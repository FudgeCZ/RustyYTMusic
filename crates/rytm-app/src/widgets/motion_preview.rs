use iced::alignment;
use iced::mouse;
use iced::widget::canvas::{self, Canvas, Geometry, Path, Stroke, Text};
use iced::{Color, Element, Length, Point, Rectangle, Renderer, Size, Theme};
use rytm_core::MotionPreset;

/// Live animated visual preview for Settings → Animations showing 3 mini demos side by side
/// using the currently selected [`MotionPreset`] physics (`Crisp`, `Snappy`, or `Lush`):
/// 1. Sheet Slide (Now Playing rise & settle)
/// 2. Preload Buffer & Shimmer Timeline
/// 3. Spring Dot & Heart Pulse micro-interaction
pub struct MotionPreview {
    preset: MotionPreset,
    accent: Color,
    /// `0.0 ..= 1.0` looping cycle time
    t: f32,
}

impl MotionPreview {
    pub fn new(preset: MotionPreset, accent: Color, t: f32) -> Self {
        Self {
            preset,
            accent,
            t: t.rem_euclid(1.0),
        }
    }

    pub fn view<Message: 'static>(self) -> Element<'static, Message> {
        Canvas::new(self)
            .width(Length::Fill)
            .height(Length::Fixed(92.0))
            .into()
    }
}

fn ease_out_preset(t: f32, preset: MotionPreset) -> f32 {
    let x = t.clamp(0.0, 1.0);
    match preset {
        MotionPreset::Crisp => 1.0 - (1.0 - x).powi(4),
        MotionPreset::Snappy => 1.0 - (1.0 - x).powi(3),
        MotionPreset::Lush => {
            // Smooth gentle curve with subtle spring overshoot
            let c1 = 1.25_f32;
            let c3 = c1 + 1.0;
            (1.0 + c3 * (x - 1.0).powi(3) + c1 * (x - 1.0).powi(2)).clamp(0.0, 1.12)
        }
    }
}

impl<Message> canvas::Program<Message> for MotionPreview {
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
        let gap = 12.0;
        let card_w = ((w - gap * 2.0) / 3.0).max(80.0);
        let speed = self.preset.speed_mult();
        let cyc = (self.t * speed).rem_euclid(1.0);
        // Active phase (0..0.55), hold (0.55..0.82), return (0.82..1.0)
        let local = if cyc < 0.55 {
            ease_out_preset(cyc / 0.55, self.preset)
        } else if cyc < 0.82 {
            1.0
        } else {
            1.0 - ((cyc - 0.82) / 0.18).clamp(0.0, 1.0)
        };

        let draw_cell = |frame: &mut canvas::Frame, idx: usize, title: &str| {
            let x = idx as f32 * (card_w + gap);
            let bg = Path::rounded_rectangle(Point::new(x, 0.0), Size::new(card_w, h), 10.0.into());
            frame.fill(&bg, Color::from_rgba(1.0, 1.0, 1.0, 0.04));
            frame.stroke(
                &bg,
                Stroke::default()
                    .with_color(Color::from_rgba(1.0, 1.0, 1.0, 0.08))
                    .with_width(1.0),
            );
            frame.fill_text(Text {
                content: title.to_string(),
                position: Point::new(x + card_w * 0.5, h - 10.0),
                color: Color::from_rgba(1.0, 1.0, 1.0, 0.52),
                size: 10.0.into(),
                align_x: alignment::Horizontal::Center.into(),
                align_y: alignment::Vertical::Bottom.into(),
                ..Text::default()
            });
            x
        };

        // ---- 1. Sheet Slide (Now Playing Open / Close) ----
        let x0 = draw_cell(&mut frame, 0, "Sheet Open / Close");
        let box_w = (card_w - 28.0).max(40.0);
        let bx = x0 + (card_w - box_w) * 0.5;
        let frame_rect = Path::rounded_rectangle(Point::new(bx, 12.0), Size::new(box_w, 50.0), 7.0.into());
        frame.fill(&frame_rect, Color::from_rgba(0.0, 0.0, 0.0, 0.35));
        let rise = (1.0 - local.clamp(0.0, 1.08)) * 26.0;
        let sheet_y = (18.0 + rise).clamp(13.0, 44.0);
        let sheet_h = (60.0 - sheet_y).max(10.0);
        let sheet = Path::rounded_rectangle(Point::new(bx + 4.0, sheet_y), Size::new(box_w - 8.0, sheet_h), 6.0.into());
        let alpha = (0.35 + local.clamp(0.0, 1.0) * 0.55).clamp(0.2, 0.92);
        frame.fill(&sheet, Color { a: alpha, ..self.accent });
        // Mini album art square inside rising sheet
        if sheet_h > 18.0 {
            let sq = Path::rounded_rectangle(Point::new(bx + 9.0, sheet_y + 6.0), Size::new(16.0, 16.0), 3.0.into());
            frame.fill(&sq, Color::from_rgba(1.0, 1.0, 1.0, 0.85 * alpha));
        }

        // ---- 2. Contiguous Preload Buffer & Progress Bar ----
        let x1 = draw_cell(&mut frame, 1, "Preload Buffer Bar");
        let bar_w = (card_w - 28.0).max(40.0);
        let bar_x = x1 + (card_w - bar_w) * 0.5;
        let bar_y = 35.0;
        let track = Path::rounded_rectangle(Point::new(bar_x, bar_y), Size::new(bar_w, 5.0), 2.5.into());
        frame.fill(&track, Color::from_rgba(1.0, 1.0, 1.0, 0.14));
        let buf_frac = (self.t * 1.4).min(1.0);
        let buf_w = bar_w * buf_frac;
        if buf_w > 1.0 {
            let b = Path::rounded_rectangle(Point::new(bar_x, bar_y), Size::new(buf_w, 5.0), 2.5.into());
            frame.fill(&b, Color::from_rgba(1.0, 1.0, 1.0, 0.36));
        }
        let play_frac = (self.t * 0.72).min(buf_frac);
        let play_w = bar_w * play_frac;
        if play_w > 1.0 {
            let p = Path::rounded_rectangle(Point::new(bar_x, bar_y), Size::new(play_w, 5.0), 2.5.into());
            frame.fill(&p, self.accent);
            frame.fill(
                &Path::circle(Point::new(bar_x + play_w, bar_y + 2.5), 5.0),
                Color::WHITE,
            );
        }

        // ---- 3. Spring Dot & Pulse Micro-Interaction ----
        let x2 = draw_cell(&mut frame, 2, "Spring & Pulse");
        let track_l = x2 + 22.0;
        let track_r = x2 + card_w - 22.0;
        let rail_y = 37.0;
        frame.fill(
            &Path::rounded_rectangle(Point::new(track_l, rail_y - 1.5), Size::new((track_r - track_l).max(10.0), 3.0), 1.5.into()),
            Color::from_rgba(1.0, 1.0, 1.0, 0.12),
        );
        let dot_x = track_l + (track_r - track_l) * local;
        let pulse_r = 11.0 + (self.t * std::f32::consts::TAU * 2.0).sin().abs() * 4.5;
        frame.fill(
            &Path::circle(Point::new(dot_x, rail_y), pulse_r),
            Color { a: 0.24, ..self.accent },
        );
        frame.fill(&Path::circle(Point::new(dot_x, rail_y), 7.5), self.accent);
        frame.fill(&Path::circle(Point::new(dot_x, rail_y), 3.5), Color::WHITE);

        vec![frame.into_geometry()]
    }
}
