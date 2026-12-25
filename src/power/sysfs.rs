//! Linux backend: battery and AC adapter readings from sysfs.

use super::{BatterySnapshot, Energy, MICRO_PER_UNIT, Voltage};
use crate::paths::{self, POWER_SUPPLY};
use std::fs;
use std::path::{Path, PathBuf};

/// sysfs distinguishes fixed (1) from programmable (2, e.g. USB PD PPS) power.
pub(crate) fn adapter_online(adapter: &Path) -> Option<bool> {
    match paths::read_trimmed(&adapter.join("online"))?.as_str() {
        "0" => Some(false),
        "1" | "2" => Some(true),
        _ => None,
    }
}

#[derive(Default)]
struct Supplies {
    battery: Option<PathBuf>,
    adapters: Vec<PathBuf>,
}

impl Supplies {
    /// Discover once per sample so hotplugged supplies appear on the next read.
    fn discover() -> Self {
        let mut found = Self::default();
        let Ok(entries) = fs::read_dir(paths::at(POWER_SUPPLY)) else {
            return found;
        };
        let mut paths: Vec<_> = entries.filter_map(Result::ok).map(|e| e.path()).collect();
        // Prefer BAT1 for compatibility, then use stable alphabetical ordering.
        paths.sort_by(|a, b| (!a.ends_with("BAT1"), a).cmp(&(!b.ends_with("BAT1"), b)));
        for path in paths {
            if paths::read_trimmed(&path.join("scope")).as_deref() == Some("Device") {
                continue;
            }
            let kind = paths::read_trimmed(&path.join("type")).unwrap_or_default();
            if kind == "Battery"
                && found.battery.is_none()
                && paths::read_trimmed(&path.join("present")).as_deref() != Some("0")
            {
                found.battery = Some(path);
            } else if matches!(kind.as_str(), "Mains" | "Wireless") || kind.starts_with("USB") {
                found.adapters.push(path);
            }
        }
        found
    }

    fn on_ac(&self) -> bool {
        self.adapters
            .iter()
            .any(|path| adapter_online(path) == Some(true))
    }

    fn attr(&self, name: &str) -> Option<String> {
        paths::read_trimmed(&self.battery.as_ref()?.join(name))
    }

    fn number(&self, name: &str) -> Option<i64> {
        self.attr(name)?.parse().ok()
    }

    fn capacity(&self) -> Option<u8> {
        self.attr("capacity")?
            .parse()
            .ok()
            .filter(|&pct| pct <= 100)
    }

    /// Full capacity relative to design capacity, including charge-based batteries.
    fn health(&self) -> Option<f64> {
        for (full, design) in [
            ("energy_full", "energy_full_design"),
            ("charge_full", "charge_full_design"),
        ] {
            if let (Some(full), Some(design)) = (self.number(full), self.number(design))
                && full >= 0
                && design > 0
            {
                return Some(full as f64 / design as f64 * 100.0);
            }
        }
        None
    }

    fn watts(&self, voltage: Option<Voltage>) -> Option<f64> {
        if let Some(power) = self.number("power_now") {
            return Some(power as f64 / MICRO_PER_UNIT);
        }
        Some(
            self.number("current_now")? as f64 / MICRO_PER_UNIT * voltage?.uv() as f64
                / MICRO_PER_UNIT,
        )
    }
}

pub fn battery_snapshot() -> BatterySnapshot {
    let supplies = Supplies::discover();
    let voltage = supplies.number("voltage_now").map(Voltage::from_uv);
    BatterySnapshot {
        capacity: supplies.capacity(),
        on_ac: supplies.on_ac(),
        status: supplies.attr("status"),
        health: supplies.health(),
        cycles: supplies.attr("cycle_count").and_then(|s| s.parse().ok()),
        power_watts: supplies.watts(voltage),
        energy: supplies.number("energy_now").map(Energy::from_uwh),
        voltage,
        manufacturer: supplies.attr("manufacturer"),
        model: supplies.attr("model_name"),
    }
}

pub(crate) fn brief_reading() -> (Option<u8>, bool) {
    let supplies = Supplies::discover();
    (supplies.capacity(), supplies.on_ac())
}

pub fn battery() -> Option<PathBuf> {
    Supplies::discover().battery
}

pub fn adapters() -> Vec<PathBuf> {
    Supplies::discover().adapters
}

pub fn on_ac() -> bool {
    Supplies::discover().on_ac()
}

pub fn capacity() -> Option<u8> {
    Supplies::discover().capacity()
}

pub fn energy() -> Option<Energy> {
    Supplies::discover()
        .number("energy_now")
        .map(Energy::from_uwh)
}

pub fn voltage() -> Option<Voltage> {
    Supplies::discover()
        .number("voltage_now")
        .map(Voltage::from_uv)
}

pub fn status() -> Option<String> {
    Supplies::discover().attr("status")
}

pub fn health() -> Option<f64> {
    Supplies::discover().health()
}

pub fn cycles() -> Option<u64> {
    Supplies::discover().attr("cycle_count")?.parse().ok()
}

pub fn power_watts() -> Option<f64> {
    let supplies = Supplies::discover();
    supplies.watts(supplies.number("voltage_now").map(Voltage::from_uv))
}

pub fn manufacturer() -> Option<String> {
    Supplies::discover().attr("manufacturer")
}

pub fn model() -> Option<String> {
    Supplies::discover().attr("model_name")
}
