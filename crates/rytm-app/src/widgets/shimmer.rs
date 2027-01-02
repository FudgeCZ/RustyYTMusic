use iced::mouse;
use iced::widget::canvas::{self, Canvas, Geometry, Path, gradient};
use iced::{Color, Element, Length, Point, Rectangle, Renderer, Size, Theme};

/// Smooth animated skeleton shimmer placeholder shown while album cover artwork loads.
pub struct ShimmerBox {
    width: f32,
    height: f32,
    radius: f32,
    phase: f32,
    animated: bool,
}

impl ShimmerBox {
    pub fn new(width: f32, height: f32, radius: f32, phase: f32) -> Self {
        Self {
            width,
            height,
            radius,
            phase,
            animated: true,
        }
    }

    pub fn animated(mut self, animated: bool) -> Self {
        self.animated = animated;
        self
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

        if self.animated {
            // Position-derived phase offset so grids ripple as a fluid wave instead of lockstep.
            let local_phase = self.phase + bounds.x * 0.0022 + bounds.y * 0.0011;

            // Gentle breathing sheen modulated per card
            let pulse = ((local_phase * 1.7).sin() * 0.5 + 0.5).clamp(0.0, 1.0);
            frame.fill(
                &base,
                Color::from_rgba(1.0, 1.0, 1.0, 0.008 + pulse * 0.024),
            );

            // Feathered diagonal highlight sweeping seamlessly inside the card's rounded bounds
            let band_half = (w.max(h) * 0.36).max(28.0);
            let tilt_y = band_half * 0.38;
            let travel = w + h * 0.38 + band_half * 2.0;
            let sweep_t = (local_phase * 0.62).rem_euclid(1.0);
            let cx = -band_half + sweep_t * travel - h * 0.19;
            let cy = h * 0.5;
            let grad = gradient::Linear::new(
                Point::new(cx - band_half, cy - tilt_y),
                Point::new(cx + band_half, cy + tilt_y),
            )
            .add_stop(0.0, Color::from_rgba(1.0, 1.0, 1.0, 0.0))
            .add_stop(0.28, Color::from_rgba(1.0, 1.0, 1.0, 0.032))
            .add_stop(0.50, Color::from_rgba(1.0, 1.0, 1.0, 0.095))
            .add_stop(0.72, Color::from_rgba(1.0, 1.0, 1.0, 0.032))
            .add_stop(1.0, Color::from_rgba(1.0, 1.0, 1.0, 0.0));
            frame.fill(&base, grad);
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
