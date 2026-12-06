use crate::app::message::{Message, PendingAction};
use crate::app::pages::dashboard::power_mode_selector;
use crate::app::state::CustomLimitsDraft;
use crate::status_colors::{CUSTOM_PURPLE, STATUS_WARN};
use crate::widgets::color_dot;
use cosmic::iced::{Alignment, Length};
use cosmic::{Element, theme, widget};
use legion_core::{FirmwareAttribute, HardwareSnapshot};
use std::collections::HashSet;

pub fn view<'a>(
    snapshot: &'a HardwareSnapshot,
    draft: &'a CustomLimitsDraft,
    pending: &'a HashSet<PendingAction>,
) -> Element<'a, Message> {
    let spacing = theme::spacing();
    let attrs = &snapshot.custom_attributes;
    let dirty_changes = draft.dirty_changes(attrs);
    let dirty_count = dirty_changes.len();
    let is_applying = pending.contains(&PendingAction::CustomApply);
    let has_defaults = attrs
        .iter()
        .any(|a| a.writable && a.default_value.is_some());

    let power_section = widget::settings::section()
        .title("Power Mode")
        .add(power_mode_selector(snapshot, pending));

    let mut apply_btn = widget::button::suggested(if is_applying {
        "Applying..."
    } else if dirty_count > 0 {
        "Apply Changes"
    } else {
        "Apply"
    });
    if dirty_count > 0 && !is_applying {
        apply_btn = apply_btn.on_press(Message::ApplyCustomLimits);
    }

    let mut discard_btn = widget::button::standard("Discard");
    if dirty_count > 0 && !is_applying {
        discard_btn = discard_btn.on_press(Message::DiscardCustomDraft);
    }

    let mut reset_btn = widget::button::standard("Reset to Defaults");
    if has_defaults && !is_applying {
        reset_btn = reset_btn.on_press(Message::ResetCustomDefaults);
    }

    let draft_status = if dirty_count > 0 {
        widget::row::with_capacity(2)
            .push(color_dot(STATUS_WARN, 8.0))
            .push(widget::text::caption(format!(
                "{dirty_count} pending change(s). Applying switches the laptop to Custom mode."
            )))
            .spacing(spacing.space_xxs)
            .align_y(Alignment::Center)
    } else {
        widget::row::with_capacity(2)
            .push(color_dot(CUSTOM_PURPLE, 8.0))
            .push(widget::text::caption(
                "Adjust sliders locally, then click Apply Changes to write limits to firmware.",
            ))
            .spacing(spacing.space_xxs)
            .align_y(Alignment::Center)
    };

    let action_bar = widget::row::with_capacity(4)
        .push(draft_status)
        .push(widget::space::horizontal())
        .push(reset_btn)
        .push(discard_btn)
        .push(apply_btn)
        .spacing(spacing.space_xs)
        .align_y(Alignment::Center)
        .width(Length::Fill);

    let mut limits_section = widget::settings::section().title("Custom Mode Limits");

    if attrs.is_empty() {
        limits_section = limits_section.add(widget::text::body(
            "No lenovo-wmi-other firmware attributes were detected on this kernel.",
        ));
    } else {
        limits_section = limits_section.add(action_bar);
        for attr in attrs {
            limits_section = limits_section.add(attribute_row(attr, draft, is_applying));
        }
    }

    widget::column::with_capacity(2)
        .push(power_section)
        .push(limits_section)
        .spacing(spacing.space_m)
        .width(Length::Fill)
        .into()
}

fn attribute_row<'a>(
    attr: &'a FirmwareAttribute,
    draft: &'a CustomLimitsDraft,
    disabled: bool,
) -> Element<'a, Message> {
    let spacing = theme::spacing();
    let effective = draft.effective_value(attr);
    let is_modified = effective != attr.current_value;

    let mut title_row = widget::row::with_capacity(3)
        .push(widget::text::body(&attr.display_name))
        .push(widget::text::caption(format!("({})", attr.name)))
        .spacing(spacing.space_xs)
        .align_y(Alignment::Center);
    if is_modified {
        title_row = title_row.push(color_dot(STATUS_WARN, 7.0));
    }

    let range_text = if attr.writable {
        format!(
            "Range {} to {} {}, step {}, default {} {}, live {} {}",
            attr.min_value,
            attr.max_value,
            attr.unit,
            attr.step.max(1),
            attr.default_value
                .map(|v| v.to_string())
                .unwrap_or_else(|| "-".into()),
            attr.unit,
            attr.current_value,
            attr.unit,
        )
    } else {
        format!(
            "Read-only on this firmware, live {} {}",
            attr.current_value, attr.unit
        )
    };

    let header = widget::row::with_capacity(3)
        .push(
            widget::column::with_capacity(2)
                .push(title_row)
                .push(widget::text::caption(range_text))
                .spacing(2),
        )
        .push(widget::space::horizontal())
        .push(widget::text::title4(format!("{effective} {}", attr.unit)))
        .align_y(Alignment::Center)
        .width(Length::Fill);

    if !attr.writable {
        return header.into();
    }

    let attr_name = attr.name.clone();
    let min_f = attr.min_value as f64;
    let max_f = attr.max_value as f64;
    let step_f = attr.step.max(1) as f64;
    let val_f = effective as f64;

    let slider = widget::slider(min_f..=max_f, val_f, move |next| {
        if disabled {
            Message::SetCustomDraft(attr_name.clone(), effective)
        } else {
            Message::SetCustomDraft(attr_name.clone(), next.round() as i64)
        }
    })
    .step(step_f)
    .width(Length::Fill);

    let dec_name = attr.name.clone();
    let inc_name = attr.name.clone();
    let step = attr.step.max(1);
    let dec_val = (effective - step).max(attr.min_value);
    let inc_val = (effective + step).min(attr.max_value);

    let mut dec_btn = widget::button::icon(widget::icon::from_name("list-remove-symbolic"));
    if !disabled && effective > attr.min_value {
        dec_btn = dec_btn.on_press(Message::SetCustomDraft(dec_name, dec_val));
    }

    let mut inc_btn = widget::button::icon(widget::icon::from_name("list-add-symbolic"));
    if !disabled && effective < attr.max_value {
        inc_btn = inc_btn.on_press(Message::SetCustomDraft(inc_name, inc_val));
    }

    let controls = widget::row::with_capacity(3)
        .push(dec_btn)
        .push(slider)
        .push(inc_btn)
        .spacing(spacing.space_xs)
        .align_y(Alignment::Center)
        .width(Length::Fill);

    widget::column::with_capacity(2)
        .push(header)
        .push(controls)
        .spacing(spacing.space_xxs)
        .width(Length::Fill)
        .into()
}
