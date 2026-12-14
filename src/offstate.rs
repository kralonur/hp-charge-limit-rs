//! Energy before shutdown is saved, so the next start can report what
//! happened while the PC was off.

use crate::paths::{self, OFF_STATE};
use crate::power::{self, Energy};
use std::fs;
use std::path::PathBuf;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

const SECS_PER_MIN: u64 = 60;
/// The last report is kept here for `status`.
const LAST_SUFFIX: &str = ".last";

/// One line: `<unix secs> <energy µWh> <capacity %> <action>`.
struct Record {
    at: SystemTime,
    energy: Energy,
    capacity: u8,
    action: String,
}

impl Record {
    fn to_line(&self) -> String {
        let secs = self
            .at
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_secs();
        format!(
            "{secs} {} {} {}\n",
            self.energy.uwh(),
            self.capacity,
            self.action
        )
    }

    fn parse(line: &str) -> Option<Self> {
        let mut f = line.split_whitespace();
        Some(Record {
            at: UNIX_EPOCH.checked_add(Duration::from_secs(f.next()?.parse().ok()?))?,
            energy: Energy::from_uwh(f.next()?.parse::<i64>().ok().filter(|&v| v >= 0)?),
            capacity: f.next()?.parse().ok()?,
            action: f.next()?.to_string(),
        })
    }
}

fn last_path() -> PathBuf {
    let mut path = paths::at(OFF_STATE).into_os_string();
    path.push(LAST_SUFFIX);
    path.into()
}

pub fn save(capacity: u8, action: &str) {
    let Some(energy) = power::energy().filter(|e| e.uwh() >= 0) else {
        return;
    };
    let record = Record {
        at: SystemTime::now(),
        energy,
        capacity,
        action: action.into(),
    };
    let path = paths::at(OFF_STATE);
    if let Err(e) = paths::ensure_dir_for(&path) {
        eprintln!("off-state not saved: {e:#}");
        return;
    }
    let _ = fs::write(path, record.to_line());
}

/// Consumes the saved record and describes the off period, e.g.
/// `off 12 min in hold: 51% -> 51%, energy +0 mWh`.
pub fn report() -> Option<String> {
    let path = paths::at(OFF_STATE);
    let Some(record) = Record::parse(&fs::read_to_string(&path).ok()?) else {
        let _ = fs::remove_file(&path);
        return None;
    };
    // Battery readings may not be ready yet at boot or on resume.
    let energy = power::energy().filter(|e| e.uwh() >= 0)?;
    let mins = record.at.elapsed().unwrap_or_default().as_secs() / SECS_PER_MIN;
    let line = format!(
        "off {mins} min in {}: {}% -> {}%, energy {:+} mWh",
        record.action,
        record.capacity,
        power::capacity().map_or("?".into(), |c| c.to_string()),
        (energy - record.energy).mwh()
    );
    if let Err(e) = fs::write(last_path(), format!("{line}\n")) {
        eprintln!("off-state report not saved: {e}");
        return None;
    }
    let _ = fs::remove_file(path);
    Some(line)
}

pub(crate) fn pending() -> bool {
    paths::at(OFF_STATE).exists()
}

/// Never present an older report as the result of a pending measurement.
pub fn last() -> Option<String> {
    if pending() {
        return None;
    }
    paths::read_trimmed(&last_path())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn invalid_records_cannot_overflow_time_or_energy_delta() {
        assert!(Record::parse("18446744073709551615 10000000 45 hold").is_none());
        assert!(Record::parse("123 -9223372036854775808 45 hold").is_none());
        let line = "123 10000000 45 hold\n";
        assert_eq!(Record::parse(line).unwrap().to_line(), line);
    }
}
