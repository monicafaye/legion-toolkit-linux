use crate::config::{AppletDisplayConfig, TemperatureUnit};
use crate::status_colors::power_mode_short_label;
use legion_core::HardwareSnapshot;

pub fn effective_gpu_temp(snapshot: &HardwareSnapshot) -> Option<f32> {
    snapshot
        .sensors
        .dgpu
        .as_ref()
        .and_then(|g| g.temp_c)
        .or(snapshot.sensors.gpu_temp_c)
}

pub fn effective_power_watts(snapshot: &HardwareSnapshot) -> Option<f32> {
    let apu = snapshot.sensors.apu_power_watts;
    let dgpu = snapshot.sensors.dgpu.as_ref().and_then(|g| g.power_watts);
    let combined_silicon = match (apu, dgpu) {
        (Some(a), Some(d)) => Some(a + d),
        (Some(a), None) => Some(a),
        (None, Some(d)) => Some(d),
        (None, None) => None,
    };
    let bat_power = snapshot.battery.power_watts.filter(|w| *w > 0.05);

    if snapshot.battery.ac_online {
        combined_silicon.or(bat_power)
    } else {
        bat_power.or(combined_silicon)
    }
}

pub fn format_temp_or(temp_c: Option<f32>, unit: TemperatureUnit, fallback: &str) -> String {
    temp_c
        .map(|t| unit.format_temp(t))
        .unwrap_or_else(|| fallback.to_string())
}

pub fn format_panel_readout(
    snapshot: &HardwareSnapshot,
    display: &AppletDisplayConfig,
) -> Option<String> {
    let mut parts = Vec::with_capacity(6);
    let unit = display.temperature_unit;
    let labels = display.show_metric_labels;
    let label_temps = labels || (display.show_cpu_temp && display.show_gpu_temp);

    if display.show_power_mode
        && let Some(mode) = snapshot.power_mode
    {
        parts.push(power_mode_short_label(mode).to_string());
    }

    if display.show_cpu_temp
        && let Some(temp) = snapshot.sensors.cpu_temp_c
    {
        let formatted = unit.format_temp(temp);
        if label_temps {
            parts.push(format!("CPU {formatted}"));
        } else {
            parts.push(formatted);
        }
    }

    if display.show_gpu_temp {
        match effective_gpu_temp(snapshot) {
            Some(temp) => {
                let formatted = unit.format_temp(temp);
                if label_temps {
                    parts.push(format!("GPU {formatted}"));
                } else {
                    parts.push(formatted);
                }
            }
            None => {
                if label_temps {
                    parts.push("GPU Idle".to_string());
                } else {
                    parts.push("Idle".to_string());
                }
            }
        }
    }

    if display.show_fan_rpm {
        let fan_str = match (snapshot.sensors.fan1_rpm, snapshot.sensors.fan2_rpm) {
            (Some(f1), Some(f2)) if f1 == f2 => Some((format!("{f1} RPM"), false)),
            (Some(f1), Some(f2)) => Some((format!("{f1}/{f2} RPM"), true)),
            (Some(f), None) | (None, Some(f)) => Some((format!("{f} RPM"), false)),
            (None, None) => None,
        };
        if let Some((rpm, dual)) = fan_str {
            if labels {
                let prefix = if dual { "Fans" } else { "Fan" };
                parts.push(format!("{prefix} {rpm}"));
            } else {
                parts.push(rpm);
            }
        }
    }

    if display.show_battery
        && let Some(pct) = snapshot.battery.capacity_pct
    {
        let suffix = if snapshot.battery.ac_online {
            " AC"
        } else {
            ""
        };
        if labels {
            parts.push(format!("Bat {pct}%{suffix}"));
        } else {
            parts.push(format!("{pct}%{suffix}"));
        }
    }

    if display.show_power_draw
        && let Some(watts) = effective_power_watts(snapshot)
    {
        let formatted = if watts < 10.0 {
            format!("{watts:.1}W")
        } else {
            format!("{watts:.0}W")
        };
        if labels {
            parts.push(format!("Pwr {formatted}"));
        } else {
            parts.push(formatted);
        }
    }

    if parts.is_empty() {
        None
    } else {
        Some(parts.join(" · "))
    }
}

pub fn format_tooltip(snapshot: &HardwareSnapshot, display: &AppletDisplayConfig) -> String {
    let unit = display.temperature_unit;
    let mode = snapshot.power_mode.map(|m| m.label()).unwrap_or("Unknown");
    let cpu = format_temp_or(snapshot.sensors.cpu_temp_c, unit, "N/A");

    let mut summary = format!("Legion Toolkit: {mode}, CPU {cpu}");
    if let Some(gpu_temp) = effective_gpu_temp(snapshot) {
        summary.push_str(&format!(", GPU {}", unit.format_temp(gpu_temp)));
    }
    if let Some(pct) = snapshot.battery.capacity_pct {
        let power_src = if snapshot.battery.ac_online {
            " AC"
        } else {
            ""
        };
        summary.push_str(&format!(", Battery {pct}%{power_src}"));
    }
    summary
}

#[cfg(test)]
mod tests {
    use super::*;
    use legion_core::{DgpuTelemetry, PowerMode};

    fn sample_snapshot() -> HardwareSnapshot {
        let mut snap = HardwareSnapshot {
            power_mode: Some(PowerMode::Balanced),
            ..Default::default()
        };
        snap.sensors.cpu_temp_c = Some(55.0);
        snap.sensors.gpu_temp_c = Some(46.0);
        snap.sensors.apu_power_watts = Some(18.0);
        snap.sensors.fan1_rpm = Some(2200);
        snap.sensors.fan2_rpm = Some(2400);
        snap.sensors.dgpu = Some(DgpuTelemetry {
            name: "RTX 4060".into(),
            temp_c: Some(48.0),
            power_watts: Some(12.0),
            ..Default::default()
        });
        snap.battery.present = true;
        snap.battery.ac_online = true;
        snap.battery.capacity_pct = Some(80);
        snap.battery.power_watts = Some(14.5);
        snap
    }

    #[test]
    fn default_readout_has_no_text_metrics() {
        let snap = sample_snapshot();
        let display = AppletDisplayConfig::default();
        assert!(display.show_icon);
        assert!(display.show_power_mode_dot);
        assert_eq!(format_panel_readout(&snap, &display), None);
    }

    #[test]
    fn modular_metrics_combine_with_labels_and_fahrenheit() {
        let snap = sample_snapshot();
        let display = AppletDisplayConfig {
            show_icon: true,
            show_power_mode_dot: true,
            show_power_mode: true,
            show_cpu_temp: true,
            show_gpu_temp: true,
            show_fan_rpm: true,
            show_battery: true,
            show_power_draw: true,
            show_metric_labels: true,
            temperature_unit: TemperatureUnit::Fahrenheit,
        };
        assert_eq!(
            format_panel_readout(&snap, &display).as_deref(),
            Some("Bal · CPU 131°F · GPU 118°F · Fans 2200/2400 RPM · Bat 80% AC · Pwr 30W")
        );
    }

    #[test]
    fn compact_cpu_and_gpu_auto_label_to_avoid_ambiguity() {
        let snap = sample_snapshot();
        let display = AppletDisplayConfig {
            show_power_mode: false,
            show_cpu_temp: true,
            show_gpu_temp: true,
            ..Default::default()
        };
        assert_eq!(
            format_panel_readout(&snap, &display).as_deref(),
            Some("CPU 55°C · GPU 48°C")
        );
    }

    #[test]
    fn equal_fan_speeds_collapse_to_single_rpm() {
        let mut snap = sample_snapshot();
        snap.sensors.fan1_rpm = Some(2400);
        snap.sensors.fan2_rpm = Some(2400);
        let display = AppletDisplayConfig {
            show_power_mode: false,
            show_fan_rpm: true,
            ..Default::default()
        };
        assert_eq!(
            format_panel_readout(&snap, &display).as_deref(),
            Some("2400 RPM")
        );
    }

    #[test]
    fn battery_discharge_power_takes_precedence_off_ac() {
        let mut snap = sample_snapshot();
        snap.battery.ac_online = false;
        snap.battery.power_watts = Some(9.4);
        let display = AppletDisplayConfig {
            show_power_mode: false,
            show_battery: true,
            show_power_draw: true,
            ..Default::default()
        };
        assert_eq!(
            format_panel_readout(&snap, &display).as_deref(),
            Some("80% · 9.4W")
        );
    }

    #[test]
    fn gpu_temp_shows_idle_when_dgpu_asleep() {
        let mut snap = sample_snapshot();
        snap.sensors.dgpu = None;
        snap.sensors.gpu_temp_c = None;
        let display = AppletDisplayConfig {
            show_power_mode: false,
            show_gpu_temp: true,
            ..Default::default()
        };
        assert_eq!(
            format_panel_readout(&snap, &display).as_deref(),
            Some("Idle")
        );
    }

    #[test]
    fn tooltip_respects_temperature_unit() {
        let snap = sample_snapshot();
        let mut display = AppletDisplayConfig::default();
        assert_eq!(
            format_tooltip(&snap, &display),
            "Legion Toolkit: Balanced, CPU 55°C, GPU 48°C, Battery 80% AC"
        );
        display.temperature_unit = TemperatureUnit::Fahrenheit;
        assert_eq!(
            format_tooltip(&snap, &display),
            "Legion Toolkit: Balanced, CPU 131°F, GPU 118°F, Battery 80% AC"
        );
    }
}
