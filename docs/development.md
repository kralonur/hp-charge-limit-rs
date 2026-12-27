# Development

## Desktop checks

Pull requests run tests, Clippy and installer smoke tests on Linux and Windows,
including the Windows service checks. The smoke tests use dev binaries to reuse
the dependencies built for tests. Pushes to main, manual runs and releases
build optimized binaries and upload desktop bundles. Only successful builds
on main save the shared dependency caches.

Linux CI also tests the [translation checker](../desktop/check_translations.py)
and runs it against all catalogs and both platforms' desktop source files.
It checks keys, placeholders and named arguments, and reports partial coverage.
See the [translation guide](translating.md) for local checks and examples.

## Publishing releases

The release workflow uses current stable Rust and builds static
x86_64 and ARM64 binaries. Archives include the binary, README, licenses,
systemd unit, default config, D-Bus policy, and notifier autostart entry, with
a separate SHA256 checksum. The same workflow builds an x86_64 Windows
`.exe` (static CRT) packaged as a `.zip` with README and licenses. The
Desktop workflow is reused to build the optional Linux GUI/tray bundle and
the Windows GUI/tray ZIP and unsigned Inno Setup installer. Successful optional builds are attached after
CLI publication. Optional failures do not block the CLI
release.

Use a descriptive PR title and label changes `bug`, `enhancement` or
`documentation` as appropriate. Prefer squash for a single change; rebase
when the commits stand on their own.

### Preparing a release

In the same PR, set the version in the root `Cargo.toml`, refresh `Cargo.lock`
and write [`release-notes/<tag>.md`](../release-notes/) with the full tag,
for example `release-notes/v0.6.5.md` or `release-notes/v0.6.5-beta.1.md`.
Describe the changes for users. Credit external fixes, reports, suggestions
and testing with `@username` beside the relevant change and link the evidence.
Leave downloads and checksums in Assets. Only report tests already completed.

The [notes check](../.github/workflows/check-release-notes.yml) runs on release
PRs and again on the tag. Notes must be nonblank, under 10,000 characters and
free of template placeholders. End with a full changelog link to the exact
tag (full history for a first release). The publisher uses the tag as the title
and the validated Markdown from that commit as the body. Missing or invalid
notes block publication. There is no generated fallback.

Verify all three workspaces with `--locked` and wait for both desktop checks
and the notes check. After merging, tag the reviewed commit on an up-to-date
local `main`:

```sh
version=$(cargo pkgid --locked | awk -F'[#@]' '{print $NF}')
git tag "v$version"
git push origin "v$version"
```

The AUR packages pick up new releases automatically.

A pre-release version such as `0.4.0-beta.1` is published as a GitHub
prerelease, which never becomes the repository's latest release.

The tag must match the package version. GitHub Actions publishes the
release and assets using its built-in token; no personal token is needed.
The workflow can also be run manually to build downloadable Actions
artifacts without publishing a release. Do not rerun publication to
correct an existing description.

### Correcting published release notes

To correct a published description, edit [`release-notes/<tag>.md`](../release-notes/)
in a pull request. Use the exact tag, including any prerelease suffix. On a push
to `main`, the [sync workflow](../.github/workflows/release-notes.yml) updates
only the body of the matching published release. It never changes tags or assets.
Adding, renaming or deleting a file does not publish, update or remove a release.

Keep the notes nonempty and under 10,000 characters. If someone edited the
description directly on GitHub, first bring the file in line with the live
text in a separate merge. Then submit the correction.

## Code layout

`main.rs` only parses the CLI and calls `hp_charge_limit_rs::run` (`lib.rs`).

| module | role |
|---|---|
| `cli` | clap definitions, defaults as named constants |
| `daemon/` | `mod.rs` loop: waits on a control channel with the poll interval as timeout; `limiter` the charge band state machine and exit policy; `linux` signals, `windows` service/console control |
| `firmware/` | `Mode`/`Reported`, `ChargeControl` trait (implemented by `Wmi`); `acpi_call` command building, reply validation, transport (lock, single read); `acpi_call/signature` offline Linux signature discovery; `hpqbint` the Windows `hpqBIntM` call |
| `power/` | `Energy`/`Voltage` unit types; `sysfs` (Linux) and `windows` battery/AC readings |
| `offstate` | energy record across shutdown |
| `bypass` | temporary bypass flag shared by the CLI and daemon (file under `/run`; volatile registry key on Windows) |
| `diagnose` | machine/board identification, setup checks, GBCC readback, service configuration reporting; no mode changes |
| `events/` | limiter events; `dbus` signal definitions and the daemon-side emitter (best effort, Linux) |
| `notify` | user-side helper turning those signals into desktop notifications (Linux) |
| `service/` | `systemd` queries (Linux); `windows` install/uninstall and SCM queries |
| `wmi` | minimal COM/WMI wrapper (Windows) |
| `acl` | creates/checks the Windows data directory so only SYSTEM and Administrators can change it |
| `status`, `paths` | status command, system paths |
| `desktop/locales/en.json` | English source for the dashboard and tray |
| `desktop/src/i18n.rs`, `desktop/build.rs` | shared translation macro and language preference; rebuilds when embedded catalogs change |

During normal polling, a failed threshold transition keeps the current state
and is retried on the next AC-powered poll if the threshold condition still
holds. If a startup write fails, initialization is retried on each AC-powered
poll, including between thresholds. Each retry uses the current capacity and
bypass request to select the mode. After a successful write, normal hysteresis
resumes. Successful Linux writes mean the ACPI call and its firmware status
reported no error. Some setters always return zero, even for ignored writes;
success does not independently verify the requested mode or charge flow. `finish`
consumes the limiter, so nothing ticks after it.
