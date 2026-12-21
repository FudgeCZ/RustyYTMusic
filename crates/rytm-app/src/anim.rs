use iced::Color;
use rytm_core::MotionPreset;

/// Lightweight VSync-locked animation state (only runs VSync while transitioning!).
/// All steady-state animations (visualizer, mesh drift, shimmer, preview) tick at a capped 30 fps.
#[derive(Debug, Clone)]
pub struct AnimState {
    /// 0.0 (closed) ..= 1.0 (fully open) progress for the slide-up Now Playing sheet
    pub now_playing_open_t: f32,
    pub now_playing_target: f32,

    /// Smoothly crossfaded ambient album-art background color
    pub ambient_color: Color,
    pub ambient_target: Color,

    /// 0.0 (UP NEXT) ..= 1.0 (LYRICS) ..= 2.0 (RELATED) sliding underline indicator
    pub np_tab_pos: f32,
    pub np_tab_target: f32,

    /// Continuous phase (seconds) for animated EQ bars, shimmer & seekbar pulse
    pub phase: f32,

    /// Continuous slow drift phase for the Apple Music-style mesh backdrop orbs
    pub mesh_phase: f32,

    /// Smoothed live sub-bass FFT energy (`0.0 ..= 1.0`) for beat-reactive aura glow
    pub bass_energy: f32,

    /// Smoothly interpolated contiguous preload/buffer bar (`0.0 ..= 1.0`)
    pub buffer_display_ratio: f32,
    pub buffer_target_ratio: f32,

    /// `0.0 -> 1.0` page/route switch entrance fade + vertical lift
    pub route_enter_t: f32,

    /// `0.0 -> 1.0` cover pop & fade settle when track changes
    pub track_change_t: f32,

    /// `1.0 -> 0.0` heart bounce pulse when toggling Like
    pub like_pulse_t: f32,

    /// `1.0 -> 0.0` play/pause button bounce pulse
    pub play_pulse_t: f32,

    /// `0.0 -> 1.0` toast slide-up entrance
    pub toast_t: f32,

    /// `0.0 -> 1.0` modal/popover entrance glide
    pub popover_t: f32,

    /// `0.0 ..= 1.0` looping cycle clock for the Settings → Animations visual preview
    pub demo_t: f32,

    /// Critically damped spring scroll offset + velocity for silky Apple Music-style lyrics glide
    pub lyrics_scroll_y: f32,
    pub lyrics_scroll_vel: f32,
    pub lyrics_scroll_target_y: f32,
    pub lyrics_scroll_active: bool,
    pub lyrics_settle_frames: u8,

    /// 0.0 -> 1.0 smooth cubic ease when active lyric line changes + previous active index for cross-fade
    pub lyrics_line_ease: f32,
    pub prev_active_lyric_idx: Option<usize>,
    pub cur_active_lyric_idx: Option<usize>,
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
            mesh_phase: 0.0,
            bass_energy: 0.0,
            buffer_display_ratio: 0.0,
            buffer_target_ratio: 0.0,
            route_enter_t: 1.0,
            track_change_t: 1.0,
            like_pulse_t: 0.0,
            play_pulse_t: 0.0,
            toast_t: 0.0,
            popover_t: 0.0,
            demo_t: 0.0,
            lyrics_scroll_y: 0.0,
            lyrics_scroll_vel: 0.0,
            lyrics_scroll_target_y: 0.0,
            lyrics_scroll_active: false,
            lyrics_settle_frames: 0,
            lyrics_line_ease: 1.0,
            prev_active_lyric_idx: None,
            cur_active_lyric_idx: None,
        }
    }
}

impl AnimState {
    /// Returns true while any transition is still moving toward its target.
    pub fn is_transitioning(&self) -> bool {
        (self.now_playing_open_t - self.now_playing_target).abs() > 0.003
            || color_dist(self.ambient_color, self.ambient_target) > 0.003
            || (self.np_tab_pos - self.np_tab_target).abs() > 0.003
            || (self.buffer_display_ratio - self.buffer_target_ratio).abs() > 0.004
            || self.route_enter_t < 0.997
            || self.track_change_t < 0.997
            || self.like_pulse_t > 0.005
            || self.play_pulse_t > 0.005
            || (self.toast_t > 0.0 && self.toast_t < 0.997)
            || (self.popover_t > 0.0 && self.popover_t < 0.997)
            || self.lyrics_scroll_active
            || self.lyrics_settle_frames > 0
            || self.lyrics_line_ease < 0.997
    }

    pub fn snap_all(&mut self) {
        self.now_playing_open_t = self.now_playing_target;
        self.ambient_color = self.ambient_target;
        self.np_tab_pos = self.np_tab_target;
        self.buffer_display_ratio = self.buffer_target_ratio;
        self.route_enter_t = 1.0;
        self.track_change_t = 1.0;
        self.like_pulse_t = 0.0;
        self.play_pulse_t = 0.0;
        self.toast_t = if self.toast_t > 0.0 { 1.0 } else { 0.0 };
        self.popover_t = if self.popover_t > 0.0 { 1.0 } else { 0.0 };
        self.lyrics_scroll_y = self.lyrics_scroll_target_y;
        self.lyrics_scroll_vel = 0.0;
        self.lyrics_scroll_active = false;
        self.lyrics_settle_frames = 0;
        self.lyrics_line_ease = 1.0;
        self.prev_active_lyric_idx = None;
    }

    pub fn trigger_route_enter(&mut self, animations_enabled: bool) {
        self.route_enter_t = if animations_enabled { 0.0 } else { 1.0 };
    }

    pub fn trigger_track_change(&mut self, animations_enabled: bool) {
        self.track_change_t = if animations_enabled { 0.0 } else { 1.0 };
        self.buffer_display_ratio = 0.0;
        self.buffer_target_ratio = 0.0;
    }

    pub fn trigger_like_pulse(&mut self, animations_enabled: bool) {
        self.like_pulse_t = if animations_enabled { 1.0 } else { 0.0 };
    }

    pub fn trigger_play_pulse(&mut self, animations_enabled: bool) {
        self.play_pulse_t = if animations_enabled { 1.0 } else { 0.0 };
    }

    pub fn trigger_toast_enter(&mut self, animations_enabled: bool) {
        self.toast_t = if animations_enabled { 0.01 } else { 1.0 };
    }

    pub fn trigger_popover_enter(&mut self, animations_enabled: bool) {
        self.popover_t = if animations_enabled { 0.01 } else { 1.0 };
    }

    pub fn set_lyrics_target_for_line(
        &mut self,
        active_idx: Option<usize>,
        target_y: f32,
        immediate: bool,
        animations_enabled: bool,
    ) {
        let clamped = target_y.max(0.0);
        self.lyrics_scroll_target_y = clamped;
        if active_idx != self.cur_active_lyric_idx {
            self.prev_active_lyric_idx = self.cur_active_lyric_idx;
            self.cur_active_lyric_idx = active_idx;
            self.lyrics_line_ease = if immediate || !animations_enabled {
                1.0
            } else {
                0.0
            };
        }
        if immediate || !animations_enabled {
            self.lyrics_scroll_y = clamped;
            self.lyrics_scroll_vel = 0.0;
            self.lyrics_scroll_active = false;
            self.lyrics_settle_frames = 0;
            self.lyrics_line_ease = 1.0;
            self.prev_active_lyric_idx = None;
        } else {
            self.lyrics_scroll_active = true;
            self.lyrics_settle_frames = 3;
        }
    }

    /// Returns a smooth cubic ease-out `0.0 ..= 1.0` for active lyric crossfade.
    pub fn eased_lyric_transition(&self) -> f32 {
        let t = self.lyrics_line_ease.clamp(0.0, 1.0);
        1.0 - (1.0 - t).powi(3)
    }

    pub fn eased_route_enter(&self) -> f32 {
        let t = self.route_enter_t.clamp(0.0, 1.0);
        1.0 - (1.0 - t).powi(3)
    }

    pub fn eased_track_change(&self) -> f32 {
        let t = self.track_change_t.clamp(0.0, 1.0);
        1.0 - (1.0 - t).powi(3)
    }

    pub fn eased_toast(&self) -> f32 {
        let t = self.toast_t.clamp(0.0, 1.0);
        1.0 - (1.0 - t).powi(3)
    }

    pub fn eased_popover(&self) -> f32 {
        let t = self.popover_t.clamp(0.0, 1.0);
        1.0 - (1.0 - t).powi(3)
    }

    #[allow(clippy::too_many_arguments)]
    pub fn step(
        &mut self,
        dt_secs: f32,
        speed: f32,
        preset: MotionPreset,
        enabled: bool,
        crossfade_bg: bool,
        playing: bool,
        lyrics_spring_speed: f32,
        lyrics_crossfade_enabled: bool,
    ) {
        if !enabled {
            self.snap_all();
            return;
        }
        let spd = (speed * preset.speed_mult()).clamp(0.35, 3.0);
        let dt = (dt_secs * spd).clamp(0.001, 0.05);

        // Smooth exponential damping for silky Now Playing sheet open/close (~260ms on Snappy)
        let k_slide = 1.0 - (-10.8 * dt).exp();
        self.now_playing_open_t += (self.now_playing_target - self.now_playing_open_t) * k_slide;
        if (self.now_playing_open_t - self.now_playing_target).abs() <= 0.0025 {
            self.now_playing_open_t = self.now_playing_target;
        }

        // Sliding tab underline indicator
        let k_tab = 1.0 - (-15.0 * dt).exp();
        self.np_tab_pos += (self.np_tab_target - self.np_tab_pos) * k_tab;
        if (self.np_tab_pos - self.np_tab_target).abs() <= 0.002 {
            self.np_tab_pos = self.np_tab_target;
        }

        // Smooth contiguous buffer/preload bar glide
        let k_buf = 1.0 - (-9.5 * dt_secs.clamp(0.001, 0.06)).exp();
        self.buffer_display_ratio += (self.buffer_target_ratio - self.buffer_display_ratio) * k_buf;
        if (self.buffer_display_ratio - self.buffer_target_ratio).abs() <= 0.002 {
            self.buffer_display_ratio = self.buffer_target_ratio;
        }

        // Route entrance, track change, toast, popover & micro-bounce channels
        if self.route_enter_t < 1.0 {
            self.route_enter_t = (self.route_enter_t + dt / 0.24).min(1.0);
        }
        if self.track_change_t < 1.0 {
            self.track_change_t = (self.track_change_t + dt / 0.30).min(1.0);
        }
        if self.like_pulse_t > 0.0 {
            self.like_pulse_t = (self.like_pulse_t - dt / 0.30).max(0.0);
        }
        if self.play_pulse_t > 0.0 {
            self.play_pulse_t = (self.play_pulse_t - dt / 0.22).max(0.0);
        }
        if self.toast_t > 0.0 && self.toast_t < 1.0 {
            self.toast_t = (self.toast_t + dt / 0.24).min(1.0);
        }
        if self.popover_t > 0.0 && self.popover_t < 1.0 {
            self.popover_t = (self.popover_t + dt / 0.22).min(1.0);
        }

        // Smooth ambient background color crossfade (~0.6s transition)
        if crossfade_bg {
            let k_col = 1.0 - (-5.2 * dt).exp();
            self.ambient_color = lerp_color(self.ambient_color, self.ambient_target, k_col);
            if color_dist(self.ambient_color, self.ambient_target) <= 0.002 {
                self.ambient_color = self.ambient_target;
            }
        } else {
            self.ambient_color = self.ambient_target;
        }

        // Ultra-fluid critically damped spring physics for Apple Music-style lyrics centering!
        if self.lyrics_scroll_active {
            let omega = 8.4_f32
                * preset.lyrics_omega_mult()
                * lyrics_spring_speed.clamp(0.4, 2.2);
            let disp = self.lyrics_scroll_y - self.lyrics_scroll_target_y;
            let exp = (-omega * dt).exp();
            let temp = (self.lyrics_scroll_vel + omega * disp) * dt;
            self.lyrics_scroll_vel = (self.lyrics_scroll_vel - omega * temp) * exp;
            self.lyrics_scroll_y = self.lyrics_scroll_target_y + (disp + temp) * exp;

            if (self.lyrics_scroll_y - self.lyrics_scroll_target_y).abs() <= 0.12
                && self.lyrics_scroll_vel.abs() <= 0.8
            {
                self.lyrics_scroll_y = self.lyrics_scroll_target_y;
                self.lyrics_scroll_vel = 0.0;
                self.lyrics_scroll_active = false;
                self.lyrics_settle_frames = 2;
            }
        } else if self.lyrics_settle_frames > 0 {
            self.lyrics_settle_frames -= 1;
        }

        // Linear progress for lyric cross-fade (~0.40s), eased via `eased_lyric_transition()`
        if self.lyrics_line_ease < 1.0 {
            if lyrics_crossfade_enabled {
                self.lyrics_line_ease = (self.lyrics_line_ease + dt / 0.40).min(1.0);
                if self.lyrics_line_ease >= 0.998 {
                    self.lyrics_line_ease = 1.0;
                    self.prev_active_lyric_idx = None;
                }
            } else {
                self.lyrics_line_ease = 1.0;
                self.prev_active_lyric_idx = None;
            }
        }

        // Advance Settings demo clock & live visual phases
        self.demo_t = (self.demo_t + dt_secs.clamp(0.001, 0.06) * 0.42) % 1.0;
        if playing {
            self.phase = (self.phase + dt_secs.clamp(0.001, 0.06)) % 1000.0;
            self.mesh_phase = (self.mesh_phase + dt_secs.clamp(0.001, 0.06) * 0.85) % 10000.0;
        } else {
            self.phase = (self.phase + dt_secs.clamp(0.001, 0.06) * 0.65) % 1000.0;
            self.mesh_phase = (self.mesh_phase + dt_secs.clamp(0.001, 0.06) * 0.14) % 10000.0;
        }
    }

    pub fn update_bass_energy(&mut self, target: f32, dt_secs: f32) {
        let target = target.clamp(0.0, 1.0);
        let dt = dt_secs.clamp(0.001, 0.08);
        let k = if target > self.bass_energy {
            1.0 - (-22.0 * dt).exp()
        } else {
            1.0 - (-6.8 * dt).exp()
        };
        self.bass_energy = (self.bass_energy + (target - self.bass_energy) * k).clamp(0.0, 1.0);
        if target == 0.0 && self.bass_energy < 0.004 {
            self.bass_energy = 0.0;
        }
    }

    /// Gentle cubic ease-out value for Now Playing sheet open/close.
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

fn color_dist(a: Color, b: Color) -> f32 {
    (a.r - b.r).abs() + (a.g - b.g).abs() + (a.b - b.b).abs()
}

fn lerp_color(a: Color, b: Color, t: f32) -> Color {
    let t = t.clamp(0.0, 1.0);
    Color::from_rgb(
        a.r + (b.r - a.r) * t,
        a.g + (b.g - a.g) * t,
        a.b + (b.b - a.b) * t,
    )
}
