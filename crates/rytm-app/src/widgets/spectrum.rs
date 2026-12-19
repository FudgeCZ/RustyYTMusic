use iced::mouse;
use iced::widget::canvas::{self, Canvas, Geometry, Path};
use iced::{Color, Element, Length, Point, Rectangle, Renderer, Size, Theme};
use rytm_audio::SPECTRUM_BANDS;

/// Sleek 24-band real-time FFT spectrum strip rendered beneath the Now Playing cover art.
/// Uses the active Material 3 album accent with luminous top tips and gentle peak-hold caps.
pub struct SpectrumStrip {
    bands: [f32; SPECTRUM_BANDS],
    peaks: [f32; SPECTRUM_BANDS],
    accent: Color,
    playing: bool,
    width: f32,
    height: f32,
}

impl SpectrumStrip {
    pub fn new(
        bands: [f32; SPECTRUM_BANDS],
        peaks: [f32; SPECTRUM_BANDS],
        accent: Color,
        playing: bool,
        width: f32,
        height: f32,
    ) -> Self {
        Self {
            bands,
            peaks,
            accent,
            playing,
            width,
            height,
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

impl<Message> canvas::Program<Message> for SpectrumStrip {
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
        let n = SPECTRUM_BANDS as f32;
        let gap = 5.0_f32;
        let bar_w = ((w - gap * (n - 1.0)) / n).max(3.0);
        let tip_color = Color::from_rgb(
            (self.accent.r * 0.45 + 0.55).clamp(0.0, 1.0),
            (self.accent.g * 0.45 + 0.55).clamp(0.0, 1.0),
            (self.accent.b * 0.45 + 0.55).clamp(0.0, 1.0),
        );

        for i in 0..SPECTRUM_BANDS {
            let level = self.bands[i].clamp(0.0, 1.0);
            let peak = self.peaks[i].clamp(0.0, 1.0);
            let x = i as f32 * (bar_w + gap);

            // Subtle floor pill so the visualizer feels intentional even during quiet passages.
            let min_h = 3.0;
            let bar_h = (level * (h - 5.0)).max(min_h);
            let y = h - bar_h;

            let alpha = if self.playing {
                (0.28 + level * 0.68).clamp(0.24, 0.96)
            } else {
                0.18
            };
            let body_color = Color {
                r: self.accent.r + (tip_color.r - self.accent.r) * (level * 0.55),
                g: self.accent.g + (tip_color.g - self.accent.g) * (level * 0.55),
                b: self.accent.b + (tip_color.b - self.accent.b) * (level * 0.55),
                a: alpha,
            };

            let bar = Path::rounded_rectangle(
                Point::new(x, y),
                Size::new(bar_w, bar_h),
                (bar_w * 0.5).into(),
            );
            frame.fill(&bar, body_color);

            // Crisp floating peak-hold tick cap when audio is lively.
            if peak > 0.08 {
                let peak_y = (h - peak * (h - 5.0) - 3.5).max(0.0);
                if peak_y + 2.0 < y {
                    let cap = Path::rounded_rectangle(
                        Point::new(x, peak_y),
                        Size::new(bar_w, 2.2),
                        1.1.into(),
                    );
                    frame.fill(
                        &cap,
                        Color {
                            a: (0.45 + peak * 0.5).clamp(0.3, 0.95),
                            ..tip_color
                        },
                    );
                }
            }
        }

        vec![frame.into_geometry()]
    }
}
