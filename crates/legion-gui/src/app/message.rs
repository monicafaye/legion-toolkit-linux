use crate::client::ActionOutcome;
use crate::config::{AppThemeMode, AppletDisplayUpdate, GuiConfig, TemperatureUnit};
use cosmic::widget::toaster::ToastId;
use legion_core::{
    AutomationRule, BatteryMode, GpuWorkingMode, HardwareSnapshot, PowerMode, ToggleKind,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Page {
    Dashboard,
    PowerCustom,
    Hardware,
    Automation,
    System,
}

impl Page {
    pub const ALL: [Self; 5] = [
        Self::Dashboard,
        Self::PowerCustom,
        Self::Hardware,
        Self::Automation,
        Self::System,
    ];

    pub const fn title(self) -> &'static str {
        match self {
            Self::Dashboard => "Dashboard",
            Self::PowerCustom => "Power & Custom",
            Self::Hardware => "Hardware",
            Self::Automation => "Automation",
            Self::System => "System",
        }
    }

    pub const fn icon_name(self) -> &'static str {
        match self {
            Self::Dashboard => "utilities-system-monitor-symbolic",
            Self::PowerCustom => "power-profile-performance-symbolic",
            Self::Hardware => "computer-laptop-symbolic",
            Self::Automation => "system-run-symbolic",
            Self::System => "preferences-system-symbolic",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum PendingAction {
    PowerMode,
    BatteryMode,
    GpuMode,
    Toggle(ToggleKind),
    CustomApply,
    Rule(String),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ConfirmDialog {
    GpuReboot { mode: GpuWorkingMode },
    DeleteRule { id: String, name: String },
}

#[derive(Debug, Clone)]
pub enum RuleDraftMessage {
    SetName(String),
    SetEnabled(bool),
    SelectTriggerKind(usize),
    SetBatteryPercent(String),
    SetProcessName(String),
    SetStartHour(String),
    SetStartMinute(String),
    SetEndHour(String),
    SetEndMinute(String),
    AddAction,
    RemoveAction(usize),
    SelectActionKind(usize, usize),
    SetActionPowerMode(usize, usize),
    SetActionBatteryMode(usize, usize),
    SetActionToggleKind(usize, usize),
    SetActionToggleEnabled(usize, bool),
    SetActionAttrName(usize, String),
    SetActionAttrValue(usize, String),
    Save,
    Cancel,
}

#[derive(Debug, Clone)]
pub enum Message {
    Tick,
    RefreshNow,
    SnapshotLoaded(Box<HardwareSnapshot>),
    NavigateTo(Page),

    SetPowerMode(PowerMode),
    SetBatteryMode(BatteryMode),
    RequestGpuMode(GpuWorkingMode),
    SetToggle(ToggleKind, bool),

    SetCustomDraft(String, i64),
    ApplyCustomLimits,
    DiscardCustomDraft,
    ResetCustomDefaults,

    ToggleAutomationRule(String, bool),
    RunAutomationRule(String),
    AddPresetRule(AutomationRule),
    OpenNewRuleDrawer,
    OpenEditRuleDrawer(String),
    CloseContextDrawer,
    RuleDraft(RuleDraftMessage),
    RequestDeleteRule {
        id: String,
        name: String,
    },

    ConfirmDialogAccept,
    ConfirmDialogCancel,

    ActionFinished {
        key: PendingAction,
        result: Result<ActionOutcome, String>,
        snapshot: Box<HardwareSnapshot>,
        close_drawer_on_ok: bool,
    },

    DismissRebootBanner,
    CloseToast(ToastId),

    ConfigChanged(GuiConfig),
    SetThemeMode(usize),
    SetPollIntervalMs(u64),
    SetAppletClosedPollMs(u64),
    UpdateAppletDisplay(AppletDisplayUpdate),
}

pub fn theme_mode_from_index(idx: usize) -> AppThemeMode {
    AppThemeMode::ALL.get(idx).copied().unwrap_or_default()
}

pub fn temperature_unit_from_index(idx: usize) -> TemperatureUnit {
    TemperatureUnit::ALL.get(idx).copied().unwrap_or_default()
}
