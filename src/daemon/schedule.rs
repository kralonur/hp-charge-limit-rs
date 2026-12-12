//! The running limiter's next check, readable by an unprivileged `status`.

use crate::paths;
use std::fs;
use std::io::{self, Write};
use std::path::Path;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

pub(crate) struct Schedule {
    pub deadline: u64,
    pub applied_bypass: Option<bool>,
}

pub(super) fn publish(interval: Duration, applied_bypass: Option<bool>) {
    if let Some(deadline) = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .ok()
        .and_then(|elapsed| elapsed.checked_add(interval))
        .and_then(|deadline| u64::try_from(deadline.as_millis()).ok())
    {
        let _ = write(
            &paths::at(paths::NEXT_CHECK),
            std::process::id(),
            deadline,
            applied_bypass,
        );
    }
}

pub(super) fn clear() {
    let path = paths::at(paths::NEXT_CHECK);
    if read(&path, std::process::id()).is_some() {
        let _ = fs::remove_file(path);
    }
}

pub(crate) fn current_schedule(pid: u32) -> Option<Schedule> {
    read(&paths::at(paths::NEXT_CHECK), pid)
}

fn write(path: &Path, pid: u32, deadline: u64, applied_bypass: Option<bool>) -> io::Result<()> {
    // Publish the PID and deadline together so readers never see a partial update.
    let mut file =
        tempfile::NamedTempFile::new_in(path.parent().expect("schedule has a directory"))?;
    write!(file, "{pid} {deadline}")?;
    if let Some(applied) = applied_bypass {
        write!(file, " {applied}")?;
    }
    writeln!(file)?;
    #[cfg(target_os = "linux")]
    {
        use std::os::unix::fs::PermissionsExt;
        file.as_file()
            .set_permissions(fs::Permissions::from_mode(0o644))?;
    }
    file.persist(path)?;
    Ok(())
}

fn read(path: &Path, pid: u32) -> Option<Schedule> {
    let line = fs::read_to_string(path).ok()?;
    let mut fields = line.split_whitespace();
    if fields.next()?.parse::<u32>().ok()? != pid {
        return None;
    }
    // Older daemons only published the first two fields.
    Some(Schedule {
        deadline: fields.next()?.parse().ok()?,
        applied_bypass: fields.next().and_then(|s| s.parse().ok()),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn schedule_is_only_reported_for_the_running_process() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("next-check");
        assert!(read(&path, 12).is_none());
        write(&path, 12, 1_000, None).unwrap();
        let old = read(&path, 12).unwrap();
        assert_eq!(old.deadline, 1_000);
        assert_eq!(old.applied_bypass, None);
        assert!(read(&path, 13).is_none());
        write(&path, 13, 2_000, Some(true)).unwrap();
        assert!(read(&path, 12).is_none());
        let new = read(&path, 13).unwrap();
        assert_eq!(new.deadline, 2_000);
        assert_eq!(new.applied_bypass, Some(true));
        fs::write(&path, "13 partial").unwrap();
        assert!(read(&path, 13).is_none());
    }
}
