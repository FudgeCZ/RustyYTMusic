use iced::mouse;
use iced::widget::canvas::{self, Canvas, Geometry, Path};
use iced::{Color, Element, Length, Point, Rectangle, Renderer, Theme};

/// Apple Music-style drifting multi-blob album-color mesh backdrop rendered purely on GPU
/// using multi-stop radial gradients (zero noise, zero CPU blur cost).
pub struct MeshBackdrop {
    base_color: Color,
    phase: f32,
    intensity: f32,
    bass_energy: f32,
}

impl MeshBackdrop {
    pub fn new(base_color: Color, phase: f32, intensity: f32, bass_energy: f32) -> Self {
        Self {
            base_color,
            phase,
            intensity: intensity.clamp(0.0, 1.0),
            bass_energy: bass_energy.clamp(0.0, 1.0),
        }
    }

    pub fn view<Message: 'static>(self) -> Element<'static, Message> {
        Canvas::new(self)
            .width(Length::Fill)
            .height(Length::Fill)
            .into()
    }
}

/// Soft bass-reactive radial glow halo drawn directly behind album artwork.
pub struct BassAura {
    color: Color,
    size: f32,
    bass_energy: f32,
    intensity: f32,
}

impl BassAura {
    pub fn new(color: Color, size: f32, bass_energy: f32, intensity: f32) -> Self {
        Self {
            color,
            size,
            bass_energy: bass_energy.clamp(0.0, 1.0),
            intensity: intensity.clamp(0.0, 1.0),
        }
    }

    pub fn view<Message: 'static>(self) -> Element<'static, Message> {
        let s = self.size;
        Canvas::new(self)
            .width(Length::Fixed(s))
            .height(Length::Fixed(s))
            .into()
    }
}

/// Draws a buttery-smooth Gaussian-falloff glow orb using stacked translucent circles
/// (GPU-accelerated, zero speckles, resolution-independent on Iced 0.14 Canvas).
fn draw_soft_orb(frame: &mut canvas::Frame, center: Point, radius: f32, color: Color, peak_alpha: f32) {
    let target = peak_alpha.clamp(0.0, 0.65);
    if target <= 0.004 || radius <= 2.0 {
        return;
    }
    const LAYERS: usize = 20;
    // Cumulative alpha at center ≈ 1 - (1 - a)^LAYERS; solve conservatively so outer falloff is soft.
    let per_layer_base = (1.0 - (1.0 - target).powf(1.0 / LAYERS as f32)).clamp(0.002, 0.09);
    for i in 0..LAYERS {
        let frac = i as f32 / (LAYERS - 1) as f32; // 0.0 = outer edge, 1.0 = tight core
        let r = radius * (1.0 - frac * 0.84);
        let bell = 0.55 + 0.90 * frac;
        let alpha = (per_layer_base * bell).clamp(0.002, 0.085);
        frame.fill(&Path::circle(center, r), Color { a: alpha, ..color });
    }
}
fn shift_hue(c: Color, deg: f32, sat_boost: f32, val_scale: f32) -> Color {
    let max = c.r.max(c.g).max(c.b);
    let min = c.r.min(c.g).min(c.b);
    let delta = max - min;

    let mut h = if delta < 1e-4 {
        0.0
    } else if (max - c.r).abs() < 1e-4 {
        ((c.g - c.b) / delta).rem_euclid(6.0)
    } else if (max - c.g).abs() < 1e-4 {
        (c.b - c.r) / delta + 2.0
    } else {
        (c.r - c.g) / delta + 4.0
    };
    h = (h * 60.0 + deg).rem_euclid(360.0);

    let s = if max < 1e-4 {
        0.35
    } else {
        (delta / max * sat_boost).clamp(0.28, 0.92)
    };
    let v = (max * val_scale).clamp(0.28, 0.95);

    let sector = (h / 60.0).floor() as i32;
    let f = h / 60.0 - sector as f32;
    let p = v * (1.0 - s);
    let q = v * (1.0 - s * f);
    let t = v * (1.0 - s * (1.0 - f));
    let (r, g, b) = match sector {
        0 => (v, t, p),
        1 => (q, v, p),
        2 => (p, v, t),
        3 => (p, q, v),
        4 => (t, p, v),
        _ => (v, p, q),
    };
    Color::from_rgb(r, g, b)
}

impl<Message> canvas::Program<Message> for MeshBackdrop {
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
        let min_dim = w.min(h).max(120.0);
        let max_dim = w.max(h).max(200.0);
        let p = self.phase;
        let boost = 1.0 + self.bass_energy * 0.42;
        let alpha_scale = self.intensity * (0.28 + self.bass_energy * 0.14);

        let c_main = shift_hue(self.base_color, 0.0, 1.25, 1.15);
        let c_warm = shift_hue(self.base_color, 42.0, 1.35, 1.05);
        let c_cool = shift_hue(self.base_color, -48.0, 1.20, 0.95);
        let c_comp = shift_hue(self.base_color, 138.0, 0.92, 0.80);

        let orbs: [(Point, f32, Color, f32); 4] = [
            (
                Point::new(
                    w * (0.24 + 0.16 * (p * 0.23).sin()),
                    h * (0.34 + 0.18 * (p * 0.19).cos()),
                ),
                max_dim * 0.54 * boost,
                c_main,
                alpha_scale * 1.15,
            ),
            (
                Point::new(
                    w * (0.76 + 0.15 * (p * 0.17 + 1.4).cos()),
                    h * (0.28 + 0.19 * (p * 0.27 + 0.8).sin()),
                ),
                max_dim * 0.48 * (1.0 + self.bass_energy * 0.28),
                c_warm,
                alpha_scale * 0.92,
            ),
            (
                Point::new(
                    w * (0.64 + 0.20 * (p * 0.21 + 3.1).sin()),
                    h * (0.76 + 0.14 * (p * 0.15 + 2.2).cos()),
                ),
                max_dim * 0.50 * (1.0 + self.bass_energy * 0.34),
                c_cool,
                alpha_scale * 0.88,
            ),
            (
                Point::new(
                    w * (0.34 + 0.18 * (p * 0.13 + 4.7).cos()),
                    h * (0.78 + 0.14 * (p * 0.24 + 1.1).sin()),
                ),
                min_dim * 0.62 * boost,
                c_comp,
                alpha_scale * 0.58,
            ),
        ];

        for (center, radius, color, a) in orbs {
            draw_soft_orb(&mut frame, center, radius, color, a.clamp(0.0, 0.52));
        }

        vec![frame.into_geometry()]
    }
}

impl<Message> canvas::Program<Message> for BassAura {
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
        let cx = bounds.width * 0.5;
        let cy = bounds.height * 0.5;
        let max_r = bounds.width.min(bounds.height) * 0.5;
        let pulse_r = max_r * (0.82 + self.bass_energy * 0.18);
        let alpha = (self.intensity * (0.14 + self.bass_energy * 0.36)).clamp(0.0, 0.52);

        if alpha > 0.004 {
            let vivid = shift_hue(self.color, 0.0, 1.32, 1.25);
            draw_soft_orb(&mut frame, Point::new(cx, cy), pulse_r, vivid, alpha);
        }

        vec![frame.into_geometry()]
    }
}
