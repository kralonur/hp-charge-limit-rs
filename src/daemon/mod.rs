//! `hp-charge-limit-rs daemon`: the limiter loop the service runs.
//!
//! The loop is shared; each platform only feeds it `Control` messages:
//! signals and systemd state on Linux, Service Control Manager requests
//! (stop, pre-shutdown, sleep/resume) or Ctrl+C on Windows.

mod limiter;
#[cfg(target_os = "linux")]
mod linux;
mod schedule;
#[cfg(windows)]
mod windows;

#[cfg(target_os = "linux")]
use self::linux as platform;
#[cfg(windows)]
use self::windows as platform;

use crate::cli::DaemonOpts;
#[cfg(target_os = "linux")]
use crate::events::Emitter;
use crate::events::Event;
use crate::firmware::Wmi;
use crate::{bypass, offstate, paths, power};
use anyhow::{Context, Result};
use hp_charge_limit_protocol::StopAction;
use limiter::{Band, Exit, ExitPolicy, Limiter};
pub(crate) use schedule::current_schedule;
use std::fs::File;
use std::path::Path;
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender};
use std::time::{Duration, Instant};

/// Used when capacity can't be read at start or exit: counts as empty, so
/// the battery charges rather than holds.
const UNKNOWN_CAPACITY: u8 = 0;

/// What the platform asks of the running loop.
pub enum Control {
    /// Leave the loop and set the exit mode
    Exit(Exit),
    /// Set the shutdown mode before sleep/hibernate, then answer on the sender
    #[cfg_attr(not(windows), allow(dead_code))]
    Suspend(Sender<()>),
    /// Back from sleep/hibernate: report the off period, limit afresh
    #[cfg_attr(not(windows), allow(dead_code))]
    Resume,
}

/// Where limiter events go: D-Bus signals on Linux when enabled.
struct Publisher {
    #[cfg(target_os = "linux")]
    emitter: Option<Emitter>,
}

impl Publisher {
    #[cfg_attr(not(target_os = "linux"), allow(unused_variables))]
    fn new(o: &DaemonOpts) -> Self {
        Publisher {
            #[cfg(target_os = "linux")]
            emitter: o.notify.then(Emitter::new),
        }
    }

    /// Sends the limiter's new events, or drops them with notifications
    /// off; taken either way so they never pile up.
    fn publish(&mut self, limiter: &mut Limiter) {
        let events: Vec<Event> = limiter.take_events();
        #[cfg(target_os = "linux")]
        if let Some(emitter) = self.emitter.as_mut() {
            emitter.emit_all(events);
        }
        #[cfg(not(target_os = "linux"))]
        drop(events);
    }
}

fn exit_policy(o: &DaemonOpts) -> ExitPolicy {
    if bypass::enabled() {
        ExitPolicy {
            off_mode: StopAction::Auto,
            off_min: o.off_min,
            stop_mode: StopAction::Auto,
        }
    } else {
        ExitPolicy {
            off_mode: o.off_mode,
            off_min: o.off_min,
            stop_mode: o.stop_mode,
        }
    }
}

fn capacity() -> u8 {
    power::capacity().unwrap_or(UNKNOWN_CAPACITY)
}

/// `hold`, `auto`, ... or `keep` for what an exit left set.
fn action(left: Option<crate::firmware::Mode>) -> String {
    left.map_or(StopAction::Keep.to_string(), |mode| mode.to_string())
}

/// Held by a daemon or a guarded manual write, never by status readers.
pub(crate) fn lock_controller() -> Result<File> {
    #[cfg(windows)]
    paths::secure_data_dir()?;
    daemon_lock(&paths::at(paths::DAEMON_LOCK))
}

fn daemon_lock(path: &Path) -> Result<File> {
    let lock = File::options()
        .write(true)
        .create(true)
        .truncate(false)
        .open(path)
        .with_context(|| format!("open {}", path.display()))?;
    lock.try_lock()
        .context("Charge control is busy. Stop the service or foreground daemon and try again.")?;
    Ok(lock)
}

pub fn run(o: &DaemonOpts) -> Result<()> {
    o.validate()?;
    platform::run(o)
}

/// Returns whether the saved measurement still needs a current reading.
fn report_off_state() -> bool {
    if let Some(line) = offstate::report() {
        println!("{line}");
        return false;
    }
    offstate::pending()
}

/// The limiter loop until `Control::Exit` (or the sender is gone).
fn run_loop(o: &DaemonOpts, controls: Receiver<Control>) -> Result<()> {
    #[cfg(target_os = "linux")]
    let notify = format!(" notify={}", o.notify);
    #[cfg(not(target_os = "linux"))]
    let notify = String::new();
    println!(
        "hp-charge-limit-rs: stop={}% start={}% poll={}s run={} off={} (min {}%) stop-mode={}{notify}",
        o.stop, o.start, o.interval, o.run_mode, o.off_mode, o.off_min, o.stop_mode
    );
    let mut report_pending = report_off_state();
    let mut quick_retries = 2;

    let band = Band {
        stop: o.stop,
        start: o.start,
        run_mode: o.run_mode,
    };
    let interval = Duration::from_secs(o.interval);
    let mut wmi = Wmi;
    let mut publisher = Publisher::new(o);
    let mut limiter = Limiter::start(band, capacity(), bypass::enabled(), &mut wmi);
    publisher.publish(&mut limiter);
    let tick = |limiter: &mut Limiter, publisher: &mut Publisher, wmi: &mut Wmi| {
        if let Some(reading) = power::reading() {
            limiter.tick(reading, bypass::enabled(), wmi);
            publisher.publish(limiter);
        }
    };
    let exit = loop {
        let waiting_since = Instant::now();
        schedule::publish(interval, limiter.applied_bypass());
        // Retry twice after startup or resume without moving the poll deadline.
        // If energy still isn't available, retry only at regular charge polls.
        let control = loop {
            let remaining = interval.saturating_sub(waiting_since.elapsed());
            let delay = Duration::from_secs(1);
            if !report_pending || quick_retries == 0 || remaining <= delay {
                break controls.recv_timeout(remaining);
            }
            match controls.recv_timeout(delay) {
                Err(RecvTimeoutError::Timeout) => {
                    quick_retries -= 1;
                    report_pending = report_off_state();
                }
                control => break control,
            }
        };
        match control {
            Err(RecvTimeoutError::Timeout) => {
                tick(&mut limiter, &mut publisher, &mut wmi);
                if report_pending {
                    report_pending = report_off_state();
                }
            }
            Ok(Control::Suspend(done)) => {
                // Don't consume the new suspend record before resume.
                report_pending = false;
                let capacity = capacity();
                let left = limiter.suspend(&exit_policy(o), capacity, &mut wmi);
                if let Ok(mode) = left {
                    offstate::save(capacity, &action(mode));
                }
                let _ = done.send(());
            }
            Ok(Control::Resume) => {
                report_pending = report_off_state();
                quick_retries = 2;
                limiter.resume();
                tick(&mut limiter, &mut publisher, &mut wmi);
            }
            Ok(Control::Exit(exit)) => break exit,
            Err(RecvTimeoutError::Disconnected) => break Exit::ServiceStop,
        }
    };

    schedule::clear();
    let capacity = capacity();
    let left = limiter.finish(exit, &exit_policy(o), capacity, &mut wmi)?;
    if exit == Exit::Shutdown {
        offstate::save(capacity, &action(left));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_one_daemon_until_the_owner_exits() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("daemon.lock");
        let owner = daemon_lock(&path).unwrap();
        assert!(daemon_lock(&path).is_err());
        drop(owner);
        daemon_lock(&path).unwrap();
    }
}
