# Legion Toolkit for Linux

Legion Toolkit for Linux controls Lenovo Legion and LOQ laptops on Linux. It includes the `legiond` background daemon, the `legionctl` command line tool, the `legion-toolkit` COSMIC desktop app, and the `legion-toolkit-applet` COSMIC panel applet.

## What it controls

The daemon prefers upstream Linux kernel drivers and falls back to the `legion_laptop` kernel module when available. Controls that your kernel or firmware does not expose stay hidden or marked unsupported.

- **Power modes.** Switch between Quiet, Balanced, Performance, Extreme, and Custom modes through `lenovo-wmi-gamezone` or `/sys/firmware/acpi/platform_profile`.
- **Custom mode limits.** Adjust CPU and GPU power and temperature limits through `lenovo-wmi-other`. Applying staged limits switches the laptop to Custom mode.
- **Battery charging.** Switch between Conservation Mode, Normal, and Rapid Charge. Conservation Mode uses `ideapad_acpi`, Rapid Charge uses `legion_laptop`, and both stay mutually exclusive.
- **GPU working mode.** Switch between Hybrid, Hybrid-iGPU Only, Hybrid-Auto, and dGPU Only through `legion_laptop`. Switching to or from dGPU Only requires a reboot.
- **Hardware toggles.** Toggle Fn Lock, Camera Power, and Always-On USB through `ideapad_acpi`, and toggle Touchpad, Windows Key, and Fan Full Speed through `legion_laptop`.
- **Live telemetry.** Read CPU temperature, GPU temperature, APU power, dual fan speeds, battery charge and health, and NVIDIA GPU metrics from kernel hwmon drivers, `/sys/class/power_supply`, and `nvidia-smi`.
- **Automation rules.** Apply power modes, battery modes, hardware toggles, or custom limits on AC power changes, battery percentage thresholds, process start or stop, and local time windows.

## Requirements

- Linux with systemd.
- A Lenovo Legion or LOQ laptop with upstream Lenovo kernel drivers loaded. Install the [LenovoLegionLinux](https://github.com/johnfanv2/LenovoLegionLinux) `legion_laptop` module if you want Rapid Charge, GPU working mode, Windows Key lock, or Fan Full Speed.
- Rust and Cargo to build from source. Install them from [rustup.rs](https://rustup.rs) if your distribution does not ship a recent Rust toolchain.

### Extra packages for the COSMIC desktop app

If you only want the daemon and `legionctl`, skip this step. To build the COSMIC desktop app and panel applet on Pop!_OS, Ubuntu, or Debian, install these libraries first:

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

## Install

Clone the repository and build the release binaries:

```bash
git clone https://github.com/monicafaye/legion-toolkit-linux.git
cd legion-toolkit-linux
cargo build --release
```

If you do not use the COSMIC desktop and only want the daemon and command line tool, build those two crates instead:

```bash
cargo build --release -p legiond -p legion-cli
```

Install the binaries, desktop entries, icons, udev rules, and systemd service:

```bash
sudo ./packaging/install.sh
```

`install.sh` copies the compiled binaries into `/usr/local/bin`, creates the `legion` system group, adds your user to that group, and enables `legiond.service`. The daemon runs in the background so the desktop app, panel applet, and `legionctl` can change hardware settings without prompting for `sudo`.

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

Stop the daemon and remove the installed files:

```bash
sudo systemctl disable --now legiond.service
sudo rm -f \
  /etc/systemd/system/legiond.service \
  /etc/udev/rules.d/99-legion-toolkit.rules \
  /usr/local/bin/legiond \
  /usr/local/bin/legionctl \
  /usr/local/bin/legion-toolkit \
  /usr/local/bin/legion-toolkit-applet \
  /usr/share/applications/io.github.legion_toolkit.LegionToolkit.desktop \
  /usr/share/applications/io.github.legion_toolkit.LegionToolkitApplet.desktop \
  /usr/share/icons/hicolor/scalable/apps/io.github.legion_toolkit.LegionToolkit.svg \
  /usr/share/icons/hicolor/scalable/apps/io.github.legion_toolkit.LegionToolkit-symbolic.svg
sudo systemctl daemon-reload
sudo udevadm control --reload-rules
```

Remove `/etc/legion-toolkit` and `~/.config/cosmic/io.github.legion_toolkit.LegionToolkit` if you do not want to keep saved rules and settings.

## Development

The Cargo workspace contains four crates:

- `crates/legion-core` contains the hardware backend, sensor readers, automation evaluator, and Unix socket IPC types.
- `crates/legiond` builds the privileged background daemon.
- `crates/legion-cli` builds `legionctl`.
- `crates/legion-gui` builds `legion-toolkit` and `legion-toolkit-applet` on `libcosmic`.

Run tests and lints across the workspace:

```bash
cargo test --workspace
cargo clippy --workspace --all-targets -- -D warnings
cargo fmt --all -- --check
```

## License

MIT. See [LICENSE](LICENSE).
