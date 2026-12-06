use cosmic::cosmic_config::{
    self, ConfigGet, CosmicConfigEntry, cosmic_config_derive::CosmicConfigEntry,
};
use serde::{Deserialize, Serialize};

pub const APP_ID: &str = "io.github.legion_toolkit.LegionToolkit";
pub const APPLET_APP_ID: &str = "io.github.legion_toolkit.LegionToolkitApplet";
pub const CONFIG_ID: &str = APP_ID;
pub const CONFIG_VERSION: u64 = 1;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum AppThemeMode {
    #[default]
    System,
    Dark,
    Light,
}

impl AppThemeMode {
    pub const ALL: [Self; 3] = [Self::System, Self::Dark, Self::Light];

    pub const fn label(self) -> &'static str {
        match self {
            Self::System => "System",
            Self::Dark => "Dark",
            Self::Light => "Light",
        }
    }

    pub fn to_cosmic_theme(self) -> cosmic::Theme {
        match self {
            Self::System => cosmic::theme::system_preference(),
            Self::Dark => cosmic::theme::system_dark(),
            Self::Light => cosmic::theme::system_light(),
        }
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum TemperatureUnit {
    #[default]
    Celsius,
    Fahrenheit,
}

impl TemperatureUnit {
    pub const ALL: [Self; 2] = [Self::Celsius, Self::Fahrenheit];

    pub const fn label(self) -> &'static str {
        match self {
            Self::Celsius => "Celsius (°C)",
            Self::Fahrenheit => "Fahrenheit (°F)",
        }
    }

    pub const fn short_label(self) -> &'static str {
        match self {
            Self::Celsius => "°C",
            Self::Fahrenheit => "°F",
        }
    }

    pub fn format_temp(self, celsius: f32) -> String {
        match self {
            Self::Celsius => format!("{celsius:.0}°C"),
            Self::Fahrenheit => {
                let fahrenheit = celsius * 9.0 / 5.0 + 32.0;
                format!("{fahrenheit:.0}°F")
            }
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
enum LegacyAppletReadoutMode {
    IconOnly,
    PowerMode,
    CpuTemp,
    PowerAndCpuTemp,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AppletDisplayUpdate {
    ShowIcon(bool),
    ShowPowerModeDot(bool),
    ShowPowerMode(bool),
    ShowCpuTemp(bool),
    ShowGpuTemp(bool),
    ShowFanRpm(bool),
    ShowBattery(bool),
    ShowPowerDraw(bool),
    ShowMetricLabels(bool),
    TemperatureUnit(TemperatureUnit),
    ResetDefaults,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct AppletDisplayConfig {
    pub show_icon: bool,
    pub show_power_mode_dot: bool,
    pub show_power_mode: bool,
    pub show_cpu_temp: bool,
    pub show_gpu_temp: bool,
    pub show_fan_rpm: bool,
    pub show_battery: bool,
    pub show_power_draw: bool,
    pub show_metric_labels: bool,
    pub temperature_unit: TemperatureUnit,
}

impl Default for AppletDisplayConfig {
    fn default() -> Self {
        Self {
            show_icon: true,
            show_power_mode_dot: true,
            show_power_mode: false,
            show_cpu_temp: false,
            show_gpu_temp: false,
            show_fan_rpm: false,
            show_battery: false,
            show_power_draw: false,
            show_metric_labels: false,
            temperature_unit: TemperatureUnit::Celsius,
        }
    }
}

impl AppletDisplayConfig {
    pub fn has_any_metric(&self) -> bool {
        self.show_power_mode
            || self.show_cpu_temp
            || self.show_gpu_temp
            || self.show_fan_rpm
            || self.show_battery
            || self.show_power_draw
    }

    pub fn effectively_shows_icon(&self, has_readout_text: bool) -> bool {
        self.show_icon || (!self.show_power_mode_dot && !has_readout_text)
    }

    pub fn apply(&mut self, update: AppletDisplayUpdate) {
        match update {
            AppletDisplayUpdate::ShowIcon(v) => self.show_icon = v,
            AppletDisplayUpdate::ShowPowerModeDot(v) => self.show_power_mode_dot = v,
            AppletDisplayUpdate::ShowPowerMode(v) => self.show_power_mode = v,
            AppletDisplayUpdate::ShowCpuTemp(v) => self.show_cpu_temp = v,
            AppletDisplayUpdate::ShowGpuTemp(v) => self.show_gpu_temp = v,
            AppletDisplayUpdate::ShowFanRpm(v) => self.show_fan_rpm = v,
            AppletDisplayUpdate::ShowBattery(v) => self.show_battery = v,
            AppletDisplayUpdate::ShowPowerDraw(v) => self.show_power_draw = v,
            AppletDisplayUpdate::ShowMetricLabels(v) => self.show_metric_labels = v,
            AppletDisplayUpdate::TemperatureUnit(unit) => self.temperature_unit = unit,
            AppletDisplayUpdate::ResetDefaults => *self = Self::default(),
        }
    }

    fn from_legacy_readout(mode: LegacyAppletReadoutMode) -> Self {
        let mut cfg = Self {
            show_power_mode_dot: false,
            ..Self::default()
        };
        match mode {
            LegacyAppletReadoutMode::IconOnly => {
                cfg.show_power_mode = false;
            }
            LegacyAppletReadoutMode::PowerMode => {
                cfg.show_power_mode = true;
            }
            LegacyAppletReadoutMode::CpuTemp => {
                cfg.show_power_mode = false;
                cfg.show_cpu_temp = true;
            }
            LegacyAppletReadoutMode::PowerAndCpuTemp => {
                cfg.show_power_mode = true;
                cfg.show_cpu_temp = true;
            }
        }
        cfg
    }
}

#[derive(Debug, Clone, PartialEq, Eq, CosmicConfigEntry)]
#[version = 1]
pub struct GuiConfig {
    pub theme_mode: AppThemeMode,
    pub poll_interval_ms: u64,
    pub applet_closed_poll_ms: u64,
    pub applet_display: AppletDisplayConfig,
}

impl Default for GuiConfig {
    fn default() -> Self {
        Self {
            theme_mode: AppThemeMode::System,
            poll_interval_ms: 1500,
            applet_closed_poll_ms: 5000,
            applet_display: AppletDisplayConfig::default(),
        }
    }
}

impl GuiConfig {
    pub fn load() -> (Self, Option<cosmic_config::Config>) {
        match cosmic_config::Config::new(CONFIG_ID, CONFIG_VERSION) {
            Ok(handler) => {
                let mut config = match Self::get_entry(&handler) {
                    Ok(cfg) => cfg,
                    Err((errors, cfg)) => {
                        for err in errors {
                            tracing::debug!("config key fallback: {err}");
                        }
                        cfg
                    }
                };
                if handler
                    .get::<AppletDisplayConfig>("applet_display")
                    .is_err()
                    && let Ok(legacy) = handler.get::<LegacyAppletReadoutMode>("applet_readout")
                {
                    let migrated = AppletDisplayConfig::from_legacy_readout(legacy);
                    if let Err(err) = config.set_applet_display(&handler, migrated.clone()) {
                        tracing::debug!("Could not persist migrated applet_display: {err}");
                        config.applet_display = migrated;
                    }
                }
                (config, Some(handler))
            }
            Err(err) => {
                tracing::warn!("Could not open cosmic-config handler: {err}");
                (Self::default(), None)
            }
        }
    }

    pub fn apply_applet_display(
        &mut self,
        handler: Option<&cosmic_config::Config>,
        update: AppletDisplayUpdate,
    ) {
        let mut next = self.applet_display.clone();
        next.apply(update);
        if let Some(handler) = handler {
            if let Err(err) = self.set_applet_display(handler, next.clone()) {
                tracing::warn!("Could not save applet display config: {err}");
                self.applet_display = next;
            }
        } else {
            self.applet_display = next;
        }
    }

    pub fn clamped_poll_ms(&self) -> u64 {
        self.poll_interval_ms.clamp(500, 10_000)
    }

    pub fn clamped_applet_closed_poll_ms(&self) -> u64 {
        self.applet_closed_poll_ms.clamp(1500, 30_000)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn temperature_unit_formats_celsius_and_fahrenheit() {
        assert_eq!(TemperatureUnit::Celsius.format_temp(52.4), "52°C");
        assert_eq!(TemperatureUnit::Fahrenheit.format_temp(0.0), "32°F");
        assert_eq!(TemperatureUnit::Fahrenheit.format_temp(100.0), "212°F");
    }

    #[test]
    fn icon_fallback_prevents_empty_panel_button() {
        let mut cfg = AppletDisplayConfig {
            show_icon: false,
            show_power_mode_dot: false,
            ..Default::default()
        };
        assert!(cfg.effectively_shows_icon(false));
        assert!(!cfg.effectively_shows_icon(true));

        cfg.show_power_mode_dot = true;
        assert!(!cfg.effectively_shows_icon(false));
    }

    #[test]
    fn legacy_readout_migrates_expected_flags() {
        let icon_only = AppletDisplayConfig::from_legacy_readout(LegacyAppletReadoutMode::IconOnly);
        assert!(icon_only.show_icon);
        assert!(!icon_only.show_power_mode_dot);
        assert!(!icon_only.show_power_mode);
        assert!(!icon_only.show_cpu_temp);

        let both =
            AppletDisplayConfig::from_legacy_readout(LegacyAppletReadoutMode::PowerAndCpuTemp);
        assert!(both.show_icon);
        assert!(!both.show_power_mode_dot);
        assert!(both.show_power_mode);
        assert!(both.show_cpu_temp);
    }

    #[test]
    fn apply_updates_and_resets_defaults() {
        let mut cfg = AppletDisplayConfig::default();
        assert!(cfg.show_icon);
        assert!(cfg.show_power_mode_dot);
        assert!(!cfg.has_any_metric());

        cfg.apply(AppletDisplayUpdate::ShowIcon(false));
        cfg.apply(AppletDisplayUpdate::ShowPowerModeDot(false));
        cfg.apply(AppletDisplayUpdate::ShowGpuTemp(true));
        cfg.apply(AppletDisplayUpdate::TemperatureUnit(
            TemperatureUnit::Fahrenheit,
        ));
        assert!(!cfg.show_icon);
        assert!(!cfg.show_power_mode_dot);
        assert!(cfg.show_gpu_temp);
        assert_eq!(cfg.temperature_unit, TemperatureUnit::Fahrenheit);

        cfg.apply(AppletDisplayUpdate::ResetDefaults);
        assert_eq!(cfg, AppletDisplayConfig::default());
    }
}
