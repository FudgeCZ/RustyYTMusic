use iced::advanced::layout::{Limits, Node};
use iced::advanced::renderer;
use iced::advanced::widget::tree::{self, Tree};
use iced::advanced::widget::{Operation, Widget};
use iced::advanced::{Clipboard, Layout, Shell, overlay};
use iced::keyboard;
use iced::mouse;
use iced::window;
use iced::{Element, Event, Length, Point, Rectangle, Renderer, Size, Theme, Vector};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::time::Instant;

static SMOOTH_ENABLED: AtomicBool = AtomicBool::new(true);
static SMOOTH_SPEED_BITS: AtomicU32 = AtomicU32::new(0x3F80_0000); // 1.0f32
static SMOOTH_DAMPING_BITS: AtomicU32 = AtomicU32::new(0x3F80_0000); // 1.0f32

/// Updates live global smooth-scroll preferences without recreating any widget tree.
pub fn configure(enabled: bool, speed: f32, damping: f32) {
    SMOOTH_ENABLED.store(enabled, Ordering::Relaxed);
    SMOOTH_SPEED_BITS.store(speed.clamp(0.4, 2.5).to_bits(), Ordering::Relaxed);
    SMOOTH_DAMPING_BITS.store(damping.clamp(0.4, 2.5).to_bits(), Ordering::Relaxed);
}

/// Axis handled by a [`SmoothScroll`] wrapper.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ScrollAxis {
    Vertical,
    Horizontal,
}

/// Wraps any Iced `scrollable` with buttery VSync-locked exponential-inertia smooth scrolling
/// across mouse wheels and trackpads — zero jumps, works cleanly with nested horizontal carousels.
pub fn smooth_v<'a, Message: 'a>(
    inner: impl Into<Element<'a, Message, Theme, Renderer>>,
) -> Element<'a, Message, Theme, Renderer> {
    Element::new(SmoothScroll::new(inner.into(), ScrollAxis::Vertical))
}

/// Horizontal counterpart of [`smooth_v`] (responds to horizontal wheel and `Shift + Wheel`).
pub fn smooth_h<'a, Message: 'a>(
    inner: impl Into<Element<'a, Message, Theme, Renderer>>,
) -> Element<'a, Message, Theme, Renderer> {
    Element::new(SmoothScroll::new(inner.into(), ScrollAxis::Horizontal))
}

pub struct SmoothScroll<'a, Message> {
    inner: Element<'a, Message, Theme, Renderer>,
    axis: ScrollAxis,
}

impl<'a, Message> SmoothScroll<'a, Message> {
    pub fn new(inner: Element<'a, Message, Theme, Renderer>, axis: ScrollAxis) -> Self {
        Self { inner, axis }
    }
}

/// Converts a mouse wheel or trackpad scroll delta into a normalized volume step
/// (e.g. `+0.05` per wheel line up, `-0.05` per wheel line down) for player-bar volume scrubbing.
#[allow(dead_code)]
pub fn wheel_volume_delta(delta: mouse::ScrollDelta) -> f32 {
    let step = match delta {
        mouse::ScrollDelta::Lines { y, .. } => y * 0.05,
        mouse::ScrollDelta::Pixels { y, .. } => (y / 120.0) * 0.05,
    };
    step.clamp(-0.15, 0.15)
}

#[derive(Debug, Default)]
struct SmoothScrollState {
    rem_x: f32,
    rem_y: f32,
    shift_down: bool,
    last_frame: Option<Instant>,
    last_cursor: Option<Point>,
    is_pixel_input: bool,
}

#[derive(Debug, Clone, Copy)]
struct ScrollMetrics {
    tx: f32,
    ty: f32,
    max_x: f32,
    max_y: f32,
}

#[derive(Default)]
struct ScrollProbe {
    found: Option<ScrollMetrics>,
}

impl Operation for ScrollProbe {
    fn traverse(&mut self, operate: &mut dyn FnMut(&mut dyn Operation)) {
        if self.found.is_none() {
            operate(self);
        }
    }

    fn scrollable(
        &mut self,
        _id: Option<&iced::widget::Id>,
        bounds: Rectangle,
        content_bounds: Rectangle,
        translation: Vector,
        _state: &mut dyn iced::advanced::widget::operation::Scrollable,
    ) {
        if self.found.is_none() {
            self.found = Some(ScrollMetrics {
                tx: translation.x,
                ty: translation.y,
                max_x: (content_bounds.width - bounds.width).max(0.0),
                max_y: (content_bounds.height - bounds.height).max(0.0),
            });
        }
    }
}

const MAX_QUEUED_PX: f32 = 820.0;
const LINE_STEP_V_PX: f32 = 96.0;
const LINE_STEP_H_PX: f32 = 124.0;
const DAMPING_WHEEL: f32 = 12.0; // Silky ~0.35s glide on mouse wheel
const DAMPING_TRACKPAD: f32 = 36.0; // Crisp, responsive feel on precision trackpads

impl<'a, Message> Widget<Message, Theme, Renderer> for SmoothScroll<'a, Message> {
    fn size(&self) -> Size<Length> {
        self.inner.as_widget().size()
    }

    fn size_hint(&self) -> Size<Length> {
        self.inner.as_widget().size_hint()
    }

    fn tag(&self) -> tree::Tag {
        tree::Tag::of::<SmoothScrollState>()
    }

    fn state(&self) -> tree::State {
        tree::State::new(SmoothScrollState::default())
    }

    fn children(&self) -> Vec<Tree> {
        vec![Tree::new(&self.inner)]
    }

    fn diff(&self, tree: &mut Tree) {
        tree.diff_children(std::slice::from_ref(&self.inner));
    }

    fn layout(&mut self, tree: &mut Tree, renderer: &Renderer, limits: &Limits) -> Node {
        self.inner
            .as_widget_mut()
            .layout(&mut tree.children[0], renderer, limits)
    }

    fn operate(
        &mut self,
        tree: &mut Tree,
        layout: Layout<'_>,
        renderer: &Renderer,
        operation: &mut dyn Operation,
    ) {
        self.inner
            .as_widget_mut()
            .operate(&mut tree.children[0], layout, renderer, operation);
    }

    fn draw(
        &self,
        tree: &Tree,
        renderer: &mut Renderer,
        theme: &Theme,
        style: &renderer::Style,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
    ) {
        self.inner.as_widget().draw(
            &tree.children[0],
            renderer,
            theme,
            style,
            layout,
            cursor,
            viewport,
        );
    }

    fn mouse_interaction(
        &self,
        tree: &Tree,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
        renderer: &Renderer,
    ) -> mouse::Interaction {
        self.inner.as_widget().mouse_interaction(
            &tree.children[0],
            layout,
            cursor,
            viewport,
            renderer,
        )
    }

    fn overlay<'b>(
        &'b mut self,
        tree: &'b mut Tree,
        layout: Layout<'b>,
        renderer: &Renderer,
        viewport: &Rectangle,
        translation: Vector,
    ) -> Option<overlay::Element<'b, Message, Theme, Renderer>> {
        self.inner.as_widget_mut().overlay(
            &mut tree.children[0],
            layout,
            renderer,
            viewport,
            translation,
        )
    }

    fn update(
        &mut self,
        tree: &mut Tree,
        event: &Event,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        renderer: &Renderer,
        clipboard: &mut dyn Clipboard,
        shell: &mut Shell<'_, Message>,
        viewport: &Rectangle,
    ) {
        let state = tree.state.downcast_mut::<SmoothScrollState>();
        let bounds = layout.bounds();

        match event {
            Event::Keyboard(keyboard::Event::ModifiersChanged(mods)) => {
                state.shift_down = mods.shift();
                self.inner.as_widget_mut().update(
                    &mut tree.children[0],
                    event,
                    layout,
                    cursor,
                    renderer,
                    clipboard,
                    shell,
                    viewport,
                );
            }
            Event::Window(window::Event::Unfocused) => {
                state.shift_down = false;
                self.inner.as_widget_mut().update(
                    &mut tree.children[0],
                    event,
                    layout,
                    cursor,
                    renderer,
                    clipboard,
                    shell,
                    viewport,
                );
            }
            Event::Mouse(mouse::Event::WheelScrolled { delta }) => {
                if !cursor.is_over(bounds) {
                    return;
                }
                if !SMOOTH_ENABLED.load(Ordering::Relaxed) {
                    self.inner.as_widget_mut().update(
                        &mut tree.children[0],
                        event,
                        layout,
                        cursor,
                        renderer,
                        clipboard,
                        shell,
                        viewport,
                    );
                    return;
                }

                let speed = f32::from_bits(SMOOTH_SPEED_BITS.load(Ordering::Relaxed));
                let (raw_x, raw_y, is_pixels) = match *delta {
                    mouse::ScrollDelta::Lines { x, y } => (x, y, false),
                    mouse::ScrollDelta::Pixels { x, y } => (x, y, true),
                };

                let handled = match self.axis {
                    ScrollAxis::Horizontal => {
                        let wants_h = state.shift_down && raw_y.abs() > 0.0
                            || (raw_x.abs() > 0.0 && raw_x.abs() >= raw_y.abs());
                        if wants_h {
                            let dx = if state.shift_down && raw_y.abs() > 0.0 && raw_x.abs() < 0.001
                            {
                                raw_y
                            } else {
                                raw_x
                            };
                            let scale = if is_pixels {
                                1.0
                            } else {
                                LINE_STEP_H_PX * speed
                            };
                            state.rem_x = (state.rem_x + dx * scale).clamp(-MAX_QUEUED_PX, MAX_QUEUED_PX);
                            state.is_pixel_input = is_pixels;
                            state.last_cursor = cursor.position();
                            shell.capture_event();
                            shell.request_redraw();
                            true
                        } else {
                            // Plain vertical wheel over a horizontal carousel bubbles up to parent page.
                            false
                        }
                    }
                    ScrollAxis::Vertical => {
                        let wants_child_h = state.shift_down
                            || (raw_x.abs() > 0.0 && raw_x.abs() > raw_y.abs());
                        if wants_child_h {
                            // Let nested horizontal carousels intercept Shift+Wheel or sideways scroll.
                            self.inner.as_widget_mut().update(
                                &mut tree.children[0],
                                event,
                                layout,
                                cursor,
                                renderer,
                                clipboard,
                                shell,
                                viewport,
                            );
                            true
                        } else if raw_y.abs() > 0.0 {
                            let scale = if is_pixels {
                                1.0
                            } else {
                                LINE_STEP_V_PX * speed
                            };
                            state.rem_y = (state.rem_y + raw_y * scale).clamp(-MAX_QUEUED_PX, MAX_QUEUED_PX);
                            state.is_pixel_input = is_pixels;
                            state.last_cursor = cursor.position();
                            shell.capture_event();
                            shell.request_redraw();
                            true
                        } else {
                            false
                        }
                    }
                };

                if !handled && self.axis == ScrollAxis::Vertical {
                    self.inner.as_widget_mut().update(
                        &mut tree.children[0],
                        event,
                        layout,
                        cursor,
                        renderer,
                        clipboard,
                        shell,
                        viewport,
                    );
                }
            }
            Event::Window(window::Event::RedrawRequested(now)) => {
                // Always forward RedrawRequested first so nested SmoothScroll carousels animate too.
                self.inner.as_widget_mut().update(
                    &mut tree.children[0],
                    event,
                    layout,
                    cursor,
                    renderer,
                    clipboard,
                    shell,
                    viewport,
                );

                if state.rem_x.abs() > 0.05 || state.rem_y.abs() > 0.05 {
                    let dt = state
                        .last_frame
                        .map(|prev| now.duration_since(prev).as_secs_f32())
                        .unwrap_or(1.0 / 60.0)
                        .clamp(0.001, 0.05);
                    state.last_frame = Some(*now);

                    let damp_mult = f32::from_bits(SMOOTH_DAMPING_BITS.load(Ordering::Relaxed));
                    let damp = if state.is_pixel_input {
                        DAMPING_TRACKPAD * damp_mult
                    } else {
                        DAMPING_WHEEL * damp_mult
                    };
                    let k = 1.0 - (-damp * dt).exp();

                    let step_x = if state.rem_x.abs() < 0.35 {
                        state.rem_x
                    } else {
                        state.rem_x * k
                    };
                    let step_y = if state.rem_y.abs() < 0.35 {
                        state.rem_y
                    } else {
                        state.rem_y * k
                    };

                    state.rem_x -= step_x;
                    state.rem_y -= step_y;

                    if state.rem_x.abs() < 0.05 {
                        state.rem_x = 0.0;
                    }
                    if state.rem_y.abs() < 0.05 {
                        state.rem_y = 0.0;
                    }

                    let mut before_probe = ScrollProbe::default();
                    self.inner.as_widget_mut().operate(
                        &mut tree.children[0],
                        layout,
                        renderer,
                        &mut before_probe,
                    );

                    // Immediately stop momentum if already pinned at a scroll boundary.
                    let mut adj_step_x = step_x;
                    let mut adj_step_y = step_y;
                    if let Some(before) = before_probe.found {
                        if self.axis == ScrollAxis::Vertical && step_y.abs() > 0.05 {
                            if before.max_y <= 0.5
                                || (step_y > 0.0 && before.ty <= 0.05)
                                || (step_y < 0.0 && before.ty >= before.max_y - 0.05)
                            {
                                state.rem_y = 0.0;
                                adj_step_y = 0.0;
                            }
                        }
                        if self.axis == ScrollAxis::Horizontal && step_x.abs() > 0.05 {
                            if before.max_x <= 0.5
                                || (step_x > 0.0 && before.tx <= 0.05)
                                || (step_x < 0.0 && before.tx >= before.max_x - 0.05)
                            {
                                state.rem_x = 0.0;
                                adj_step_x = 0.0;
                            }
                        }
                    }

                    if adj_step_x.abs() > 0.01 || adj_step_y.abs() > 0.01 {
                        let synthetic_cursor = state
                            .last_cursor
                            .map(mouse::Cursor::Available)
                            .unwrap_or(cursor);

                        let synthetic = Event::Mouse(mouse::Event::WheelScrolled {
                            delta: mouse::ScrollDelta::Pixels {
                                x: adj_step_x,
                                y: adj_step_y,
                            },
                        });

                        // Use an isolated shell so inner capture_event() cannot block sibling RedrawRequested!
                        let mut temp_msgs = Vec::new();
                        let mut temp_shell = Shell::new(&mut temp_msgs);
                        self.inner.as_widget_mut().update(
                            &mut tree.children[0],
                            &synthetic,
                            layout,
                            synthetic_cursor,
                            renderer,
                            clipboard,
                            &mut temp_shell,
                            viewport,
                        );
                        let layout_invalid = temp_shell.is_layout_invalid();
                        let widgets_invalid = temp_shell.are_widgets_invalid();
                        let redraw_req = temp_shell.redraw_request();
                        drop(temp_shell);
                        for m in temp_msgs {
                            shell.publish(m);
                        }
                        if layout_invalid {
                            shell.invalidate_layout();
                        }
                        if widgets_invalid {
                            shell.invalidate_widgets();
                        }
                        if redraw_req == window::RedrawRequest::NextFrame {
                            shell.request_redraw();
                        } else if let window::RedrawRequest::At(at) = redraw_req {
                            shell.request_redraw_at(at);
                        }

                        // Stop momentum immediately on the frame we hit the top/bottom/left/right edge.
                        let mut after_probe = ScrollProbe::default();
                        self.inner.as_widget_mut().operate(
                            &mut tree.children[0],
                            layout,
                            renderer,
                            &mut after_probe,
                        );
                        if let (Some(before), Some(after)) = (before_probe.found, after_probe.found)
                        {
                            if self.axis == ScrollAxis::Vertical && adj_step_y.abs() > 0.05 {
                                if after.max_y <= 0.5
                                    || (after.ty - before.ty).abs() < 0.05
                                    || (state.rem_y > 0.0 && after.ty <= 0.05)
                                    || (state.rem_y < 0.0 && after.ty >= after.max_y - 0.05)
                                {
                                    state.rem_y = 0.0;
                                }
                            }
                            if self.axis == ScrollAxis::Horizontal && adj_step_x.abs() > 0.05 {
                                if after.max_x <= 0.5
                                    || (after.tx - before.tx).abs() < 0.05
                                    || (state.rem_x > 0.0 && after.tx <= 0.05)
                                    || (state.rem_x < 0.0 && after.tx >= after.max_x - 0.05)
                                {
                                    state.rem_x = 0.0;
                                }
                            }
                        }
                    }

                    if state.rem_x.abs() > 0.05 || state.rem_y.abs() > 0.05 {
                        shell.request_redraw();
                    } else {
                        state.last_frame = None;
                    }
                } else {
                    state.last_frame = None;
                }
            }
            _ => {
                // Track cursor position when hovering so momentum finishes smoothly even if pointer drifts.
                if let Event::Mouse(mouse::Event::CursorMoved { position }) = event {
                    if bounds.contains(*position) {
                        state.last_cursor = Some(*position);
                    }
                }
                self.inner.as_widget_mut().update(
                    &mut tree.children[0],
                    event,
                    layout,
                    cursor,
                    renderer,
                    clipboard,
                    shell,
                    viewport,
                );
            }
        }
    }
}
