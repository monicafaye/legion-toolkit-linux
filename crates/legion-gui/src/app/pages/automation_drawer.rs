use crate::app::message::{Message, RuleDraftMessage};
use crate::app::state::{
    ActionDraft, ActionKindDraft, BATTERY_MODES_ALL, POWER_MODES_ALL, RuleDraft, TOGGLE_KINDS_ALL,
    TriggerKindDraft,
};
use cosmic::app::context_drawer::{ContextDrawer, context_drawer};
use cosmic::iced::{Alignment, Length};
use cosmic::{Element, theme, widget};
use legion_core::FirmwareAttribute;

const POWER_MODE_LABELS: [&str; 5] = ["Quiet", "Balanced", "Performance", "Extreme", "Custom"];
const BATTERY_MODE_LABELS: [&str; 3] = ["Conservation", "Normal", "Rapid Charge"];
const TOGGLE_KIND_LABELS: [&str; 6] = [
    "Fn Lock",
    "Touchpad",
    "Camera Power",
    "Windows Key",
    "Always-On USB",
    "Fan Full Speed",
];

pub fn view_drawer<'a>(
    draft: &'a RuleDraft,
    custom_attributes: &'a [FirmwareAttribute],
    is_saving: bool,
) -> ContextDrawer<'a, Message> {
    let spacing = theme::spacing();
    let title = if draft.original_id.is_some() {
        "Edit Automation Rule"
    } else {
        "New Automation Rule"
    };

    let mut content = widget::column::with_capacity(8)
        .spacing(spacing.space_s)
        .width(Length::Fill);

    if let Some(err) = &draft.validation_error {
        content = content.push(widget::warning(err.as_str()));
    }

    content = content
        .push(widget::text::heading("General"))
        .push(
            widget::text_input::text_input("Rule name", &draft.name)
                .on_input(|val| Message::RuleDraft(RuleDraftMessage::SetName(val))),
        )
        .push(widget::settings::item::item(
            "Enabled",
            widget::toggler(draft.enabled)
                .on_toggle(|val| Message::RuleDraft(RuleDraftMessage::SetEnabled(val))),
        ))
        .push(widget::divider::horizontal::default())
        .push(widget::text::heading("Trigger"))
        .push(widget::dropdown(
            &TriggerKindDraft::LABELS[..],
            Some(draft.trigger_kind.index()),
            |idx| Message::RuleDraft(RuleDraftMessage::SelectTriggerKind(idx)),
        ));

    if let Some(trigger_fields) = view_trigger_fields(draft) {
        content = content.push(trigger_fields);
    }

    content = content.push(widget::divider::horizontal::default()).push(
        widget::row::with_capacity(2)
            .push(widget::text::heading("Actions"))
            .push(widget::space::horizontal())
            .push(
                widget::button::standard("Add action")
                    .leading_icon(widget::icon::from_name("list-add-symbolic"))
                    .on_press(Message::RuleDraft(RuleDraftMessage::AddAction)),
            )
            .align_y(Alignment::Center)
            .width(Length::Fill),
    );

    let can_remove = draft.actions.len() > 1;
    for (idx, action) in draft.actions.iter().enumerate() {
        content = content.push(view_action_card(idx, action, can_remove, custom_attributes));
    }

    let mut save_btn = widget::button::suggested(if is_saving { "Saving..." } else { "Save Rule" });
    if !is_saving {
        save_btn = save_btn.on_press(Message::RuleDraft(RuleDraftMessage::Save));
    }

    let cancel_btn =
        widget::button::standard("Cancel").on_press(Message::RuleDraft(RuleDraftMessage::Cancel));

    let footer = widget::row::with_capacity(3)
        .push(widget::space::horizontal())
        .push(cancel_btn)
        .push(save_btn)
        .spacing(spacing.space_xs)
        .padding([spacing.space_xs, 0])
        .width(Length::Fill);

    context_drawer(content, Message::CloseContextDrawer)
        .title(title)
        .footer(footer)
}

fn view_trigger_fields<'a>(draft: &'a RuleDraft) -> Option<Element<'a, Message>> {
    let spacing = theme::spacing();
    match draft.trigger_kind {
        TriggerKindDraft::AcConnected | TriggerKindDraft::AcDisconnected => None,
        TriggerKindDraft::BatteryBelow | TriggerKindDraft::BatteryAbove => Some(
            widget::column::with_capacity(2)
                .push(widget::text::caption(
                    "Battery percentage threshold (1 to 100)",
                ))
                .push(
                    widget::text_input::text_input("25", &draft.battery_percent).on_input(|val| {
                        Message::RuleDraft(RuleDraftMessage::SetBatteryPercent(val))
                    }),
                )
                .spacing(spacing.space_xxs)
                .into(),
        ),
        TriggerKindDraft::ProcessStarted | TriggerKindDraft::ProcessStopped => Some(
            widget::column::with_capacity(2)
                .push(widget::text::caption(
                    "Substring matched against /proc/<pid>/comm (case-insensitive)",
                ))
                .push(
                    widget::text_input::text_input("gamescope", &draft.process_name)
                        .on_input(|val| Message::RuleDraft(RuleDraftMessage::SetProcessName(val))),
                )
                .spacing(spacing.space_xxs)
                .into(),
        ),
        TriggerKindDraft::TimeWindow => Some(
            widget::column::with_capacity(3)
                .push(widget::text::caption("24-hour local time window (HH:MM)"))
                .push(
                    widget::row::with_capacity(3)
                        .push(widget::text::caption("Start"))
                        .push(
                            widget::text_input::text_input("22", &draft.start_hour)
                                .on_input(|v| Message::RuleDraft(RuleDraftMessage::SetStartHour(v)))
                                .width(Length::Fixed(64.0)),
                        )
                        .push(widget::text::body(":"))
                        .push(
                            widget::text_input::text_input("00", &draft.start_minute)
                                .on_input(|v| {
                                    Message::RuleDraft(RuleDraftMessage::SetStartMinute(v))
                                })
                                .width(Length::Fixed(64.0)),
                        )
                        .spacing(spacing.space_xxs)
                        .align_y(Alignment::Center),
                )
                .push(
                    widget::row::with_capacity(3)
                        .push(widget::text::caption("End  "))
                        .push(
                            widget::text_input::text_input("07", &draft.end_hour)
                                .on_input(|v| Message::RuleDraft(RuleDraftMessage::SetEndHour(v)))
                                .width(Length::Fixed(64.0)),
                        )
                        .push(widget::text::body(":"))
                        .push(
                            widget::text_input::text_input("00", &draft.end_minute)
                                .on_input(|v| Message::RuleDraft(RuleDraftMessage::SetEndMinute(v)))
                                .width(Length::Fixed(64.0)),
                        )
                        .spacing(spacing.space_xxs)
                        .align_y(Alignment::Center),
                )
                .spacing(spacing.space_xxs)
                .into(),
        ),
    }
}

fn view_action_card<'a>(
    idx: usize,
    action: &'a ActionDraft,
    can_remove: bool,
    custom_attributes: &'a [FirmwareAttribute],
) -> Element<'a, Message> {
    let spacing = theme::spacing();

    let mut header = widget::row::with_capacity(3)
        .push(widget::text::caption(format!("Action {}", idx + 1)))
        .push(widget::space::horizontal())
        .align_y(Alignment::Center);
    if can_remove {
        header = header.push(
            widget::button::icon(widget::icon::from_name("window-close-symbolic"))
                .on_press(Message::RuleDraft(RuleDraftMessage::RemoveAction(idx))),
        );
    }

    let kind_picker = widget::dropdown(
        &ActionKindDraft::LABELS[..],
        Some(action.kind.index()),
        move |sel| Message::RuleDraft(RuleDraftMessage::SelectActionKind(idx, sel)),
    );

    let detail: Element<'a, Message> = match action.kind {
        ActionKindDraft::SetPowerMode => {
            let selected = POWER_MODES_ALL
                .iter()
                .position(|m| *m == action.power_mode)
                .unwrap_or(1);
            widget::dropdown(&POWER_MODE_LABELS[..], Some(selected), move |sel| {
                Message::RuleDraft(RuleDraftMessage::SetActionPowerMode(idx, sel))
            })
            .into()
        }
        ActionKindDraft::SetBatteryMode => {
            let selected = BATTERY_MODES_ALL
                .iter()
                .position(|m| *m == action.battery_mode)
                .unwrap_or(0);
            widget::dropdown(&BATTERY_MODE_LABELS[..], Some(selected), move |sel| {
                Message::RuleDraft(RuleDraftMessage::SetActionBatteryMode(idx, sel))
            })
            .into()
        }
        ActionKindDraft::SetToggle => {
            let selected = TOGGLE_KINDS_ALL
                .iter()
                .position(|t| *t == action.toggle_kind)
                .unwrap_or(0);
            widget::column::with_capacity(2)
                .push(widget::dropdown(
                    &TOGGLE_KIND_LABELS[..],
                    Some(selected),
                    move |sel| Message::RuleDraft(RuleDraftMessage::SetActionToggleKind(idx, sel)),
                ))
                .push(widget::settings::item::item(
                    "State",
                    widget::toggler(action.toggle_enabled).on_toggle(move |val| {
                        Message::RuleDraft(RuleDraftMessage::SetActionToggleEnabled(idx, val))
                    }),
                ))
                .spacing(spacing.space_xxs)
                .into()
        }
        ActionKindDraft::SetCustomAttribute => {
            let hint = custom_attributes
                .iter()
                .filter(|a| a.writable)
                .map(|a| a.name.as_str())
                .take(3)
                .collect::<Vec<_>>()
                .join(", ");
            let placeholder = if hint.is_empty() {
                "ppt_pl1_spl".to_string()
            } else {
                format!("e.g. {hint}")
            };

            widget::column::with_capacity(2)
                .push(
                    widget::text_input::text_input(placeholder, &action.attr_name).on_input(
                        move |v| Message::RuleDraft(RuleDraftMessage::SetActionAttrName(idx, v)),
                    ),
                )
                .push(
                    widget::text_input::text_input("Integer value", &action.attr_value).on_input(
                        move |v| Message::RuleDraft(RuleDraftMessage::SetActionAttrValue(idx, v)),
                    ),
                )
                .spacing(spacing.space_xxs)
                .into()
        }
    };

    let body = widget::column::with_capacity(3)
        .push(header)
        .push(kind_picker)
        .push(detail)
        .spacing(spacing.space_xxs)
        .width(Length::Fill);

    widget::container(body)
        .padding(spacing.space_xs)
        .width(Length::Fill)
        .class(theme::Container::Card)
        .into()
}
