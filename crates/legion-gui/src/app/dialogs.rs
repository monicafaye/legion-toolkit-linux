use crate::app::message::{ConfirmDialog, Message};
use cosmic::{Element, widget};

pub fn view_confirm_dialog(dialog_state: &ConfirmDialog) -> Element<'_, Message> {
    match dialog_state {
        ConfirmDialog::GpuReboot { mode } => widget::dialog()
            .title("Switch GPU working mode?")
            .icon(widget::icon::from_name("dialog-warning-symbolic").size(48))
            .body(format!(
                "Switching to {} requires a full system reboot before the new GPU routing takes effect.",
                mode.label()
            ))
            .primary_action(
                widget::button::suggested("Switch mode").on_press(Message::ConfirmDialogAccept),
            )
            .secondary_action(
                widget::button::standard("Cancel").on_press(Message::ConfirmDialogCancel),
            )
            .into(),
        ConfirmDialog::DeleteRule { name, .. } => widget::dialog()
            .title("Delete automation rule?")
            .icon(widget::icon::from_name("user-trash-symbolic").size(48))
            .body(format!(
                "Delete '{name}' from your automation configuration? This action cannot be undone."
            ))
            .primary_action(
                widget::button::destructive("Delete").on_press(Message::ConfirmDialogAccept),
            )
            .secondary_action(
                widget::button::standard("Cancel").on_press(Message::ConfirmDialogCancel),
            )
            .into(),
    }
}
