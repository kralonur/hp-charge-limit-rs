# Using the CLI

```sh
sudo hp-charge-limit-rs status --watch 60   # energy over 60 s: charging or not
sudo hp-charge-limit-rs set hold            # one-off mode change
sudo hp-charge-limit-rs set auto            # restore normal charging
journalctl -u hp-charge-limit-rs -b         # daemon log for this boot
```

`set` makes a one-time firmware change; it does not pause or reconfigure the
daemon. A running service or foreground daemon can overwrite it on a later
poll, even after `set auto` reports success. To allow a full charge while
the daemon is running, use [`bypass on`](#temporary-full-charge-bypass);
use `bypass off` to resume limiting.
Stop the service first if you want manual control.

Status also shows battery manufacturer/model, health
(full capacity relative to design capacity), cycle count, and power in watts.
Missing readings are shown as `?`. Power uses `power_now`, or current × voltage
when available; health supports both energy- and charge-based sysfs values.
Power measures battery power flow, not total laptop consumption; zero is normal
when the adapter powers the laptop and the battery is neither charging nor
discharging. Cycle count is firmware-reported: a zero may mean an unused battery
or an unimplemented/inaccurate firmware reading. Health is a capacity estimate,
not an independent battery diagnostic.

## Setup diagnostics

```sh
sudo hp-charge-limit-rs diagnose
```

Reports the machine (vendor, model, board ID, BIOS version) for compatibility
reports, then checks battery discovery and capacity, external power supplies,
the `acpi_call` interface and access permissions, and firmware mode readback.
Reports service state and systemd unit/configuration paths; it does not
validate configuration values. An offline adapter is normal. Missing required
supplies, invalid readings, access failures, or failed firmware queries give a
nonzero exit status. An inactive/missing service or unavailable systemd is only
a warning, since manual commands do not require the service.

No charge modes are set, modules loaded, or services changed. Firmware readback
first discovers signatures with `iasl`, then issues a GBCC or GBCO query
through `/proc/acpi/call` (requiring write access), not a mode-setting call.
Running without sudo can report permission failures. Successful diagnostics do not prove firmware compatibility or actual
charge blocking.

## Temporary full-charge bypass

Use bypass, not `set auto`, when you want a full charge while the service
or a foreground daemon is running. Bypass pauses the daemon's charge limits;
`set auto` only changes the firmware once and can be overridden by the daemon.

```sh
sudo hp-charge-limit-rs bypass on    # pause thresholds and allow normal charging
sudo hp-charge-limit-rs bypass off   # resume the configured charge band
```

On Windows, from an administrator terminal:

```powershell
.\hp-charge-limit-rs.exe bypass on    # allow a full charge without uninstalling the service
.\hp-charge-limit-rs.exe bypass off   # resume the configured charge band
```

The daemon must be running. Changes take effect on its next AC-powered poll;
`status` shows the request. In full `status --json`, `bypass` is the request
and `applied_bypass` is the last policy the running service successfully
applied (`null` when unknown). This does not measure actual charge flow.
While enabled, the daemon requests auto instead of enforcing thresholds,
including when it exits at shutdown or service stop. Turning bypass off
reapplies the startup policy on the next AC-powered poll: auto at or below
the start threshold, otherwise the configured run mode.

The flag lives at `/run/hp-charge-limit-rs.bypass` on Linux and in a volatile
registry key on Windows. A service restart keeps it but a reboot clears it.
Bypass allows a full charge while powered off too; after boot, normal limiting
resumes. While on AC, failed bypass/resume writes
are retried on subsequent polls. Shutdown and service-stop writes are attempted
once. A failed final write is logged and makes a foreground daemon or
`service stop` return an error. If the service reports a failed stop-mode
write during `service uninstall`, the command returns an error and leaves
the service installed. An explicit `keep` skips the write unless bypass
overrides it.

## Daemon options

Each is a `daemon` flag or the environment variable in brackets
(the conf file sets these; a flag wins over the variable).

- `--stop` / `--start` (`HP_CHARGE_LIMIT_RS_STOP` / `_START`): stop and resume thresholds
  while running (defaults: stop 50%, start 40%)
- `--run-mode inhibit` (`_RUN_MODE`): mode used at `--stop` (`hold` also works, orange LED)
- `--off-mode hold` (`_OFF_MODE`): mode set at shutdown/reboot (`inhibit`, `auto`, `keep`)
- `--off-min` (`_OFF_MIN`): at shutdown, at or below this threshold use auto
  to charge while off (default: 40%)
- `--stop-mode auto` (`_STOP_MODE`): mode set when only the service is stopped (`systemctl stop`);
  with auto a stopped service leaves the laptop stock, including while off
- `--interval 30` (`_INTERVAL`): poll interval in seconds (minimum 5)
- `--notify true` (`_NOTIFY`): broadcast D-Bus signals for desktop
  notifications; `false` keeps the daemon off the bus entirely

Percentages must be within 0–100, with `start < stop` and `stop >= 1`.
`--run-mode` accepts `auto`, `inhibit`, or `hold`; both exit modes also accept
`keep`. With `--off-mode keep`, the low-battery override does not change the
mode. The config file is read by the systemd service, not by direct CLI runs.

At start it requests auto at or below `start`, otherwise the run mode,
replacing a hold left from shutdown. While running, it stops charging at
`stop` and resumes at `start`; ticks on battery leave the mode alone.
Only one daemon can run at a time, including foreground runs. The dashboard
uses `set --require-idle` to avoid racing the daemon. Plain `set` still allows
a one-time override that the next poll can undo.

On Linux, the daemon uses the shutdown policy if `systemctl is-system-running` reports
`stopping` or cannot determine the system state. A valid `degraded` state
still uses the normal service-stop policy.
At shutdown it saves energy_now; at the next start it logs
`off N min in hold: 51% -> 51%, energy +0 mWh` (journal, and in `status`).
