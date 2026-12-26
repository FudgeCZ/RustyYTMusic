use iced::mouse;
use iced::widget::canvas::{self, Canvas, Geometry, Path};
use iced::{Color, Element, Length, Point, Rectangle, Renderer, Size, Theme};

/// Smooth animated skeleton shimmer placeholder shown while album cover artwork loads.
pub struct ShimmerBox {
    width: f32,
    height: f32,
    radius: f32,
    phase: f32,
}

impl ShimmerBox {
    pub fn new(width: f32, height: f32, radius: f32, phase: f32) -> Self {
        Self {
            width,
            height,
            radius,
            phase,
        }
    }

    pub fn view<Message: 'static>(self) -> Element<'static, Message> {
        let w = self.width;
        let h = self.height;
        Canvas::new(self)
            .width(Length::Fixed(w))
            .height(Length::Fixed(h))
            .into()
    }
}

impl<Message> canvas::Program<Message> for ShimmerBox {
    type State = ();

    fn draw(
        &self,
        _state: &Self::State,
        renderer: &Renderer,
        _theme: &Theme,
        bounds: Rectangle,
        _cursor: mouse::Cursor,
    ) -> Vec<Geometry> {
        let mut frame = canvas::Frame::new(renderer, bounds.size());
        let w = bounds.width;
        let h = bounds.height;

        let base = Path::rounded_rectangle(Point::ORIGIN, Size::new(w, h), self.radius.into());
        frame.fill(&base, Color::from_rgba(1.0, 1.0, 1.0, 0.055));

        // Gentle breathing shimmer glow wave
        let pulse = ((self.phase * 1.9).sin() * 0.5 + 0.5).clamp(0.0, 1.0);
        let sheen = Path::rounded_rectangle(
            Point::ORIGIN,
            Size::new(w, h),
            self.radius.into(),
        );
        frame.fill(
            &sheen,
            Color::from_rgba(1.0, 1.0, 1.0, 0.015 + pulse * 0.045),
        );

        // Subtle sweeping vertical highlight stripe clipped gently within card padding
        let band_w = (w * 0.34).max(24.0);
        let sweep_t = (self.phase * 0.65).fract();
        let x = -band_w + sweep_t * (w + band_w * 2.0);
        let clamped_x = x.max(2.0);
        let clamped_w = ((x + band_w).min(w - 2.0) - clamped_x).max(0.0);
        if clamped_w > 2.0 {
            let stripe = Path::rounded_rectangle(
                Point::new(clamped_x, 2.0),
                Size::new(clamped_w, (h - 4.0).max(1.0)),
                self.radius.min(clamped_w * 0.5).into(),
            );
            frame.fill(&stripe, Color::from_rgba(1.0, 1.0, 1.0, 0.035));
        }

        // Subtle inner vinyl ring hint (only on roughly square artwork placeholders)
        if h >= 56.0 && (w / h.max(1.0)) <= 2.2 {
            let center = Point::new(w * 0.5, h * 0.5);
            let ring = Path::circle(center, (w.min(h) * 0.16).max(8.0));
            frame.fill(&ring, Color::from_rgba(1.0, 1.0, 1.0, 0.03));
            let dot = Path::circle(center, (w.min(h) * 0.05).max(3.0));
            frame.fill(&dot, Color::from_rgba(0.0, 0.0, 0.0, 0.25));
        }

        vec![frame.into_geometry()]
    }
}
