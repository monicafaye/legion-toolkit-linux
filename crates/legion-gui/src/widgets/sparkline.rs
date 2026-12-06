use cosmic::iced::{Color, Length, Point, Rectangle, mouse};
use cosmic::widget::canvas::{self, Canvas, Frame, Geometry, Path, Stroke};
use cosmic::{Element, Renderer, Theme};

pub struct Sparkline {
    samples: Vec<f32>,
    min_bound: f32,
    max_bound: f32,
    color: Color,
}

impl Sparkline {
    pub fn new(samples: Vec<f32>, min_bound: f32, max_bound: f32, color: Color) -> Self {
        Self {
            samples,
            min_bound,
            max_bound: max_bound.max(min_bound + 1.0),
            color,
        }
    }

    pub fn view<'a, Message: 'a>(self, height: f32) -> Element<'a, Message> {
        Canvas::new(self)
            .width(Length::Fill)
            .height(Length::Fixed(height))
            .into()
    }
}

impl<Message> canvas::Program<Message, Theme, Renderer> for Sparkline {
    type State = ();

    fn draw(
        &self,
        _state: &Self::State,
        renderer: &Renderer,
        theme: &Theme,
        bounds: Rectangle,
        _cursor: mouse::Cursor,
    ) -> Vec<Geometry<Renderer>> {
        let mut frame = Frame::new(renderer, bounds.size());
        let width = bounds.width;
        let height = bounds.height;
        if width <= 2.0 || height <= 2.0 {
            return vec![frame.into_geometry()];
        }

        let cosmic = theme.cosmic();
        let divider: Color = cosmic.primary(theme.transparent).divider.into();
        let baseline = Path::line(
            Point::new(0.0, height - 1.0),
            Point::new(width, height - 1.0),
        );
        frame.stroke(
            &baseline,
            Stroke::default()
                .with_width(1.0)
                .with_color(Color::from_rgba(divider.r, divider.g, divider.b, 0.35)),
        );

        if self.samples.len() < 2 {
            if let Some(&single) = self.samples.first() {
                let norm =
                    ((single - self.min_bound) / (self.max_bound - self.min_bound)).clamp(0.0, 1.0);
                let y = height - 2.0 - norm * (height - 4.0);
                let line = Path::line(Point::new(0.0, y), Point::new(width, y));
                frame.stroke(
                    &line,
                    Stroke::default().with_width(1.8).with_color(self.color),
                );
            }
            return vec![frame.into_geometry()];
        }

        let count = self.samples.len();
        let step_x = width / (count - 1) as f32;
        let range = (self.max_bound - self.min_bound).max(1.0);

        let points: Vec<Point> = self
            .samples
            .iter()
            .enumerate()
            .map(|(idx, &val)| {
                let x = idx as f32 * step_x;
                let norm = ((val - self.min_bound) / range).clamp(0.0, 1.0);
                let y = height - 2.0 - norm * (height - 4.0);
                Point::new(x, y)
            })
            .collect();

        let area = Path::new(|b| {
            b.move_to(Point::new(0.0, height - 1.0));
            for pt in &points {
                b.line_to(*pt);
            }
            b.line_to(Point::new(width, height - 1.0));
            b.close();
        });
        frame.fill(
            &area,
            Color::from_rgba(self.color.r, self.color.g, self.color.b, 0.16),
        );

        let stroke_path = Path::new(|b| {
            if let Some((first, rest)) = points.split_first() {
                b.move_to(*first);
                for pt in rest {
                    b.line_to(*pt);
                }
            }
        });
        frame.stroke(
            &stroke_path,
            Stroke::default().with_width(1.8).with_color(self.color),
        );

        if let Some(&last) = points.last() {
            let dot = Path::circle(last, 2.5);
            frame.fill(&dot, self.color);
        }

        vec![frame.into_geometry()]
    }
}
