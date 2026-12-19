use iced::Color;

/// Lightweight 60fps animation state. Only requests high-frequency ticks while animating
/// or when live visualizer bars / breathing art are actively playing.
#[derive(Debug, Clone)]
pub struct AnimState {
    /// 0.0 (closed) ..= 1.0 (fully open) progress for the slide-up Now Playing screen
    pub now_playing_open_t: f32,
    pub now_playing_target: f32,

    /// Smoothly crossfaded ambient album-art background color
    pub ambient_color: Color,
    pub ambient_target: Color,

    /// 0.0 (UP NEXT) ..= 1.0 (LYRICS) ..= 2.0 (RELATED) sliding underline indicator
    pub np_tab_pos: f32,
    pub np_tab_target: f32,

    /// Continuous phase (seconds) for animated EQ bars & gentle album-art breathing
    pub phase: f32,

    /// Smooth 60fps animated lyrics scroll offset (in logical pixels)
    pub lyrics_scroll_y: f32,
    pub lyrics_scroll_target_y: f32,
    pub lyrics_scroll_active: bool,
    /// 0.0 -> 1.0 smooth ease when active lyric line changes
    pub lyrics_line_ease: f32,
}

impl Default for AnimState {
    fn default() -> Self {
        let initial = Color::from_rgb(0.24, 0.08, 0.11);
        Self {
            now_playing_open_t: 0.0,
            now_playing_target: 0.0,
            ambient_color: initial,
            ambient_target: initial,
            np_tab_pos: 0.0,
            np_tab_target: 0.0,
            phase: 0.0,
            lyrics_scroll_y: 0.0,
            lyrics_scroll_target_y: 0.0,
            lyrics_scroll_active: false,
            lyrics_line_ease: 1.0,
        }
    }
}

impl AnimState {
    /// Returns true while any transition is still moving toward its target.
    pub fn is_transitioning(&self) -> bool {
        (self.now_playing_open_t - self.now_playing_target).abs() > 0.004
            || color_dist(self.ambient_color, self.ambient_target) > 0.004
            || (self.np_tab_pos - self.np_tab_target).abs() > 0.004
            || self.lyrics_scroll_active
            || self.lyrics_line_ease < 0.996
    }

    pub fn snap_all(&mut self) {
        self.now_playing_open_t = self.now_playing_target;
        self.ambient_color = self.ambient_target;
        self.np_tab_pos = self.np_tab_target;
        self.lyrics_scroll_y = self.lyrics_scroll_target_y;
        self.lyrics_scroll_active = false;
        self.lyrics_line_ease = 1.0;
    }

    pub fn set_lyrics_target(&mut self, target_y: f32, immediate: bool, animations_enabled: bool) {
        let clamped = target_y.max(0.0);
        self.lyrics_scroll_target_y = clamped;
        if immediate || !animations_enabled {
            self.lyrics_scroll_y = clamped;
            self.lyrics_scroll_active = false;
            self.lyrics_line_ease = 1.0;
        } else {
            self.lyrics_scroll_active = true;
            self.lyrics_line_ease = 0.0;
        }
    }

    pub fn step(&mut self, dt_secs: f32, speed: f32, enabled: bool, crossfade_bg: bool, playing: bool) {
        if !enabled {
            self.snap_all();
            return;
        }
        let spd = speed.clamp(0.4, 2.5);
        let dt = (dt_secs * spd).clamp(0.0, 0.1);

        // Smooth exponential damping for silky slide-up & tab underline
        let k_slide = 1.0 - (-12.0 * dt).exp();
        self.now_playing_open_t += (self.now_playing_target - self.now_playing_open_t) * k_slide;
        if (self.now_playing_open_t - self.now_playing_target).abs() <= 0.003 {
            self.now_playing_open_t = self.now_playing_target;
        }

        let k_tab = 1.0 - (-16.0 * dt).exp();
        self.np_tab_pos += (self.np_tab_target - self.np_tab_pos) * k_tab;
        if (self.np_tab_pos - self.np_tab_target).abs() <= 0.003 {
            self.np_tab_pos = self.np_tab_target;
        }

        // Smooth ambient background color crossfade (~0.6s transition)
        if crossfade_bg {
            let k_col = 1.0 - (-5.2 * dt).exp();
            self.ambient_color = lerp_color(self.ambient_color, self.ambient_target, k_col);
            if color_dist(self.ambient_color, self.ambient_target) <= 0.003 {
                self.ambient_color = self.ambient_target;
            }
        } else {
            self.ambient_color = self.ambient_target;
        }

        // Silky-smooth Material 3 / Apple Music lyrics glide (~0.42s ease-out)
        if self.lyrics_scroll_active {
            let k_lyr = 1.0 - (-8.5 * dt).exp();
            self.lyrics_scroll_y += (self.lyrics_scroll_target_y - self.lyrics_scroll_y) * k_lyr;
            if (self.lyrics_scroll_y - self.lyrics_scroll_target_y).abs() <= 0.6 {
                self.lyrics_scroll_y = self.lyrics_scroll_target_y;
                self.lyrics_scroll_active = false;
            }
        }
        if self.lyrics_line_ease < 1.0 {
            let k_ease = 1.0 - (-9.0 * dt).exp();
            self.lyrics_line_ease += (1.0 - self.lyrics_line_ease) * k_ease;
            if self.lyrics_line_ease >= 0.996 {
                self.lyrics_line_ease = 1.0;
            }
        }

        if playing {
            self.phase = (self.phase + dt) % 1000.0;
        }
    }

    /// Gentle cubic ease-out value for transitions.
    pub fn eased_np_open(&self) -> f32 {
        let t = self.now_playing_open_t.clamp(0.0, 1.0);
        1.0 - (1.0 - t).powi(3)
    }

    /// Subtle breathing glow factor (0.0 ..= 1.0) while music is playing.
    #[allow(dead_code)]
    pub fn breathe(&self) -> f32 {
        (self.phase * 1.4).sin() * 0.5 + 0.5
    }
}

fn lerp_color(a: Color, b: Color, t: f32) -> Color {
    Color::from_rgba(
        a.r + (b.r - a.r) * t,
        a.g + (b.g - a.g) * t,
        a.b + (b.b - a.b) * t,
        a.a + (b.a - a.a) * t,
    )
}

fn color_dist(a: Color, b: Color) -> f32 {
    (a.r - b.r).abs() + (a.g - b.g).abs() + (a.b - b.b).abs()
}
