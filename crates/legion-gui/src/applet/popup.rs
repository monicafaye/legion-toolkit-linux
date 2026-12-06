use crate::applet::format::{effective_gpu_temp, format_temp_or};
use crate::applet::{AppletMessage, AppletPopupView, LegionApplet};
use crate::config::{AppletDisplayConfig, AppletDisplayUpdate, TemperatureUnit};
use crate::status_colors::{STATUS_WARN, power_mode_color};
use crate::widgets::color_dot;
use cosmic::applet::{menu_button, padded_control};
use cosmic::iced::{Alignment, Length};
use cosmic::{Element, Theme, theme, widget};
use legion_core::{BatteryMode, PowerMode, ToggleKind};

pub fn view_popup<'a>(state: &'a LegionApplet) -> Element<'a, AppletMessage> {
    let content = match state.popup_view {
        AppletPopupView::Controls => view_controls(state),
        AppletPopupView::Customize => view_customize(state),
    };
    state.core.applet.popup_container(content).into()
}

fn view_controls<'a>(state: &'a LegionApplet) -> Element<'a, AppletMessage> {
    let spacing = theme::spacing();
    let snap = &state.snapshot;
    let unit = state.config.applet_display.temperature_unit;

    let mut content = widget::column::with_capacity(14)
        .padding([spacing.space_xs, 0])
        .spacing(spacing.space_xxs)
        .width(Length::Fill);

    if !snap.daemon_connected {
        content = content.push(padded_control(
            widget::row::with_capacity(2)
                .push(color_dot(STATUS_WARN, 8.0))
                .push(widget::text::caption(
                    "legiond disconnected (read-only mode)",
                ))
                .spacing(spacing.space_xxs)
                .align_y(Alignment::Center),
        ));
    }

    if let Some(msg) = &state.status_message {
        content = content.push(padded_control(widget::text::caption(msg.as_str())));
    }

    // Power mode section
    let modes: Vec<PowerMode> = if snap.available_power_modes.is_empty() {
        vec![
            PowerMode::Quiet,
            PowerMode::Balanced,
            PowerMode::Performance,
            PowerMode::Custom,
        ]
    } else {
        snap.available_power_modes.clone()
    };

    let power_buttons: Vec<Element<'a, AppletMessage>> = modes
        .into_iter()
        .map(|mode| {
            let active = snap.power_mode == Some(mode);
            let accent = power_mode_color(mode);
            let label = widget::row::with_capacity(2)
                .push(color_dot(accent, 7.0))
                .push(widget::text::caption(mode.label()))
                .spacing(spacing.space_xxxs)
                .align_y(Alignment::Center);

            let btn = widget::button::custom(label)
                .padding([spacing.space_xxs, spacing.space_xs])
                .class(theme::Button::Custom {
                    active: Box::new(move |_focused, theme: &Theme| {
                        let c = theme.cosmic();
                        widget::button::Style {
                            background: Some(if active {
                                c.secondary_container_color().into()
                            } else {
                                c.primary_container_color().into()
                            }),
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

            if state.busy {
                btn.into()
            } else {
                btn.on_press(AppletMessage::SetPowerMode(mode)).into()
            }
        })
        .collect();

    content = content
        .push(padded_control(
            widget::column::with_capacity(2)
                .push(widget::text::caption("Power Mode"))
                .push(
                    widget::flex_row(power_buttons)
                        .column_spacing(spacing.space_xxs)
                        .row_spacing(spacing.space_xxs),
                )
                .spacing(spacing.space_xxs),
        ))
        .push(padded_control(widget::divider::horizontal::default()));

    // Compact sensor strip
    let s = &snap.sensors;
    let cpu = format_temp_or(s.cpu_temp_c, unit, "N/A");
    let gpu = format_temp_or(effective_gpu_temp(snap), unit, "Idle");
    let fans = match (s.fan1_rpm, s.fan2_rpm) {
        (Some(f1), Some(f2)) => format!("{f1} / {f2} RPM"),
        (Some(f1), None) => format!("{f1} RPM"),
        (None, Some(f2)) => format!("{f2} RPM"),
        (None, None) => "N/A".into(),
    };
    let bat = format!(
        "{}% {}",
        snap.battery
            .capacity_pct
            .map(|p| p.to_string())
            .unwrap_or_else(|| "?".into()),
        if snap.battery.ac_online { "AC" } else { "Bat" }
    );

    let sensor_grid = widget::column::with_capacity(2)
        .push(
            widget::row::with_capacity(2)
                .push(sensor_pill("CPU", cpu))
                .push(sensor_pill("GPU", gpu))
                .spacing(spacing.space_xs)
                .width(Length::Fill),
        )
        .push(
            widget::row::with_capacity(2)
                .push(sensor_pill("Fans", fans))
                .push(sensor_pill("Battery", bat))
                .spacing(spacing.space_xs)
                .width(Length::Fill),
        )
        .spacing(spacing.space_xxs);

    content = content
        .push(padded_control(sensor_grid))
        .push(padded_control(widget::divider::horizontal::default()));

    // Battery mode controls
    let mut bat_modes = Vec::new();
    if snap.battery.supports_conservation {
        bat_modes.push(BatteryMode::Conservation);
    }
    bat_modes.push(BatteryMode::Normal);
    if snap.battery.supports_rapid_charge {
        bat_modes.push(BatteryMode::RapidCharge);
    }

    let bat_buttons: Vec<Element<'a, AppletMessage>> = bat_modes
        .into_iter()
        .map(|mode| {
            let active = snap.battery.mode == Some(mode);
            let btn = if active {
                widget::button::suggested(mode.label())
            } else {
                widget::button::standard(mode.label())
            };
            if state.busy {
                btn.into()
            } else {
                btn.on_press(AppletMessage::SetBatteryMode(mode)).into()
            }
        })
        .collect();

    content = content
        .push(padded_control(
            widget::column::with_capacity(2)
                .push(widget::text::caption("Battery Mode"))
                .push(
                    widget::flex_row(bat_buttons)
                        .column_spacing(spacing.space_xxs)
                        .row_spacing(spacing.space_xxs),
                )
                .spacing(spacing.space_xxs),
        ))
        .push(padded_control(widget::divider::horizontal::default()));

    // Supported hardware toggles
    let t = &snap.toggles;
    let supported_toggles: Vec<(ToggleKind, bool)> = [
        (ToggleKind::FanFullSpeed, t.fan_full_speed),
        (ToggleKind::FnLock, t.fn_lock),
        (ToggleKind::Camera, t.camera),
        (ToggleKind::Touchpad, t.touchpad),
        (ToggleKind::WinKey, t.win_key),
        (ToggleKind::UsbAlwaysOn, t.usb_always_on),
    ]
    .into_iter()
    .filter_map(|(kind, state)| state.map(|val| (kind, val)))
    .collect();

    if !supported_toggles.is_empty() {
        for (kind, enabled) in supported_toggles {
            let mut sw = widget::toggler(enabled);
            if !state.busy {
                sw = sw.on_toggle(move |next| AppletMessage::SetToggle(kind, next));
            }
            content = content.push(padded_control(
                widget::row::with_capacity(3)
                    .push(widget::text::body(kind.label()))
                    .push(widget::space::horizontal())
                    .push(sw)
                    .align_y(Alignment::Center)
                    .width(Length::Fill),
            ));
        }
        content = content.push(padded_control(widget::divider::horizontal::default()));
    }

    content = content
        .push(
            menu_button(
                widget::row::with_capacity(3)
                    .push(widget::text::body("Customize Panel Bar"))
                    .push(widget::space::horizontal())
                    .push(widget::icon::from_name("go-next-symbolic").size(16))
                    .align_y(Alignment::Center)
                    .width(Length::Fill),
            )
            .on_press(AppletMessage::SetPopupView(AppletPopupView::Customize)),
        )
        .push(
            menu_button(
                widget::row::with_capacity(3)
                    .push(widget::text::body("Open Legion Toolkit"))
                    .push(widget::space::horizontal())
                    .push(widget::icon::from_name("go-next-symbolic").size(16))
                    .align_y(Alignment::Center)
                    .width(Length::Fill),
            )
            .on_press(AppletMessage::OpenMainWindow),
        );

    content.into()
}

fn view_customize<'a>(state: &'a LegionApplet) -> Element<'a, AppletMessage> {
    let spacing = theme::spacing();
    let display = &state.config.applet_display;
    let is_default = *display == AppletDisplayConfig::default();

    let mut header = widget::row::with_capacity(4)
        .push(
            widget::button::icon(widget::icon::from_name("go-previous-symbolic"))
                .on_press(AppletMessage::SetPopupView(AppletPopupView::Controls)),
        )
        .push(widget::text::body("Customize Panel Bar"))
        .push(widget::space::horizontal())
        .spacing(spacing.space_xxs)
        .align_y(Alignment::Center)
        .width(Length::Fill);

    if !is_default {
        header = header.push(
            widget::button::link("Reset").on_press(AppletMessage::UpdateDisplay(
                AppletDisplayUpdate::ResetDefaults,
            )),
        );
    }

    let temp_buttons = widget::row::with_capacity(2)
        .push(unit_button(
            TemperatureUnit::Celsius,
            display.temperature_unit == TemperatureUnit::Celsius,
        ))
        .push(unit_button(
            TemperatureUnit::Fahrenheit,
            display.temperature_unit == TemperatureUnit::Fahrenheit,
        ))
        .spacing(spacing.space_xxs)
        .align_y(Alignment::Center);

    let mut content = widget::column::with_capacity(16)
        .padding([spacing.space_xs, 0])
        .spacing(spacing.space_xxs)
        .width(Length::Fill)
        .push(padded_control(header))
        .push(padded_control(widget::divider::horizontal::default()))
        .push(padded_control(widget::text::caption("Panel Bar")))
        .push(toggle_row("Show icon", display.show_icon, |v| {
            AppletMessage::UpdateDisplay(AppletDisplayUpdate::ShowIcon(v))
        }))
        .push(toggle_row(
            "Power mode color dot",
            display.show_power_mode_dot,
            |v| AppletMessage::UpdateDisplay(AppletDisplayUpdate::ShowPowerModeDot(v)),
        ))
        .push(toggle_row(
            "Show metric labels",
            display.show_metric_labels,
            |v| AppletMessage::UpdateDisplay(AppletDisplayUpdate::ShowMetricLabels(v)),
        ))
        .push(padded_control(
            widget::row::with_capacity(3)
                .push(widget::text::body("Temperature unit"))
                .push(widget::space::horizontal())
                .push(temp_buttons)
                .align_y(Alignment::Center)
                .width(Length::Fill),
        ))
        .push(padded_control(widget::divider::horizontal::default()))
        .push(padded_control(widget::text::caption("Panel Metrics")))
        .push(toggle_row("Power mode", display.show_power_mode, |v| {
            AppletMessage::UpdateDisplay(AppletDisplayUpdate::ShowPowerMode(v))
        }))
        .push(toggle_row("CPU temperature", display.show_cpu_temp, |v| {
            AppletMessage::UpdateDisplay(AppletDisplayUpdate::ShowCpuTemp(v))
        }))
        .push(toggle_row("GPU temperature", display.show_gpu_temp, |v| {
            AppletMessage::UpdateDisplay(AppletDisplayUpdate::ShowGpuTemp(v))
        }))
        .push(toggle_row("Fan speed", display.show_fan_rpm, |v| {
            AppletMessage::UpdateDisplay(AppletDisplayUpdate::ShowFanRpm(v))
        }))
        .push(toggle_row("Battery", display.show_battery, |v| {
            AppletMessage::UpdateDisplay(AppletDisplayUpdate::ShowBattery(v))
        }))
        .push(toggle_row("Power draw", display.show_power_draw, |v| {
            AppletMessage::UpdateDisplay(AppletDisplayUpdate::ShowPowerDraw(v))
        }));

    if !display.show_icon && !display.show_power_mode_dot && !display.has_any_metric() {
        content = content.push(padded_control(widget::text::caption(
            "Icon stays visible until a dot or metric is enabled.",
        )));
    }

    content.into()
}

fn toggle_row<'a>(
    label: &'a str,
    enabled: bool,
    on_toggle: impl Fn(bool) -> AppletMessage + 'static,
) -> Element<'a, AppletMessage> {
    padded_control(
        widget::row::with_capacity(3)
            .push(widget::text::body(label))
            .push(widget::space::horizontal())
            .push(widget::toggler(enabled).on_toggle(on_toggle))
            .align_y(Alignment::Center)
            .width(Length::Fill),
    )
    .into()
}

fn unit_button<'a>(unit: TemperatureUnit, active: bool) -> Element<'a, AppletMessage> {
    let btn = if active {
        widget::button::suggested(unit.short_label())
    } else {
        widget::button::standard(unit.short_label())
    };
    btn.on_press(AppletMessage::UpdateDisplay(
        AppletDisplayUpdate::TemperatureUnit(unit),
    ))
    .into()
}

fn sensor_pill<'a>(label: &'a str, value: String) -> Element<'a, AppletMessage> {
    let spacing = theme::spacing();
    widget::container(
        widget::row::with_capacity(3)
            .push(widget::text::caption(label))
            .push(widget::space::horizontal())
            .push(widget::text::body(value))
            .align_y(Alignment::Center)
            .width(Length::Fill),
    )
    .padding([spacing.space_xxxs, spacing.space_xs])
    .width(Length::Fill)
    .class(theme::Container::Card)
    .into()
}
