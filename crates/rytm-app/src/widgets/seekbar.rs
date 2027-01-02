use iced::alignment;
use iced::mouse;
use iced::widget::canvas::{self, Canvas, Geometry, Path, Stroke, Text, gradient};
use iced::{Color, Element, Length, Point, Rectangle, Renderer, Size, Theme};
use rytm_core::format_duration_ms;
use std::time::{Duration, Instant};

const DRAG_EMIT_INTERVAL: Duration = Duration::from_millis(83); // ~12 Hz live drag seek throttling

/// Interactive Spotify/YouTube-style horizontal seekbar rendered cleanly on an Iced Canvas.
/// Supports:
/// - Smooth contiguous preload/buffer bar (`0..buffered_ratio`) with feathered shimmer while loading
/// - Subtle playhead glow pulse while playing
/// - Hover / scrub preview timestamp pill
/// - Optional bipolar mode (fills from 50% center tick outward, e.g. Global Sync Offset)
/// - Reduced-motion `.animated(false)` support
pub struct SeekBar<Message> {
    progress: f32, // 0.0 ..= 1.0
    buffered: f32, // 0.0 ..= 1.0 contiguous preload bar
    phase: f32,
    playing: bool,
    animated: bool,
    bipolar: bool,
    focused: bool,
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
            animated: true,
            bipolar: false,
            focused: false,
            accent,
            track_bg: Color::from_rgba(1.0, 1.0, 1.0, 0.28),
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

    pub fn animated(mut self, animated: bool) -> Self {
        self.animated = animated;
        self
    }

    pub fn bipolar(mut self, bipolar: bool) -> Self {
        self.bipolar = bipolar;
        self
    }

    pub fn focused(mut self, focused: bool) -> Self {
        self.focused = focused;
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
    last_emit: Option<Instant>,
    last_emitted_ratio: f32,
}

fn shimmer_bell(x: f32, center: f32, half_w: f32, peak: f32) -> f32 {
    if half_w <= 1e-4 {
        return 0.0;
    }
    let t = (1.0 - (x - center).abs() / half_w).clamp(0.0, 1.0);
    peak * t * t * (3.0 - 2.0 * t)
}

fn build_buffer_shimmer_gradient(
    buf_w: f32,
    y: f32,
    center: f32,
    half_w: f32,
    peak: f32,
) -> gradient::Linear {
    let w = buf_w.max(1.0);
    let mut grad = gradient::Linear::new(Point::new(0.0, y), Point::new(w, y));
    let mut candidates = [
        0.0_f32,
        ((center - half_w) / w).clamp(0.0, 1.0),
        ((center - half_w * 0.45) / w).clamp(0.0, 1.0),
        (center / w).clamp(0.0, 1.0),
        ((center + half_w * 0.45) / w).clamp(0.0, 1.0),
        ((center + half_w) / w).clamp(0.0, 1.0),
        1.0_f32,
    ];
    candidates.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));

    let mut prev = -1.0_f32;
    let mut count = 0usize;
    for off in candidates {
        if count >= 7 {
            break;
        }
        if off - prev > 0.002 || (off == 1.0 && prev < 0.999) {
            let a = shimmer_bell(off * w, center, half_w, peak);
            grad = grad.add_stop(off, Color::from_rgba(1.0, 1.0, 1.0, a));
            prev = off;
            count += 1;
        }
    }
    if count < 2 {
        grad = grad
            .add_stop(0.0, Color::from_rgba(1.0, 1.0, 1.0, shimmer_bell(0.0, center, half_w, peak)))
            .add_stop(1.0, Color::from_rgba(1.0, 1.0, 1.0, shimmer_bell(w, center, half_w, peak)));
    }
    grad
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
                    state.last_emit = Some(Instant::now());
                    state.last_emitted_ratio = r;
                    return Some(canvas::Action::publish((self.on_seek)(r)).and_capture());
                }
            }
            canvas::Event::Mouse(mouse::Event::CursorMoved { position }) => {
                if state.dragging {
                    let r = ratio_from(*position);
                    state.drag_ratio = r;
                    let now = Instant::now();
                    let due = state
                        .last_emit
                        .map(|t| now.duration_since(t) >= DRAG_EMIT_INTERVAL)
                        .unwrap_or(true);
                    if due && (r - state.last_emitted_ratio).abs() > 0.001 {
                        state.last_emit = Some(now);
                        state.last_emitted_ratio = r;
                        return Some(canvas::Action::publish((self.on_seek)(r)).and_capture());
                    }
                    return Some(canvas::Action::request_redraw().and_capture());
                }
            }
            canvas::Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left)) => {
                if state.dragging {
                    state.dragging = false;
                    state.last_emit = None;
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

        let show_pill = active && !self.bipolar && self.duration_ms.is_some() && bounds.height >= 13.5;
        let short_with_pill = show_pill && bounds.height < 26.0;

        let bar_h: f32 = if short_with_pill {
            if bounds.height >= 17.0 {
                3.5_f32
            } else {
                3.0_f32
            }
        } else if active {
            5.2_f32
        } else {
            3.8_f32
        }
        .min(bounds.height.max(2.0));

        let y = if short_with_pill {
            (bounds.height - bar_h - 0.5).max(0.0)
        } else {
            (bounds.height - bar_h) * 0.5
        };
        let track_mid_y = y + bar_h * 0.5;
        let fill_w = (bounds.width * ratio).clamp(0.0, bounds.width);

        // Background track (WCAG 1.4.11 visibility)
        let bg = Path::rounded_rectangle(
            Point::new(0.0, y),
            Size::new(bounds.width, bar_h),
            (bar_h * 0.5).into(),
        );
        frame.fill(&bg, self.track_bg);

        if self.bipolar {
            let mid_x = bounds.width * 0.5;
            let seg_x = mid_x.min(fill_w);
            let seg_w = (fill_w - mid_x).abs();
            if seg_w > 0.5 {
                let fg = Path::rounded_rectangle(
                    Point::new(seg_x, y),
                    Size::new(seg_w, bar_h),
                    (bar_h * 0.5).into(),
                );
                frame.fill(&fg, self.accent);
            }
            // Crisp 50% center tick mark
            let tick_h = (bar_h + 6.0).min(bounds.height);
            let tick_y = (track_mid_y - tick_h * 0.5).clamp(0.0, (bounds.height - tick_h).max(0.0));
            let tick = Path::rounded_rectangle(
                Point::new((mid_x - 0.75).max(0.0), tick_y),
                Size::new(1.5, tick_h),
                0.75.into(),
            );
            frame.fill(&tick, Color::from_rgba(1.0, 1.0, 1.0, 0.48));
        } else {
            let buf_ratio = self.buffered.max(ratio).clamp(0.0, 1.0);
            let buf_w = (bounds.width * buf_ratio).clamp(0.0, bounds.width);

            // Contiguous YouTube-style preload / buffer bar
            if buf_w > 0.5 {
                let buf_bar = Path::rounded_rectangle(
                    Point::new(0.0, y),
                    Size::new(buf_w, bar_h),
                    (bar_h * 0.5).into(),
                );
                let buf_alpha = if self.buffered >= 0.995 { 0.32 } else { 0.40 };
                frame.fill(&buf_bar, Color::from_rgba(1.0, 1.0, 1.0, buf_alpha));

                // Smooth feathered shimmer glint sweeping cleanly across the buffered bar
                if self.animated && self.buffered > 0.01 && self.buffered < 0.995 {
                    let half_w = (bounds.width * 0.14).clamp(24.0, 84.0).min(buf_w * 0.85).max(8.0);
                    let sweep = (self.phase * 0.78).rem_euclid(1.0);
                    let center = -half_w + sweep * (buf_w + half_w * 2.0);
                    let peak = 0.28 + 0.14 * (self.phase * 3.6).sin().abs();
                    let grad = build_buffer_shimmer_gradient(buf_w, y, center, half_w, peak);
                    frame.fill(&buf_bar, grad);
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
        }

        // Unified knob center clamped cleanly inside bounds so `cx` never jumps on hover at track start/end.
        let max_r_vert = track_mid_y.min(bounds.height - track_mid_y).max(2.0);
        let knob_r = if short_with_pill {
            (bar_h * 0.72).min(max_r_vert)
        } else {
            6.0_f32.min((bounds.height * 0.45).max(3.0))
        };
        let halo_r = 10.0_f32.min(max_r_vert.max(knob_r));
        let half_w = bounds.width * 0.5;
        let c_min = knob_r.min(half_w);
        let c_max = (bounds.width - knob_r).max(c_min);
        let cx = fill_w.clamp(c_min, c_max);

        // Subtle playhead breathing glow while playing (disabled under reduced motion)
        if !self.bipolar && self.animated && self.playing && !active && fill_w > 2.0 {
            let pulse = (self.phase * 3.1).sin() * 0.5 + 0.5;
            let glow_r = (4.5 + pulse * 3.2).min(max_r_vert);
            let glow_a = 0.14 + pulse * 0.14;
            frame.fill(
                &Path::circle(Point::new(cx, track_mid_y), glow_r),
                Color {
                    a: glow_a,
                    ..self.accent
                },
            );
        }

        // Resting indicator dot for bipolar sliders so center offset stays readable
        if self.bipolar && !active {
            let dot_r = (knob_r * 0.78).max(3.5);
            let dot = Path::circle(Point::new(cx, track_mid_y), dot_r);
            frame.fill(&dot, Color::WHITE);
            frame.stroke(
                &dot,
                Stroke::default().with_color(self.accent).with_width(1.2),
            );
        }

        // Thumb knob + subtle glow halo on hover/drag/focus
        if active || self.focused {
            if halo_r > knob_r + 0.5 {
                let halo = Path::circle(Point::new(cx, track_mid_y), halo_r);
                frame.fill(
                    &halo,
                    Color {
                        a: 0.24,
                        ..self.accent
                    },
                );
            }
            let knob = Path::circle(Point::new(cx, track_mid_y), knob_r);
            frame.fill(&knob, Color::WHITE);
            frame.stroke(
                &knob,
                Stroke::default().with_color(self.accent).with_width(1.5),
            );
        }

        // Subtle keyboard focus ring when caller passes `.focused(true)`
        if self.focused && bounds.width > 4.0 && bounds.height > 4.0 {
            let ring = Path::rounded_rectangle(
                Point::new(0.75, 0.75),
                Size::new((bounds.width - 1.5).max(1.0), (bounds.height - 1.5).max(1.0)),
                ((bounds.height - 1.5) * 0.5).min(6.0).into(),
            );
            frame.stroke(
                &ring,
                Stroke::default()
                    .with_color(Color {
                        a: 0.72,
                        ..self.accent
                    })
                    .with_width(1.5),
            );
        }

        // Hover / scrub preview timestamp pill strictly inside bounds without covering the track line
        if show_pill {
            if let Some(dur) = self.duration_ms {
                let hover_ratio = if state.dragging {
                    Some(state.drag_ratio)
                } else {
                    cursor
                        .position_in(bounds)
                        .map(|p| (p.x / bounds.width.max(1.0)).clamp(0.0, 1.0))
                };
                if let Some(hr) = hover_ratio {
                    let ms = (dur as f64 * hr as f64).round() as u64;
                    let label = format_duration_ms(ms);
                    let font_sz = if short_with_pill {
                        if bounds.height >= 17.0 {
                            9.5
                        } else {
                            8.5
                        }
                    } else {
                        10.5
                    };
                    let pill_h = if short_with_pill {
                        (y - 1.0).clamp(9.0, 12.5)
                    } else {
                        16.0_f32.min((y - 3.0).max(12.0))
                    };
                    let pill_w = (label.len() as f32 * (font_sz * 0.64) + 10.0).max(34.0);
                    let hx = bounds.width * hr;
                    let px = (hx - pill_w * 0.5).clamp(0.0, (bounds.width - pill_w).max(0.0));
                    let py = if short_with_pill {
                        0.0
                    } else {
                        (y - pill_h - 4.0).max(0.0)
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
                            .with_color(Color::from_rgba(1.0, 1.0, 1.0, 0.18))
                            .with_width(1.0),
                    );
                    frame.fill_text(Text {
                        content: label,
                        position: Point::new(px + pill_w * 0.5, py + pill_h * 0.5),
                        color: Color::WHITE,
                        size: font_sz.into(),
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
