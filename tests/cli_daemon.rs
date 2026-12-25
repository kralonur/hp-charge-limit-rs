#![cfg(target_os = "linux")]

use std::fs;
use std::process::{Command, Stdio};
use std::thread::sleep;
use std::time::{Duration, Instant};

// No systemctl on PATH and no ACPI tables or hardware in the fixture.
fn cli(root: &std::path::Path) -> Command {
    let mut command = Command::new(env!("CARGO_BIN_EXE_hp-charge-limit-rs"));
    command
        .env_clear()
        .env("PATH", root)
        .env("HP_CHARGE_LIMIT_RS_TEST_ROOT", root.to_str().unwrap());
    command
}

#[test]
fn daemon_retries_a_missing_energy_reading_without_waiting_for_a_charge_poll() {
    check_delayed_energy("60", Duration::ZERO);
}

#[test]
fn daemon_retries_at_the_next_poll_when_energy_is_still_missing_after_two_seconds() {
    check_delayed_energy("5", Duration::from_secs(3));
}

fn check_delayed_energy(interval: &str, delay: Duration) {
    let root = tempfile::tempdir().unwrap();
    let root = root.path();
    let schedule = root.join("run/hp-charge-limit-rs.next-check");
    let record = root.join("var/lib/hp-charge-limit-rs/off-state");
    let battery = root.join("sys/class/power_supply/BAT1");
    fs::create_dir(root.join("run")).unwrap();
    fs::create_dir_all(&battery).unwrap();
    fs::write(battery.join("type"), "Battery").unwrap();
    fs::write(battery.join("capacity"), "74").unwrap();
    fs::create_dir_all(record.parent().unwrap()).unwrap();
    fs::write(&record, "123 25000000 72 hold\n").unwrap();

    let mut child = cli(root)
        .args(["daemon", "--notify=false", "--interval", interval])
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    let deadline = Instant::now() + Duration::from_secs(10);
    while !schedule.exists() && Instant::now() < deadline {
        sleep(Duration::from_millis(10));
    }
    let initial_schedule = fs::read(&schedule);
    sleep(delay);
    let pending = record.exists();
    fs::write(battery.join("energy_now"), "26000000").unwrap();
    while record.exists() && Instant::now() < deadline {
        sleep(Duration::from_millis(10));
    }
    // SIGTERM would save a new shutdown record, obscuring the result.
    child.kill().unwrap();
    child.wait().unwrap();

    assert!(pending, "the daemon discarded the pending record");
    if delay.is_zero() {
        assert_eq!(fs::read(schedule).unwrap(), initial_schedule.unwrap());
    }
    assert!(!record.exists());
    assert!(
        fs::read_to_string(record.with_extension("last"))
            .unwrap()
            .ends_with("in hold: 72% -> 74%, energy +1000 mWh\n")
    );
}

#[test]
fn foreground_daemon_guards_manual_writes_and_reports_shutdown_failure() {
    let root = tempfile::tempdir().unwrap();
    let run = root.path().join("run");
    let schedule = run.join("hp-charge-limit-rs.next-check");
    let record = root.path().join("var/lib/hp-charge-limit-rs/off-state");
    fs::create_dir(&run).unwrap();
    let battery = root.path().join("sys/class/power_supply/BAT1");
    fs::create_dir_all(&battery).unwrap();
    fs::write(battery.join("type"), "Battery").unwrap();
    fs::write(battery.join("capacity"), "74").unwrap();
    fs::write(battery.join("energy_now"), "26000000").unwrap();

    fs::create_dir_all(record.parent().unwrap()).unwrap();
    fs::write(&record, "18446744073709551615 10000000 45 hold\n").unwrap();

    let cli = || cli(root.path());
    for mode in ["hold", "keep"] {
        let mut child = cli()
            .args(["daemon", "--notify=false", "--off-mode", mode])
            .stdout(Stdio::null())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        let deadline = Instant::now() + Duration::from_secs(5);
        let mut manual = None;
        while child.try_wait().unwrap().is_none() {
            if Instant::now() >= deadline {
                child.kill().unwrap();
                child.wait().unwrap();
                panic!("daemon did not start and stop in time");
            }
            if manual.is_none() && schedule.exists() {
                manual = Some(
                    cli()
                        .args(["set", "auto", "--require-idle"])
                        .output()
                        .unwrap(),
                );
                Command::new("kill")
                    .args(["-TERM", &child.id().to_string()])
                    .status()
                    .unwrap();
            }
            sleep(Duration::from_millis(10));
        }
        let result = child.wait_with_output().unwrap();
        let manual = manual.unwrap();
        assert!(!manual.status.success());
        assert!(String::from_utf8_lossy(&manual.stderr).contains("Charge control is busy"));
        assert!(!schedule.exists());
        assert_eq!(result.status.success(), mode == "keep");
        if mode == "hold" {
            assert!(
                String::from_utf8_lossy(&result.stderr)
                    .contains("shutdown: cap=74% -> hold FAILED")
            );
            assert!(!record.exists());
        } else {
            assert!(
                fs::read_to_string(&record)
                    .unwrap()
                    .ends_with(" 26000000 74 keep\n")
            );
        }
    }
}
