use iced::alignment;
use iced::mouse;
use iced::widget::canvas::{self, Canvas, Geometry, Path, Stroke, Text};
use iced::{Color, Element, Length, Point, Rectangle, Renderer, Size, Theme};
use rytm_core::format_duration_ms;

/// Interactive Spotify-style horizontal seekbar / volume slider rendered cleanly on an Iced Canvas.
/// Optionally displays a floating timestamp preview pill above the cursor while hovering/scrubbing.
pub struct SeekBar<Message> {
    progress: f32, // 0.0 ..= 1.0
    accent: Color,
    track_bg: Color,
    height: f32,
    duration_ms: Option<u64>,
    on_seek: Box<dyn Fn(f32) -> Message>,
}

impl<Message> SeekBar<Message> {
    pub fn new(
        progress: f32,
        accent: Color,
        height: f32,
        on_seek: impl Fn(f32) -> Message + 'static,
    ) -> Self {
        Self {
            progress: progress.clamp(0.0, 1.0),
            accent,
            track_bg: Color::from_rgba(1.0, 1.0, 1.0, 0.22),
            height,
            duration_ms: None,
            on_seek: Box::new(on_seek),
        }
    }

    pub fn with_duration(mut self, duration_ms: u64) -> Self {
        if duration_ms > 0 {
            self.duration_ms = Some(duration_ms);
        }
        self
    }

    pub fn view(self) -> Element<'static, Message>
    where
        Message: 'static,
    {
        let h = self.height;
        Canvas::new(self)
            .width(Length::Fill)
            .height(Length::Fixed(h))
            .into()
    }
}

#[derive(Default)]
pub struct SeekBarState {
    dragging: bool,
    hovered: bool,
    drag_ratio: f32,
}

impl<Message> canvas::Program<Message> for SeekBar<Message> {
    type State = SeekBarState;

    fn update(
        &self,
        state: &mut Self::State,
        event: &canvas::Event,
        bounds: Rectangle,
        cursor: mouse::Cursor,
    ) -> Option<canvas::Action<Message>> {
        let over = cursor.is_over(bounds);
        state.hovered = over;

        let ratio_from = |pos: Point| -> f32 {
            if bounds.width <= 1.0 {
                0.0
            } else {
                ((pos.x - bounds.x) / bounds.width).clamp(0.0, 1.0)
            }
        };

        match event {
            canvas::Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)) => {
                if let Some(pos) = cursor.position_in(bounds) {
                    let r = (pos.x / bounds.width.max(1.0)).clamp(0.0, 1.0);
                    state.dragging = true;
                    state.drag_ratio = r;
                    return Some(canvas::Action::publish((self.on_seek)(r)).and_capture());
                }
            }
            canvas::Event::Mouse(mouse::Event::CursorMoved { position }) => {
                if state.dragging {
                    let r = ratio_from(*position);
                    state.drag_ratio = r;
                    return Some(canvas::Action::publish((self.on_seek)(r)).and_capture());
                }
            }
            canvas::Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left)) => {
                if state.dragging {
                    state.dragging = false;
                    return Some(
                        canvas::Action::publish((self.on_seek)(state.drag_ratio)).and_capture(),
                    );
                }
            }
            _ => {}
        }
        None
    }

    fn draw(
        &self,
        state: &Self::State,
        renderer: &Renderer,
        _theme: &Theme,
        bounds: Rectangle,
        cursor: mouse::Cursor,
    ) -> Vec<Geometry> {
        let mut frame = canvas::Frame::new(renderer, bounds.size());
        let active = state.dragging || cursor.is_over(bounds);
        let ratio = if state.dragging {
            state.drag_ratio
        } else {
            self.progress
        };

        let bar_h = if active { 5.0 } else { 3.5 };
        let y = (bounds.height - bar_h) * 0.5;
        let fill_w = (bounds.width * ratio).clamp(0.0, bounds.width);

        // Background track
        let bg = Path::rounded_rectangle(
            Point::new(0.0, y),
            Size::new(bounds.width, bar_h),
            (bar_h * 0.5).into(),
        );
        frame.fill(&bg, self.track_bg);

        // Filled progress
        if fill_w > 0.5 {
            let fg = Path::rounded_rectangle(
                Point::new(0.0, y),
                Size::new(fill_w, bar_h),
                (bar_h * 0.5).into(),
            );
            frame.fill(&fg, self.accent);
        }

        // Thumb knob + subtle glow halo on hover/drag
        if active {
            let cx = fill_w.clamp(6.0, (bounds.width - 6.0).max(6.0));
            let halo = Path::circle(Point::new(cx, bounds.height * 0.5), 9.5);
            frame.fill(
                &halo,
                Color {
                    a: 0.22,
                    ..self.accent
                },
            );
            let knob = Path::circle(Point::new(cx, bounds.height * 0.5), 5.8);
            frame.fill(&knob, Color::WHITE);
            frame.stroke(
                &knob,
                Stroke::default().with_color(self.accent).with_width(1.6),
            );
        }

        // Hover / scrub preview timestamp pill when duration is known
        if active {
            if let Some(dur) = self.duration_ms {
                let hover_ratio = if state.dragging {
                    Some(state.drag_ratio)
                } else {
                    cursor.position_in(bounds).map(|p| {
                        (p.x / bounds.width.max(1.0)).clamp(0.0, 1.0)
                    })
                };
                if let Some(hr) = hover_ratio {
                    let ms = (dur as f64 * hr as f64).round() as u64;
                    let label = format_duration_ms(ms);
                    let pill_w = (label.len() as f32 * 6.8 + 12.0).max(40.0);
                    let pill_h = 18.0;
                    let px = (bounds.width * hr - pill_w * 0.5)
                        .clamp(0.0, (bounds.width - pill_w).max(0.0));
                    let py = (y - pill_h - 6.0).max(-pill_h - 2.0);
                    let pill = Path::rounded_rectangle(
                        Point::new(px, py),
                        Size::new(pill_w, pill_h),
                        9.0.into(),
                    );
                    frame.fill(&pill, Color::from_rgba(0.08, 0.08, 0.11, 0.94));
                    frame.stroke(
                        &pill,
                        Stroke::default()
                            .with_color(Color::from_rgba(1.0, 1.0, 1.0, 0.16))
                            .with_width(1.0),
                    );
                    frame.fill_text(Text {
                        content: label,
                        position: Point::new(px + pill_w * 0.5, py + pill_h * 0.5),
                        color: Color::WHITE,
                        size: 10.5.into(),
                        align_x: alignment::Horizontal::Center.into(),
                        align_y: alignment::Vertical::Center,
                        ..Text::default()
                    });
                }
            }
        }

        vec![frame.into_geometry()]
    }

    fn mouse_interaction(
        &self,
        state: &Self::State,
        bounds: Rectangle,
        cursor: mouse::Cursor,
    ) -> mouse::Interaction {
        if state.dragging || cursor.is_over(bounds) {
            mouse::Interaction::Pointer
        } else {
            mouse::Interaction::default()
        }
    }
}
