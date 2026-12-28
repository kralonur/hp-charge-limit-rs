# HP Charge Limit

Stop your HP laptop from charging past a limit you choose, for example 80%.
Use the desktop app or command line on Windows and Linux.

[Models](#tested-models) · [Windows](#windows-desktop) · [Linux](#linux-desktop) · [Downloads](https://github.com/kralonur/hp-charge-limit-rs/releases/latest)

<p align="center">
  <img src="docs/images/desktop-dashboard.png" width="600"
    alt="HP Charge Limit dashboard: plugged in at 80%, not charging, with charge limiting on and a Charge to full button">
</p>

## Main features

- **Custom limits:** Stop at 80% and resume at 75%, or set your own percentages.
- **Shutdown limits:** Block or slow charging while off on supported boards.
- **Charge to full:** Pause limiting until you resume it or reboot.
- **Background service:** Apply limits at boot without opening the dashboard.
- **Timed checks:** Measure charge flow instead of relying on the battery icon.

## Is it safe for my laptop?

HP Charge Limit uses the laptop's own firmware controls. It doesn't flash the
BIOS, change BIOS settings, disconnect the battery or force it to discharge.
If you're already at 85% when you set an 80% limit, the battery can stay at
85% until you unplug and use it.

> [!IMPORTANT]
> This unofficial tool has no warranty. It doesn't check your model against
> a list. Reading the firmware successfully doesn't prove it can stop charging.
> [Test your laptop](#check-your-laptop) before enabling the service.
> [Safety details](docs/how-it-works.md#safety-details)

## Pick how to install

- **Dashboard and optional tray:** [Windows](#windows-desktop) or
  [Linux](#linux-desktop). Both include the command-line tool, `hp-charge-limit-rs`.
- **Command line only:** [Windows ZIP](docs/windows.md),
  [Arch Linux AUR](docs/linux.md#arch-linux-aur) or
  [Linux binaries](docs/linux.md#linux-manual-installation). You can add the
  desktop app later without replacing the service.

## Desktop app

The installer sets up the app for your user account. It **doesn't start
charge limiting** or launch the tray at login. The background service runs
independently of both. If a release has no desktop download for your OS,
use the newest [release](https://github.com/kralonur/hp-charge-limit-rs/releases)
that includes it.

### Windows desktop

1. In [Releases](https://github.com/kralonur/hp-charge-limit-rs/releases),
   open **Assets** and download `hp-charge-limit-desktop-v<version>-x86_64-setup.exe`
   for 64-bit Windows 10 or 11. Choose the installer, not a ZIP or **Source code**.
2. Run setup as your normal user, **not** as administrator. The installer and
   executables are unsigned, so Windows may show a SmartScreen or unknown-publisher
   warning. Only use files from the project's release page.
3. Leave **Launch HP Charge Limit** checked and click **Finish**, or open
   **HP Charge Limit** from Start. Continue with [Check your laptop](#check-your-laptop).

Windows uses HP BIOS WMI, with no extra driver. The dashboard asks for
administrator approval when needed. Automated installer tests don't check
[charging on real hardware](#tested-models).

**Updating?** The installer doesn't update the Windows service. Choose
**Service management → Update service from this app** to update it or repair
a missing service executable. [Windows upgrade instructions](docs/windows.md)

### Linux desktop

**Check before downloading.** The desktop bundle is for x86-64 PCs with
systemd and a graphical session. The v0.6.4 dashboard, built on Ubuntu 26.04,
requires glibc 2.43 or newer. Check with `getconf GNU_LIBC_VERSION`. On older
systems, including stock Debian 13 and Ubuntu 24.04, use the
[prebuilt CLI](docs/linux.md#linux-manual-installation) or
[build the desktop app locally](docs/desktop.md#build-from-source).

1. Install `acpi_call` for your running kernel, ACPICA's `iasl` and polkit
   with a desktop authentication agent. On Arch with the standard `linux` kernel:

   ```sh
   sudo pacman -S acpica \
     acpi_call polkit
   ```

   On Debian or Ubuntu with a distribution kernel (enable Universe on Ubuntu):

   ```sh
   sudo apt update
   sudo apt install acpica-tools \
     "linux-headers-$(uname -r)" \
     acpi-call-dkms pkexec
   ```

2. Under **Assets** in [Releases](https://github.com/kralonur/hp-charge-limit-rs/releases),
   download `hp-charge-limit-desktop-v<version>-x86_64-unknown-linux-gnu.tar.gz`.
   The `musl` archives contain only the CLI.
3. Extract the archive. Open a terminal in the folder containing `install.sh`
   and run this **without `sudo`**:

   ```sh
   sh ./install.sh
   ```

4. Open **HP Charge Limit** from your applications menu. If you see
   **Load ACPI driver**, click it and approve the prompt. This loads the
   installed module; it can't install a missing one.

### Check your laptop

**Already using the service?** The dashboard keeps your settings. Choose
**Start existing service** if it's stopped. To verify an active limit, run
only step 3 at or above your stop percentage while plugged in and below full.
Don't set a manual mode while the service is running.

**New installation:** If you started `daemon` in a terminal, stop it with
Ctrl+C first. Then test the charge switch before enabling it at boot:

1. Click **Run read-only diagnostics** and approve the prompt. Compare the
   board ID and BIOS in the report with [Tested models](#tested-models).
   **Stop if diagnostics fail.**
2. Plug in while the battery is below full and confirm it's gaining charge.
   Under **Diagnostics & manual control**, click **Set Inhibit** and confirm.
   This changes the firmware's charging mode.
3. Under **Timed charging check**, leave the duration at **300 seconds** and
   click **Start check**. Keep the charger connected and the mode unchanged.
   Look for **no charge flow** rather than relying on the battery icon.
4. **Click Set Auto to restore normal charging**, even if the test failed.
   Confirm charging resumes. If the battery kept gaining energy in Inhibit,
   a command failed or the result was unclear, leave the service off and
   [report what happened](#report-a-result).

For example, on [Pavilion board 88E4](https://github.com/kralonur/hp-charge-limit-rs/issues/43),
Windows still said “Charging” in Inhibit, but the five-minute check showed:

```text
no charge flow · +0 mWh in 300 s
```

The app treats changes within ±10 mWh as **no charge flow**. This test
can't tell you what happens [after shutdown](#charging-after-shutdown).

### Turn on charge limiting

1. Under **Charging settings**, set **Stop at or above** to **80%**, then
   **Resume at or below** to **75%**. These are examples. A fresh setup
   defaults to **40% resume, 50% stop**.
2. Choose **Shutdown behavior**. For a limit only while running, select
   **Allow normal charging**. The default, **Hold**, can still let the
   battery charge while off.
3. Check the compatibility and installation consent box, click **Install and
   enable service** and approve the prompt. The service starts now and at boot.

If Linux finds an existing configuration file, setup keeps it. Edit the
limits after installation instead.

Look for **Charge limiting on**. At the stop threshold, repeat the
[timed check](#check-your-laptop) to verify the result. Closing the dashboard
or tray doesn't stop the service. To change the limits later, choose **Save
settings**. Saving restarts a running service but doesn't change boot startup.

<details>
<summary>Show charging and advanced settings</summary>

<p align="center">
  <img src="docs/images/desktop-advanced-settings.png" width="600"
    alt="Charging settings showing a 70% resume and 80% stop example, Hold at shutdown and the advanced options">
</p>

</details>

### Why isn't it charging at 78%?

Between 75% and 80%, the service keeps the previous mode. If you started
charging at 75% (**Auto**), charging continues through 78%. If charging
stopped at 80% (**Inhibit**), it won't resume until you reach 75% or below.

```mermaid
stateDiagram-v2
    Auto --> Inhibit: ≥ 80%
    Inhibit --> Auto: ≤ 75%
```

When the service starts or restarts at 78%, it requests Inhibit because
you're above the resume threshold. It checks on AC power every 30 seconds by
default, so the battery can go a little past the stop percentage.

**Need 100% today?** Choose **Charge to full** in the dashboard or tray.
The service allows normal charging on its next check while plugged in.
**Resume limiting** or reboot to return to your thresholds. With the service
running, use this option or [CLI bypass](docs/usage.md#temporary-full-charge-bypass),
not **Set Auto**.

### Charging after shutdown

The service can't monitor the battery while the laptop is off. It requests a
mode at shutdown and the firmware takes over. On some boards **Hold** blocks
charging; on others it only slows it down. **Inhibit** can work instead, but
some boards reset it. **Keep the current mode** leaves whatever mode is
active, even if that's normal charging.

To check **Hold** or **Inhibit**, save your choice under **Shutdown behavior**.
With limiting on and the battery above the low-battery cutoff but below full,
shut down normally. Leave the charger connected for at least 30 minutes.
After boot, look for **Last shutdown** in the dashboard or `last off` in
`status`. For example, [board 8DD0 on Windows](https://github.com/kralonur/hp-charge-limit-rs/issues/12) reported:

> `last off: off 34 min in inhibit: 80% -> 80%, energy -15 mWh`

Check the duration, mode and energy change. A gain means the battery charged;
a missing or zero-minute record is inconclusive. By default, at **40% or
below** the service allows normal charging at shutdown instead of applying
Hold or Inhibit. Keep skips this override.

For the CLI, choose [a shutdown mode](docs/usage.md#daemon-options) with
`--off-mode hold`, `--off-mode inhibit`, `--off-mode auto` or `--off-mode keep`.

### Use the tray icon (optional)

Launch **HP Charge Limit Tray** from Start or your Linux applications menu.
On Windows, check the hidden icons near the clock. KDE Plasma supports the
tray directly; GNOME needs an AppIndicator or StatusNotifierItem extension.
Use **Open dashboard** to see the settings. To launch the tray automatically,
check **Start tray at login** in the tray menu or **Preferences & help**.

### Remove the service and app

1. To stop automatic limiting, choose **Service management → Remove service**.
   If you installed a Linux service separately, follow the
   [manual](docs/linux.md#linux-manual-installation) or
   [AUR](docs/linux.md#arch-linux-aur) removal steps instead.
2. On Windows, uninstall **HP Charge Limit Desktop** in **Settings → Apps**.
   On Linux, run `sh ./install.sh --uninstall` from the extracted folder.

Removing just the desktop app leaves the service and its settings in place.

## Tested models

Search for the **board ID** from diagnostics, then match the BIOS and OS.
The same laptop name can cover different boards. If yours isn't listed,
start with [read-only diagnostics](#check-your-laptop).

[Victus 15](#victus-15) · [Victus 16](#victus-16) · [OMEN](#omen) · [Pavilion Gaming](#pavilion-gaming) · [Other HP laptops](#other-hp-laptops) · [Back to setup](#check-your-laptop)

Testers reported that **Inhibit stopped charging while running** on every
configuration below. **Off** marks shutdown results; otherwise shutdown is
unverified. A positive energy change means the battery still charged, even
if slowly. Sleep and hibernation are separate tests.

### Victus 15

| Board · BIOS | Report |
| --- | --- |
| **8A4F** · F.31<br>15-fa0xxx (15-fa0350TX)<br>Windows | Hold also blocked charging while running. **Off:** Hold +6,638 mWh in 36 min; Inhibit +0 mWh in 35 min. [#30](https://github.com/kralonur/hp-charge-limit-rs/issues/30) |
| **8A4F** · F.34<br>15-fa0xxx<br>Windows 11 | Hold charged slowly while running (about 2.4 W). |
| **8BB1** · F.23<br>15-fa1xxx<br>Arch Linux | Direct ACPI test and CLI retest. Inhibit +0 mWh in 60 s; Auto restored charging. [#4](https://github.com/kralonur/hp-charge-limit-rs/issues/4) |
| **8C2D** · F.18<br>15-fa1xxx<br>Windows 11 | Hold charged at about 2.34 W while running. No charge overnight in hibernation. |
| **8DCD** · F.07<br>15-fa2xxx<br>Windows 11 | Inhibit +0 mWh in 60 s. Hold not tested. [#2](https://github.com/kralonur/hp-charge-limit-rs/issues/2) |
| **8A3C** · F.26<br>15-fb0xxx (15-fb0051ax)<br>Windows | Hold +185 mWh in 5 min (2.22 W) while running. **Off:** Hold charged slowly; Inhibit blocked until AC was reconnected. Replacement battery had calibration issues. [#10](https://github.com/kralonur/hp-charge-limit-rs/issues/10) |
| **8A3D** · F.26<br>15-fb0xxx<br>Windows 11 | **Off:** Hold charged at about 1.7 W, 80% → 81% in 30 min and 80% → 100% overnight. |
| **8C2F** · F.05<br>15-fb2xxx (15-fb2111AX)<br>Windows | Inhibit worked while running. Hold not tested. |
| **8C2F** · F.10<br>15-fb2xxx (15-fb2082wm)<br>Windows | Hold rose from 50% to 53% while running. **Off:** Keep preserved Inhibit, 53% → 53%, +0 mWh in 30 min. [#14](https://github.com/kralonur/hp-charge-limit-rs/issues/14) |
| **8DD0** · F.15<br>15-fb3xxx<br>Pop!_OS 24.04 | Inhibit +0 mWh in 60 s on v0.4.2. Hold not tested. [#5](https://github.com/kralonur/hp-charge-limit-rs/issues/5) |
| **8DD0** · F.15<br>15-fb3xxx<br>Windows 11 | **Off:** Hold let the battery rise from 70% to 95% in 39 min. Use Inhibit: 80% → 80%, −15 mWh in 34 min. [#12](https://github.com/kralonur/hp-charge-limit-rs/issues/12) |
| **8E5F** · F.15<br>15-fb3xxx<br>Windows 11 | Hold +185 mWh in 5 min (2.22 W) while running. **Off:** Hold +709 mWh in 18 min (2.36 W), 80% → 81%. [#7](https://github.com/kralonur/hp-charge-limit-rs/issues/7) |
| Not reported<br>15-fb3xxx<br>Windows | Hold charged slowly. Board, BIOS and rate not reported. |

On **8A3C**, unplugging and reconnecting AC while off reportedly reset
charging to Auto with `--off-mode hold`, `inhibit` or `keep`. The service
reapplies the limit when Windows starts. [Report #10](https://github.com/kralonur/hp-charge-limit-rs/issues/10)

### Victus 16

| Board · BIOS | Report |
| --- | --- |
| **88F9** · F.05<br>16-d0xxx<br>Windows | Stopped at 80% and resumed after reconnecting AC below 75%. [#29](https://github.com/kralonur/hp-charge-limit-rs/issues/29) |
| **88EB** · F.21<br>16-e0xxx<br>Windows 11 | Hold +0 mWh in 5 min while running. **Off:** An earlier Hold record showed 78% → 76%, −724 mWh in 269 min, not a controlled test. [#9](https://github.com/kralonur/hp-charge-limit-rs/issues/9) |
| **88ED** · F.27<br>16-e0xxx<br>Windows 10 | **Off:** Hold blocked charging. |
| **8A22** · F.28<br>16-e1xxx<br>Windows | **Off:** Hold charged at about 3.5 W, 80% → 87% in 50 min. |
| **8BC2** · F.30<br>16-r0xxx<br>Arch Linux | Hold +240 mWh in 5 min (2.88 W) while running. The shutdown test started at 100%, so it can't confirm blocking. [#6](https://github.com/kralonur/hp-charge-limit-rs/issues/6) |
| **8C99** · F.16<br>16-r1xxx<br>Linux | **Off:** Hold blocked charging in the [maintainer's tests](docs/how-it-works.md#verification-and-limitations), including shutdowns of up to 14 hours. |
| **8BD4** · F.15<br>16-s0xxx<br>NixOS | Stopped at 60%, +0 mWh in 150 s. In separate 66 s sleep tests, Inhibit gained 1,020 mWh and Hold gained 60 mWh. [#20](https://github.com/kralonur/hp-charge-limit-rs/issues/20) |
| **8BD4** · F.29<br>16-s0xxx<br>Windows | Inhibit +0 mWh in 5 min while running. [#20](https://github.com/kralonur/hp-charge-limit-rs/issues/20) |

### OMEN

| Board · BIOS | Report |
| --- | --- |
| **8D26** · F.11<br>16-ap0xxx<br>Windows 11 | Inhibit +0 mWh in 5 min while running. **Off:** Hold +243 mWh in 5 min (2.9 W); Inhibit +0 mWh in 8 min. [#23](https://github.com/kralonur/hp-charge-limit-rs/issues/23) |
| **8BCD** · F.32<br>16-xd0xxx<br>Windows 11 | Hold +250 mWh in 5 min while running. **Off:** Inhibit blocked charging, 80% → 79%, −370 mWh in 883 min. [#8](https://github.com/kralonur/hp-charge-limit-rs/issues/8) |
| **8E10** · F.20<br>17-db1xxx<br>CachyOS | Inhibit +0 mWh in 5 min while running. **Off:** Hold +1,367 mWh in 51 min (1.6 W), 80% → 81%; Inhibit +0 mWh in 422 min, 85% → 85%. [#33](https://github.com/kralonur/hp-charge-limit-rs/issues/33) |

### Pavilion Gaming

| Board · BIOS | Report |
| --- | --- |
| **8741** · T.01<br>15-dk1xxx (15-dk1070tx)<br>Windows 10 | Inhibit −120 mWh and Hold +270 mWh (3.24 W) in 5 min while running. [#24](https://github.com/kralonur/hp-charge-limit-rs/issues/24) **Off:** Hold +300 mWh in 5 min (3.6 W). Inhibit failed in 2 of 3 tests, including +7,160 mWh in 25 min. [#25](https://github.com/kralonur/hp-charge-limit-rs/issues/25) |
| **8742** · F.50<br>15-dk1xxx (15-dk1022la)<br>Windows | Inhibit +0 mWh in 60 s; Hold +260 mWh in 5 min (3.12 W) while running. [#22](https://github.com/kralonur/hp-charge-limit-rs/issues/22) |
| **88E4** · F.30<br>15-dk2xxx<br>Windows | Inhibit +0 mWh and Hold +100 mWh (1.2 W) in 5 min while running. **Off:** The Inhibit record showed 0 min, so the result is inconclusive. [#43](https://github.com/kralonur/hp-charge-limit-rs/issues/43) |

### Other HP laptops

| Board · BIOS | Report |
| --- | --- |
| **8BF8** · F.12<br>HP 255 G9<br>Windows 11 | Inhibit +0 mWh in 60 s; Hold +227 mWh in 5 min (about 2.7 W) while running. [#37](https://github.com/kralonur/hp-charge-limit-rs/issues/37) |
| **8A2E** · F.37<br>Envy 17-cr0xxx (17t-cr000)<br>Arch Linux | Inhibit +0 mWh in 5 min while running. Hold not tested. [#21](https://github.com/kralonur/hp-charge-limit-rs/issues/21) |
| **89A1** · F.69<br>HP Laptop 15s-du4xxx<br>Windows 11 | Hold +500 mWh in 10 min while running. **Off:** Hold +230 mWh in 4 min. Longer shutdowns unverified. [#3](https://github.com/kralonur/hp-charge-limit-rs/issues/3) |
| **89A1** · F.69<br>HP Laptop 15s-du4xxx<br>Linux | Hold +230 mWh in 5 min (2.76 W) while running. [#3](https://github.com/kralonur/hp-charge-limit-rs/issues/3) |
| **8E2D** · F.06<br>OmniBook 3 14-ha0xxx<br>NixOS | **Off:** Hold blocked charging. |

### Report a result

Missing model or different behavior? Under **Diagnostics & manual control**,
choose **Run diagnostics**. On Windows, press Ctrl+C while the report dialog
is open. On Linux, click **Copy report**. You can also use the CLI's
[`diagnose`](docs/usage.md#setup-diagnostics).

Review the output for private information before
[opening an issue](https://github.com/kralonur/hp-charge-limit-rs/issues).
Include the app version, OS, board, BIOS, thresholds and timed result. If you
tested shutdown, include `last off` and whether AC stayed connected.
[Windows CLI test order and reporting details](docs/windows.md)

## More documentation

- [Using the CLI](docs/usage.md) · [Linux installation, notifications and shell completion](docs/linux.md) · [Windows service and tests](docs/windows.md)
- [Desktop dashboard and tray](docs/desktop.md) · [Linux memory measurements](docs/desktop.md#linux-ram-usage) (about 6 MiB each for the service and tray on one Arch Linux system)
- [Charging policy, firmware interface and limitations](docs/how-it-works.md)
- [Contributing](CONTRIBUTING.md) · [Translate the desktop app](docs/translating.md) (no Rust required) · [Development and publishing releases](docs/development.md)

## License

This project's original code is dual-licensed under either
[MIT](LICENSE-MIT) or [Apache-2.0](LICENSE-APACHE), at your option
(`MIT OR Apache-2.0`).
