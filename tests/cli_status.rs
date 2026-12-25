#![cfg(target_os = "linux")]

use hp_charge_limit_protocol::{API_VERSION, StatusSnapshot, WatchResult};
use std::fs;
use std::process::Command;

#[test]
fn status_and_diagnostics_agree_on_usb_power() {
    let root = tempfile::tempdir().unwrap();
    let adapter = root.path().join("sys/class/power_supply/USB");
    fs::create_dir_all(&adapter).unwrap();
    fs::write(adapter.join("type"), "USB_PD\n").unwrap();
    let cli = |args: &[&str]| {
        Command::new(env!("CARGO_BIN_EXE_hp-charge-limit-rs"))
            .env(
                "HP_CHARGE_LIMIT_RS_TEST_ROOT",
                root.path().to_str().unwrap(),
            )
            .args(args)
            .output()
            .unwrap()
    };

    for (value, on_ac, mark, detail) in [
        ("2", true, "ok", "online"),
        ("1", true, "ok", "online"),
        ("0", false, "ok", "offline (normal when unplugged)"),
        ("3", false, "fail", "missing or invalid online attribute"),
    ] {
        fs::write(adapter.join("online"), format!("{value}\n")).unwrap();
        let status = cli(&["status", "--json", "--brief"]);
        let snapshot: StatusSnapshot = serde_json::from_slice(&status.stdout).unwrap();
        assert_eq!(snapshot.battery.on_ac, on_ac, "online={value}");

        // Other diagnostics fail because the fixture has no firmware interface.
        let report = cli(&["diagnose"]);
        let report = String::from_utf8_lossy(&report.stdout);
        let line = format!("[{mark}] {}: {detail}", adapter.display());
        assert!(report.contains(&line), "{line} missing from {report}");
    }
}

#[test]
fn status_json_reads_battery_and_bypass_without_firmware_access() {
    let root = tempfile::tempdir().unwrap();
    let fixture = |path: &str, value: &str| {
        let path = root.path().join(path);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, value).unwrap();
    };
    for (name, value) in [
        ("type", "Battery"),
        ("capacity", "74"),
        ("status", "Not charging"),
        ("energy_now", "26000000"),
        ("voltage_now", "11490000"),
        ("current_now", "2000000"),
        ("charge_full", "4000"),
        ("charge_full_design", "5000"),
        ("cycle_count", "137"),
        ("manufacturer", "HP"),
        ("model_name", "test pack"),
    ] {
        fixture(&format!("sys/class/power_supply/BAT1/{name}"), value);
    }
    fixture("sys/class/power_supply/BAT0/type", "Battery");
    fixture("sys/class/power_supply/BAT0/capacity", "19");
    fixture("sys/class/power_supply/AC/type", "Mains");
    fixture("sys/class/power_supply/AC/online", "1");
    fixture("run/hp-charge-limit-rs.bypass", "");
    fixture(
        "var/lib/hp-charge-limit-rs/off-state.last",
        "off 12 min in hold",
    );
    fixture("proc/acpi/call", "unchanged");

    let status = |args: &[&str]| {
        let output = Command::new(env!("CARGO_BIN_EXE_hp-charge-limit-rs"))
            .env("HP_CHARGE_LIMIT_RS_TEST_ROOT", root.path())
            .args(["status", "--json"])
            .args(args)
            .output()
            .unwrap();
        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
        output.stdout
    };
    let full: StatusSnapshot = serde_json::from_slice(&status(&[])).unwrap();
    assert_eq!(full.api_version, API_VERSION);
    assert_eq!(full.battery.capacity, Some(74));
    assert_eq!(full.battery.status.as_deref(), Some("Not charging"));
    assert_eq!(full.battery.energy_uwh, Some(26_000_000));
    assert_eq!(full.battery.voltage_uv, Some(11_490_000));
    assert_eq!(full.battery.health, Some(80.0));
    assert_eq!(full.battery.cycles, Some(137));
    assert_eq!(full.battery.power_watts, Some(22.98));
    assert_eq!(full.battery.manufacturer.as_deref(), Some("HP"));
    assert_eq!(full.battery.model.as_deref(), Some("test pack"));
    assert!(full.battery.on_ac && full.bypass);
    assert_eq!(full.last_off.as_deref(), Some("off 12 min in hold"));
    assert!(full.driver_hint.is_none());

    fixture(
        "var/lib/hp-charge-limit-rs/off-state",
        "123 25000000 72 hold",
    );
    let pending: StatusSnapshot = serde_json::from_slice(&status(&[])).unwrap();
    assert!(
        pending.last_off.is_none(),
        "showed an older report while pending"
    );

    let brief: StatusSnapshot = serde_json::from_slice(&status(&["--brief"])).unwrap();
    assert_eq!(brief.battery.capacity, full.battery.capacity);
    assert!(brief.battery.on_ac && brief.bypass);
    assert!(brief.battery.energy_uwh.is_none());
    assert!(brief.settings.is_none() && brief.startup.is_none() && brief.last_off.is_none());
    assert!(brief.next_check_unix_ms.is_none());

    for (value, expected) in [
        ("0", Some(0)),
        ("100", Some(100)),
        ("101", None),
        ("255", None),
    ] {
        fixture("sys/class/power_supply/BAT1/capacity", value);
        for args in [&[][..], &["--brief"]] {
            let snapshot: StatusSnapshot = serde_json::from_slice(&status(args)).unwrap();
            assert_eq!(
                snapshot.battery.capacity, expected,
                "capacity={value} {args:?}"
            );
            assert!(snapshot.battery.on_ac);
        }
    }
    fixture("sys/class/power_supply/BAT1/capacity", "74");
    fixture("sys/class/power_supply/BAT1/present", "0");
    fixture("sys/class/power_supply/AC/scope", "Device");
    let changed: StatusSnapshot = serde_json::from_slice(&status(&["--brief"])).unwrap();
    assert_eq!(changed.battery.capacity, Some(19));
    assert!(!changed.battery.on_ac);
    fixture("sys/class/power_supply/BAT1/present", "1");

    let watch: WatchResult = serde_json::from_slice(&status(&["--watch", "1"])).unwrap();
    assert_eq!(watch.flow, "no charge flow");
    assert_eq!(watch.delta_mwh, 0);
    assert_eq!(watch.seconds, 1);
    assert_eq!(
        fs::read_to_string(root.path().join("proc/acpi/call")).unwrap(),
        "unchanged"
    );
}
