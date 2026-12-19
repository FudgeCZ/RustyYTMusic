use iced::mouse;
use iced::widget::canvas::{self, Canvas, Geometry, Path};
use iced::{Color, Element, Length, Point, Rectangle, Renderer, Size, Theme};

/// Compact animated 3-bar audio equalizer visualizer shown next to the currently playing track.
/// When real FFT levels are provided, bars react directly to live bass / mid / treble energy.
pub struct EqBars {
    phase: f32,
    playing: bool,
    color: Color,
    size: f32,
    levels: Option<[f32; 3]>,
}

impl EqBars {
    pub fn new(phase: f32, playing: bool, color: Color, size: f32) -> Self {
        Self {
            phase,
            playing,
            color,
            size,
            levels: None,
        }
    }

    pub fn with_levels(mut self, levels: [f32; 3]) -> Self {
        self.levels = Some(levels);
        self
    }

    pub fn view<Message: 'static>(self) -> Element<'static, Message> {
        let s = self.size;
        Canvas::new(self)
            .width(Length::Fixed(s))
            .height(Length::Fixed(s))
            .into()
    }
}

impl<Message> canvas::Program<Message> for EqBars {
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
        let bar_w = (w * 0.21).max(2.0);
        let gap = (w - bar_w * 3.0) * 0.5;

        let heights: [f32; 3] = if self.playing {
            if let Some(lv) = self.levels {
                if lv[0] + lv[1] + lv[2] > 0.03 {
                    [
                        (lv[0] * 1.15).clamp(0.16, 1.0),
                        (lv[1] * 1.25).clamp(0.16, 1.0),
                        (lv[2] * 1.35).clamp(0.16, 1.0),
                    ]
                } else {
                    [
                        ((self.phase * 7.2).sin() * 0.35 + 0.58).clamp(0.20, 0.96),
                        ((self.phase * 9.1 + 1.8).sin() * 0.40 + 0.56).clamp(0.22, 0.98),
                        ((self.phase * 6.4 + 3.4).sin() * 0.34 + 0.52).clamp(0.18, 0.90),
                    ]
                }
            } else {
                [
                    ((self.phase * 7.2).sin() * 0.35 + 0.58).clamp(0.20, 0.96),
                    ((self.phase * 9.1 + 1.8).sin() * 0.40 + 0.56).clamp(0.22, 0.98),
                    ((self.phase * 6.4 + 3.4).sin() * 0.34 + 0.52).clamp(0.18, 0.90),
                ]
            }
        } else {
            [0.32, 0.52, 0.26]
        };

        for (i, frac) in heights.iter().enumerate() {
            let bh = (h * frac).max(2.5);
            let x = i as f32 * (bar_w + gap);
            let y = h - bh;
            let bar = Path::rounded_rectangle(
                Point::new(x, y),
                Size::new(bar_w, bh),
                (bar_w * 0.5).into(),
            );
            frame.fill(&bar, self.color);
        }

        vec![frame.into_geometry()]
    }
}
