use crate::backend::is_valid_custom_attribute_name;
use crate::error::{LegionError, Result};
use crate::model::{AutomationAction, AutomationRule, AutomationTrigger, BatteryMode, PowerMode};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

pub const MAX_AUTOMATION_RULES: usize = 100;
pub const MAX_ACTIONS_PER_RULE: usize = 20;
const MAX_RULE_ID_LEN: usize = 64;
const MAX_RULE_NAME_LEN: usize = 128;
const MAX_PROCESS_NAME_LEN: usize = 128;

static TEMP_COUNTER: AtomicU64 = AtomicU64::new(0);

pub fn validate_rule(rule: &AutomationRule) -> Result<()> {
    let id = rule.id.trim();
    if id.is_empty()
        || id.len() > MAX_RULE_ID_LEN
        || !id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
    {
        return Err(LegionError::InvalidValue {
            field: "rule.id".into(),
            reason: "must be 1 to 64 ASCII letters, digits, hyphens, or underscores".into(),
        });
    }

    let name = rule.name.trim();
    if name.is_empty() || name.len() > MAX_RULE_NAME_LEN {
        return Err(LegionError::InvalidValue {
            field: "rule.name".into(),
            reason: format!("must be 1 to {MAX_RULE_NAME_LEN} characters"),
        });
    }

    match &rule.trigger {
        AutomationTrigger::AcConnected | AutomationTrigger::AcDisconnected => {}
        AutomationTrigger::BatteryBelow { percent }
        | AutomationTrigger::BatteryAbove { percent } => {
            if !(1..=100).contains(percent) {
                return Err(LegionError::InvalidValue {
                    field: "trigger.percent".into(),
                    reason: "must be between 1 and 100".into(),
                });
            }
        }
        AutomationTrigger::ProcessStarted { name } | AutomationTrigger::ProcessStopped { name } => {
            let proc_name = name.trim();
            if proc_name.is_empty() || proc_name.len() > MAX_PROCESS_NAME_LEN {
                return Err(LegionError::InvalidValue {
                    field: "trigger.name".into(),
                    reason: format!("must be 1 to {MAX_PROCESS_NAME_LEN} characters"),
                });
            }
        }
        AutomationTrigger::TimeWindow {
            start_hour,
            start_minute,
            end_hour,
            end_minute,
        } => {
            if *start_hour > 23 || *end_hour > 23 || *start_minute > 59 || *end_minute > 59 {
                return Err(LegionError::InvalidValue {
                    field: "trigger.time_window".into(),
                    reason: "hours must be 0..=23 and minutes must be 0..=59".into(),
                });
            }
        }
    }

    if rule.actions.is_empty() || rule.actions.len() > MAX_ACTIONS_PER_RULE {
        return Err(LegionError::InvalidValue {
            field: "rule.actions".into(),
            reason: format!("must contain 1 to {MAX_ACTIONS_PER_RULE} actions"),
        });
    }

    for action in &rule.actions {
        if let AutomationAction::SetCustomAttribute { name, .. } = action
            && !is_valid_custom_attribute_name(name)
        {
            return Err(LegionError::InvalidValue {
                field: "action.name".into(),
                reason: format!("invalid firmware attribute name '{name}'"),
            });
        }
    }

    Ok(())
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AutomationConfig {
    #[serde(default)]
    pub rules: Vec<AutomationRule>,
}

impl Default for AutomationConfig {
    fn default() -> Self {
        Self {
            rules: default_starter_rules(),
        }
    }
}

pub fn default_starter_rules() -> Vec<AutomationRule> {
    vec![
        AutomationRule {
            id: "ac-plugged-balanced".into(),
            name: "Balanced on AC power".into(),
            enabled: false,
            trigger: AutomationTrigger::AcConnected,
            actions: vec![AutomationAction::SetPowerMode {
                mode: PowerMode::Balanced,
            }],
        },
        AutomationRule {
            id: "battery-quiet".into(),
            name: "Quiet mode on battery".into(),
            enabled: false,
            trigger: AutomationTrigger::AcDisconnected,
            actions: vec![AutomationAction::SetPowerMode {
                mode: PowerMode::Quiet,
            }],
        },
        AutomationRule {
            id: "low-battery-conserve".into(),
            name: "Quiet mode below 25% battery".into(),
            enabled: false,
            trigger: AutomationTrigger::BatteryBelow { percent: 25 },
            actions: vec![
                AutomationAction::SetPowerMode {
                    mode: PowerMode::Quiet,
                },
                AutomationAction::SetBatteryMode {
                    mode: BatteryMode::Normal,
                },
            ],
        },
        AutomationRule {
            id: "game-performance".into(),
            name: "Performance mode when Steam game starts".into(),
            enabled: false,
            trigger: AutomationTrigger::ProcessStarted {
                name: "gamescope".into(),
            },
            actions: vec![AutomationAction::SetPowerMode {
                mode: PowerMode::Performance,
            }],
        },
    ]
}

pub fn default_config_path() -> PathBuf {
    if let Ok(path) = std::env::var("LEGION_AUTOMATION_CONFIG") {
        return PathBuf::from(path);
    }
    if Path::new("/etc/legion-toolkit/automation.toml").exists() {
        return PathBuf::from("/etc/legion-toolkit/automation.toml");
    }
    if let Some(dir) = dirs::config_dir() {
        return dir.join("legion-toolkit").join("automation.toml");
    }
    PathBuf::from("/etc/legion-toolkit/automation.toml")
}

pub fn load_config(path: &Path) -> Result<AutomationConfig> {
    if !path.exists() {
        return Ok(AutomationConfig::default());
    }
    let raw = fs::read_to_string(path).map_err(|e| LegionError::from_io(path, e))?;
    toml::from_str(&raw).map_err(|e| LegionError::Config(e.to_string()))
}

pub fn save_config(path: &Path, config: &AutomationConfig) -> Result<()> {
    let parent = path.parent().unwrap_or_else(|| Path::new("."));
    fs::create_dir_all(parent).map_err(|e| LegionError::from_io(parent, e))?;
    let raw = toml::to_string_pretty(config).map_err(|e| LegionError::Config(e.to_string()))?;

    let seq = TEMP_COUNTER.fetch_add(1, Ordering::Relaxed);
    let file_name = path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("automation.toml");
    let tmp_path = parent.join(format!(".{file_name}.tmp.{}.{seq}", std::process::id()));
    fs::write(&tmp_path, raw).map_err(|e| LegionError::from_io(&tmp_path, e))?;
    if let Err(err) = fs::rename(&tmp_path, path) {
        let _ = fs::remove_file(&tmp_path);
        return Err(LegionError::from_io(path, err));
    }
    Ok(())
}

#[derive(Debug, Clone)]
pub struct EnvironmentState {
    pub ac_online: bool,
    pub battery_pct: Option<u8>,
    pub running_processes: HashSet<String>,
    pub local_hour: u8,
    pub local_minute: u8,
}

#[derive(Debug, Default)]
pub struct AutomationEvaluator {
    prev_ac: Option<bool>,
    prev_battery_pct: Option<u8>,
    prev_processes: HashSet<String>,
    prev_in_window: HashMap<String, bool>,
    initialized: bool,
}

impl AutomationEvaluator {
    pub fn evaluate<'a>(
        &mut self,
        rules: &'a [AutomationRule],
        env: &EnvironmentState,
    ) -> Vec<&'a AutomationRule> {
        if !self.initialized {
            self.prev_ac = Some(env.ac_online);
            self.prev_battery_pct = env.battery_pct;
            self.prev_processes = env.running_processes.clone();
            for rule in rules {
                if let AutomationTrigger::TimeWindow {
                    start_hour,
                    start_minute,
                    end_hour,
                    end_minute,
                } = &rule.trigger
                {
                    let active = is_in_time_window(
                        env.local_hour,
                        env.local_minute,
                        *start_hour,
                        *start_minute,
                        *end_hour,
                        *end_minute,
                    );
                    self.prev_in_window.insert(rule.id.clone(), active);
                }
            }
            self.initialized = true;
            return Vec::new();
        }

        let mut fired = Vec::new();
        for rule in rules.iter().filter(|r| r.enabled) {
            let matched = match &rule.trigger {
                AutomationTrigger::AcConnected => self.prev_ac == Some(false) && env.ac_online,
                AutomationTrigger::AcDisconnected => self.prev_ac == Some(true) && !env.ac_online,
                AutomationTrigger::BatteryBelow { percent } => {
                    match (self.prev_battery_pct, env.battery_pct) {
                        (Some(prev), Some(cur)) => prev >= *percent && cur < *percent,
                        _ => false,
                    }
                }
                AutomationTrigger::BatteryAbove { percent } => {
                    match (self.prev_battery_pct, env.battery_pct) {
                        (Some(prev), Some(cur)) => prev <= *percent && cur > *percent,
                        _ => false,
                    }
                }
                AutomationTrigger::ProcessStarted { name } => {
                    let needle = name.trim().to_ascii_lowercase();
                    if needle.is_empty() {
                        false
                    } else {
                        let was_running = self.prev_processes.iter().any(|p| p.contains(&needle));
                        let is_running = env.running_processes.iter().any(|p| p.contains(&needle));
                        !was_running && is_running
                    }
                }
                AutomationTrigger::ProcessStopped { name } => {
                    let needle = name.trim().to_ascii_lowercase();
                    if needle.is_empty() {
                        false
                    } else {
                        let was_running = self.prev_processes.iter().any(|p| p.contains(&needle));
                        let is_running = env.running_processes.iter().any(|p| p.contains(&needle));
                        was_running && !is_running
                    }
                }
                AutomationTrigger::TimeWindow {
                    start_hour,
                    start_minute,
                    end_hour,
                    end_minute,
                } => {
                    let now_in = is_in_time_window(
                        env.local_hour,
                        env.local_minute,
                        *start_hour,
                        *start_minute,
                        *end_hour,
                        *end_minute,
                    );
                    let was_in = self
                        .prev_in_window
                        .insert(rule.id.clone(), now_in)
                        .unwrap_or(false);
                    !was_in && now_in
                }
            };

            if matched {
                fired.push(rule);
            }
        }

        self.prev_ac = Some(env.ac_online);
        self.prev_battery_pct = env.battery_pct;
        self.prev_processes = env.running_processes.clone();
        fired
    }
}

pub fn is_in_time_window(
    hour: u8,
    minute: u8,
    start_hour: u8,
    start_minute: u8,
    end_hour: u8,
    end_minute: u8,
) -> bool {
    let cur = u16::from(hour) * 60 + u16::from(minute);
    let start = u16::from(start_hour) * 60 + u16::from(start_minute);
    let end = u16::from(end_hour) * 60 + u16::from(end_minute);
    if start <= end {
        cur >= start && cur < end
    } else {
        cur >= start || cur < end
    }
}

pub fn scan_running_processes() -> HashSet<String> {
    let mut set = HashSet::new();
    let Ok(entries) = fs::read_dir("/proc") else {
        return set;
    };
    for entry in entries.flatten() {
        let fname = entry.file_name();
        let name_str = fname.to_string_lossy();
        if !name_str.bytes().all(|b| b.is_ascii_digit()) {
            continue;
        }
        if let Ok(comm) = fs::read_to_string(entry.path().join("comm")) {
            let trimmed = comm.trim().to_ascii_lowercase();
            if !trimmed.is_empty() {
                set.insert(trimmed);
            }
        }
    }
    set
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fires_on_ac_and_process_edges() {
        let mut eval = AutomationEvaluator::default();
        let rules = vec![
            AutomationRule {
                id: "ac-off".into(),
                name: "AC off".into(),
                enabled: true,
                trigger: AutomationTrigger::AcDisconnected,
                actions: vec![AutomationAction::SetPowerMode {
                    mode: PowerMode::Quiet,
                }],
            },
            AutomationRule {
                id: "proc-start".into(),
                name: "Game start".into(),
                enabled: true,
                trigger: AutomationTrigger::ProcessStarted {
                    name: "cyberpunk".into(),
                },
                actions: vec![AutomationAction::SetPowerMode {
                    mode: PowerMode::Performance,
                }],
            },
        ];

        let baseline = EnvironmentState {
            ac_online: true,
            battery_pct: Some(80),
            running_processes: HashSet::new(),
            local_hour: 14,
            local_minute: 0,
        };
        assert!(eval.evaluate(&rules, &baseline).is_empty());

        let mut next = baseline.clone();
        next.ac_online = false;
        next.running_processes.insert("cyberpunk2077".into());
        let fired = eval.evaluate(&rules, &next);
        assert_eq!(fired.len(), 2);

        // No duplicate fire while state stays identical.
        assert!(eval.evaluate(&rules, &next).is_empty());
    }

    #[test]
    fn time_window_handles_midnight_wrap() {
        assert!(is_in_time_window(23, 30, 22, 0, 7, 0));
        assert!(is_in_time_window(6, 59, 22, 0, 7, 0));
        assert!(!is_in_time_window(12, 0, 22, 0, 7, 0));
    }

    #[test]
    fn validate_rule_rejects_malformed_inputs() {
        let valid = AutomationRule {
            id: "good-rule_1".into(),
            name: "Valid Rule".into(),
            enabled: true,
            trigger: AutomationTrigger::AcConnected,
            actions: vec![AutomationAction::SetPowerMode {
                mode: PowerMode::Balanced,
            }],
        };
        assert!(validate_rule(&valid).is_ok());

        let mut bad_id = valid.clone();
        bad_id.id = "../bad".into();
        assert!(validate_rule(&bad_id).is_err());

        let mut bad_attr = valid.clone();
        bad_attr.actions = vec![AutomationAction::SetCustomAttribute {
            name: "../escape".into(),
            value: 50,
        }];
        assert!(validate_rule(&bad_attr).is_err());

        let mut bad_time = valid.clone();
        bad_time.trigger = AutomationTrigger::TimeWindow {
            start_hour: 25,
            start_minute: 0,
            end_hour: 7,
            end_minute: 0,
        };
        assert!(validate_rule(&bad_time).is_err());

        let mut empty_proc = valid;
        empty_proc.trigger = AutomationTrigger::ProcessStarted { name: "   ".into() };
        assert!(validate_rule(&empty_proc).is_err());
    }
}
