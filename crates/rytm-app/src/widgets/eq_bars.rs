use iced::mouse;
use iced::widget::canvas::{self, Canvas, Geometry, Path};
use iced::window;
use iced::{Color, Element, Length, Point, Rectangle, Renderer, Size, Theme};
use std::time::Instant;

/// Compact animated 3-bar audio equalizer visualizer shown next to the currently playing track.
/// When real FFT levels are provided, bars react directly to live bass / mid / treble energy,
/// stay flat low in quiet intros/outros (`sum <= 0.03`), and smoothly settle on pause.
pub struct EqBars {
    phase: f32,
    playing: bool,
    animated: bool,
    color: Color,
    size: f32,
    levels: Option<[f32; 3]>,
}

impl EqBars {
    pub fn new(phase: f32, playing: bool, color: Color, size: f32) -> Self {
        Self {
            phase,
            playing,
            animated: true,
            color,
            size,
            levels: None,
        }
    }

    pub fn with_levels(mut self, levels: [f32; 3]) -> Self {
        self.levels = Some(levels);
        self
    }

    pub fn animated(mut self, animated: bool) -> Self {
        self.animated = animated;
        self
    }

    fn target_heights(&self) -> [f32; 3] {
        const REST_PAUSED: [f32; 3] = [0.24, 0.34, 0.20];
        const REST_SILENT: [f32; 3] = [0.16, 0.16, 0.16];

        if !self.animated {
            return REST_PAUSED;
        }
        if !self.playing {
            return REST_PAUSED;
        }
        if let Some(lv) = self.levels {
            if lv[0] + lv[1] + lv[2] > 0.03 {
                [
                    (lv[0] * 1.15).clamp(0.16, 1.0),
                    (lv[1] * 1.25).clamp(0.16, 1.0),
                    (lv[2] * 1.35).clamp(0.16, 1.0),
                ]
            } else {
                REST_SILENT
            }
        } else {
            [
                ((self.phase * 7.2).sin() * 0.35 + 0.58).clamp(0.20, 0.96),
                ((self.phase * 9.1 + 1.8).sin() * 0.40 + 0.56).clamp(0.22, 0.98),
                ((self.phase * 6.4 + 3.4).sin() * 0.34 + 0.52).clamp(0.18, 0.90),
            ]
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

#[derive(Default)]
pub struct EqBarsState {
    heights: [f32; 3],
    initialized: bool,
    last_update: Option<Instant>,
}

impl<Message> canvas::Program<Message> for EqBars {
    type State = EqBarsState;

    fn update(
        &self,
        state: &mut Self::State,
        event: &canvas::Event,
        _bounds: Rectangle,
        _cursor: mouse::Cursor,
    ) -> Option<canvas::Action<Message>> {
        if let canvas::Event::Window(window::Event::RedrawRequested(now)) = event {
            let target = self.target_heights();
            if !self.animated || !state.initialized {
                state.heights = target;
                state.initialized = true;
                state.last_update = Some(*now);
                return None;
            }
            let dt = state
                .last_update
                .map(|prev| now.duration_since(prev).as_secs_f32())
                .unwrap_or(1.0 / 60.0)
                .clamp(0.001, 0.05);
            state.last_update = Some(*now);

            let mut still_settling = false;
            for i in 0..3 {
                let diff = target[i] - state.heights[i];
                let rate = if diff > 0.0 { 24.0 } else { 12.0 };
                let k = 1.0 - (-rate * dt).exp();
                state.heights[i] = (state.heights[i] + diff * k).clamp(0.14, 1.0);
                if (target[i] - state.heights[i]).abs() > 0.008 {
                    still_settling = true;
                } else {
                    state.heights[i] = target[i];
                }
            }
            if still_settling {
                return Some(canvas::Action::request_redraw());
            }
        }
        None
    }

    fn draw(
        &self,
        state: &Self::State,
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
        let heights = if state.initialized && self.animated {
            state.heights
        } else {
            self.target_heights()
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
