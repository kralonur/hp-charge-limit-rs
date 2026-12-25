# Contributing

**Want to translate the dashboard and tray?** Follow the
[translation guide](docs/translating.md). You can contribute a single JSON
file using GitHub's editor. No Rust toolchain or HP laptop is required.

For a compatibility report, see [Tested models](README.md#tested-models).
Include the model, board ID, BIOS version, OS and what you actually observed.
Remove serial numbers and other identifying details. Firmware readback alone
doesn't prove charging stopped.

## Code changes

Open a focused pull request against `main`. Explain the behavior change, how
you tested it, and which platforms you couldn't test. Keep CLI arguments,
the JSON protocol and firmware behavior independent of display language.

Run the checks for the workspaces you changed from the repository root:

```sh
cargo test --locked
cargo test --locked --manifest-path desktop/Cargo.toml --features tray
cargo test --locked --manifest-path gui/Cargo.toml
python3 -B desktop/test_check_translations.py
python3 desktop/check_translations.py
```

Use `cargo fmt --check` and `cargo clippy --locked --all-targets -- -D warnings`
with the corresponding `--manifest-path`. For the desktop crate, pass
`--features tray` to tests and Clippy, **not** to `cargo fmt`. For example:

```sh
cargo fmt --check --manifest-path desktop/Cargo.toml
cargo clippy --locked --manifest-path desktop/Cargo.toml --features tray --all-targets -- -D warnings
```

See the [desktop build instructions](docs/desktop.md) for platform dependencies.
Local tests don't require changing firmware settings or installing a service.
