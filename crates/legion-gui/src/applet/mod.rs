pub mod format;
pub mod popup;

use crate::applet::format::{format_panel_readout, format_tooltip};
use crate::client::{ActionOutcome, AsyncToolkitClient};
use crate::config::{APPLET_APP_ID, AppletDisplayUpdate, CONFIG_ID, GuiConfig};
use crate::status_colors::{STATUS_MUTED, power_mode_color};
use crate::widgets::color_dot;
use cosmic::app::{Core, Task};
use cosmic::cosmic_config;
use cosmic::iced::core::window;
use cosmic::iced::window::Id;
use cosmic::iced::{Alignment, Length, Rectangle, Subscription};
use cosmic::surface::action::{app_popup, destroy_popup};
use cosmic::{Element, executor, iced, theme, widget};
use legion_core::{BatteryMode, HardwareSnapshot, IpcRequest, PowerMode, ToggleKind};
use std::process::Command;
use std::time::Duration;

pub const SYMBOLIC_ICON_SVG: &[u8] = include_bytes!("../../assets/legion-toolkit-symbolic.svg");

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum AppletPopupView {
    #[default]
    Controls,
    Customize,
}

#[derive(Debug, Clone)]
pub enum AppletMessage {
    Tick,
    SnapshotLoaded(Box<HardwareSnapshot>),
    ConfigChanged(GuiConfig),
    PopupClosed(Id),
    Surface(cosmic::surface::Action<AppletMessage>),
    SetPowerMode(PowerMode),
    SetBatteryMode(BatteryMode),
    SetToggle(ToggleKind, bool),
    SetPopupView(AppletPopupView),
    UpdateDisplay(AppletDisplayUpdate),
    ActionFinished {
        result: Result<ActionOutcome, String>,
        snapshot: Box<HardwareSnapshot>,
    },
    OpenMainWindow,
}

pub struct LegionApplet {
    pub(crate) core: Core,
    pub(crate) popup: Option<Id>,
    pub(crate) popup_view: AppletPopupView,
    pub(crate) client: AsyncToolkitClient,
    pub(crate) snapshot: HardwareSnapshot,
    pub(crate) config: GuiConfig,
    pub(crate) config_handler: Option<cosmic_config::Config>,
    pub(crate) busy: bool,
    pub(crate) status_message: Option<String>,
}

pub fn run() -> cosmic::iced::Result {
    cosmic::applet::run::<LegionApplet>(())
}

impl cosmic::Application for LegionApplet {
    type Executor = executor::Default;
    type Flags = ();
    type Message = AppletMessage;
    const APP_ID: &'static str = APPLET_APP_ID;

    fn core(&self) -> &Core {
        &self.core
    }

    fn core_mut(&mut self) -> &mut Core {
        &mut self.core
    }

    fn init(core: Core, _flags: Self::Flags) -> (Self, Task<Self::Message>) {
        let (config, config_handler) = GuiConfig::load();
        let client = AsyncToolkitClient::default();
        let applet = Self {
            core,
            popup: None,
            popup_view: AppletPopupView::Controls,
            client,
            snapshot: HardwareSnapshot::default(),
            config,
            config_handler,
            busy: false,
            status_message: None,
        };
        let task = applet.spawn_snapshot_fetch();
        (applet, task)
    }

    fn on_close_requested(&self, id: window::Id) -> Option<Self::Message> {
        Some(AppletMessage::PopupClosed(id))
    }

    fn subscription(&self) -> Subscription<Self::Message> {
        let poll_ms = if self.popup.is_some() {
            self.config.clamped_poll_ms()
        } else {
            self.config.clamped_applet_closed_poll_ms()
        };

        Subscription::batch([
            iced::time::every(Duration::from_millis(poll_ms)).map(|_| AppletMessage::Tick),
            self.core
                .watch_config::<GuiConfig>(CONFIG_ID)
                .map(|update| AppletMessage::ConfigChanged(update.config)),
        ])
    }

    fn update(&mut self, message: Self::Message) -> Task<Self::Message> {
        match message {
            AppletMessage::Tick => return self.spawn_snapshot_fetch(),
            AppletMessage::SnapshotLoaded(snap) => {
                self.snapshot = *snap;
            }
            AppletMessage::ConfigChanged(next) => {
                self.config = next;
            }
            AppletMessage::PopupClosed(id) => {
                if self.popup == Some(id) {
                    self.popup = None;
                    self.popup_view = AppletPopupView::Controls;
                    self.status_message = None;
                }
            }
            AppletMessage::Surface(action) => {
                let opening = self.popup.is_none();
                let surface_task = cosmic::task::message(cosmic::Action::Surface(action));
                if opening {
                    self.popup_view = AppletPopupView::Controls;
                    return Task::batch([surface_task, self.spawn_snapshot_fetch()]);
                }
                return surface_task;
            }
            AppletMessage::SetPowerMode(mode) => {
                return self.dispatch_action(IpcRequest::SetPowerMode { mode });
            }
            AppletMessage::SetBatteryMode(mode) => {
                return self.dispatch_action(IpcRequest::SetBatteryMode { mode });
            }
            AppletMessage::SetToggle(kind, enabled) => {
                return self.dispatch_action(IpcRequest::SetToggle { kind, enabled });
            }
            AppletMessage::SetPopupView(view) => {
                self.popup_view = view;
            }
            AppletMessage::UpdateDisplay(update) => {
                self.config
                    .apply_applet_display(self.config_handler.as_ref(), update);
            }
            AppletMessage::ActionFinished { result, snapshot } => {
                self.busy = false;
                self.snapshot = *snapshot;
                self.status_message = result.err();
            }
            AppletMessage::OpenMainWindow => {
                launch_main_window();
                if let Some(id) = self.popup.take() {
                    self.popup_view = AppletPopupView::Controls;
                    return cosmic::task::message(cosmic::Action::Surface(destroy_popup(id)));
                }
            }
        }
        Task::none()
    }

    fn view(&self) -> Element<'_, Self::Message> {
        let have_popup = self.popup;
        let icon_size = self.core.applet.suggested_size(true);
        let icon_handle = widget::icon::from_svg_bytes(SYMBOLIC_ICON_SVG).symbolic(true);
        let display = &self.config.applet_display;
        let horizontal = self.core.applet.is_horizontal();
        let readout = if horizontal {
            format_panel_readout(&self.snapshot, display)
        } else {
            None
        };
        let show_dot = display.show_power_mode_dot;
        let show_icon = display.effectively_shows_icon(readout.is_some());
        let dot_color = self
            .snapshot
            .power_mode
            .map(power_mode_color)
            .unwrap_or(STATUS_MUTED);

        let button = if show_icon && !show_dot && readout.is_none() {
            self.core.applet.icon_button_from_handle(icon_handle)
        } else if horizontal {
            let (major_pad, minor_pad) = self.core.applet.suggested_padding(true);
            let mut row = widget::row::with_capacity(3)
                .spacing(5)
                .align_y(Alignment::Center);

            if show_icon {
                row = row.push(
                    widget::icon(icon_handle)
                        .width(Length::Fixed(f32::from(icon_size.0)))
                        .height(Length::Fixed(f32::from(icon_size.1))),
                );
            }
            if show_dot {
                row = row.push(color_dot(dot_color, 8.0));
            }
            if let Some(label) = readout {
                row = row.push(self.core.applet.text(label));
            }

            widget::button::custom(
                widget::layer_container(row)
                    .center_y(Length::Fixed(f32::from(icon_size.1 + 2 * minor_pad))),
            )
            .padding([0, major_pad])
            .class(theme::Button::AppletIcon)
        } else {
            let (major_pad, minor_pad) = self.core.applet.suggested_padding(true);
            let mut col = widget::column::with_capacity(2)
                .spacing(4)
                .align_x(Alignment::Center);

            if show_icon {
                col = col.push(
                    widget::icon(icon_handle)
                        .width(Length::Fixed(f32::from(icon_size.0)))
                        .height(Length::Fixed(f32::from(icon_size.1))),
                );
            }
            if show_dot {
                col = col.push(color_dot(dot_color, 8.0));
            }

            widget::button::custom(
                widget::layer_container(col)
                    .center_x(Length::Fixed(f32::from(icon_size.0 + 2 * minor_pad))),
            )
            .padding([major_pad, 0])
            .class(theme::Button::AppletIcon)
        };

        let button = button.on_press_with_rectangle(move |offset, bounds| {
            if let Some(id) = have_popup {
                AppletMessage::Surface(destroy_popup(id))
            } else {
                AppletMessage::Surface(app_popup::<LegionApplet>(
                    |_| Default::default(),
                    move |state: &mut LegionApplet| {
                        let new_id = Id::unique();
                        state.popup = Some(new_id);
                        state.popup_view = AppletPopupView::Controls;
                        let mut popup_settings = state.core.applet.get_popup_settings(
                            state.core.main_window_id().unwrap_or(Id::RESERVED),
                            new_id,
                            None,
                            None,
                            None,
                        );
                        popup_settings.positioner.anchor_rect = Rectangle {
                            x: (bounds.x - offset.x) as i32,
                            y: (bounds.y - offset.y) as i32,
                            width: bounds.width as i32,
                            height: bounds.height as i32,
                        };
                        popup_settings
                    },
                    Some(Box::new(|state: &LegionApplet| {
                        popup::view_popup(state).map(cosmic::Action::App)
                    })),
                ))
            }
        });

        let tooltip_text = format_tooltip(&self.snapshot, display);
        let tooltip = self.core.applet.applet_tooltip::<AppletMessage>(
            button,
            tooltip_text,
            self.popup.is_some(),
            AppletMessage::Surface,
            None,
        );

        self.core.applet.autosize_window(tooltip).into()
    }

    fn view_window(&self, _id: Id) -> Element<'_, Self::Message> {
        widget::text::body("Legion Toolkit").into()
    }

    fn style(&self) -> Option<cosmic::iced::theme::Style> {
        Some(cosmic::applet::style())
    }
}

impl LegionApplet {
    fn spawn_snapshot_fetch(&self) -> Task<AppletMessage> {
        let client = self.client.clone();
        cosmic::task::future(async move {
            let snap = client.fetch_snapshot().await;
            AppletMessage::SnapshotLoaded(Box::new(snap))
        })
    }

    fn dispatch_action(&mut self, request: IpcRequest) -> Task<AppletMessage> {
        if self.busy {
            return Task::none();
        }
        self.busy = true;
        let client = self.client.clone();
        cosmic::task::future(async move {
            let result = client.execute(request).await;
            let snapshot = Box::new(client.fetch_snapshot().await);
            AppletMessage::ActionFinished { result, snapshot }
        })
    }
}

fn launch_main_window() {
    if let Ok(exe) = std::env::current_exe()
        && let Some(dir) = exe.parent()
    {
        let sibling = dir.join("legion-toolkit");
        if sibling.is_file() && Command::new(&sibling).spawn().is_ok() {
            return;
        }
    }
    let _ = Command::new("legion-toolkit").spawn();
}
