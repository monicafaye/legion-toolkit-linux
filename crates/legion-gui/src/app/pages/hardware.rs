use crate::app::message::{Message, PendingAction};
use cosmic::iced::{Alignment, Length};
use cosmic::{Element, theme, widget};
use legion_core::{BatteryMode, HardwareSnapshot, ToggleKind};
use std::collections::HashSet;

pub fn view<'a>(
    snapshot: &'a HardwareSnapshot,
    pending: &'a HashSet<PendingAction>,
) -> Element<'a, Message> {
    let spacing = theme::spacing();

    widget::column::with_capacity(3)
        .push(battery_section(snapshot, pending))
        .push(gpu_section(snapshot, pending))
        .push(toggles_section(snapshot, pending))
        .spacing(spacing.space_m)
        .width(Length::Fill)
        .into()
}

fn battery_section<'a>(
    snapshot: &'a HardwareSnapshot,
    pending: &'a HashSet<PendingAction>,
) -> Element<'a, Message> {
    let spacing = theme::spacing();
    let bat = &snapshot.battery;
    let is_busy = pending.contains(&PendingAction::BatteryMode);

    let mut modes = Vec::new();
    if bat.supports_conservation {
        modes.push(BatteryMode::Conservation);
    }
    modes.push(BatteryMode::Normal);
    if bat.supports_rapid_charge {
        modes.push(BatteryMode::RapidCharge);
    }

    let mode_buttons: Vec<Element<'a, Message>> = modes
        .into_iter()
        .map(|mode| {
            let active = bat.mode == Some(mode);
            let btn = if active {
                widget::button::suggested(mode.label())
            } else {
                widget::button::standard(mode.label())
            };
            if is_busy {
                btn.into()
            } else {
                btn.on_press(Message::SetBatteryMode(mode)).into()
            }
        })
        .collect();

    let charge_text = format!(
        "{}% ({}, {})",
        bat.capacity_pct
            .map(|v| v.to_string())
            .unwrap_or_else(|| "?".into()),
        bat.status,
        if bat.ac_online {
            "AC online"
        } else {
            "Battery"
        }
    );
    let health_text = bat
        .health_pct
        .map(|h| format!("{h:.1}%"))
        .unwrap_or_else(|| "N/A".into());
    let cycles_text = bat
        .cycle_count
        .map(|c| c.to_string())
        .unwrap_or_else(|| "N/A".into());
    let energy_text = match (bat.energy_wh, bat.energy_full_wh, bat.energy_design_wh) {
        (Some(cur), Some(full), Some(des)) => {
            format!("{cur:.1} / {full:.1} Wh (design {des:.1} Wh)")
        }
        _ => "N/A".into(),
    };
    let power_voltage_text = match (bat.power_watts, bat.voltage_volts) {
        (Some(w), Some(v)) => format!("{w:.1} W at {v:.2} V"),
        (Some(w), None) => format!("{w:.1} W"),
        (None, Some(v)) => format!("{v:.2} V"),
        (None, None) => "N/A".into(),
    };
    let model_text = format!(
        "{} {}",
        bat.manufacturer.as_deref().unwrap_or(""),
        bat.model_name.as_deref().unwrap_or("Unknown")
    )
    .trim()
    .to_string();

    widget::settings::section()
        .title("Battery and Charging Policy")
        .add(widget::settings::item::item(
            "Charging mode",
            widget::flex_row(mode_buttons)
                .column_spacing(spacing.space_xs)
                .row_spacing(spacing.space_xs),
        ))
        .add(widget::settings::item::item(
            "Charge",
            widget::text::body(charge_text),
        ))
        .add(widget::settings::item::item(
            "Health and cycles",
            widget::text::body(format!("{health_text}, {cycles_text} cycles")),
        ))
        .add(widget::settings::item::item(
            "Energy",
            widget::text::body(energy_text),
        ))
        .add(widget::settings::item::item(
            "Power draw and voltage",
            widget::text::body(power_voltage_text),
        ))
        .add(widget::settings::item::item(
            "Battery model",
            widget::text::body(model_text),
        ))
        .into()
}

fn gpu_section<'a>(
    snapshot: &'a HardwareSnapshot,
    pending: &'a HashSet<PendingAction>,
) -> Element<'a, Message> {
    let spacing = theme::spacing();
    let gpu = &snapshot.gpu_mode;
    let is_busy = pending.contains(&PendingAction::GpuMode);

    let mode_control: Element<'a, Message> = if gpu.supported.is_empty() {
        widget::text::caption("No GPU working mode sysfs interface detected.").into()
    } else {
        let buttons: Vec<Element<'a, Message>> = gpu
            .supported
            .iter()
            .copied()
            .map(|mode| {
                let active = gpu.current == Some(mode);
                let btn = if active {
                    widget::button::suggested(mode.label())
                } else {
                    widget::button::standard(mode.label())
                };
                if is_busy {
                    btn.into()
                } else {
                    btn.on_press(Message::RequestGpuMode(mode)).into()
                }
            })
            .collect();
        widget::flex_row(buttons)
            .column_spacing(spacing.space_xs)
            .row_spacing(spacing.space_xs)
            .into()
    };

    let mut section = widget::settings::section()
        .title("GPU Working Mode")
        .add(widget::settings::item::item("Working mode", mode_control))
        .add(widget::text::caption(
            "Switching to or from dGPU Only requires a system reboot.",
        ));

    if let Some(dgpu) = &snapshot.sensors.dgpu {
        section = section
            .add(widget::settings::item::item(
                "Discrete GPU",
                widget::text::body(&dgpu.name),
            ))
            .add(widget::settings::item::item(
                "VRAM usage",
                widget::text::body(format!(
                    "{} / {} MiB",
                    dgpu.vram_used_mib.unwrap_or(0),
                    dgpu.vram_total_mib.unwrap_or(0)
                )),
            ))
            .add(widget::settings::item::item(
                "Clocks and P-state",
                widget::text::body(format!(
                    "{} MHz core, {} MHz memory, {}",
                    dgpu.graphics_clock_mhz.unwrap_or(0),
                    dgpu.memory_clock_mhz.unwrap_or(0),
                    dgpu.pstate.as_deref().unwrap_or("-")
                )),
            ));
    }

    section.into()
}

fn toggles_section<'a>(
    snapshot: &'a HardwareSnapshot,
    pending: &'a HashSet<PendingAction>,
) -> Element<'a, Message> {
    let t = &snapshot.toggles;
    let items = [
        (
            ToggleKind::FnLock,
            "Lock function row to F1 through F12",
            t.fn_lock,
        ),
        (ToggleKind::Touchpad, "Enable built-in touchpad", t.touchpad),
        (
            ToggleKind::Camera,
            "Supply power to integrated webcam",
            t.camera,
        ),
        (
            ToggleKind::WinKey,
            "Keep Super / Windows key active",
            t.win_key,
        ),
        (
            ToggleKind::UsbAlwaysOn,
            "Keep USB charging active while asleep",
            t.usb_always_on,
        ),
        (
            ToggleKind::FanFullSpeed,
            "Override fan curve to maximum RPM",
            t.fan_full_speed,
        ),
    ];

    let mut section = widget::settings::section().title("Hardware Toggles");

    for (kind, description, state) in items {
        let is_busy = pending.contains(&PendingAction::Toggle(kind));
        let control: Element<'a, Message> = match state {
            Some(enabled) => {
                let mut sw = widget::toggler(enabled);
                if !is_busy {
                    sw = sw.on_toggle(move |next| Message::SetToggle(kind, next));
                }
                sw.into()
            }
            None => widget::text::caption("Unavailable").into(),
        };

        let label = widget::column::with_capacity(2)
            .push(widget::text::body(kind.label()))
            .push(widget::text::caption(description))
            .spacing(2);

        section = section.add(
            widget::row::with_capacity(3)
                .push(label)
                .push(widget::space::horizontal())
                .push(control)
                .align_y(Alignment::Center)
                .width(Length::Fill),
        );
    }

    section.into()
}
