use iced::mouse;
use iced::widget::canvas::{self, Canvas, Geometry, Path, Stroke};
use iced::{Color, Element, Length, Point, Rectangle, Renderer, Size, Theme};

/// Interactive Spotify-style horizontal seekbar / volume slider rendered cleanly on an Iced Canvas.
pub struct SeekBar<Message> {
    progress: f32, // 0.0 ..= 1.0
    accent: Color,
    track_bg: Color,
    height: f32,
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
            on_seek: Box::new(on_seek),
        }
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

        // Thumb knob on hover/drag
        if active {
            let cx = fill_w.clamp(6.0, (bounds.width - 6.0).max(6.0));
            let knob = Path::circle(Point::new(cx, bounds.height * 0.5), 6.0);
            frame.fill(&knob, Color::WHITE);
            frame.stroke(
                &knob,
                Stroke::default().with_color(self.accent).with_width(1.5),
            );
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
