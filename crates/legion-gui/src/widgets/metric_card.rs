use crate::widgets::sparkline::Sparkline;
use cosmic::iced::{Alignment, Background, Border, Color, Length};
use cosmic::{Element, Theme, theme, widget};

pub struct MetricCardData {
    pub label: String,
    pub value: String,
    pub subtitle: String,
    pub progress: f32,
    pub samples: Vec<f32>,
    pub min_bound: f32,
    pub max_bound: f32,
    pub accent: Color,
}

pub fn color_dot<'a, Message: 'a>(color: Color, diameter: f32) -> Element<'a, Message> {
    widget::container(widget::space())
        .width(Length::Fixed(diameter))
        .height(Length::Fixed(diameter))
        .class(theme::Container::custom(move |_theme: &Theme| {
            widget::container::Style {
                background: Some(Background::Color(color)),
                border: Border {
                    radius: (diameter / 2.0).into(),
                    ..Default::default()
                },
                ..Default::default()
            }
        }))
        .into()
}

pub fn metric_card<'a, Message: Clone + 'a>(data: MetricCardData) -> Element<'a, Message> {
    let spacing = theme::spacing();

    let header = widget::row::with_capacity(2)
        .push(color_dot(data.accent, 8.0))
        .push(widget::text::caption(data.label))
        .spacing(spacing.space_xxs)
        .align_y(Alignment::Center);

    let bar = widget::progress_bar::linear::Linear::new()
        .girth(6.0)
        .progress(data.progress.clamp(0.0, 1.0))
        .width(Length::Fill);

    let sparkline =
        Sparkline::new(data.samples, data.min_bound, data.max_bound, data.accent).view(34.0);

    let body = widget::column::with_capacity(5)
        .push(header)
        .push(widget::text::title3(data.value))
        .push(bar)
        .push(sparkline)
        .push(widget::text::caption(data.subtitle))
        .spacing(spacing.space_xxs)
        .width(Length::Fill);

    widget::container(body)
        .padding(spacing.space_s)
        .width(Length::Fill)
        .class(theme::Container::Card)
        .into()
}
