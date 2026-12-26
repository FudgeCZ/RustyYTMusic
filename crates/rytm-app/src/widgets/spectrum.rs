use iced::mouse;
use iced::widget::canvas::{self, Canvas, Geometry, Path, Stroke};
use iced::{Color, Element, Length, Point, Rectangle, Renderer, Size, Theme};
use rytm_audio::SPECTRUM_BANDS;
use rytm_core::{VisualizerColorMode, VisualizerStyle};

/// Configurable real-time FFT spectrum visualizer supporting 5 visual styles
/// (`Bars`, `Mirror`, `GlowWave`, `Blocks`, `Waveform`) and 4 color modes (`AlbumAccent`, `AppAccent`, `Rainbow`, `Monochrome`).
pub struct SpectrumStrip {
    bands: [f32; SPECTRUM_BANDS],
    peaks: [f32; SPECTRUM_BANDS],
    accent: Color,
    playing: bool,
    width: f32,
    height: f32,
    style: VisualizerStyle,
    color_mode: VisualizerColorMode,
    bar_count: usize,
    sensitivity: f32,
    show_peaks: bool,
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
            style: VisualizerStyle::Bars,
            color_mode: VisualizerColorMode::AlbumAccent,
            bar_count: SPECTRUM_BANDS,
            sensitivity: 1.0,
            show_peaks: true,
        }
    }

    pub fn with_config(
        mut self,
        style: VisualizerStyle,
        color_mode: VisualizerColorMode,
        bar_count: u16,
        sensitivity: f32,
        show_peaks: bool,
    ) -> Self {
        self.style = style;
        self.color_mode = color_mode;
        self.bar_count = (bar_count as usize).clamp(8, 48);
        self.sensitivity = sensitivity.clamp(0.3, 3.0);
        self.show_peaks = show_peaks;
        self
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

fn sample_band(src: &[f32; SPECTRUM_BANDS], idx: usize, count: usize) -> f32 {
    if count <= 1 {
        return src[0];
    }
    let pos = (idx as f32 / (count - 1) as f32) * (SPECTRUM_BANDS - 1) as f32;
    let lo = pos.floor() as usize;
    let hi = (lo + 1).min(SPECTRUM_BANDS - 1);
    let t = pos - lo as f32;
    src[lo] * (1.0 - t) + src[hi] * t
}

fn hsv_to_rgb(h: f32, s: f32, v: f32) -> Color {
    let h6 = (h.rem_euclid(1.0)) * 6.0;
    let sector = h6.floor() as i32;
    let f = h6 - sector as f32;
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

impl SpectrumStrip {
    fn bar_color(&self, idx: usize, count: usize, level: f32, alpha: f32) -> Color {
        match self.color_mode {
            VisualizerColorMode::Rainbow => {
                let c = hsv_to_rgb(idx as f32 / count.max(1) as f32 * 0.85, 0.78, 0.96);
                Color { a: alpha, ..c }
            }
            VisualizerColorMode::Monochrome => Color::from_rgba(0.95, 0.96, 0.99, alpha),
            VisualizerColorMode::AlbumAccent | VisualizerColorMode::AppAccent => {
                let tip = Color::from_rgb(
                    (self.accent.r * 0.45 + 0.55).clamp(0.0, 1.0),
                    (self.accent.g * 0.45 + 0.55).clamp(0.0, 1.0),
                    (self.accent.b * 0.45 + 0.55).clamp(0.0, 1.0),
                );
                Color {
                    r: self.accent.r + (tip.r - self.accent.r) * (level * 0.55),
                    g: self.accent.g + (tip.g - self.accent.g) * (level * 0.55),
                    b: self.accent.b + (tip.b - self.accent.b) * (level * 0.55),
                    a: alpha,
                }
            }
        }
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
        let count = self.bar_count.max(8);
        let base_gap: f32 = if count > 32 { 3.0 } else { 4.5 };
        let gaps = (count - 1).max(1) as f32;
        let max_gap = ((w - count as f32 * 1.5) / gaps).max(0.5);
        let gap = base_gap.min(max_gap);
        let bar_w = ((w - gap * gaps) / count as f32).clamp(1.0, 24.0);

        match self.style {
            VisualizerStyle::GlowWave => {
                let step = w / (count.saturating_sub(1).max(1) as f32);
                let line = Path::new(|b| {
                    for i in 0..count {
                        let lv = (sample_band(&self.bands, i, count) * self.sensitivity).clamp(0.0, 1.0);
                        let x = i as f32 * step;
                        let y = h - 3.0 - lv * (h - 6.0);
                        if i == 0 {
                            b.move_to(Point::new(x, y));
                        } else {
                            let prev_lv = (sample_band(&self.bands, i - 1, count) * self.sensitivity)
                                .clamp(0.0, 1.0);
                            let px = (i - 1) as f32 * step;
                            let py = h - 3.0 - prev_lv * (h - 6.0);
                            let mx = (px + x) * 0.5;
                            b.bezier_curve_to(Point::new(mx, py), Point::new(mx, y), Point::new(x, y));
                        }
                    }
                });
                let fill = Path::new(|b| {
                    b.move_to(Point::new(0.0, h));
                    for i in 0..count {
                        let lv = (sample_band(&self.bands, i, count) * self.sensitivity).clamp(0.0, 1.0);
                        let x = i as f32 * step;
                        let y = h - 3.0 - lv * (h - 6.0);
                        if i == 0 {
                            b.line_to(Point::new(x, y));
                        } else {
                            let prev_lv = (sample_band(&self.bands, i - 1, count) * self.sensitivity)
                                .clamp(0.0, 1.0);
                            let px = (i - 1) as f32 * step;
                            let py = h - 3.0 - prev_lv * (h - 6.0);
                            let mx = (px + x) * 0.5;
                            b.bezier_curve_to(Point::new(mx, py), Point::new(mx, y), Point::new(x, y));
                        }
                    }
                    b.line_to(Point::new(w, h));
                    b.close();
                });
                let base_fill = self.bar_color(count / 2, count, 0.5, if self.playing { 0.28 } else { 0.14 });
                let stroke_c = self.bar_color(count / 2, count, 0.9, if self.playing { 0.92 } else { 0.35 });
                frame.fill(&fill, base_fill);
                frame.stroke(&line, Stroke::default().with_color(stroke_c).with_width(2.0));
            }
            VisualizerStyle::Mirror => {
                let mid = h * 0.5;
                for i in 0..count {
                    let level = (sample_band(&self.bands, i, count) * self.sensitivity).clamp(0.0, 1.0);
                    let peak = (sample_band(&self.peaks, i, count) * self.sensitivity).clamp(0.0, 1.0);
                    let x = i as f32 * (bar_w + gap);
                    let half_h = (level * (mid - 3.0)).max(1.8);
                    let alpha = if self.playing {
                        (0.32 + level * 0.64).clamp(0.24, 0.96)
                    } else {
                        0.18
                    };
                    let color = self.bar_color(i, count, level, alpha);
                    let bar = Path::rounded_rectangle(
                        Point::new(x, mid - half_h),
                        Size::new(bar_w, half_h * 2.0),
                        (bar_w * 0.5).into(),
                    );
                    frame.fill(&bar, color);

                    if self.show_peaks && peak > 0.1 {
                        let py = (mid - peak * (mid - 3.0) - 2.5).max(0.0);
                        let cap_top = Path::rounded_rectangle(
                            Point::new(x, py),
                            Size::new(bar_w, 1.8),
                            0.9.into(),
                        );
                        frame.fill(&cap_top, self.bar_color(i, count, 1.0, 0.85));
                    }
                }
            }
            VisualizerStyle::Blocks => {
                let block_h = 3.5_f32;
                let block_gap = 2.0_f32;
                let max_blocks = ((h / (block_h + block_gap)).floor() as usize).max(3);
                for i in 0..count {
                    let level = (sample_band(&self.bands, i, count) * self.sensitivity).clamp(0.0, 1.0);
                    let peak = (sample_band(&self.peaks, i, count) * self.sensitivity).clamp(0.0, 1.0);
                    let x = i as f32 * (bar_w + gap);
                    let lit = ((level * max_blocks as f32).round() as usize).max(1);
                    for b in 0..lit.min(max_blocks) {
                        let y = h - (b as f32 + 1.0) * block_h - b as f32 * block_gap;
                        let frac = b as f32 / max_blocks.max(1) as f32;
                        let alpha = if self.playing { 0.45 + frac * 0.5 } else { 0.16 };
                        let cell = Path::rounded_rectangle(
                            Point::new(x, y),
                            Size::new(bar_w, block_h),
                            1.0.into(),
                        );
                        frame.fill(&cell, self.bar_color(i, count, frac, alpha));
                    }
                    if self.show_peaks && peak > 0.12 {
                        let pb = ((peak * max_blocks as f32).floor() as usize).min(max_blocks - 1);
                        if pb >= lit {
                            let y = h - (pb as f32 + 1.0) * block_h - pb as f32 * block_gap;
                            let cap = Path::rounded_rectangle(
                                Point::new(x, y),
                                Size::new(bar_w, block_h * 0.65),
                                0.8.into(),
                            );
                            frame.fill(&cap, self.bar_color(i, count, 1.0, 0.90));
                        }
                    }
                }
            }
            VisualizerStyle::Waveform => {
                let mid = h * 0.5;
                let pts = (count * 2).max(32);
                let step = w / (pts - 1) as f32;
                let amp_max = (mid - 3.0).max(4.0);
                let sample_env = |i: usize| -> (f32, f32) {
                    let frac = i as f32 / (pts - 1) as f32;
                    let idx_f = frac * (count.saturating_sub(1) as f32);
                    let lv = (sample_band(&self.bands, idx_f.round() as usize, count) * self.sensitivity)
                        .clamp(0.0, 1.0);
                    let wave = (frac * 14.0 + self.bands[0] * 8.0 + self.bands[3] * 5.0).sin();
                    let env = (frac * std::f32::consts::PI).sin().powf(0.45);
                    let y_off = lv * amp_max * env * (0.62 + 0.38 * wave.abs());
                    (y_off, lv)
                };

                // Filled symmetrical reactive ribbon
                let ribbon = Path::new(|b| {
                    b.move_to(Point::new(0.0, mid));
                    for i in 0..pts {
                        let (off, _) = sample_env(i);
                        b.line_to(Point::new(i as f32 * step, mid - off.max(1.0)));
                    }
                    for i in (0..pts).rev() {
                        let (off, _) = sample_env(i);
                        b.line_to(Point::new(i as f32 * step, mid + off.max(1.0)));
                    }
                    b.close();
                });

                // Upper & lower oscilloscope curves
                let upper = Path::new(|b| {
                    for i in 0..pts {
                        let (off, _) = sample_env(i);
                        let p = Point::new(i as f32 * step, mid - off.max(0.8));
                        if i == 0 { b.move_to(p); } else { b.line_to(p); }
                    }
                });
                let lower = Path::new(|b| {
                    for i in 0..pts {
                        let (off, _) = sample_env(i);
                        let p = Point::new(i as f32 * step, mid + off.max(0.8));
                        if i == 0 { b.move_to(p); } else { b.line_to(p); }
                    }
                });

                let center_line = Path::line(Point::new(0.0, mid), Point::new(w, mid));
                frame.fill(
                    &ribbon,
                    self.bar_color(count / 2, count, 0.45, if self.playing { 0.24 } else { 0.10 }),
                );
                let outer_glow = self.bar_color(count / 2, count, 0.9, if self.playing { 0.36 } else { 0.12 });
                let core_col = self.bar_color(count / 2, count, 1.0, if self.playing { 0.96 } else { 0.36 });
                frame.stroke(&upper, Stroke::default().with_color(outer_glow).with_width(4.5));
                frame.stroke(&lower, Stroke::default().with_color(outer_glow).with_width(4.5));
                frame.stroke(&upper, Stroke::default().with_color(core_col).with_width(1.7));
                frame.stroke(&lower, Stroke::default().with_color(core_col).with_width(1.3));
                frame.stroke(
                    &center_line,
                    Stroke::default()
                        .with_color(Color::from_rgba(1.0, 1.0, 1.0, if self.playing { 0.16 } else { 0.10 }))
                        .with_width(1.0),
                );
            }
            VisualizerStyle::Bars => {
                for i in 0..count {
                    let level = (sample_band(&self.bands, i, count) * self.sensitivity).clamp(0.0, 1.0);
                    let peak = (sample_band(&self.peaks, i, count) * self.sensitivity).clamp(0.0, 1.0);
                    let x = i as f32 * (bar_w + gap);
                    let bar_h = (level * (h - 5.0)).max(3.0);
                    let y = h - bar_h;
                    let alpha = if self.playing {
                        (0.28 + level * 0.68).clamp(0.24, 0.96)
                    } else {
                        0.18
                    };
                    let body_color = self.bar_color(i, count, level, alpha);
                    let bar = Path::rounded_rectangle(
                        Point::new(x, y),
                        Size::new(bar_w, bar_h),
                        (bar_w * 0.5).into(),
                    );
                    frame.fill(&bar, body_color);

                    if self.show_peaks && peak > 0.08 {
                        let peak_y = (h - peak * (h - 5.0) - 3.5).max(0.0);
                        if peak_y + 2.0 < y {
                            let cap = Path::rounded_rectangle(
                                Point::new(x, peak_y),
                                Size::new(bar_w, 2.2),
                                1.1.into(),
                            );
                            frame.fill(&cap, self.bar_color(i, count, 1.0, (0.45 + peak * 0.5).clamp(0.3, 0.95)));
                        }
                    }
                }
            }
        }

        vec![frame.into_geometry()]
    }
}
