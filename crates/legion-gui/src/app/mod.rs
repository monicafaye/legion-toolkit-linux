pub mod dialogs;
pub mod message;
pub mod pages;
pub mod state;

use crate::app::message::{
    ConfirmDialog, Message, Page, PendingAction, RuleDraftMessage, theme_mode_from_index,
};
use crate::app::state::{
    ActionDraft, ActionKindDraft, BATTERY_MODES_ALL, CustomLimitsDraft, POWER_MODES_ALL, RuleDraft,
    TOGGLE_KINDS_ALL, TriggerKindDraft,
};
use crate::client::AsyncToolkitClient;
use crate::config::{APP_ID, CONFIG_ID, GuiConfig};
use crate::status_colors::{STATUS_OK, STATUS_WARN};
use crate::telemetry::TelemetryHistory;
use crate::widgets::color_dot;
use cosmic::app::context_drawer::ContextDrawer;
use cosmic::app::{Core, CosmicFlags, Settings, Task};
use cosmic::cosmic_config;
use cosmic::iced::{Alignment, Length, Size, Subscription};
use cosmic::widget::nav_bar;
use cosmic::widget::toaster::{Toast, Toasts};
use cosmic::{ApplicationExt, Element, executor, iced, theme, widget};
use legion_core::{HardwareSnapshot, IpcRequest};
use std::collections::HashSet;
use std::path::PathBuf;
use std::time::Duration;

#[derive(Debug, Clone, Default)]
pub struct AppFlags;

impl CosmicFlags for AppFlags {
    type SubCommand = String;
    type Args = Vec<String>;
}

pub struct LegionApp {
    core: Core,
    nav_model: nav_bar::Model,
    client: AsyncToolkitClient,
    socket_path: PathBuf,
    snapshot: HardwareSnapshot,
    history: TelemetryHistory,
    custom_draft: CustomLimitsDraft,
    pending: HashSet<PendingAction>,
    rule_draft: Option<RuleDraft>,
    confirm_dialog: Option<ConfirmDialog>,
    reboot_required_banner: bool,
    toasts: Toasts<Message>,
    config: GuiConfig,
    config_handler: Option<cosmic_config::Config>,
}

pub fn run() -> cosmic::iced::Result {
    let settings = Settings::default()
        .antialiasing(true)
        .size(Size::new(1080.0, 760.0))
        .size_limits(iced::Limits::NONE.min_width(720.0).min_height(520.0));

    cosmic::app::run_single_instance::<LegionApp>(settings, AppFlags)
}

impl cosmic::Application for LegionApp {
    type Executor = executor::Default;
    type Flags = AppFlags;
    type Message = Message;
    const APP_ID: &'static str = APP_ID;

    fn core(&self) -> &Core {
        &self.core
    }

    fn core_mut(&mut self) -> &mut Core {
        &mut self.core
    }

    fn init(core: Core, _flags: Self::Flags) -> (Self, Task<Self::Message>) {
        let mut nav_model = nav_bar::Model::builder().build();
        for page in Page::ALL {
            nav_model
                .insert()
                .text(page.title())
                .icon(widget::icon::from_name(page.icon_name()))
                .data::<Page>(page);
        }
        nav_model.activate_position(0);

        let (config, config_handler) = GuiConfig::load();
        let client = AsyncToolkitClient::default();
        let socket_path = client.resolved_socket_path();

        let mut app = Self {
            core,
            nav_model,
            client,
            socket_path,
            snapshot: HardwareSnapshot::default(),
            history: TelemetryHistory::default(),
            custom_draft: CustomLimitsDraft::default(),
            pending: HashSet::new(),
            rule_draft: None,
            confirm_dialog: None,
            reboot_required_banner: false,
            toasts: Toasts::new(Message::CloseToast),
            config,
            config_handler,
        };

        let title_task = app.update_title();
        let theme_task = cosmic::command::set_theme(app.config.theme_mode.to_cosmic_theme());
        let fetch_task = app.spawn_snapshot_fetch();

        (app, Task::batch([title_task, theme_task, fetch_task]))
    }

    fn nav_model(&self) -> Option<&nav_bar::Model> {
        Some(&self.nav_model)
    }

    fn on_nav_select(&mut self, id: nav_bar::Id) -> Task<Self::Message> {
        self.nav_model.activate(id);
        self.update_title()
    }

    fn header_end(&self) -> Vec<Element<'_, Self::Message>> {
        let spacing = theme::spacing();
        let connected = self.snapshot.daemon_connected;
        let status_pill = widget::row::with_capacity(2)
            .push(color_dot(
                if connected { STATUS_OK } else { STATUS_WARN },
                8.0,
            ))
            .push(widget::text::caption(if connected {
                "legiond"
            } else {
                "Read-only"
            }))
            .spacing(spacing.space_xxs)
            .align_y(Alignment::Center);

        let refresh_btn = widget::button::icon(widget::icon::from_name("view-refresh-symbolic"))
            .tooltip("Refresh telemetry")
            .on_press(Message::RefreshNow);

        vec![
            widget::container(status_pill)
                .padding([0, spacing.space_xs])
                .center_y(Length::Fill)
                .into(),
            refresh_btn.into(),
        ]
    }

    fn context_drawer(&self) -> Option<ContextDrawer<'_, Self::Message>> {
        let draft = self.rule_draft.as_ref()?;
        let is_saving = draft
            .original_id
            .as_ref()
            .map(|id| self.pending.contains(&PendingAction::Rule(id.clone())))
            .unwrap_or_else(|| {
                self.pending
                    .contains(&PendingAction::Rule("__new__".into()))
            });
        Some(pages::automation_drawer::view_drawer(
            draft,
            &self.snapshot.custom_attributes,
            is_saving,
        ))
    }

    fn dialog(&self) -> Option<Element<'_, Self::Message>> {
        self.confirm_dialog
            .as_ref()
            .map(dialogs::view_confirm_dialog)
    }

    fn subscription(&self) -> Subscription<Self::Message> {
        let poll_ms = self.config.clamped_poll_ms();
        Subscription::batch([
            iced::time::every(Duration::from_millis(poll_ms)).map(|_| Message::Tick),
            self.core
                .watch_config::<GuiConfig>(CONFIG_ID)
                .map(|update| Message::ConfigChanged(update.config)),
        ])
    }

    fn update(&mut self, message: Self::Message) -> Task<Self::Message> {
        match message {
            Message::Tick | Message::RefreshNow => return self.spawn_snapshot_fetch(),
            Message::SnapshotLoaded(snap) => {
                self.history.record(&snap);
                self.custom_draft.prune_matching(&snap.custom_attributes);
                self.snapshot = *snap;
            }
            Message::NavigateTo(page) => {
                let target = self
                    .nav_model
                    .iter()
                    .find(|&entity| self.nav_model.data::<Page>(entity) == Some(&page));
                if let Some(id) = target {
                    self.nav_model.activate(id);
                    return self.update_title();
                }
            }
            Message::SetPowerMode(mode) => {
                return self.dispatch_action(
                    PendingAction::PowerMode,
                    IpcRequest::SetPowerMode { mode },
                    false,
                );
            }
            Message::SetBatteryMode(mode) => {
                return self.dispatch_action(
                    PendingAction::BatteryMode,
                    IpcRequest::SetBatteryMode { mode },
                    false,
                );
            }
            Message::RequestGpuMode(mode) => {
                if mode.requires_reboot(self.snapshot.gpu_mode.current) {
                    self.confirm_dialog = Some(ConfirmDialog::GpuReboot { mode });
                } else {
                    return self.dispatch_action(
                        PendingAction::GpuMode,
                        IpcRequest::SetGpuMode { mode },
                        false,
                    );
                }
            }
            Message::SetToggle(kind, enabled) => {
                return self.dispatch_action(
                    PendingAction::Toggle(kind),
                    IpcRequest::SetToggle { kind, enabled },
                    false,
                );
            }
            Message::SetCustomDraft(name, value) => {
                if let Some(attr) = self
                    .snapshot
                    .custom_attributes
                    .iter()
                    .find(|a| a.name == name)
                    .cloned()
                {
                    self.custom_draft.set(&attr, value);
                }
            }
            Message::DiscardCustomDraft => {
                self.custom_draft.clear();
            }
            Message::ResetCustomDefaults => {
                self.custom_draft
                    .stage_defaults(&self.snapshot.custom_attributes);
            }
            Message::ApplyCustomLimits => {
                let changes = self
                    .custom_draft
                    .dirty_changes(&self.snapshot.custom_attributes);
                if changes.is_empty() || self.pending.contains(&PendingAction::CustomApply) {
                    return Task::none();
                }
                self.pending.insert(PendingAction::CustomApply);
                let client = self.client.clone();
                return cosmic::task::future(async move {
                    let result = client.apply_custom_attributes(changes).await;
                    let snapshot = Box::new(client.fetch_snapshot().await);
                    Message::ActionFinished {
                        key: PendingAction::CustomApply,
                        result,
                        snapshot,
                        close_drawer_on_ok: false,
                    }
                });
            }
            Message::ToggleAutomationRule(id, enabled) => {
                return self.dispatch_action(
                    PendingAction::Rule(id.clone()),
                    IpcRequest::SetAutomationRuleEnabled { id, enabled },
                    false,
                );
            }
            Message::RunAutomationRule(id) => {
                return self.dispatch_action(
                    PendingAction::Rule(id.clone()),
                    IpcRequest::TriggerAutomationRule { id },
                    false,
                );
            }
            Message::AddPresetRule(rule) => {
                let id = rule.id.clone();
                return self.dispatch_action(
                    PendingAction::Rule(id),
                    IpcRequest::UpsertAutomationRule { rule },
                    false,
                );
            }
            Message::OpenNewRuleDrawer => {
                let default_attr = self
                    .snapshot
                    .custom_attributes
                    .iter()
                    .find(|a| a.writable)
                    .map(|a| a.name.clone());
                self.rule_draft = Some(RuleDraft::new_rule(default_attr));
                self.set_show_context(true);
            }
            Message::OpenEditRuleDrawer(id) => {
                if let Some(rule) = self
                    .snapshot
                    .automation_rules
                    .iter()
                    .find(|r| r.id == id)
                    .cloned()
                {
                    self.rule_draft = Some(RuleDraft::from_rule(&rule));
                    self.set_show_context(true);
                }
            }
            Message::CloseContextDrawer => {
                self.set_show_context(false);
            }
            Message::RuleDraft(msg) => {
                return self.handle_rule_draft(msg);
            }
            Message::RequestDeleteRule { id, name } => {
                self.confirm_dialog = Some(ConfirmDialog::DeleteRule { id, name });
            }
            Message::ConfirmDialogCancel => {
                self.confirm_dialog = None;
            }
            Message::ConfirmDialogAccept => {
                let Some(dialog) = self.confirm_dialog.take() else {
                    return Task::none();
                };
                match dialog {
                    ConfirmDialog::GpuReboot { mode } => {
                        return self.dispatch_action(
                            PendingAction::GpuMode,
                            IpcRequest::SetGpuMode { mode },
                            false,
                        );
                    }
                    ConfirmDialog::DeleteRule { id, .. } => {
                        return self.dispatch_action(
                            PendingAction::Rule(id.clone()),
                            IpcRequest::DeleteAutomationRule { id },
                            false,
                        );
                    }
                }
            }
            Message::ActionFinished {
                key,
                result,
                snapshot,
                close_drawer_on_ok,
            } => {
                self.pending.remove(&key);
                self.history.record(&snapshot);
                if matches!(key, PendingAction::CustomApply) && result.is_ok() {
                    self.custom_draft.clear();
                } else {
                    self.custom_draft
                        .prune_matching(&snapshot.custom_attributes);
                }
                self.snapshot = *snapshot;

                match result {
                    Ok(outcome) => {
                        if outcome.requires_reboot {
                            self.reboot_required_banner = true;
                        }
                        if close_drawer_on_ok {
                            self.set_show_context(false);
                        }
                        return self.push_toast(outcome.message);
                    }
                    Err(err) => {
                        return self.push_toast(format!("Error: {err}"));
                    }
                }
            }
            Message::DismissRebootBanner => {
                self.reboot_required_banner = false;
            }
            Message::CloseToast(id) => {
                self.toasts.remove(id);
            }
            Message::ConfigChanged(next) => {
                let theme_changed = self.config.theme_mode != next.theme_mode;
                self.config = next;
                if theme_changed {
                    return cosmic::command::set_theme(self.config.theme_mode.to_cosmic_theme());
                }
            }
            Message::SetThemeMode(idx) => {
                let mode = theme_mode_from_index(idx);
                if let Some(handler) = &self.config_handler {
                    if let Err(err) = self.config.set_theme_mode(handler, mode) {
                        tracing::warn!("Could not save theme_mode: {err}");
                        self.config.theme_mode = mode;
                    }
                } else {
                    self.config.theme_mode = mode;
                }
                return cosmic::command::set_theme(mode.to_cosmic_theme());
            }
            Message::SetPollIntervalMs(ms) => {
                let clamped = ms.clamp(500, 10_000);
                if let Some(handler) = &self.config_handler {
                    if let Err(err) = self.config.set_poll_interval_ms(handler, clamped) {
                        tracing::warn!("Could not save poll_interval_ms: {err}");
                        self.config.poll_interval_ms = clamped;
                    }
                } else {
                    self.config.poll_interval_ms = clamped;
                }
            }
            Message::SetAppletClosedPollMs(ms) => {
                let clamped = ms.clamp(1500, 30_000);
                if let Some(handler) = &self.config_handler {
                    if let Err(err) = self.config.set_applet_closed_poll_ms(handler, clamped) {
                        tracing::warn!("Could not save applet_closed_poll_ms: {err}");
                        self.config.applet_closed_poll_ms = clamped;
                    }
                } else {
                    self.config.applet_closed_poll_ms = clamped;
                }
            }
            Message::UpdateAppletDisplay(update) => {
                self.config
                    .apply_applet_display(self.config_handler.as_ref(), update);
            }
        }

        Task::none()
    }

    fn view(&self) -> Element<'_, Self::Message> {
        let spacing = theme::spacing();
        let active_page = self
            .nav_model
            .active_data::<Page>()
            .copied()
            .unwrap_or(Page::Dashboard);

        let page_view: Element<'_, Message> = match active_page {
            Page::Dashboard => pages::dashboard::view(&self.snapshot, &self.history, &self.pending),
            Page::PowerCustom => {
                pages::power_custom::view(&self.snapshot, &self.custom_draft, &self.pending)
            }
            Page::Hardware => pages::hardware::view(&self.snapshot, &self.pending),
            Page::Automation => pages::automation::view(&self.snapshot, &self.pending),
            Page::System => pages::system::view(&self.snapshot, &self.config, &self.socket_path),
        };

        let mut stack = widget::column::with_capacity(4)
            .spacing(spacing.space_s)
            .width(Length::Fill);

        if !self.snapshot.daemon_connected {
            stack = stack.push(widget::warning(
                "legiond is not connected. Start legiond to apply hardware changes and run automation rules.",
            ));
        }

        if self.reboot_required_banner {
            stack = stack.push(
                widget::warning(
                    "GPU working mode changed. Reboot your system for the new GPU routing to take effect.",
                )
                .on_close(Message::DismissRebootBanner),
            );
        }

        stack = stack.push(page_view);

        let centered = widget::container(
            widget::container(stack)
                .max_width(980.0)
                .width(Length::Fill)
                .padding([spacing.space_m, spacing.space_l]),
        )
        .width(Length::Fill)
        .align_x(Alignment::Center);

        let scrollable = widget::scrollable(centered)
            .width(Length::Fill)
            .height(Length::Fill);

        widget::toaster(&self.toasts, scrollable)
    }
}

impl LegionApp {
    fn update_title(&mut self) -> Task<Message> {
        let page_title = self
            .nav_model
            .active_data::<Page>()
            .map(|p| p.title())
            .unwrap_or("Legion Toolkit");
        self.set_header_title(page_title.to_string());
        let window_title = format!("{page_title} - Legion Toolkit");
        if let Some(id) = self.core.main_window_id() {
            self.set_window_title(window_title, id)
        } else {
            Task::none()
        }
    }

    fn spawn_snapshot_fetch(&self) -> Task<Message> {
        let client = self.client.clone();
        cosmic::task::future(async move {
            let snap = client.fetch_snapshot().await;
            Message::SnapshotLoaded(Box::new(snap))
        })
    }

    fn dispatch_action(
        &mut self,
        key: PendingAction,
        request: IpcRequest,
        close_drawer_on_ok: bool,
    ) -> Task<Message> {
        if self.pending.contains(&key) {
            return Task::none();
        }
        self.pending.insert(key.clone());
        let client = self.client.clone();
        cosmic::task::future(async move {
            let result = client.execute(request).await;
            let snapshot = Box::new(client.fetch_snapshot().await);
            Message::ActionFinished {
                key,
                result,
                snapshot,
                close_drawer_on_ok,
            }
        })
    }

    fn push_toast(&mut self, message: impl Into<String>) -> Task<Message> {
        self.toasts
            .push(Toast::new(message))
            .map(cosmic::Action::App)
    }

    fn handle_rule_draft(&mut self, msg: RuleDraftMessage) -> Task<Message> {
        match msg {
            RuleDraftMessage::Cancel => {
                self.set_show_context(false);
                return Task::none();
            }
            RuleDraftMessage::Save => {
                let existing_ids: Vec<String> = self
                    .snapshot
                    .automation_rules
                    .iter()
                    .map(|r| r.id.clone())
                    .collect();
                let Some(draft) = self.rule_draft.as_mut() else {
                    return Task::none();
                };
                match draft.build_rule(&existing_ids) {
                    Ok(rule) => {
                        draft.validation_error = None;
                        let key = PendingAction::Rule(
                            draft
                                .original_id
                                .clone()
                                .unwrap_or_else(|| "__new__".into()),
                        );
                        return self.dispatch_action(
                            key,
                            IpcRequest::UpsertAutomationRule { rule },
                            true,
                        );
                    }
                    Err(err) => {
                        draft.validation_error = Some(err);
                        return Task::none();
                    }
                }
            }
            _ => {}
        }

        let Some(draft) = self.rule_draft.as_mut() else {
            return Task::none();
        };
        draft.validation_error = None;

        match msg {
            RuleDraftMessage::SetName(v) => draft.name = v,
            RuleDraftMessage::SetEnabled(v) => draft.enabled = v,
            RuleDraftMessage::SelectTriggerKind(idx) => {
                draft.trigger_kind = TriggerKindDraft::from_index(idx);
            }
            RuleDraftMessage::SetBatteryPercent(v) => draft.battery_percent = v,
            RuleDraftMessage::SetProcessName(v) => draft.process_name = v,
            RuleDraftMessage::SetStartHour(v) => draft.start_hour = v,
            RuleDraftMessage::SetStartMinute(v) => draft.start_minute = v,
            RuleDraftMessage::SetEndHour(v) => draft.end_hour = v,
            RuleDraftMessage::SetEndMinute(v) => draft.end_minute = v,
            RuleDraftMessage::AddAction => {
                let mut action = ActionDraft::default();
                if let Some(attr) = self.snapshot.custom_attributes.iter().find(|a| a.writable) {
                    action.attr_name = attr.name.clone();
                }
                draft.actions.push(action);
            }
            RuleDraftMessage::RemoveAction(idx) => {
                if draft.actions.len() > 1 && idx < draft.actions.len() {
                    draft.actions.remove(idx);
                }
            }
            RuleDraftMessage::SelectActionKind(idx, sel) => {
                if let Some(action) = draft.actions.get_mut(idx) {
                    action.kind = ActionKindDraft::from_index(sel);
                }
            }
            RuleDraftMessage::SetActionPowerMode(idx, sel) => {
                if let Some(action) = draft.actions.get_mut(idx)
                    && let Some(&mode) = POWER_MODES_ALL.get(sel)
                {
                    action.power_mode = mode;
                }
            }
            RuleDraftMessage::SetActionBatteryMode(idx, sel) => {
                if let Some(action) = draft.actions.get_mut(idx)
                    && let Some(&mode) = BATTERY_MODES_ALL.get(sel)
                {
                    action.battery_mode = mode;
                }
            }
            RuleDraftMessage::SetActionToggleKind(idx, sel) => {
                if let Some(action) = draft.actions.get_mut(idx)
                    && let Some(&kind) = TOGGLE_KINDS_ALL.get(sel)
                {
                    action.toggle_kind = kind;
                }
            }
            RuleDraftMessage::SetActionToggleEnabled(idx, enabled) => {
                if let Some(action) = draft.actions.get_mut(idx) {
                    action.toggle_enabled = enabled;
                }
            }
            RuleDraftMessage::SetActionAttrName(idx, name) => {
                if let Some(action) = draft.actions.get_mut(idx) {
                    action.attr_name = name;
                }
            }
            RuleDraftMessage::SetActionAttrValue(idx, val) => {
                if let Some(action) = draft.actions.get_mut(idx) {
                    action.attr_value = val;
                }
            }
            RuleDraftMessage::Save | RuleDraftMessage::Cancel => {}
        }

        Task::none()
    }
}
