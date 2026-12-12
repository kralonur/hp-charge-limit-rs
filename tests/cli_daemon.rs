#![cfg(target_os = "linux")]

use std::fs;
use std::process::{Command, Stdio};
use std::thread::sleep;
use std::time::{Duration, Instant};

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

    // No systemctl, ACPI tables or real hardware. The shutdown policy must win.
    let cli = || {
        let mut command = Command::new(env!("CARGO_BIN_EXE_hp-charge-limit-rs"));
        command.env_clear().env("PATH", root.path()).env(
            "HP_CHARGE_LIMIT_RS_TEST_ROOT",
            root.path().to_str().unwrap(),
        );
        command
    };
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
