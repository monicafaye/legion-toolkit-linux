use crate::app::message::{Message, temperature_unit_from_index};
use crate::applet::SYMBOLIC_ICON_SVG;
use crate::applet::format::format_panel_readout;
use crate::config::{
    AppThemeMode, AppletDisplayConfig, AppletDisplayUpdate, GuiConfig, TemperatureUnit,
};
use crate::status_colors::{STATUS_MUTED, STATUS_OK, STATUS_WARN, power_mode_color};
use crate::widgets::color_dot;
use cosmic::iced::{Alignment, Border, Length};
use cosmic::{Element, Theme, theme, widget};
use legion_core::HardwareSnapshot;
use std::path::Path;

const THEME_LABELS: [&str; 3] = ["System", "Dark", "Light"];
const TEMP_UNIT_LABELS: [&str; 2] = ["Celsius (°C)", "Fahrenheit (°F)"];

pub fn view<'a>(
    snapshot: &'a HardwareSnapshot,
    config: &'a GuiConfig,
    socket_path: &'a Path,
) -> Element<'a, Message> {
    let spacing = theme::spacing();
    let device = &snapshot.device;
    let connected = snapshot.daemon_connected;

    let daemon_status = widget::row::with_capacity(2)
        .push(color_dot(
            if connected { STATUS_OK } else { STATUS_WARN },
            9.0,
        ))
        .push(widget::text::body(if connected {
            "Connected"
        } else {
            "Disconnected (direct read-only fallback)"
        }))
        .spacing(spacing.space_xxs)
        .align_y(Alignment::Center);

    let device_section = widget::settings::section()
        .title("Device and Daemon")
        .add(widget::settings::item::item(
            "Model",
            widget::text::body(format!(
                "{} {} ({})",
                device.vendor, device.product_family, device.product_name
            )),
        ))
        .add(widget::settings::item::item(
            "BIOS version",
            widget::text::body(&device.bios_version),
        ))
        .add(widget::settings::item::item(
            "Linux kernel",
            widget::text::body(&device.kernel_version),
        ))
        .add(widget::settings::item::item(
            "legiond daemon",
            daemon_status,
        ))
        .add(widget::settings::item::item(
            "IPC socket path",
            widget::text::caption(socket_path.display().to_string()),
        ));

    let d = &device.drivers;
    let drivers = [
        (
            "lenovo-wmi-gamezone",
            "Power mode profile control",
            d.lenovo_wmi_gamezone,
        ),
        (
            "lenovo-wmi-other",
            "Custom thermal and power limits",
            d.lenovo_wmi_other,
        ),
        (
            "ideapad_acpi",
            "Conservation mode, Fn Lock, Camera, USB",
            d.ideapad_acpi,
        ),
        (
            "legion_laptop",
            "Rapid Charge, GPU mode, Touchpad, Win Key, Fans",
            d.legion_laptop,
        ),
        ("nvidia-smi", "Discrete NVIDIA GPU telemetry", d.nvidia_smi),
    ];

    let mut drivers_section = widget::settings::section().title("Detected Kernel Drivers");
    for (name, desc, available) in drivers {
        let label = widget::column::with_capacity(2)
            .push(widget::text::body(name))
            .push(widget::text::caption(desc))
            .spacing(2);
        let badge = widget::row::with_capacity(2)
            .push(color_dot(
                if available { STATUS_OK } else { STATUS_MUTED },
                8.0,
            ))
            .push(widget::text::caption(if available {
                "Available"
            } else {
                "Not detected"
            }))
            .spacing(spacing.space_xxs)
            .align_y(Alignment::Center);

        drivers_section = drivers_section.add(
            widget::row::with_capacity(3)
                .push(label)
                .push(widget::space::horizontal())
                .push(badge)
                .align_y(Alignment::Center)
                .width(Length::Fill),
        );
    }

    let theme_idx = AppThemeMode::ALL
        .iter()
        .position(|m| *m == config.theme_mode)
        .unwrap_or(0);

    let poll_ms = config.clamped_poll_ms();
    let closed_poll_ms = config.clamped_applet_closed_poll_ms();

    let poll_control = widget::row::with_capacity(3)
        .push(
            widget::slider(500.0..=5000.0, poll_ms as f64, |v| {
                Message::SetPollIntervalMs(((v / 250.0).round() as u64) * 250)
            })
            .step(250.0)
            .width(Length::Fixed(180.0)),
        )
        .push(widget::text::body(format!(
            "{:.2} s",
            poll_ms as f32 / 1000.0
        )))
        .spacing(spacing.space_xs)
        .align_y(Alignment::Center);

    let closed_poll_control = widget::row::with_capacity(3)
        .push(
            widget::slider(2000.0..=15000.0, closed_poll_ms as f64, |v| {
                Message::SetAppletClosedPollMs(((v / 500.0).round() as u64) * 500)
            })
            .step(500.0)
            .width(Length::Fixed(180.0)),
        )
        .push(widget::text::body(format!(
            "{:.1} s",
            closed_poll_ms as f32 / 1000.0
        )))
        .spacing(spacing.space_xs)
        .align_y(Alignment::Center);

    let appearance_section = widget::settings::section()
        .title("Appearance and Polling")
        .add(widget::settings::item::item(
            "Theme",
            widget::dropdown(&THEME_LABELS[..], Some(theme_idx), Message::SetThemeMode),
        ))
        .add(widget::settings::item::item(
            "Active telemetry poll interval",
            poll_control,
        ))
        .add(widget::settings::item::item(
            "Background applet poll interval",
            closed_poll_control,
        ));

    let applet_section = applet_customization_section(snapshot, &config.applet_display);

    widget::column::with_capacity(4)
        .push(device_section)
        .push(drivers_section)
        .push(appearance_section)
        .push(applet_section)
        .spacing(spacing.space_m)
        .width(Length::Fill)
        .into()
}

fn applet_customization_section<'a>(
    snapshot: &'a HardwareSnapshot,
    display: &'a AppletDisplayConfig,
) -> Element<'a, Message> {
    let spacing = theme::spacing();
    let readout = format_panel_readout(snapshot, display);
    let show_icon = display.effectively_shows_icon(readout.is_some());
    let dot_color = snapshot
        .power_mode
        .map(power_mode_color)
        .unwrap_or(STATUS_MUTED);

    let mut preview_inner = widget::row::with_capacity(3)
        .spacing(6)
        .align_y(Alignment::Center);

    if show_icon {
        let icon_handle = widget::icon::from_svg_bytes(SYMBOLIC_ICON_SVG).symbolic(true);
        preview_inner = preview_inner.push(widget::icon(icon_handle).size(16));
    }
    if display.show_power_mode_dot {
        preview_inner = preview_inner.push(color_dot(dot_color, 8.0));
    }
    if let Some(text) = readout {
        preview_inner = preview_inner.push(widget::text::body(text));
    }

    let preview_pill = widget::container(preview_inner)
        .padding([spacing.space_xxxs, spacing.space_s])
        .class(theme::Container::custom(|theme: &Theme| {
            let c = theme.cosmic();
            widget::container::Style {
                background: Some(c.secondary_container_color().into()),
                border: Border {
                    color: c.primary(theme.transparent).divider.into(),
                    width: 1.0,
                    radius: c.corner_radii.radius_s.into(),
                },
                ..Default::default()
            }
        }));

    let mut preview_controls = widget::row::with_capacity(2)
        .push(preview_pill)
        .spacing(spacing.space_xs)
        .align_y(Alignment::Center);

    if *display != AppletDisplayConfig::default() {
        preview_controls =
            preview_controls.push(widget::button::standard("Reset defaults").on_press(
                Message::UpdateAppletDisplay(AppletDisplayUpdate::ResetDefaults),
            ));
    }

    let temp_unit_idx = TemperatureUnit::ALL
        .iter()
        .position(|u| *u == display.temperature_unit)
        .unwrap_or(0);

    let mut section = widget::settings::section()
        .title("COSMIC Panel Applet")
        .add(widget::settings::item::item(
            "Live preview",
            preview_controls,
        ))
        .add(applet_toggle_row(
            "Show panel icon",
            "Display the Legion symbolic icon in the panel bar",
            display.show_icon,
            |v| Message::UpdateAppletDisplay(AppletDisplayUpdate::ShowIcon(v)),
        ))
        .add(applet_toggle_row(
            "Power mode color dot",
            "Show a colored dot matching the active power mode",
            display.show_power_mode_dot,
            |v| Message::UpdateAppletDisplay(AppletDisplayUpdate::ShowPowerModeDot(v)),
        ))
        .add(applet_toggle_row(
            "Show metric labels",
            "Prefix panel values with short labels such as CPU, GPU, Fan, Bat, and Pwr",
            display.show_metric_labels,
            |v| Message::UpdateAppletDisplay(AppletDisplayUpdate::ShowMetricLabels(v)),
        ))
        .add(widget::settings::item::item(
            "Temperature unit",
            widget::dropdown(&TEMP_UNIT_LABELS[..], Some(temp_unit_idx), |idx| {
                Message::UpdateAppletDisplay(AppletDisplayUpdate::TemperatureUnit(
                    temperature_unit_from_index(idx),
                ))
            }),
        ))
        .add(applet_toggle_row(
            "Power mode",
            "Show the active power mode in the horizontal panel bar",
            display.show_power_mode,
            |v| Message::UpdateAppletDisplay(AppletDisplayUpdate::ShowPowerMode(v)),
        ))
        .add(applet_toggle_row(
            "CPU temperature",
            "Show the current CPU temperature",
            display.show_cpu_temp,
            |v| Message::UpdateAppletDisplay(AppletDisplayUpdate::ShowCpuTemp(v)),
        ))
        .add(applet_toggle_row(
            "GPU temperature",
            "Show discrete GPU temperature, or Idle when asleep",
            display.show_gpu_temp,
            |v| Message::UpdateAppletDisplay(AppletDisplayUpdate::ShowGpuTemp(v)),
        ))
        .add(applet_toggle_row(
            "Fan speed",
            "Show live fan speed in RPM",
            display.show_fan_rpm,
            |v| Message::UpdateAppletDisplay(AppletDisplayUpdate::ShowFanRpm(v)),
        ))
        .add(applet_toggle_row(
            "Battery",
            "Show battery percentage and AC indicator",
            display.show_battery,
            |v| Message::UpdateAppletDisplay(AppletDisplayUpdate::ShowBattery(v)),
        ))
        .add(applet_toggle_row(
            "Power draw",
            "Show current battery discharge or package power in watts",
            display.show_power_draw,
            |v| Message::UpdateAppletDisplay(AppletDisplayUpdate::ShowPowerDraw(v)),
        ));

    if !display.show_icon && !display.show_power_mode_dot && !display.has_any_metric() {
        section = section.add(widget::text::caption(
            "The panel icon stays visible until a power mode dot or at least one metric is enabled.",
        ));
    }

    section
        .add(widget::text::caption(
            "Changes save through cosmic-config and sync live with the running COSMIC panel applet.",
        ))
        .into()
}

fn applet_toggle_row<'a>(
    title: &'a str,
    description: &'a str,
    enabled: bool,
    on_toggle: impl Fn(bool) -> Message + 'static,
) -> Element<'a, Message> {
    let label = widget::column::with_capacity(2)
        .push(widget::text::body(title))
        .push(widget::text::caption(description))
        .spacing(2);

    widget::row::with_capacity(3)
        .push(label)
        .push(widget::space::horizontal())
        .push(widget::toggler(enabled).on_toggle(on_toggle))
        .align_y(Alignment::Center)
        .width(Length::Fill)
        .into()
}
