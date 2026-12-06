use serde::{Deserialize, Serialize};
use std::fmt;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum PowerMode {
    Quiet,
    Balanced,
    Performance,
    Extreme,
    Custom,
}

impl PowerMode {
    pub fn from_platform_profile(value: &str) -> Option<Self> {
        match value.trim() {
            "low-power" | "quiet" => Some(Self::Quiet),
            "balanced" => Some(Self::Balanced),
            "performance" => Some(Self::Performance),
            "max-power" | "extreme" => Some(Self::Extreme),
            "custom" | "god-mode" => Some(Self::Custom),
            _ => None,
        }
    }

    pub fn to_platform_profile(self) -> &'static str {
        match self {
            Self::Quiet => "low-power",
            Self::Balanced => "balanced",
            Self::Performance => "performance",
            Self::Extreme => "max-power",
            Self::Custom => "custom",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Quiet => "Quiet",
            Self::Balanced => "Balanced",
            Self::Performance => "Performance",
            Self::Extreme => "Extreme",
            Self::Custom => "Custom",
        }
    }

    pub fn cli_name(self) -> &'static str {
        match self {
            Self::Quiet => "quiet",
            Self::Balanced => "balanced",
            Self::Performance => "performance",
            Self::Extreme => "extreme",
            Self::Custom => "custom",
        }
    }

    pub fn parse_loose(s: &str) -> Option<Self> {
        match s.trim().to_ascii_lowercase().as_str() {
            "quiet" | "low-power" | "silent" => Some(Self::Quiet),
            "balanced" | "balance" | "auto" => Some(Self::Balanced),
            "performance" | "perf" => Some(Self::Performance),
            "extreme" | "max-power" | "max" => Some(Self::Extreme),
            "custom" | "god" | "god-mode" | "godmode" => Some(Self::Custom),
            _ => None,
        }
    }
}

impl fmt::Display for PowerMode {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.label())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum BatteryMode {
    Conservation,
    Normal,
    RapidCharge,
}

impl BatteryMode {
    pub fn label(self) -> &'static str {
        match self {
            Self::Conservation => "Conservation",
            Self::Normal => "Normal",
            Self::RapidCharge => "Rapid Charge",
        }
    }

    pub fn parse_loose(s: &str) -> Option<Self> {
        match s.trim().to_ascii_lowercase().as_str() {
            "conservation" | "conserve" => Some(Self::Conservation),
            "normal" | "standard" => Some(Self::Normal),
            "rapid" | "rapid-charge" | "rapidcharge" | "fast" => Some(Self::RapidCharge),
            _ => None,
        }
    }
}

impl fmt::Display for BatteryMode {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.label())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum GpuWorkingMode {
    Hybrid,
    HybridIgpuOnly,
    HybridAuto,
    DiscreteOnly,
}

impl GpuWorkingMode {
    pub fn label(self) -> &'static str {
        match self {
            Self::Hybrid => "Hybrid",
            Self::HybridIgpuOnly => "Hybrid-iGPU Only",
            Self::HybridAuto => "Hybrid-Auto",
            Self::DiscreteOnly => "dGPU Only",
        }
    }

    pub fn parse_loose(s: &str) -> Option<Self> {
        match s.trim().to_ascii_lowercase().as_str() {
            "hybrid" | "default" | "on" => Some(Self::Hybrid),
            "hybrid-igpu" | "hybrid-igpu-only" | "igpu" | "igpu-only" => Some(Self::HybridIgpuOnly),
            "hybrid-auto" | "auto" => Some(Self::HybridAuto),
            "dgpu" | "dgpu-only" | "discrete" | "discrete-only" | "off" => Some(Self::DiscreteOnly),
            _ => None,
        }
    }

    pub fn requires_reboot(self, current: Option<Self>) -> bool {
        match current {
            Some(cur) => (cur == Self::DiscreteOnly) != (self == Self::DiscreteOnly),
            None => self == Self::DiscreteOnly,
        }
    }
}

impl fmt::Display for GpuWorkingMode {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.label())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ToggleKind {
    FnLock,
    Touchpad,
    Camera,
    WinKey,
    UsbAlwaysOn,
    FanFullSpeed,
}

impl ToggleKind {
    pub fn label(self) -> &'static str {
        match self {
            Self::FnLock => "Fn Lock",
            Self::Touchpad => "Touchpad",
            Self::Camera => "Camera Power",
            Self::WinKey => "Windows Key",
            Self::UsbAlwaysOn => "Always-On USB",
            Self::FanFullSpeed => "Fan Full Speed",
        }
    }

    pub fn parse_loose(s: &str) -> Option<Self> {
        match s.trim().to_ascii_lowercase().as_str() {
            "fn-lock" | "fnlock" | "fn" => Some(Self::FnLock),
            "touchpad" | "tp" => Some(Self::Touchpad),
            "camera" | "cam" | "camera-power" => Some(Self::Camera),
            "win-key" | "winkey" | "windows-key" => Some(Self::WinKey),
            "usb" | "usb-always-on" | "usb-charging" | "always-on-usb" => Some(Self::UsbAlwaysOn),
            "fan-full-speed" | "fullspeed" | "fan-fullspeed" | "max-fan" => {
                Some(Self::FanFullSpeed)
            }
            _ => None,
        }
    }
}

impl fmt::Display for ToggleKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.label())
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct DetectedDrivers {
    pub lenovo_wmi_gamezone: bool,
    pub lenovo_wmi_other: bool,
    pub ideapad_acpi: bool,
    pub legion_laptop: bool,
    pub nvidia_smi: bool,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct DeviceInfo {
    pub vendor: String,
    pub product_name: String,
    pub product_family: String,
    pub bios_version: String,
    pub kernel_version: String,
    pub drivers: DetectedDrivers,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FirmwareAttribute {
    pub name: String,
    pub display_name: String,
    pub current_value: i64,
    pub default_value: Option<i64>,
    pub min_value: i64,
    pub max_value: i64,
    pub step: i64,
    pub writable: bool,
    pub unit: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct BatteryStatus {
    pub present: bool,
    pub ac_online: bool,
    pub status: String,
    pub capacity_pct: Option<u8>,
    pub power_watts: Option<f32>,
    pub voltage_volts: Option<f32>,
    pub energy_wh: Option<f32>,
    pub energy_full_wh: Option<f32>,
    pub energy_design_wh: Option<f32>,
    pub health_pct: Option<f32>,
    pub cycle_count: Option<u32>,
    pub manufacturer: Option<String>,
    pub model_name: Option<String>,
    pub mode: Option<BatteryMode>,
    pub supports_conservation: bool,
    pub supports_rapid_charge: bool,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct DgpuTelemetry {
    pub name: String,
    pub temp_c: Option<f32>,
    pub utilization_pct: Option<u8>,
    pub vram_used_mib: Option<u32>,
    pub vram_total_mib: Option<u32>,
    pub power_watts: Option<f32>,
    pub pstate: Option<String>,
    pub graphics_clock_mhz: Option<u32>,
    pub memory_clock_mhz: Option<u32>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct SensorSnapshot {
    pub cpu_temp_c: Option<f32>,
    pub gpu_temp_c: Option<f32>,
    pub igpu_temp_c: Option<f32>,
    pub apu_power_watts: Option<f32>,
    pub fan1_rpm: Option<u32>,
    pub fan1_max_rpm: Option<u32>,
    pub fan2_rpm: Option<u32>,
    pub fan2_max_rpm: Option<u32>,
    pub dgpu: Option<DgpuTelemetry>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ToggleStates {
    pub fn_lock: Option<bool>,
    pub touchpad: Option<bool>,
    pub camera: Option<bool>,
    pub win_key: Option<bool>,
    pub usb_always_on: Option<bool>,
    pub fan_full_speed: Option<bool>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct GpuModeState {
    pub current: Option<GpuWorkingMode>,
    pub supported: Vec<GpuWorkingMode>,
    pub supports_gsync: bool,
    pub supports_igpu_mode: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(tag = "type", rename_all = "kebab-case")]
pub enum AutomationTrigger {
    AcConnected,
    AcDisconnected,
    BatteryBelow {
        percent: u8,
    },
    BatteryAbove {
        percent: u8,
    },
    ProcessStarted {
        name: String,
    },
    ProcessStopped {
        name: String,
    },
    TimeWindow {
        start_hour: u8,
        start_minute: u8,
        end_hour: u8,
        end_minute: u8,
    },
}

impl AutomationTrigger {
    pub fn summary(&self) -> String {
        match self {
            Self::AcConnected => "AC power connected".to_string(),
            Self::AcDisconnected => "AC power disconnected".to_string(),
            Self::BatteryBelow { percent } => format!("Battery below {percent}%"),
            Self::BatteryAbove { percent } => format!("Battery above {percent}%"),
            Self::ProcessStarted { name } => format!("Process '{name}' started"),
            Self::ProcessStopped { name } => format!("Process '{name}' stopped"),
            Self::TimeWindow {
                start_hour,
                start_minute,
                end_hour,
                end_minute,
            } => format!("Time {start_hour:02}:{start_minute:02} to {end_hour:02}:{end_minute:02}"),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(tag = "type", rename_all = "kebab-case")]
pub enum AutomationAction {
    SetPowerMode { mode: PowerMode },
    SetBatteryMode { mode: BatteryMode },
    SetToggle { kind: ToggleKind, enabled: bool },
    SetCustomAttribute { name: String, value: i64 },
}

impl AutomationAction {
    pub fn summary(&self) -> String {
        match self {
            Self::SetPowerMode { mode } => format!("Set power mode to {}", mode.label()),
            Self::SetBatteryMode { mode } => format!("Set battery mode to {}", mode.label()),
            Self::SetToggle { kind, enabled } => {
                let state = if *enabled { "On" } else { "Off" };
                format!("Set {} to {state}", kind.label())
            }
            Self::SetCustomAttribute { name, value } => format!("Set {name} = {value}"),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AutomationRule {
    pub id: String,
    pub name: String,
    pub enabled: bool,
    pub trigger: AutomationTrigger,
    pub actions: Vec<AutomationAction>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AutomationEvent {
    pub timestamp_unix: u64,
    pub rule_id: String,
    pub rule_name: String,
    pub message: String,
    pub success: bool,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct HardwareSnapshot {
    pub device: DeviceInfo,
    pub power_mode: Option<PowerMode>,
    pub available_power_modes: Vec<PowerMode>,
    pub custom_attributes: Vec<FirmwareAttribute>,
    pub battery: BatteryStatus,
    pub gpu_mode: GpuModeState,
    pub toggles: ToggleStates,
    pub sensors: SensorSnapshot,
    pub automation_rules: Vec<AutomationRule>,
    pub recent_automation_events: Vec<AutomationEvent>,
    pub daemon_connected: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "method", rename_all = "kebab-case")]
pub enum IpcRequest {
    Ping,
    GetSnapshot,
    SetPowerMode { mode: PowerMode },
    SetCustomAttribute { name: String, value: i64 },
    SetBatteryMode { mode: BatteryMode },
    SetGpuMode { mode: GpuWorkingMode },
    SetToggle { kind: ToggleKind, enabled: bool },
    ListAutomationRules,
    UpsertAutomationRule { rule: AutomationRule },
    DeleteAutomationRule { id: String },
    SetAutomationRuleEnabled { id: String, enabled: bool },
    TriggerAutomationRule { id: String },
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "status", rename_all = "kebab-case")]
pub enum IpcResponse {
    Pong {
        version: String,
    },
    Snapshot {
        snapshot: Box<HardwareSnapshot>,
    },
    ActionOk {
        message: String,
        requires_reboot: bool,
    },
    AutomationRules {
        rules: Vec<AutomationRule>,
    },
    Error {
        message: String,
    },
}
