use legion_core::{
    AutomationAction, AutomationRule, AutomationTrigger, BatteryMode, FirmwareAttribute, PowerMode,
    ToggleKind,
};
use std::collections::BTreeMap;

pub const POWER_MODES_ALL: [PowerMode; 5] = [
    PowerMode::Quiet,
    PowerMode::Balanced,
    PowerMode::Performance,
    PowerMode::Extreme,
    PowerMode::Custom,
];

pub const BATTERY_MODES_ALL: [BatteryMode; 3] = [
    BatteryMode::Conservation,
    BatteryMode::Normal,
    BatteryMode::RapidCharge,
];

pub const TOGGLE_KINDS_ALL: [ToggleKind; 6] = [
    ToggleKind::FnLock,
    ToggleKind::Touchpad,
    ToggleKind::Camera,
    ToggleKind::WinKey,
    ToggleKind::UsbAlwaysOn,
    ToggleKind::FanFullSpeed,
];

#[derive(Debug, Clone, Default)]
pub struct CustomLimitsDraft {
    pub values: BTreeMap<String, i64>,
}

impl CustomLimitsDraft {
    pub fn effective_value(&self, attr: &FirmwareAttribute) -> i64 {
        self.values
            .get(&attr.name)
            .copied()
            .unwrap_or(attr.current_value)
    }

    pub fn set(&mut self, attr: &FirmwareAttribute, value: i64) {
        let clamped = snap_to_step(value, attr.min_value, attr.max_value, attr.step);
        if clamped == attr.current_value {
            self.values.remove(&attr.name);
        } else {
            self.values.insert(attr.name.clone(), clamped);
        }
    }

    pub fn stage_defaults(&mut self, attrs: &[FirmwareAttribute]) {
        for attr in attrs.iter().filter(|a| a.writable) {
            if let Some(default_val) = attr.default_value {
                self.set(attr, default_val);
            }
        }
    }

    pub fn prune_matching(&mut self, attrs: &[FirmwareAttribute]) {
        self.values.retain(|name, draft_val| {
            attrs
                .iter()
                .find(|a| a.name == *name)
                .map(|a| a.current_value != *draft_val)
                .unwrap_or(false)
        });
    }

    pub fn dirty_changes(&self, attrs: &[FirmwareAttribute]) -> Vec<(String, i64)> {
        attrs
            .iter()
            .filter(|a| a.writable)
            .filter_map(|attr| {
                let draft = self.values.get(&attr.name).copied()?;
                if draft != attr.current_value {
                    Some((attr.name.clone(), draft))
                } else {
                    None
                }
            })
            .collect()
    }

    pub fn is_dirty(&self, attrs: &[FirmwareAttribute]) -> bool {
        !self.dirty_changes(attrs).is_empty()
    }

    pub fn clear(&mut self) {
        self.values.clear();
    }
}

pub fn snap_to_step(value: i64, min: i64, max: i64, step: i64) -> i64 {
    let clamped = value.clamp(min, max);
    if step <= 1 {
        return clamped;
    }
    let offset = clamped - min;
    let snapped = min + ((offset + step / 2) / step) * step;
    snapped.clamp(min, max)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TriggerKindDraft {
    AcConnected,
    AcDisconnected,
    BatteryBelow,
    BatteryAbove,
    ProcessStarted,
    ProcessStopped,
    TimeWindow,
}

impl TriggerKindDraft {
    pub const ALL: [Self; 7] = [
        Self::AcConnected,
        Self::AcDisconnected,
        Self::BatteryBelow,
        Self::BatteryAbove,
        Self::ProcessStarted,
        Self::ProcessStopped,
        Self::TimeWindow,
    ];

    pub const LABELS: [&'static str; 7] = [
        "AC power connected",
        "AC power disconnected",
        "Battery below threshold",
        "Battery above threshold",
        "Process started",
        "Process stopped",
        "Time window",
    ];

    pub fn index(self) -> usize {
        Self::ALL.iter().position(|k| *k == self).unwrap_or(0)
    }

    pub fn from_index(idx: usize) -> Self {
        Self::ALL.get(idx).copied().unwrap_or(Self::AcConnected)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ActionKindDraft {
    SetPowerMode,
    SetBatteryMode,
    SetToggle,
    SetCustomAttribute,
}

impl ActionKindDraft {
    pub const ALL: [Self; 4] = [
        Self::SetPowerMode,
        Self::SetBatteryMode,
        Self::SetToggle,
        Self::SetCustomAttribute,
    ];

    pub const LABELS: [&'static str; 4] = [
        "Set power mode",
        "Set battery mode",
        "Set hardware toggle",
        "Set custom firmware limit",
    ];

    pub fn index(self) -> usize {
        Self::ALL.iter().position(|k| *k == self).unwrap_or(0)
    }

    pub fn from_index(idx: usize) -> Self {
        Self::ALL.get(idx).copied().unwrap_or(Self::SetPowerMode)
    }
}

#[derive(Debug, Clone)]
pub struct ActionDraft {
    pub kind: ActionKindDraft,
    pub power_mode: PowerMode,
    pub battery_mode: BatteryMode,
    pub toggle_kind: ToggleKind,
    pub toggle_enabled: bool,
    pub attr_name: String,
    pub attr_value: String,
}

impl Default for ActionDraft {
    fn default() -> Self {
        Self {
            kind: ActionKindDraft::SetPowerMode,
            power_mode: PowerMode::Balanced,
            battery_mode: BatteryMode::Conservation,
            toggle_kind: ToggleKind::FanFullSpeed,
            toggle_enabled: true,
            attr_name: String::new(),
            attr_value: "0".into(),
        }
    }
}

impl ActionDraft {
    pub fn from_action(action: &AutomationAction) -> Self {
        let mut draft = Self::default();
        match action {
            AutomationAction::SetPowerMode { mode } => {
                draft.kind = ActionKindDraft::SetPowerMode;
                draft.power_mode = *mode;
            }
            AutomationAction::SetBatteryMode { mode } => {
                draft.kind = ActionKindDraft::SetBatteryMode;
                draft.battery_mode = *mode;
            }
            AutomationAction::SetToggle { kind, enabled } => {
                draft.kind = ActionKindDraft::SetToggle;
                draft.toggle_kind = *kind;
                draft.toggle_enabled = *enabled;
            }
            AutomationAction::SetCustomAttribute { name, value } => {
                draft.kind = ActionKindDraft::SetCustomAttribute;
                draft.attr_name = name.clone();
                draft.attr_value = value.to_string();
            }
        }
        draft
    }

    pub fn to_action(&self) -> Result<AutomationAction, String> {
        match self.kind {
            ActionKindDraft::SetPowerMode => Ok(AutomationAction::SetPowerMode {
                mode: self.power_mode,
            }),
            ActionKindDraft::SetBatteryMode => Ok(AutomationAction::SetBatteryMode {
                mode: self.battery_mode,
            }),
            ActionKindDraft::SetToggle => Ok(AutomationAction::SetToggle {
                kind: self.toggle_kind,
                enabled: self.toggle_enabled,
            }),
            ActionKindDraft::SetCustomAttribute => {
                let name = self.attr_name.trim();
                if !legion_core::backend::is_valid_custom_attribute_name(name) {
                    return Err(
                        "Custom attribute name must use ASCII letters, digits, underscores, or hyphens"
                            .into(),
                    );
                }
                let value = self
                    .attr_value
                    .trim()
                    .parse::<i64>()
                    .map_err(|_| format!("Invalid integer value for '{name}'"))?;
                Ok(AutomationAction::SetCustomAttribute {
                    name: name.to_string(),
                    value,
                })
            }
        }
    }
}

#[derive(Debug, Clone)]
pub struct RuleDraft {
    pub original_id: Option<String>,
    pub name: String,
    pub enabled: bool,
    pub trigger_kind: TriggerKindDraft,
    pub battery_percent: String,
    pub process_name: String,
    pub start_hour: String,
    pub start_minute: String,
    pub end_hour: String,
    pub end_minute: String,
    pub actions: Vec<ActionDraft>,
    pub validation_error: Option<String>,
}

impl RuleDraft {
    pub fn new_rule(default_attr_name: Option<String>) -> Self {
        let mut first_action = ActionDraft::default();
        if let Some(attr) = default_attr_name {
            first_action.attr_name = attr;
        }
        Self {
            original_id: None,
            name: String::new(),
            enabled: true,
            trigger_kind: TriggerKindDraft::AcConnected,
            battery_percent: "25".into(),
            process_name: String::new(),
            start_hour: "22".into(),
            start_minute: "00".into(),
            end_hour: "07".into(),
            end_minute: "00".into(),
            actions: vec![first_action],
            validation_error: None,
        }
    }

    pub fn from_rule(rule: &AutomationRule) -> Self {
        let mut draft = Self::new_rule(None);
        draft.original_id = Some(rule.id.clone());
        draft.name = rule.name.clone();
        draft.enabled = rule.enabled;

        match &rule.trigger {
            AutomationTrigger::AcConnected => {
                draft.trigger_kind = TriggerKindDraft::AcConnected;
            }
            AutomationTrigger::AcDisconnected => {
                draft.trigger_kind = TriggerKindDraft::AcDisconnected;
            }
            AutomationTrigger::BatteryBelow { percent } => {
                draft.trigger_kind = TriggerKindDraft::BatteryBelow;
                draft.battery_percent = percent.to_string();
            }
            AutomationTrigger::BatteryAbove { percent } => {
                draft.trigger_kind = TriggerKindDraft::BatteryAbove;
                draft.battery_percent = percent.to_string();
            }
            AutomationTrigger::ProcessStarted { name } => {
                draft.trigger_kind = TriggerKindDraft::ProcessStarted;
                draft.process_name = name.clone();
            }
            AutomationTrigger::ProcessStopped { name } => {
                draft.trigger_kind = TriggerKindDraft::ProcessStopped;
                draft.process_name = name.clone();
            }
            AutomationTrigger::TimeWindow {
                start_hour,
                start_minute,
                end_hour,
                end_minute,
            } => {
                draft.trigger_kind = TriggerKindDraft::TimeWindow;
                draft.start_hour = format!("{start_hour:02}");
                draft.start_minute = format!("{start_minute:02}");
                draft.end_hour = format!("{end_hour:02}");
                draft.end_minute = format!("{end_minute:02}");
            }
        }

        draft.actions = if rule.actions.is_empty() {
            vec![ActionDraft::default()]
        } else {
            rule.actions.iter().map(ActionDraft::from_action).collect()
        };

        draft
    }

    pub fn build_rule(&self, existing_ids: &[String]) -> Result<AutomationRule, String> {
        let name = self.name.trim();
        if name.is_empty() {
            return Err("Rule name cannot be empty".into());
        }

        let trigger = match self.trigger_kind {
            TriggerKindDraft::AcConnected => AutomationTrigger::AcConnected,
            TriggerKindDraft::AcDisconnected => AutomationTrigger::AcDisconnected,
            TriggerKindDraft::BatteryBelow => {
                let percent = parse_percent(&self.battery_percent)?;
                AutomationTrigger::BatteryBelow { percent }
            }
            TriggerKindDraft::BatteryAbove => {
                let percent = parse_percent(&self.battery_percent)?;
                AutomationTrigger::BatteryAbove { percent }
            }
            TriggerKindDraft::ProcessStarted => {
                let proc_name = self.process_name.trim();
                if proc_name.is_empty() {
                    return Err("Process name cannot be empty".into());
                }
                AutomationTrigger::ProcessStarted {
                    name: proc_name.to_string(),
                }
            }
            TriggerKindDraft::ProcessStopped => {
                let proc_name = self.process_name.trim();
                if proc_name.is_empty() {
                    return Err("Process name cannot be empty".into());
                }
                AutomationTrigger::ProcessStopped {
                    name: proc_name.to_string(),
                }
            }
            TriggerKindDraft::TimeWindow => AutomationTrigger::TimeWindow {
                start_hour: parse_hour(&self.start_hour, "Start hour")?,
                start_minute: parse_minute(&self.start_minute, "Start minute")?,
                end_hour: parse_hour(&self.end_hour, "End hour")?,
                end_minute: parse_minute(&self.end_minute, "End minute")?,
            },
        };

        if self.actions.is_empty() {
            return Err("Add at least one action".into());
        }

        let mut actions = Vec::with_capacity(self.actions.len());
        for action in &self.actions {
            actions.push(action.to_action()?);
        }

        let id = match &self.original_id {
            Some(existing) => existing.clone(),
            None => unique_slug(name, existing_ids),
        };

        Ok(AutomationRule {
            id,
            name: name.to_string(),
            enabled: self.enabled,
            trigger,
            actions,
        })
    }
}

fn parse_percent(raw: &str) -> Result<u8, String> {
    let val = raw
        .trim()
        .parse::<u8>()
        .map_err(|_| "Battery threshold must be an integer from 1 to 100".to_string())?;
    if (1..=100).contains(&val) {
        Ok(val)
    } else {
        Err("Battery threshold must be between 1 and 100".into())
    }
}

fn parse_hour(raw: &str, label: &str) -> Result<u8, String> {
    let val = raw
        .trim()
        .parse::<u8>()
        .map_err(|_| format!("{label} must be between 0 and 23"))?;
    if val <= 23 {
        Ok(val)
    } else {
        Err(format!("{label} must be between 0 and 23"))
    }
}

fn parse_minute(raw: &str, label: &str) -> Result<u8, String> {
    let val = raw
        .trim()
        .parse::<u8>()
        .map_err(|_| format!("{label} must be between 0 and 59"))?;
    if val <= 59 {
        Ok(val)
    } else {
        Err(format!("{label} must be between 0 and 59"))
    }
}

fn unique_slug(name: &str, existing_ids: &[String]) -> String {
    let mut base = String::new();
    let mut last_dash = false;
    for ch in name.chars() {
        if ch.is_ascii_alphanumeric() {
            base.push(ch.to_ascii_lowercase());
            last_dash = false;
        } else if !last_dash && !base.is_empty() {
            base.push('-');
            last_dash = true;
        }
    }
    let base = base.trim_matches('-').to_string();
    let base = if base.is_empty() {
        "rule".to_string()
    } else {
        base
    };

    if !existing_ids.iter().any(|id| id == &base) {
        return base;
    }

    for suffix in 2..=999 {
        let candidate = format!("{base}-{suffix}");
        if !existing_ids.iter().any(|id| id == &candidate) {
            return candidate;
        }
    }

    format!("{base}-new")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn custom_draft_snaps_and_tracks_dirty() {
        let attr = FirmwareAttribute {
            name: "ppt_pl1_spl".into(),
            display_name: "CPU Sustained Power Limit".into(),
            current_value: 45,
            default_value: Some(50),
            min_value: 25,
            max_value: 80,
            step: 5,
            writable: true,
            unit: "W".into(),
        };
        let attrs = vec![attr.clone()];
        let mut draft = CustomLimitsDraft::default();

        assert!(!draft.is_dirty(&attrs));
        draft.set(&attr, 53);
        assert_eq!(draft.effective_value(&attr), 55);
        assert!(draft.is_dirty(&attrs));
        assert_eq!(
            draft.dirty_changes(&attrs),
            vec![("ppt_pl1_spl".into(), 55)]
        );

        draft.set(&attr, 45);
        assert!(!draft.is_dirty(&attrs));

        draft.stage_defaults(&attrs);
        assert_eq!(
            draft.dirty_changes(&attrs),
            vec![("ppt_pl1_spl".into(), 50)]
        );
    }

    #[test]
    fn rule_draft_round_trips_and_generates_unique_slugs() {
        let mut draft = RuleDraft::new_rule(None);
        draft.name = "Gaming Mode".into();
        draft.trigger_kind = TriggerKindDraft::ProcessStarted;
        draft.process_name = "gamescope".into();
        draft.actions[0].kind = ActionKindDraft::SetPowerMode;
        draft.actions[0].power_mode = PowerMode::Performance;

        let rule = draft
            .build_rule(&["gaming-mode".into()])
            .expect("valid rule");
        assert_eq!(rule.id, "gaming-mode-2");
        assert_eq!(
            rule.trigger,
            AutomationTrigger::ProcessStarted {
                name: "gamescope".into()
            }
        );

        let rebuilt = RuleDraft::from_rule(&rule)
            .build_rule(std::slice::from_ref(&rule.id))
            .expect("round trip");
        assert_eq!(rebuilt.id, rule.id);
        assert_eq!(rebuilt.actions, rule.actions);
    }
}
