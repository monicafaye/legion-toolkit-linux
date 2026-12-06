use crate::app::message::{Message, PendingAction};
use crate::status_colors::{STATUS_ERR, STATUS_OK};
use crate::widgets::color_dot;
use chrono::{Local, TimeZone};
use cosmic::iced::{Alignment, Length};
use cosmic::{Element, theme, widget};
use legion_core::{
    AutomationAction, AutomationRule, AutomationTrigger, BatteryMode, HardwareSnapshot, PowerMode,
};
use std::collections::HashSet;

pub fn view<'a>(
    snapshot: &'a HardwareSnapshot,
    pending: &'a HashSet<PendingAction>,
) -> Element<'a, Message> {
    let spacing = theme::spacing();

    let preset_ac_perf = AutomationRule {
        id: "ac-performance".into(),
        name: "Performance on AC".into(),
        enabled: true,
        trigger: AutomationTrigger::AcConnected,
        actions: vec![AutomationAction::SetPowerMode {
            mode: PowerMode::Performance,
        }],
    };
    let preset_bat_quiet = AutomationRule {
        id: "battery-quiet-conserve".into(),
        name: "Quiet and Conservation on battery".into(),
        enabled: true,
        trigger: AutomationTrigger::AcDisconnected,
        actions: vec![
            AutomationAction::SetPowerMode {
                mode: PowerMode::Quiet,
            },
            AutomationAction::SetBatteryMode {
                mode: BatteryMode::Conservation,
            },
        ],
    };

    let toolbar = widget::flex_row(vec![
        widget::button::suggested("New Rule")
            .leading_icon(widget::icon::from_name("list-add-symbolic"))
            .on_press(Message::OpenNewRuleDrawer)
            .into(),
        widget::button::standard("Add AC Performance preset")
            .on_press(Message::AddPresetRule(preset_ac_perf))
            .into(),
        widget::button::standard("Add Battery Quiet preset")
            .on_press(Message::AddPresetRule(preset_bat_quiet))
            .into(),
    ])
    .column_spacing(spacing.space_xs)
    .row_spacing(spacing.space_xs);

    let mut rules_section = widget::settings::section()
        .title("Automation Rules")
        .add(toolbar);

    if snapshot.automation_rules.is_empty() {
        rules_section = rules_section.add(widget::text::caption(
            "No automation rules configured yet. Click New Rule or add a starter preset.",
        ));
    } else {
        for rule in &snapshot.automation_rules {
            let is_busy = pending.contains(&PendingAction::Rule(rule.id.clone()));
            let actions_text = if rule.actions.is_empty() {
                "No actions".to_string()
            } else {
                rule.actions
                    .iter()
                    .map(|a| a.summary())
                    .collect::<Vec<_>>()
                    .join(" + ")
            };

            let info = widget::column::with_capacity(3)
                .push(widget::text::body(&rule.name))
                .push(widget::text::caption(format!(
                    "When: {}",
                    rule.trigger.summary()
                )))
                .push(widget::text::caption(format!("Then: {actions_text}")))
                .spacing(2)
                .width(Length::Fill);

            let id_toggle = rule.id.clone();
            let id_run = rule.id.clone();
            let id_edit = rule.id.clone();
            let id_del = rule.id.clone();
            let name_del = rule.name.clone();

            let mut toggle = widget::toggler(rule.enabled);
            if !is_busy {
                toggle = toggle
                    .on_toggle(move |next| Message::ToggleAutomationRule(id_toggle.clone(), next));
            }

            let mut run_btn = widget::button::standard("Run");
            if !is_busy {
                run_btn = run_btn.on_press(Message::RunAutomationRule(id_run));
            }

            let edit_btn = widget::button::icon(widget::icon::from_name("document-edit-symbolic"))
                .on_press(Message::OpenEditRuleDrawer(id_edit));

            let mut del_btn = widget::button::icon(widget::icon::from_name("user-trash-symbolic"));
            if !is_busy {
                del_btn = del_btn.on_press(Message::RequestDeleteRule {
                    id: id_del,
                    name: name_del,
                });
            }

            let controls = widget::row::with_capacity(4)
                .push(toggle)
                .push(run_btn)
                .push(edit_btn)
                .push(del_btn)
                .spacing(spacing.space_xs)
                .align_y(Alignment::Center);

            rules_section = rules_section.add(
                widget::row::with_capacity(2)
                    .push(info)
                    .push(controls)
                    .spacing(spacing.space_s)
                    .align_y(Alignment::Center)
                    .width(Length::Fill),
            );
        }
    }

    let mut events_section = widget::settings::section().title("Recent Execution History");
    if snapshot.recent_automation_events.is_empty() {
        events_section = events_section.add(widget::text::caption(
            "No automation events recorded by legiond yet.",
        ));
    } else {
        for ev in snapshot.recent_automation_events.iter().take(15) {
            let dot_color = if ev.success { STATUS_OK } else { STATUS_ERR };
            let timestamp = format_timestamp(ev.timestamp_unix);
            let status_label = if ev.success { "OK" } else { "Failed" };

            let left = widget::row::with_capacity(2)
                .push(color_dot(dot_color, 8.0))
                .push(
                    widget::column::with_capacity(2)
                        .push(widget::text::body(&ev.rule_name))
                        .push(widget::text::caption(&ev.message))
                        .spacing(2),
                )
                .spacing(spacing.space_xs)
                .align_y(Alignment::Center)
                .width(Length::Fill);

            let right = widget::column::with_capacity(2)
                .push(widget::text::caption(status_label))
                .push(widget::text::caption(timestamp))
                .align_x(Alignment::End)
                .spacing(2);

            events_section = events_section.add(
                widget::row::with_capacity(2)
                    .push(left)
                    .push(right)
                    .spacing(spacing.space_s)
                    .align_y(Alignment::Center)
                    .width(Length::Fill),
            );
        }
    }

    widget::column::with_capacity(2)
        .push(rules_section)
        .push(events_section)
        .spacing(spacing.space_m)
        .width(Length::Fill)
        .into()
}

fn format_timestamp(unix_secs: u64) -> String {
    let Ok(secs) = i64::try_from(unix_secs) else {
        return "-".into();
    };
    Local
        .timestamp_opt(secs, 0)
        .single()
        .map(|dt| dt.format("%H:%M:%S").to_string())
        .unwrap_or_else(|| "-".into())
}
