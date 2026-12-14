use super::*;

const BAND: Band = Band {
    start: 40,
    stop: 50,
    run_mode: Mode::Inhibit,
};
const POLICY: ExitPolicy = ExitPolicy {
    off_mode: StopAction::Hold,
    off_min: 30,
    stop_mode: StopAction::Auto,
};

#[derive(Default)]
struct Firmware {
    writes: Vec<Mode>,
    fail: bool,
}

impl ChargeControl for Firmware {
    fn set(&mut self, mode: Mode) -> Result<()> {
        self.writes.push(mode);
        ensure!(!self.fail, "write rejected");
        Ok(())
    }
}

fn ac(capacity: u8) -> Reading {
    Reading {
        capacity,
        on_ac: true,
    }
}

#[test]
fn hysteresis_and_reassertion_at_inclusive_thresholds() {
    let mut fw = Firmware::default();
    let mut limiter = Limiter::start(BAND, 40, false, &mut fw);
    for capacity in [41, 49, 50, 51, 49, 41, 40, 39] {
        limiter.tick(ac(capacity), false, &mut fw);
    }
    assert_eq!(
        fw.writes,
        [
            Mode::Auto,
            Mode::Inhibit,
            Mode::Inhibit,
            Mode::Auto,
            Mode::Auto
        ]
    );
    assert_eq!(
        limiter.take_events(),
        [
            Event::LimitReached { capacity: 50 },
            Event::ChargingResumed { capacity: 40 },
        ]
    );
}

#[test]
fn auto_run_mode_does_not_announce_limit_or_release() {
    let mut fw = Firmware::default();
    let band = Band {
        run_mode: Mode::Auto,
        ..BAND
    };
    let mut limiter = Limiter::start(band, 40, false, &mut fw);
    limiter.tick(ac(50), false, &mut fw);
    limiter.tick(ac(40), false, &mut fw);
    assert_eq!(fw.writes, [Mode::Auto; 3]);
    assert!(limiter.take_events().is_empty());

    limiter.tick(ac(50), true, &mut fw);
    assert_eq!(
        limiter.take_events(),
        [Event::BypassChanged { enabled: true }]
    );
    fw.fail = true;
    limiter.tick(ac(50), false, &mut fw);
    assert!(matches!(
        limiter.take_events().as_slice(),
        [Event::WriteFailed { .. }]
    ));
}

#[test]
fn failed_start_retries_inside_band_and_notifies_once_per_failure_run() {
    let mut fw = Firmware {
        fail: true,
        ..Default::default()
    };
    let mut limiter = Limiter::start(BAND, 45, false, &mut fw);
    limiter.tick(ac(46), false, &mut fw);
    assert_eq!(limiter.applied_bypass(), None);
    assert_eq!(fw.writes, [Mode::Inhibit; 2]);
    assert!(matches!(
        limiter.take_events().as_slice(),
        [Event::WriteFailed {
            mode: Mode::Inhibit,
            ..
        }]
    ));
    fw.fail = false;
    limiter.tick(ac(45), false, &mut fw);
    assert_eq!(limiter.state, State::Limiting);
    assert!(limiter.take_events().is_empty());
    fw.fail = true;
    limiter.tick(ac(40), false, &mut fw);
    assert_eq!(limiter.state, State::Limiting);
    assert!(matches!(
        limiter.take_events().as_slice(),
        [Event::WriteFailed {
            mode: Mode::Auto,
            ..
        }]
    ));
    fw.fail = false;
    limiter.tick(ac(40), false, &mut fw);
    assert_eq!(
        limiter.take_events(),
        [Event::ChargingResumed { capacity: 40 }]
    );
}

#[test]
fn bypass_waits_for_ac_and_successful_writes_in_both_directions() {
    let mut fw = Firmware::default();
    let mut limiter = Limiter::start(BAND, 45, false, &mut fw);
    limiter.tick(
        Reading {
            capacity: 45,
            on_ac: false,
        },
        true,
        &mut fw,
    );
    assert_eq!(fw.writes, [Mode::Inhibit]);
    for enabled in [true, false] {
        fw.fail = true;
        limiter.tick(ac(45), enabled, &mut fw);
        assert_eq!(limiter.applied_bypass(), Some(!enabled));
        assert!(matches!(
            limiter.take_events().as_slice(),
            [Event::WriteFailed { .. }]
        ));
        fw.fail = false;
        limiter.tick(ac(45), enabled, &mut fw);
        assert_eq!(limiter.applied_bypass(), Some(enabled));
        assert_eq!(limiter.take_events(), [Event::BypassChanged { enabled }]);
    }
    assert_eq!(
        fw.writes,
        [
            Mode::Inhibit,
            Mode::Auto,
            Mode::Auto,
            Mode::Inhibit,
            Mode::Inhibit
        ]
    );
}

#[test]
fn suspend_protects_off_mode_and_recovers_even_if_resume_is_missed() {
    for explicit_resume in [true, false] {
        let mut fw = Firmware::default();
        let mut limiter = Limiter::start(BAND, 40, false, &mut fw);
        assert_eq!(
            limiter.suspend(&POLICY, 45, &mut fw).unwrap(),
            Some(Mode::Hold)
        );
        limiter.tick(ac(45), false, &mut fw);
        assert_eq!(limiter.applied_bypass(), None);
        assert_eq!(fw.writes, [Mode::Auto, Mode::Hold]);
        if explicit_resume {
            limiter.resume();
        }
        limiter.tick(ac(45), false, &mut fw);
        assert_eq!(fw.writes, [Mode::Auto, Mode::Hold, Mode::Inhibit]);
    }
}

#[test]
fn shutdown_override_and_explicit_keep_are_distinct_from_write_failure() {
    for (exit, capacity, expected) in [
        (Exit::Shutdown, 31, Mode::Hold),
        (Exit::Shutdown, 30, Mode::Auto),
        (Exit::Shutdown, 0, Mode::Auto),
        (Exit::ServiceStop, 80, Mode::Auto),
    ] {
        let mut fw = Firmware::default();
        let limiter = Limiter::start(BAND, 80, false, &mut fw);
        assert_eq!(
            limiter.finish(exit, &POLICY, capacity, &mut fw).unwrap(),
            Some(expected)
        );
        assert_eq!(fw.writes, [Mode::Inhibit, expected]);
    }
    for exit in [Exit::Shutdown, Exit::ServiceStop] {
        let mut fw = Firmware::default();
        let limiter = Limiter::start(BAND, 80, false, &mut fw);
        fw.fail = true;
        assert!(limiter.finish(exit, &POLICY, 80, &mut fw).is_err());
        assert_eq!(fw.writes.len(), 2);
    }
    let keep = ExitPolicy {
        off_mode: StopAction::Keep,
        ..POLICY
    };
    let mut fw = Firmware::default();
    let limiter = Limiter::start(BAND, 80, false, &mut fw);
    assert_eq!(
        limiter.finish(Exit::Shutdown, &keep, 0, &mut fw).unwrap(),
        None
    );
    assert_eq!(fw.writes, [Mode::Inhibit]);
}
