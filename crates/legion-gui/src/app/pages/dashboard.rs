use crate::app::message::{Message, Page, PendingAction};
use crate::status_colors::{FAN_CYAN, power_mode_color, temp_color};
use crate::telemetry::TelemetryHistory;
use crate::widgets::{MetricCardData, color_dot, metric_card};
use cosmic::iced::{Alignment, Border, Length};
use cosmic::{Element, Theme, theme, widget};
use legion_core::{HardwareSnapshot, PowerMode};
use std::collections::HashSet;

pub fn power_mode_selector<'a>(
    snapshot: &'a HardwareSnapshot,
    pending: &'a HashSet<PendingAction>,
) -> Element<'a, Message> {
    let spacing = theme::spacing();
    let is_busy = pending.contains(&PendingAction::PowerMode);
    let modes: Vec<PowerMode> = if snapshot.available_power_modes.is_empty() {
        vec![
            PowerMode::Quiet,
            PowerMode::Balanced,
            PowerMode::Performance,
            PowerMode::Custom,
        ]
    } else {
        snapshot.available_power_modes.clone()
    };

    let buttons: Vec<Element<'a, Message>> = modes
        .into_iter()
        .map(|mode| {
            let active = snapshot.power_mode == Some(mode);
            let accent = power_mode_color(mode);
            let label = widget::row::with_capacity(2)
                .push(color_dot(accent, 9.0))
                .push(widget::text::body(mode.label()))
                .spacing(spacing.space_xxs)
                .align_y(Alignment::Center);

            let btn = widget::button::custom(label)
                .padding([spacing.space_xs, spacing.space_m])
                .class(theme::Button::Custom {
                    active: Box::new(move |_focused, theme: &Theme| {
                        let c = theme.cosmic();
                        let bg = if active {
                            c.secondary_container_color().into()
                        } else {
                            c.primary_container_color().into()
                        };
                        widget::button::Style {
                            background: Some(bg),
                            text_color: Some(c.on_bg_color().into()),
                            border_radius: c.corner_radii.radius_s.into(),
                            border_width: if active { 2.0 } else { 1.0 },
                            border_color: if active {
                                accent
                            } else {
                                c.primary(theme.transparent).divider.into()
                            },
                            ..Default::default()
                        }
                    }),
                    disabled: Box::new(move |theme: &Theme| {
                        let c = theme.cosmic();
                        widget::button::Style {
                            background: Some(c.primary_container_color().into()),
                            text_color: Some(c.on_bg_color().into()),
                            border_radius: c.corner_radii.radius_s.into(),
                            border_width: 1.0,
                            border_color: c.primary(theme.transparent).divider.into(),
                            ..Default::default()
                        }
                    }),
                    hovered: Box::new(move |_focused, theme: &Theme| {
                        let c = theme.cosmic();
                        widget::button::Style {
                            background: Some(c.secondary_container_color().into()),
                            text_color: Some(c.on_bg_color().into()),
                            border_radius: c.corner_radii.radius_s.into(),
                            border_width: if active { 2.0 } else { 1.0 },
                            border_color: accent,
                            ..Default::default()
                        }
                    }),
                    pressed: Box::new(move |_focused, theme: &Theme| {
                        let c = theme.cosmic();
                        widget::button::Style {
                            background: Some(c.secondary_container_color().into()),
                            text_color: Some(c.on_bg_color().into()),
                            border_radius: c.corner_radii.radius_s.into(),
                            border_width: 2.0,
                            border_color: accent,
                            ..Default::default()
                        }
                    }),
                });

            if is_busy {
                btn.into()
            } else {
                btn.on_press(Message::SetPowerMode(mode)).into()
            }
        })
        .collect();

    widget::flex_row(buttons)
        .column_spacing(spacing.space_xs)
        .row_spacing(spacing.space_xs)
        .into()
}

pub fn view<'a>(
    snapshot: &'a HardwareSnapshot,
    history: &'a TelemetryHistory,
    pending: &'a HashSet<PendingAction>,
) -> Element<'a, Message> {
    let spacing = theme::spacing();
    let s = &snapshot.sensors;

    let cpu_val = s
        .cpu_temp_c
        .map(|v| format!("{v:.1} °C"))
        .unwrap_or_else(|| "N/A".into());
    let cpu_sub = s
        .apu_power_watts
        .map(|w| format!("APU package {w:.1} W"))
        .unwrap_or_else(|| "CPU thermal sensor".into());
    let cpu_progress = s
        .cpu_temp_c
        .map(|v| (v / 100.0).clamp(0.0, 1.0))
        .unwrap_or(0.0);
    let cpu_color = s.cpu_temp_c.map(temp_color).unwrap_or(FAN_CYAN);

    let gpu_temp = s.dgpu.as_ref().and_then(|g| g.temp_c).or(s.gpu_temp_c);
    let gpu_val = gpu_temp
        .map(|v| format!("{v:.0} °C"))
        .unwrap_or_else(|| "Asleep".into());
    let gpu_sub = if let Some(dgpu) = &s.dgpu {
        format!(
            "{}% load, {} W, {}",
            dgpu.utilization_pct.unwrap_or(0),
            dgpu.power_watts
                .map(|w| format!("{w:.1}"))
                .unwrap_or_else(|| "-".into()),
            dgpu.pstate.as_deref().unwrap_or("-")
        )
    } else {
        "Discrete GPU telemetry".into()
    };
    let gpu_progress = gpu_temp.map(|v| (v / 95.0).clamp(0.0, 1.0)).unwrap_or(0.0);
    let gpu_color = gpu_temp.map(temp_color).unwrap_or(FAN_CYAN);

    let fan1_max = s.fan1_max_rpm.unwrap_or(5200).max(1);
    let fan1_val = s
        .fan1_rpm
        .map(|r| format!("{r} RPM"))
        .unwrap_or_else(|| "N/A".into());
    let fan1_progress = s
        .fan1_rpm
        .map(|r| (r as f32 / fan1_max as f32).clamp(0.0, 1.0))
        .unwrap_or(0.0);

    let fan2_max = s.fan2_max_rpm.unwrap_or(5200).max(1);
    let fan2_val = s
        .fan2_rpm
        .map(|r| format!("{r} RPM"))
        .unwrap_or_else(|| "N/A".into());
    let fan2_progress = s
        .fan2_rpm
        .map(|r| (r as f32 / fan2_max as f32).clamp(0.0, 1.0))
        .unwrap_or(0.0);

    let telemetry_row_top = widget::row::with_capacity(2)
        .push(metric_card(MetricCardData {
            label: "CPU".into(),
            value: cpu_val,
            subtitle: cpu_sub,
            progress: cpu_progress,
            samples: history.cpu_samples(),
            min_bound: 20.0,
            max_bound: 100.0,
            accent: cpu_color,
        }))
        .push(metric_card(MetricCardData {
            label: "GPU".into(),
            value: gpu_val,
            subtitle: gpu_sub,
            progress: gpu_progress,
            samples: history.gpu_samples(),
            min_bound: 20.0,
            max_bound: 95.0,
            accent: gpu_color,
        }))
        .spacing(spacing.space_s)
        .width(Length::Fill);

    let telemetry_row_bottom = widget::row::with_capacity(2)
        .push(metric_card(MetricCardData {
            label: "Fan 1".into(),
            value: fan1_val,
            subtitle: format!("Max {fan1_max} RPM"),
            progress: fan1_progress,
            samples: history.fan1_samples(),
            min_bound: 0.0,
            max_bound: fan1_max as f32,
            accent: FAN_CYAN,
        }))
        .push(metric_card(MetricCardData {
            label: "Fan 2".into(),
            value: fan2_val,
            subtitle: format!("Max {fan2_max} RPM"),
            progress: fan2_progress,
            samples: history.fan2_samples(),
            min_bound: 0.0,
            max_bound: fan2_max as f32,
            accent: FAN_CYAN,
        }))
        .spacing(spacing.space_s)
        .width(Length::Fill);

    let power_section = widget::settings::section().title("Power Mode").add(
        widget::column::with_capacity(2)
            .push(power_mode_selector(snapshot, pending))
            .push(
                widget::row::with_capacity(2)
                    .push(widget::text::caption(
                        "Thermal and performance profile synced with Lenovo WMI Gamezone.",
                    ))
                    .push(widget::space::horizontal())
                    .push(
                        widget::button::link("Custom limits")
                            .on_press(Message::NavigateTo(Page::PowerCustom)),
                    )
                    .align_y(Alignment::Center),
            )
            .spacing(spacing.space_xs),
    );

    let bat = &snapshot.battery;
    let bat_summary = format!(
        "{}% ({}, {})",
        bat.capacity_pct
            .map(|p| p.to_string())
            .unwrap_or_else(|| "?".into()),
        bat.status,
        if bat.ac_online {
            "AC online"
        } else {
            "On battery"
        }
    );
    let bat_mode = bat
        .mode
        .map(|m| m.label().to_string())
        .unwrap_or_else(|| "Unavailable".into());

    let gpu_mode = snapshot
        .gpu_mode
        .current
        .map(|m| m.label().to_string())
        .unwrap_or_else(|| "Unavailable".into());

    let toggles = &snapshot.toggles;
    let enabled_toggles: Vec<&str> = [
        ("Fn Lock", toggles.fn_lock),
        ("Touchpad", toggles.touchpad),
        ("Camera", toggles.camera),
        ("Windows Key", toggles.win_key),
        ("Always-On USB", toggles.usb_always_on),
        ("Fan Full Speed", toggles.fan_full_speed),
    ]
    .into_iter()
    .filter_map(|(name, state)| (state == Some(true)).then_some(name))
    .collect();
    let toggle_summary = if enabled_toggles.is_empty() {
        "None active".to_string()
    } else {
        enabled_toggles.join(", ")
    };

    let enabled_rules = snapshot
        .automation_rules
        .iter()
        .filter(|r| r.enabled)
        .count();
    let total_rules = snapshot.automation_rules.len();
    let automation_summary = format!("{enabled_rules} of {total_rules} rules active");

    let status_section = widget::settings::section()
        .title("Hardware Status")
        .add(widget::settings::item::item(
            "Battery",
            widget::row::with_capacity(2)
                .push(widget::text::body(format!("{bat_summary}, {bat_mode}")))
                .push(
                    widget::button::link("Configure").on_press(Message::NavigateTo(Page::Hardware)),
                )
                .spacing(spacing.space_s)
                .align_y(Alignment::Center),
        ))
        .add(widget::settings::item::item(
            "GPU working mode",
            widget::row::with_capacity(2)
                .push(widget::text::body(gpu_mode))
                .push(
                    widget::button::link("Configure").on_press(Message::NavigateTo(Page::Hardware)),
                )
                .spacing(spacing.space_s)
                .align_y(Alignment::Center),
        ))
        .add(widget::settings::item::item(
            "Active hardware toggles",
            widget::row::with_capacity(2)
                .push(widget::text::body(toggle_summary))
                .push(widget::button::link("Manage").on_press(Message::NavigateTo(Page::Hardware)))
                .spacing(spacing.space_s)
                .align_y(Alignment::Center),
        ))
        .add(widget::settings::item::item(
            "Automation",
            widget::row::with_capacity(2)
                .push(widget::text::body(automation_summary))
                .push(
                    widget::button::link("Manage").on_press(Message::NavigateTo(Page::Automation)),
                )
                .spacing(spacing.space_s)
                .align_y(Alignment::Center),
        ));

    let telemetry_header = widget::row::with_capacity(2)
        .push(widget::text::heading("Live Telemetry"))
        .push(widget::space::horizontal())
        .push(
            widget::container(widget::text::caption("Last 60 samples"))
                .padding([2, 8])
                .class(theme::Container::custom(|theme: &Theme| {
                    let c = theme.cosmic();
                    widget::container::Style {
                        border: Border {
                            color: c.primary(theme.transparent).divider.into(),
                            width: 1.0,
                            radius: c.corner_radii.radius_s.into(),
                        },
                        ..Default::default()
                    }
                })),
        )
        .align_y(Alignment::Center);

    widget::column::with_capacity(5)
        .push(power_section)
        .push(telemetry_header)
        .push(telemetry_row_top)
        .push(telemetry_row_bottom)
        .push(status_section)
        .spacing(spacing.space_m)
        .width(Length::Fill)
        .into()
}
