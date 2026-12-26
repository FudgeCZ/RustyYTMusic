use iced::alignment;
use iced::mouse;
use iced::widget::canvas::{self, Canvas, Geometry, Path, Stroke, Text};
use iced::{Color, Element, Length, Point, Rectangle, Renderer, Size, Theme};
use rytm_core::format_duration_ms;

/// Interactive Spotify/YouTube-style horizontal seekbar rendered cleanly on an Iced Canvas.
/// Supports:
/// - Smooth contiguous preload/buffer bar (`0..buffered_ratio`) with animated shimmer while loading
/// - Subtle playhead glow pulse while playing
/// - Hover / scrub preview timestamp pill
pub struct SeekBar<Message> {
    progress: f32, // 0.0 ..= 1.0
    buffered: f32, // 0.0 ..= 1.0 contiguous preload bar
    phase: f32,
    playing: bool,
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
            buffered: 0.0,
            phase: 0.0,
            playing: false,
            accent,
            track_bg: Color::from_rgba(1.0, 1.0, 1.0, 0.16),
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

    pub fn with_buffered(mut self, buffered: f32, phase: f32, playing: bool) -> Self {
        self.buffered = buffered.clamp(0.0, 1.0);
        self.phase = phase;
        self.playing = playing;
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

        let bar_h = if active { 5.5 } else { 3.8 };
        let y = (bounds.height - bar_h) * 0.5;
        let fill_w = (bounds.width * ratio).clamp(0.0, bounds.width);
        let buf_ratio = self.buffered.max(ratio).clamp(0.0, 1.0);
        let buf_w = (bounds.width * buf_ratio).clamp(0.0, bounds.width);

        // Background track
        let bg = Path::rounded_rectangle(
            Point::new(0.0, y),
            Size::new(bounds.width, bar_h),
            (bar_h * 0.5).into(),
        );
        frame.fill(&bg, self.track_bg);

        // Contiguous YouTube-style preload / buffer bar
        if buf_w > 0.5 {
            let buf_bar = Path::rounded_rectangle(
                Point::new(0.0, y),
                Size::new(buf_w, bar_h),
                (bar_h * 0.5).into(),
            );
            let buf_alpha = if self.buffered >= 0.995 { 0.30 } else { 0.38 };
            frame.fill(&buf_bar, Color::from_rgba(1.0, 1.0, 1.0, buf_alpha));

            // Flowing shimmer glint along the buffered edge while song is still preloading!
            if self.buffered > 0.01 && self.buffered < 0.995 {
                let sweep = (self.phase * 1.15).rem_euclid(1.0);
                let shimmer_w = (bounds.width * 0.16).clamp(24.0, 90.0).min(buf_w);
                let sx = (buf_w - shimmer_w) * sweep;
                let shimmer = Path::rounded_rectangle(
                    Point::new(sx, y),
                    Size::new(shimmer_w, bar_h),
                    (bar_h * 0.5).into(),
                );
                let glint = 0.22 + 0.16 * (self.phase * 4.2).sin().abs();
                frame.fill(&shimmer, Color::from_rgba(1.0, 1.0, 1.0, glint));
            }
        }

        // Filled playback progress
        if fill_w > 0.5 {
            let fg = Path::rounded_rectangle(
                Point::new(0.0, y),
                Size::new(fill_w, bar_h),
                (bar_h * 0.5).into(),
            );
            frame.fill(&fg, self.accent);
        }

        // Subtle playhead breathing glow while playing (even when not hovered)
        let knob_r = 6.0_f32.min((bounds.height * 0.45).max(3.0));
        let halo_r = 10.0_f32.min((bounds.height * 0.5).max(knob_r));
        let cx = if fill_w <= 0.5 {
            0.0
        } else {
            fill_w.clamp(knob_r, (bounds.width - knob_r).max(knob_r))
        };
        if self.playing && !active && fill_w > 2.0 {
            let pulse = (self.phase * 3.1).sin() * 0.5 + 0.5;
            let glow_r = (4.5 + pulse * 3.2).min(bounds.height * 0.5);
            let glow_a = 0.14 + pulse * 0.14;
            frame.fill(
                &Path::circle(Point::new(cx, bounds.height * 0.5), glow_r),
                Color {
                    a: glow_a,
                    ..self.accent
                },
            );
        }

        // Thumb knob + subtle glow halo on hover/drag
        if active {
            let draw_cx = cx.clamp(halo_r.min(bounds.width * 0.5), (bounds.width - halo_r).max(halo_r.min(bounds.width * 0.5)));
            let kx = if ratio <= 0.001 {
                knob_r.min(bounds.width * 0.5)
            } else {
                draw_cx
            };
            let halo = Path::circle(Point::new(kx, bounds.height * 0.5), halo_r);
            frame.fill(
                &halo,
                Color {
                    a: 0.26,
                    ..self.accent
                },
            );
            let knob = Path::circle(Point::new(kx, bounds.height * 0.5), knob_r);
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
                    let pill_h = 16.0_f32.min((bounds.height - 2.0).max(12.0));
                    let hx = bounds.width * hr;
                    let (px, py) = if y >= pill_h + 4.0 {
                        (
                            (hx - pill_w * 0.5).clamp(0.0, (bounds.width - pill_w).max(0.0)),
                            y - pill_h - 4.0,
                        )
                    } else {
                        // Keep pill strictly inside narrow seekbars by placing it beside the cursor.
                        let beside = if hx + 14.0 + pill_w <= bounds.width {
                            hx + 14.0
                        } else {
                            (hx - 14.0 - pill_w).max(0.0)
                        };
                        (beside, ((bounds.height - pill_h) * 0.5).max(0.0))
                    };
                    let pill = Path::rounded_rectangle(
                        Point::new(px, py),
                        Size::new(pill_w, pill_h),
                        (pill_h * 0.5).into(),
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
