<p align="center">
  <img src="packaging/icons/logo.png" alt="Legion Toolkit for Linux logo" width="128">
</p>

<h1 align="center">Legion Toolkit for Linux</h1>

<p align="center">
  Control Lenovo Legion and LOQ laptops on Linux with a background daemon, command line tool, COSMIC desktop app, and COSMIC panel applet.
</p>

## Install

Download prebuilt packages from the [Releases](https://github.com/monicafaye/legion-toolkit-linux/releases/latest) page.

### Pop!_OS, Ubuntu, or Debian

Download the `.deb` package, double-click it to install through your software center, or install it from a terminal:

```bash
sudo apt install ./legion-toolkit-linux_*_amd64.deb
```

### Other Linux distributions

Download the full `.tar.gz` bundle, or download the `-cli.tar.gz` bundle if you do not use the COSMIC desktop and only want `legiond` and `legionctl`. Extract the archive and run the installer:

```bash
tar -xzf legion-toolkit-linux-v*.tar.gz
cd legion-toolkit-linux-v*
sudo ./install.sh
```

Both installation methods install the binaries, desktop entries, icons, udev rules, and `legiond.service`. They also create the `legion` group, add your user to it, and start `legiond.service` so the desktop app, panel applet, and `legionctl` can change hardware settings without prompting for `sudo`.

## What it controls

The daemon prefers upstream Linux kernel drivers and falls back to the `legion_laptop` kernel module when available. Controls that your kernel or firmware does not expose stay hidden or marked unsupported.

- **Power modes.** Switch between Quiet, Balanced, Performance, Extreme, and Custom modes through `lenovo-wmi-gamezone` or `/sys/firmware/acpi/platform_profile`.
- **Custom mode limits.** Adjust CPU and GPU power and temperature limits through `lenovo-wmi-other`. Applying staged limits switches the laptop to Custom mode.
- **Battery charging.** Switch between Conservation Mode, Normal, and Rapid Charge. Conservation Mode uses `ideapad_acpi`, Rapid Charge uses `legion_laptop`, and both stay mutually exclusive.
- **GPU working mode.** Switch between Hybrid, Hybrid-iGPU Only, Hybrid-Auto, and dGPU Only through `legion_laptop`. Switching to or from dGPU Only requires a reboot.
- **Hardware toggles.** Toggle Fn Lock, Camera Power, and Always-On USB through `ideapad_acpi`, and toggle Touchpad, Windows Key, and Fan Full Speed through `legion_laptop`.
- **Live telemetry.** Read CPU temperature, GPU temperature, APU power, dual fan speeds, battery charge and health, and NVIDIA GPU metrics from kernel hwmon drivers, `/sys/class/power_supply`, and `nvidia-smi`.
- **Automation rules.** Apply power modes, battery modes, hardware toggles, or custom limits on AC power changes, battery percentage thresholds, process start or stop, and local time windows.

Install the [LenovoLegionLinux](https://github.com/johnfanv2/LenovoLegionLinux) `legion_laptop` kernel module if you want Rapid Charge, GPU working mode, Windows Key lock, or Fan Full Speed on laptops where upstream kernel drivers do not expose them.

## Desktop app and COSMIC panel applet

Open Legion Toolkit from your application launcher, or run `legion-toolkit` in a terminal. The app has five pages:

- **Dashboard.** View live CPU, GPU, fan, and battery telemetry alongside quick power mode controls.
- **Power & Custom.** Switch power modes and stage Custom Mode power and temperature sliders before writing them to firmware.
- **Hardware.** Control battery charging mode, GPU working mode, and hardware toggles.
- **Automation.** Create, edit, enable, disable, and test automation rules, and review recent rule executions.
- **System.** Inspect detected kernel drivers, check daemon connection state, change theme and polling intervals, and customize the panel applet.

To add the panel applet on COSMIC, open COSMIC Settings, go to Desktop, open Panel, select Configure panel applets, and add Legion Toolkit Applet. Click the applet in your panel to switch power modes, battery modes, and hardware toggles, or to choose which metrics appear in the panel bar.

## Command line usage

Run `legionctl` from any terminal to inspect hardware state or script changes:

```bash
# Check device details, active drivers, power mode, battery, GPU, and sensors
legionctl status
legionctl sensors
legionctl ping

# Change thermal power mode: quiet, balanced, performance, extreme, custom
legionctl power get
legionctl power set performance

# Change battery charging mode: conservation, normal, rapid-charge
legionctl battery get
legionctl battery set conservation

# Change GPU working mode: hybrid, hybrid-igpu, hybrid-auto, dgpu
legionctl gpu get
legionctl gpu set hybrid

# List or change hardware toggles
legionctl toggle list
legionctl toggle set fn-lock on
legionctl toggle set fan-full-speed off

# Inspect or set Custom Mode firmware limits
legionctl custom list
legionctl custom set ppt_pl1_spl 45

# Manage automation rules
legionctl automation list
legionctl automation events
legionctl automation enable ac-plugged-balanced
legionctl automation disable ac-plugged-balanced
legionctl automation run ac-plugged-balanced
legionctl automation add-process-rule game-perf "Game Performance" gamescope performance
```

Add `--json` to any `legionctl` command for JSON output.

## Configuration and access control

- **Daemon access.** `legiond` checks Unix peer credentials through `SO_PEERCRED` and accepts connections only from `root` or users in the `legion`, `sudo`, or `wheel` groups. Pass `--allow-group` to `legiond` if you want a different group list.
- **Automation rules.** `legiond` stores rules in `/etc/legion-toolkit/automation.toml` under systemd, or in `~/.config/legion-toolkit/automation.toml` for local runs.
- **App and applet preferences.** The desktop app and panel applet store settings in `~/.config/cosmic/io.github.legion_toolkit.LegionToolkit/v1/`.

## Troubleshooting

- **Permission denied from `legionctl` or the app.** Confirm `legiond.service` is active with `systemctl status legiond.service`, and verify your user belongs to `legion`, `sudo`, or `wheel` with `id`.
- **Missing controls.** Run `legionctl status` or open the System page to see which kernel drivers are loaded. Controls backed by `legion_laptop` appear only when that kernel module is installed and loaded.
- **Read-only inspection without installing.** Run `legionctl status` when `legiond` is stopped to read sensors and hardware state from sysfs.

## Uninstall

On Pop!_OS, Ubuntu, or Debian when installed from the `.deb` package:

```bash
sudo apt remove legion-toolkit-linux
```

When installed from a `.tar.gz` bundle, run `sudo ./uninstall.sh` from the extracted folder. When installed from a source checkout, run:

```bash
sudo ./packaging/uninstall.sh
```

Remove `/etc/legion-toolkit` and `~/.config/cosmic/io.github.legion_toolkit.LegionToolkit` if you do not want to keep saved rules and settings.

## Build from source and development

The Cargo workspace contains four crates:

- `crates/legion-core` contains the hardware backend, sensor readers, automation evaluator, and Unix socket IPC types.
- `crates/legiond` builds the privileged background daemon.
- `crates/legion-cli` builds `legionctl`.
- `crates/legion-gui` builds `legion-toolkit` and `legion-toolkit-applet` on `libcosmic`.

Building `legion-core`, `legiond`, and `legion-cli` needs only Rust and Cargo from [rustup.rs](https://rustup.rs). Building `legion-gui` on Pop!_OS, Ubuntu, or Debian also needs these development packages:

```bash
sudo apt update
sudo apt install -y \
  build-essential \
  pkg-config \
  libssl-dev \
  libvulkan-dev \
  libfontconfig1-dev \
  libfreetype6-dev \
  libwayland-dev \
  libxkbcommon-dev \
  libxkbcommon-x11-dev
```

Build, test, and package locally:

```bash
cargo test --workspace
cargo clippy --workspace --all-targets -- -D warnings
cargo fmt --all -- --check
cargo build --release
./packaging/package.sh
```

Install from a local source build:

```bash
sudo ./packaging/install.sh
```

## License

MIT. See [LICENSE](LICENSE).
