use cosmic::iced::Color;
use legion_core::PowerMode;

pub const QUIET_BLUE: Color = Color::from_rgb(0.23, 0.51, 0.96);
pub const BALANCED_CYAN: Color = Color::from_rgb(0.18, 0.72, 0.92);
pub const PERFORMANCE_RED: Color = Color::from_rgb(0.93, 0.27, 0.27);
pub const EXTREME_ORANGE: Color = Color::from_rgb(0.98, 0.45, 0.09);
pub const CUSTOM_PURPLE: Color = Color::from_rgb(0.66, 0.33, 0.97);

pub const THERMAL_COOL: Color = Color::from_rgb(0.13, 0.77, 0.37);
pub const THERMAL_WARM: Color = Color::from_rgb(0.96, 0.62, 0.04);
pub const THERMAL_HOT: Color = Color::from_rgb(0.93, 0.27, 0.27);

pub const FAN_CYAN: Color = Color::from_rgb(0.18, 0.72, 0.92);
pub const STATUS_OK: Color = Color::from_rgb(0.13, 0.77, 0.37);
pub const STATUS_WARN: Color = Color::from_rgb(0.96, 0.62, 0.04);
pub const STATUS_ERR: Color = Color::from_rgb(0.93, 0.27, 0.27);
pub const STATUS_MUTED: Color = Color::from_rgb(0.52, 0.56, 0.63);

pub const fn power_mode_color(mode: PowerMode) -> Color {
    match mode {
        PowerMode::Quiet => QUIET_BLUE,
        PowerMode::Balanced => BALANCED_CYAN,
        PowerMode::Performance => PERFORMANCE_RED,
        PowerMode::Extreme => EXTREME_ORANGE,
        PowerMode::Custom => CUSTOM_PURPLE,
    }
}

pub const fn power_mode_short_label(mode: PowerMode) -> &'static str {
    match mode {
        PowerMode::Quiet => "Quiet",
        PowerMode::Balanced => "Bal",
        PowerMode::Performance => "Perf",
        PowerMode::Extreme => "Ext",
        PowerMode::Custom => "Custom",
    }
}

pub fn temp_color(temp_c: f32) -> Color {
    if temp_c >= 85.0 {
        THERMAL_HOT
    } else if temp_c >= 70.0 {
        THERMAL_WARM
    } else {
        THERMAL_COOL
    }
}
