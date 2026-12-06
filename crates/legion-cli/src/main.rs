use anyhow::{Result, bail};
use clap::{Parser, Subcommand};
use legion_core::automation::{default_config_path, load_config, save_config};
use legion_core::ipc::default_socket_path;
use legion_core::{
    AutomationAction, AutomationRule, AutomationTrigger, BatteryMode, GpuWorkingMode,
    HardwareSnapshot, IpcClient, IpcRequest, IpcResponse, LegionBackend, PowerMode, ToggleKind,
};
use std::path::PathBuf;

#[derive(Debug, Parser)]
#[command(name = "legionctl", about = "CLI for Lenovo Legion Toolkit on Linux")]
struct Cli {
    #[arg(long, global = true, help = "Override legiond Unix socket path")]
    socket: Option<PathBuf>,

    #[arg(long, global = true, help = "Output machine-readable JSON")]
    json: bool,

    #[command(subcommand)]
    command: Commands,
}

#[derive(Debug, Subcommand)]
enum Commands {
    /// Show device summary, power mode, battery, GPU, toggles, and sensors
    Status,
    /// Show live CPU, GPU, fan, and battery telemetry
    Sensors,
    /// Ping the running legiond daemon
    Ping,
    /// Read or change the thermal power mode
    Power {
        #[command(subcommand)]
        action: PowerCmd,
    },
    /// Inspect or write Custom Mode (lenovo-wmi-other) power and thermal limits
    Custom {
        #[command(subcommand)]
        action: CustomCmd,
    },
    /// Read or change battery charging mode
    Battery {
        #[command(subcommand)]
        action: BatteryCmd,
    },
    /// Read or change GPU working mode
    Gpu {
        #[command(subcommand)]
        action: GpuCmd,
    },
    /// Read or change hardware toggles
    Toggle {
        #[command(subcommand)]
        action: ToggleCmd,
    },
    /// Manage automation rules
    Automation {
        #[command(subcommand)]
        action: AutomationCmd,
    },
}

#[derive(Debug, Subcommand)]
enum PowerCmd {
    Get,
    Set { mode: String },
}

#[derive(Debug, Subcommand)]
enum CustomCmd {
    List,
    Set { name: String, value: i64 },
}

#[derive(Debug, Subcommand)]
enum BatteryCmd {
    Get,
    Set { mode: String },
}

#[derive(Debug, Subcommand)]
enum GpuCmd {
    Get,
    Set { mode: String },
}

#[derive(Debug, Subcommand)]
enum ToggleCmd {
    List,
    Set { name: String, state: String },
}

#[derive(Debug, Subcommand)]
enum AutomationCmd {
    List,
    Events,
    Enable {
        id: String,
    },
    Disable {
        id: String,
    },
    Run {
        id: String,
    },
    Delete {
        id: String,
    },
    AddProcessRule {
        id: String,
        name: String,
        process: String,
        power_mode: String,
    },
}

fn main() -> Result<()> {
    let cli = Cli::parse();
    let socket = cli.socket.unwrap_or_else(default_socket_path);
    let client = IpcClient::new(socket);
    let backend = LegionBackend::default();

    match cli.command {
        Commands::Ping => match client.send(&IpcRequest::Ping)? {
            IpcResponse::Pong { version } => {
                if cli.json {
                    println!(
                        "{}",
                        serde_json::json!({ "connected": true, "version": version })
                    );
                } else {
                    println!(
                        "legiond {version} is running ({})",
                        client.socket_path().display()
                    );
                }
            }
            IpcResponse::Error { message } => bail!("{message}"),
            _ => bail!("unexpected response from legiond"),
        },
        Commands::Status => {
            let snap = fetch_snapshot(&client, &backend);
            if cli.json {
                println!("{}", serde_json::to_string_pretty(&snap)?);
            } else {
                print_status(&snap);
            }
        }
        Commands::Sensors => {
            let snap = fetch_snapshot(&client, &backend);
            if cli.json {
                println!("{}", serde_json::to_string_pretty(&snap.sensors)?);
            } else {
                print_sensors(&snap);
            }
        }
        Commands::Power { action } => match action {
            PowerCmd::Get => {
                let snap = fetch_snapshot(&client, &backend);
                if cli.json {
                    println!(
                        "{}",
                        serde_json::json!({
                            "power_mode": snap.power_mode,
                            "available": snap.available_power_modes,
                        })
                    );
                } else {
                    let cur = snap
                        .power_mode
                        .map(|m| m.label().to_string())
                        .unwrap_or_else(|| "Unknown".into());
                    let avail: Vec<&str> = snap
                        .available_power_modes
                        .iter()
                        .map(|m| m.cli_name())
                        .collect();
                    println!("Power mode: {cur}");
                    println!("Available:  {}", avail.join(", "));
                }
            }
            PowerCmd::Set { mode } => {
                let parsed = PowerMode::parse_loose(&mode).ok_or_else(|| {
                    anyhow::anyhow!(
                        "unknown power mode '{mode}'; expected quiet, balanced, performance, extreme, or custom"
                    )
                })?;
                run_write(
                    &client,
                    &IpcRequest::SetPowerMode { mode: parsed },
                    || {
                        backend.set_power_mode(parsed)?;
                        Ok(format!("Power mode set to {}", parsed.label()))
                    },
                    cli.json,
                )?;
            }
        },
        Commands::Custom { action } => match action {
            CustomCmd::List => {
                let snap = fetch_snapshot(&client, &backend);
                if cli.json {
                    println!("{}", serde_json::to_string_pretty(&snap.custom_attributes)?);
                } else if snap.custom_attributes.is_empty() {
                    println!("No lenovo-wmi-other custom attributes detected.");
                } else {
                    println!(
                        "{:<20} {:>8} {:>14} {:<10}",
                        "ATTRIBUTE", "VALUE", "RANGE", "ACCESS"
                    );
                    for attr in &snap.custom_attributes {
                        let range = if attr.writable {
                            format!("{}..={}{}", attr.min_value, attr.max_value, attr.unit)
                        } else {
                            "-".into()
                        };
                        let access = if attr.writable {
                            "read-write"
                        } else {
                            "read-only"
                        };
                        println!(
                            "{:<20} {:>6}{} {:>14} {:<10}",
                            attr.name, attr.current_value, attr.unit, range, access
                        );
                    }
                }
            }
            CustomCmd::Set { name, value } => {
                run_write(
                    &client,
                    &IpcRequest::SetCustomAttribute {
                        name: name.clone(),
                        value,
                    },
                    || {
                        backend.set_custom_attribute(&name, value)?;
                        Ok(format!("Set {name} to {value}"))
                    },
                    cli.json,
                )?;
            }
        },
        Commands::Battery { action } => match action {
            BatteryCmd::Get => {
                let snap = fetch_snapshot(&client, &backend);
                if cli.json {
                    println!("{}", serde_json::to_string_pretty(&snap.battery)?);
                } else {
                    let b = &snap.battery;
                    println!(
                        "Battery: {}% ({}), AC: {}",
                        b.capacity_pct
                            .map(|v| v.to_string())
                            .unwrap_or_else(|| "?".into()),
                        b.status,
                        if b.ac_online {
                            "Connected"
                        } else {
                            "Disconnected"
                        }
                    );
                    println!(
                        "Mode:    {}",
                        b.mode.map(|m| m.label()).unwrap_or("Unavailable")
                    );
                    if let Some(health) = b.health_pct {
                        println!("Health:  {health:.1}%");
                    }
                    if let Some(cycles) = b.cycle_count {
                        println!("Cycles:  {cycles}");
                    }
                }
            }
            BatteryCmd::Set { mode } => {
                let parsed = BatteryMode::parse_loose(&mode).ok_or_else(|| {
                    anyhow::anyhow!(
                        "unknown battery mode '{mode}'; expected conservation, normal, or rapid-charge"
                    )
                })?;
                run_write(
                    &client,
                    &IpcRequest::SetBatteryMode { mode: parsed },
                    || {
                        backend.set_battery_mode(parsed)?;
                        Ok(format!("Battery mode set to {}", parsed.label()))
                    },
                    cli.json,
                )?;
            }
        },
        Commands::Gpu { action } => match action {
            GpuCmd::Get => {
                let snap = fetch_snapshot(&client, &backend);
                if cli.json {
                    println!("{}", serde_json::to_string_pretty(&snap.gpu_mode)?);
                } else {
                    let cur = snap
                        .gpu_mode
                        .current
                        .map(|m| m.label())
                        .unwrap_or("Unavailable");
                    let sup: Vec<&str> =
                        snap.gpu_mode.supported.iter().map(|m| m.label()).collect();
                    println!("GPU working mode: {cur}");
                    println!("Supported:        {}", sup.join(", "));
                }
            }
            GpuCmd::Set { mode } => {
                let parsed = GpuWorkingMode::parse_loose(&mode).ok_or_else(|| {
                    anyhow::anyhow!(
                        "unknown GPU mode '{mode}'; expected hybrid, hybrid-igpu, hybrid-auto, or dgpu"
                    )
                })?;
                run_write(
                    &client,
                    &IpcRequest::SetGpuMode { mode: parsed },
                    || {
                        let reboot = backend.set_gpu_mode(parsed)?;
                        if reboot {
                            Ok(format!(
                                "GPU mode set to {} (reboot required)",
                                parsed.label()
                            ))
                        } else {
                            Ok(format!("GPU mode set to {}", parsed.label()))
                        }
                    },
                    cli.json,
                )?;
            }
        },
        Commands::Toggle { action } => match action {
            ToggleCmd::List => {
                let snap = fetch_snapshot(&client, &backend);
                if cli.json {
                    println!("{}", serde_json::to_string_pretty(&snap.toggles)?);
                } else {
                    let t = &snap.toggles;
                    for (label, val) in [
                        ("fn-lock", t.fn_lock),
                        ("touchpad", t.touchpad),
                        ("camera", t.camera),
                        ("win-key", t.win_key),
                        ("usb-always-on", t.usb_always_on),
                        ("fan-full-speed", t.fan_full_speed),
                    ] {
                        let state = match val {
                            Some(true) => "on",
                            Some(false) => "off",
                            None => "unsupported",
                        };
                        println!("{label:<16} {state}");
                    }
                }
            }
            ToggleCmd::Set { name, state } => {
                let kind = ToggleKind::parse_loose(&name).ok_or_else(|| {
                    anyhow::anyhow!(
                        "unknown toggle '{name}'; expected fn-lock, touchpad, camera, win-key, usb-always-on, or fan-full-speed"
                    )
                })?;
                let enabled = parse_bool_arg(&state)?;
                run_write(
                    &client,
                    &IpcRequest::SetToggle { kind, enabled },
                    || {
                        backend.set_toggle(kind, enabled)?;
                        Ok(format!(
                            "{} {}",
                            kind.label(),
                            if enabled { "enabled" } else { "disabled" }
                        ))
                    },
                    cli.json,
                )?;
            }
        },
        Commands::Automation { action } => match action {
            AutomationCmd::List => {
                let snap = fetch_snapshot(&client, &backend);
                if cli.json {
                    println!("{}", serde_json::to_string_pretty(&snap.automation_rules)?);
                } else if snap.automation_rules.is_empty() {
                    println!("No automation rules configured.");
                } else {
                    for rule in &snap.automation_rules {
                        let flag = if rule.enabled { "ENABLED " } else { "DISABLED" };
                        let actions: Vec<String> =
                            rule.actions.iter().map(|a| a.summary()).collect();
                        println!(
                            "[{flag}] {} ({})\n  Trigger: {}\n  Actions: {}",
                            rule.name,
                            rule.id,
                            rule.trigger.summary(),
                            actions.join(", ")
                        );
                    }
                }
            }
            AutomationCmd::Events => {
                let snap = fetch_snapshot(&client, &backend);
                if cli.json {
                    println!(
                        "{}",
                        serde_json::to_string_pretty(&snap.recent_automation_events)?
                    );
                } else if snap.recent_automation_events.is_empty() {
                    println!("No recent automation events recorded.");
                } else {
                    for ev in &snap.recent_automation_events {
                        let tag = if ev.success { "OK" } else { "ERR" };
                        println!(
                            "[{tag}] {} ({}): {}",
                            ev.rule_name, ev.timestamp_unix, ev.message
                        );
                    }
                }
            }
            AutomationCmd::Enable { id } => {
                toggle_automation_rule(&client, &id, true, cli.json)?;
            }
            AutomationCmd::Disable { id } => {
                toggle_automation_rule(&client, &id, false, cli.json)?;
            }
            AutomationCmd::Run { id } => {
                match client.send(&IpcRequest::TriggerAutomationRule { id })? {
                    IpcResponse::ActionOk { message, .. } => {
                        if cli.json {
                            println!("{}", serde_json::json!({ "ok": true, "message": message }));
                        } else {
                            println!("{message}");
                        }
                    }
                    IpcResponse::Error { message } => bail!("{message}"),
                    _ => bail!("unexpected response from legiond"),
                }
            }
            AutomationCmd::Delete { id } => {
                match client.send(&IpcRequest::DeleteAutomationRule { id: id.clone() }) {
                    Ok(IpcResponse::AutomationRules { .. }) => println!("Deleted rule '{id}'."),
                    Ok(IpcResponse::Error { message }) => bail!("{message}"),
                    Err(_) => {
                        let path = default_config_path();
                        let mut cfg = load_config(&path)?;
                        cfg.rules.retain(|r| r.id != id);
                        save_config(&path, &cfg)?;
                        println!("Deleted rule '{id}' in {}.", path.display());
                    }
                    _ => bail!("unexpected response"),
                }
            }
            AutomationCmd::AddProcessRule {
                id,
                name,
                process,
                power_mode,
            } => {
                let mode = PowerMode::parse_loose(&power_mode)
                    .ok_or_else(|| anyhow::anyhow!("unknown power mode '{power_mode}'"))?;
                let rule = AutomationRule {
                    id: id.clone(),
                    name,
                    enabled: true,
                    trigger: AutomationTrigger::ProcessStarted { name: process },
                    actions: vec![AutomationAction::SetPowerMode { mode }],
                };
                match client.send(&IpcRequest::UpsertAutomationRule { rule: rule.clone() }) {
                    Ok(IpcResponse::AutomationRules { .. }) => {
                        println!("Saved automation rule '{id}'.");
                    }
                    Ok(IpcResponse::Error { message }) => bail!("{message}"),
                    Err(_) => {
                        let path = default_config_path();
                        let mut cfg = load_config(&path)?;
                        cfg.rules.retain(|r| r.id != id);
                        cfg.rules.push(rule);
                        save_config(&path, &cfg)?;
                        println!("Saved automation rule '{id}' to {}.", path.display());
                    }
                    _ => bail!("unexpected response"),
                }
            }
        },
    }

    Ok(())
}

fn fetch_snapshot(client: &IpcClient, backend: &LegionBackend) -> HardwareSnapshot {
    if let Ok(IpcResponse::Snapshot { snapshot }) = client.send(&IpcRequest::GetSnapshot) {
        return *snapshot;
    }
    let mut snap = backend.read_snapshot();
    if let Ok(cfg) = load_config(&default_config_path()) {
        snap.automation_rules = cfg.rules;
    }
    snap
}

fn run_write<F>(client: &IpcClient, req: &IpcRequest, fallback: F, json: bool) -> Result<()>
where
    F: FnOnce() -> Result<String>,
{
    match client.send(req) {
        Ok(IpcResponse::ActionOk {
            message,
            requires_reboot,
        }) => {
            if json {
                println!(
                    "{}",
                    serde_json::json!({
                        "ok": true,
                        "message": message,
                        "requires_reboot": requires_reboot,
                    })
                );
            } else {
                println!("{message}");
            }
            Ok(())
        }
        Ok(IpcResponse::Error { message }) => bail!("{message}"),
        Ok(_) => bail!("unexpected response from legiond"),
        Err(_) => {
            let message = fallback()?;
            if json {
                println!("{}", serde_json::json!({ "ok": true, "message": message }));
            } else {
                println!("{message}");
            }
            Ok(())
        }
    }
}

fn toggle_automation_rule(client: &IpcClient, id: &str, enabled: bool, json: bool) -> Result<()> {
    match client.send(&IpcRequest::SetAutomationRuleEnabled {
        id: id.to_string(),
        enabled,
    }) {
        Ok(IpcResponse::ActionOk { message, .. }) => {
            if json {
                println!("{}", serde_json::json!({ "ok": true, "message": message }));
            } else {
                println!("{message}");
            }
            Ok(())
        }
        Ok(IpcResponse::Error { message }) => bail!("{message}"),
        Err(_) => {
            let path = default_config_path();
            let mut cfg = load_config(&path)?;
            let Some(rule) = cfg.rules.iter_mut().find(|r| r.id == id) else {
                bail!("automation rule '{id}' not found");
            };
            rule.enabled = enabled;
            let rule_name = rule.name.clone();
            save_config(&path, &cfg)?;
            println!(
                "Rule '{rule_name}' {} in {}.",
                if enabled { "enabled" } else { "disabled" },
                path.display()
            );
            Ok(())
        }
        _ => bail!("unexpected response"),
    }
}

fn parse_bool_arg(raw: &str) -> Result<bool> {
    match raw.trim().to_ascii_lowercase().as_str() {
        "on" | "1" | "true" | "enable" | "enabled" => Ok(true),
        "off" | "0" | "false" | "disable" | "disabled" => Ok(false),
        _ => bail!("expected 'on' or 'off', got '{raw}'"),
    }
}

fn print_status(snap: &HardwareSnapshot) {
    println!(
        "{} {} ({}) | BIOS {} | Kernel {}",
        snap.device.vendor,
        snap.device.product_family,
        snap.device.product_name,
        snap.device.bios_version,
        snap.device.kernel_version
    );
    println!(
        "Daemon:      {}",
        if snap.daemon_connected {
            "Connected"
        } else {
            "Not running (direct read-only fallback)"
        }
    );
    println!(
        "Drivers:     gamezone={} wmi-other={} ideapad={} legion_laptop={} nvidia={}",
        yes_no(snap.device.drivers.lenovo_wmi_gamezone),
        yes_no(snap.device.drivers.lenovo_wmi_other),
        yes_no(snap.device.drivers.ideapad_acpi),
        yes_no(snap.device.drivers.legion_laptop),
        yes_no(snap.device.drivers.nvidia_smi),
    );
    println!(
        "Power Mode:  {}",
        snap.power_mode.map(|m| m.label()).unwrap_or("Unknown")
    );
    println!(
        "Battery:     {}% ({}) | AC {} | Mode {}",
        snap.battery
            .capacity_pct
            .map(|v| v.to_string())
            .unwrap_or_else(|| "?".into()),
        snap.battery.status,
        if snap.battery.ac_online { "On" } else { "Off" },
        snap.battery.mode.map(|m| m.label()).unwrap_or("N/A"),
    );
    println!(
        "GPU Mode:    {}",
        snap.gpu_mode
            .current
            .map(|m| m.label())
            .unwrap_or("Unavailable")
    );
    println!();
    print_sensors(snap);
}

fn print_sensors(snap: &HardwareSnapshot) {
    let s = &snap.sensors;
    println!(
        "CPU Temp:    {}",
        s.cpu_temp_c
            .map(|v| format!("{v:.1} °C"))
            .unwrap_or_else(|| "N/A".into())
    );
    println!(
        "GPU Temp:    {}",
        s.gpu_temp_c
            .map(|v| format!("{v:.1} °C"))
            .unwrap_or_else(|| "N/A".into())
    );
    if let Some(w) = s.apu_power_watts {
        println!("APU Power:   {w:.1} W");
    }
    println!(
        "Fans:        Fan 1 {} RPM | Fan 2 {} RPM",
        s.fan1_rpm
            .map(|v| v.to_string())
            .unwrap_or_else(|| "-".into()),
        s.fan2_rpm
            .map(|v| v.to_string())
            .unwrap_or_else(|| "-".into()),
    );
    if let Some(dgpu) = &s.dgpu {
        println!(
            "dGPU:        {} | {}°C | {}% util | {}/{} MiB | {} W | {}",
            dgpu.name,
            dgpu.temp_c
                .map(|v| format!("{v:.0}"))
                .unwrap_or_else(|| "-".into()),
            dgpu.utilization_pct
                .map(|v| v.to_string())
                .unwrap_or_else(|| "-".into()),
            dgpu.vram_used_mib
                .map(|v| v.to_string())
                .unwrap_or_else(|| "-".into()),
            dgpu.vram_total_mib
                .map(|v| v.to_string())
                .unwrap_or_else(|| "-".into()),
            dgpu.power_watts
                .map(|v| format!("{v:.1}"))
                .unwrap_or_else(|| "-".into()),
            dgpu.pstate.as_deref().unwrap_or("-"),
        );
    }
}

fn yes_no(v: bool) -> &'static str {
    if v { "yes" } else { "no" }
}
