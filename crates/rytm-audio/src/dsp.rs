use biquad::{Biquad, Coefficients, DirectForm1, ToHertz, Type};
use rytm_core::EqSettings;

/// Stereo 5-band parametric Equalizer + Loudness Normalization + Mono Downmix + Soft Limiter.
pub struct DspProcessor {
    sample_rate: f64,
    eq_settings: EqSettings,
    filters_l: [DirectForm1<f64>; 5],
    filters_r: [DirectForm1<f64>; 5],
    eq_wet: f32,
    normalize_enabled: bool,
    target_lufs: f32,
    track_loudness_db: Option<f32>,
    cached_norm_gain: f32,
    mono_audio: bool,
    pub volume: f32,
    pub muted: bool,
    smoothed_gain: f32,
    gain_smooth_alpha: f32,
}

impl DspProcessor {
    pub fn new(sample_rate: u32) -> Self {
        let sr = (sample_rate.max(8000)) as f64;
        let eq = EqSettings::default();
        let filters_l = Self::build_filters(sr, &eq.bands_db);
        let filters_r = Self::build_filters(sr, &eq.bands_db);
        let initial_vol = 0.85;
        Self {
            sample_rate: sr,
            eq_settings: eq,
            filters_l,
            filters_r,
            eq_wet: 0.0,
            normalize_enabled: true,
            target_lufs: -14.0,
            track_loudness_db: None,
            cached_norm_gain: 1.0,
            mono_audio: false,
            volume: initial_vol,
            muted: false,
            smoothed_gain: initial_vol,
            gain_smooth_alpha: Self::compute_smooth_alpha(sr),
        }
    }

    fn compute_smooth_alpha(sr: f64) -> f32 {
        // ~10 ms one-pole smoothing to eliminate clicks on volume/mute/EQ toggles.
        let tau = 0.010;
        (1.0 - (-1.0 / (sr * tau)).exp()).clamp(0.0005, 0.25) as f32
    }

    pub fn set_sample_rate(&mut self, sample_rate: u32) {
        let sr = (sample_rate.max(8000)) as f64;
        if (sr - self.sample_rate).abs() > 1.0 {
            self.sample_rate = sr;
            self.gain_smooth_alpha = Self::compute_smooth_alpha(sr);
            self.update_filter_coeffs();
            self.reset();
        }
    }

    pub fn set_volume(&mut self, volume: f32) {
        self.volume = if volume.is_finite() {
            volume.clamp(0.0, 1.5)
        } else {
            0.0
        };
    }

    pub fn set_muted(&mut self, muted: bool) {
        self.muted = muted;
    }

    pub fn set_mono_audio(&mut self, enabled: bool) {
        self.mono_audio = enabled;
    }

    pub fn mono_audio(&self) -> bool {
        self.mono_audio
    }

    pub fn set_eq(&mut self, mut eq: EqSettings) {
        for b in &mut eq.bands_db {
            *b = if b.is_finite() {
                b.clamp(-12.0, 12.0)
            } else {
                0.0
            };
        }
        let bands_changed = self.eq_settings.bands_db != eq.bands_db;
        let was_enabled = self.eq_settings.enabled;
        self.eq_settings = eq;
        if bands_changed {
            self.update_filter_coeffs();
        }
        if !was_enabled && self.eq_settings.enabled && self.eq_wet <= 1e-4 {
            // Avoid feeding stale delay memory when re-enabling EQ after bypass.
            self.reset_filters();
        }
    }

    pub fn set_normalize_enabled(&mut self, enabled: bool) {
        if self.normalize_enabled != enabled {
            self.normalize_enabled = enabled;
            self.recompute_norm_gain();
        }
    }

    pub fn set_target_lufs(&mut self, target_lufs: f32) {
        let clamped = if target_lufs.is_finite() {
            target_lufs.clamp(-30.0, -5.0)
        } else {
            -14.0
        };
        if (self.target_lufs - clamped).abs() > 1e-4 {
            self.target_lufs = clamped;
            self.recompute_norm_gain();
        }
    }

    pub fn target_lufs(&self) -> f32 {
        self.target_lufs
    }

    pub fn set_track_loudness(&mut self, loudness_db: Option<f32>) {
        self.track_loudness_db = loudness_db.filter(|v| v.is_finite());
        self.recompute_norm_gain();
    }

    /// Computes linear loudness gain targeting `self.target_lufs` for a given YouTube `loudnessDb`.
    /// Safe to call per-deck before crossfade mixing so outgoing and incoming tracks match levels.
    #[inline]
    pub fn norm_gain_for(&self, loudness_db: Option<f32>) -> f32 {
        if !self.normalize_enabled {
            return 1.0;
        }
        let Some(ldb) = loudness_db.filter(|v| v.is_finite()) else {
            return 1.0;
        };
        let target = if self.target_lufs.is_finite() {
            self.target_lufs.clamp(-30.0, -5.0)
        } else {
            -14.0
        };
        // YouTube's `loudnessDb` is relative to -14 LUFS (positive = louder than -14 LUFS).
        let delta_db = ((target + 14.0) - ldb).clamp(-18.0, 9.0);
        let gain = 10.0_f32.powf(delta_db / 20.0);
        if gain.is_finite() { gain } else { 1.0 }
    }

    fn recompute_norm_gain(&mut self) {
        self.cached_norm_gain = self.norm_gain_for(self.track_loudness_db);
    }

    /// Clears biquad delay lines (e.g. after seek or track switch) without touching coefficients.
    pub fn reset(&mut self) {
        self.reset_filters();
    }

    fn reset_filters(&mut self) {
        for i in 0..5 {
            self.filters_l[i].reset_state();
            self.filters_r[i].reset_state();
        }
    }

    fn make_coeffs(sr: f64, idx: usize, raw_gain: f32) -> Coefficients<f64> {
        let freq = (EqSettings::FREQUENCIES[idx] as f64).min(sr * 0.45).max(10.0);
        let gain = if raw_gain.is_finite() {
            raw_gain.clamp(-12.0, 12.0) as f64
        } else {
            0.0
        };
        Coefficients::<f64>::from_params(
            Type::PeakingEQ(gain),
            sr.hz(),
            freq.hz(),
            1.0, // musical Q
        )
        .or_else(|_| Coefficients::<f64>::from_params(Type::AllPass, sr.hz(), 1000.0.hz(), 0.707))
        .unwrap_or(Coefficients {
            a1: 0.0,
            a2: 0.0,
            b0: 1.0,
            b1: 0.0,
            b2: 0.0,
        })
    }

    fn build_filters(sr: f64, bands_db: &[f32; 5]) -> [DirectForm1<f64>; 5] {
        std::array::from_fn(|idx| DirectForm1::<f64>::new(Self::make_coeffs(sr, idx, bands_db[idx])))
    }

    fn update_filter_coeffs(&mut self) {
        for i in 0..5 {
            let coeffs = Self::make_coeffs(self.sample_rate, i, self.eq_settings.bands_db[i]);
            self.filters_l[i].update_coefficients(coeffs);
            self.filters_r[i].update_coefficients(coeffs);
        }
    }

    /// Returns cached linear loudness gain targeting `target_lufs` from YouTube's `loudnessDb`.
    #[inline]
    pub fn normalization_gain(&self) -> f32 {
        self.cached_norm_gain
    }

    #[inline]
    fn target_output_gain(&self) -> f32 {
        if self.muted {
            0.0
        } else if self.volume.is_finite() {
            self.volume.clamp(0.0, 1.5)
        } else {
            0.0
        }
    }

    /// Processes a stereo sample pair `(l, r)` that has **already** been loudness-normalized
    /// per-deck (used by the crossfading engine), applying EQ, mono downmix, smoothed volume/mute,
    /// and the C1-continuous soft limiter.
    #[inline]
    pub fn process_stereo_normalized(&mut self, l: f32, r: f32) -> (f32, f32) {
        let mut l = if l.is_finite() { l } else { 0.0 };
        let mut r = if r.is_finite() { r } else { 0.0 };

        let target_gain = self.target_output_gain();
        let prev_gain = self.smoothed_gain;
        let next_gain = prev_gain + (target_gain - prev_gain) * self.gain_smooth_alpha;
        self.smoothed_gain = if (target_gain - next_gain).abs() < 1e-5 && target_gain == 0.0 {
            0.0
        } else if next_gain.is_finite() {
            next_gain
        } else {
            target_gain
        };

        let eq_target = if self.eq_settings.enabled { 1.0 } else { 0.0 };
        self.eq_wet += (eq_target - self.eq_wet) * self.gain_smooth_alpha;
        if (eq_target - self.eq_wet).abs() < 1e-4 {
            self.eq_wet = eq_target;
        }

        if self.smoothed_gain <= 1e-5 && target_gain == 0.0 {
            return (0.0, 0.0);
        }

        if self.eq_wet > 1e-4 {
            let mut l64 = l as f64;
            let mut r64 = r as f64;
            for i in 0..5 {
                let fl = self.filters_l[i].run(l64);
                let fr = self.filters_r[i].run(r64);
                l64 = if fl.is_finite() {
                    if fl.abs() < 1e-24 { 0.0 } else { fl }
                } else {
                    self.filters_l[i].reset_state();
                    0.0
                };
                r64 = if fr.is_finite() {
                    if fr.abs() < 1e-24 { 0.0 } else { fr }
                } else {
                    self.filters_r[i].reset_state();
                    0.0
                };
            }
            let wet = self.eq_wet;
            let dry = 1.0 - wet;
            l = dry * l + wet * (l64 as f32);
            r = dry * r + wet * (r64 as f32);
        }

        if self.mono_audio {
            let m = 0.5 * (l + r);
            l = m;
            r = m;
        }

        let gain = self.smoothed_gain;
        l *= gain;
        r *= gain;

        (soft_clip(l), soft_clip(r))
    }

    /// Processes a single stereo sample pair `(l, r)` through loudness normalization, EQ,
    /// mono downmix, smoothed volume/mute, and soft limiter.
    #[inline]
    pub fn process_stereo(&mut self, l: f32, r: f32) -> (f32, f32) {
        let g = self.cached_norm_gain;
        self.process_stereo_normalized(l * g, r * g)
    }
}

/// C1-continuous soft limiter with linear pass-through up to `0.92` and smooth `tanh` knee above.
#[inline]
pub fn soft_clip(x: f32) -> f32 {
    if !x.is_finite() {
        return 0.0;
    }
    let a = x.abs();
    if a <= 0.92 {
        x
    } else {
        x.signum() * (0.92 + 0.08 * ((a - 0.92) / 0.08).tanh())
    }
}

/// Equal-power crossfade weights `(outgoing, incoming)` for progress `t` in `[0.0, 1.0]`.
#[inline]
pub fn equal_power_crossfade(t: f32) -> (f32, f32) {
    let clamped = if t.is_finite() {
        t.clamp(0.0, 1.0)
    } else {
        0.0
    };
    let angle = clamped * std::f32::consts::FRAC_PI_2;
    (angle.cos(), angle.sin())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn equal_power_crossfade_preserves_energy() {
        for i in 0..=10 {
            let t = i as f32 / 10.0;
            let (a, b) = equal_power_crossfade(t);
            assert!((a * a + b * b - 1.0).abs() < 1e-5);
        }
        assert_eq!(equal_power_crossfade(f32::NAN), (1.0, 0.0));
    }

    #[test]
    fn normalization_reduces_loud_tracks() {
        let mut dsp = DspProcessor::new(48_000);
        dsp.set_normalize_enabled(true);
        dsp.set_track_loudness(Some(6.0)); // 6 dB louder than -14 LUFS
        let g = dsp.normalization_gain();
        assert!((g - 0.501187).abs() < 0.01);
        assert!((dsp.norm_gain_for(Some(6.0)) - g).abs() < 1e-6);

        dsp.set_target_lufs(-18.0); // 4 dB quieter target => -10 dB total
        assert!((dsp.normalization_gain() - 10.0_f32.powf(-10.0 / 20.0)).abs() < 1e-4);

        dsp.set_target_lufs(-100.0); // clamped to -30
        assert!((dsp.target_lufs() - (-30.0)).abs() < 1e-5);
        dsp.set_target_lufs(5.0); // clamped to -5
        assert!((dsp.target_lufs() - (-5.0)).abs() < 1e-5);
        dsp.set_target_lufs(f32::NAN);
        assert!((dsp.target_lufs() - (-14.0)).abs() < 1e-5);
        assert!((dsp.norm_gain_for(Some(f32::NAN)) - 1.0).abs() < 1e-6);
    }

    #[test]
    fn soft_clip_is_c1_continuous_and_bounded() {
        assert!(soft_clip(5.0) <= 1.0);
        assert!(soft_clip(-5.0) >= -1.0);
        assert!(soft_clip(f32::INFINITY) <= 1.0);
        assert!(soft_clip(f32::NEG_INFINITY) >= -1.0);
        assert_eq!(soft_clip(f32::NAN), 0.0);
        assert!((soft_clip(0.5) - 0.5).abs() < 1e-6);
        assert!((soft_clip(0.92) - 0.92).abs() < 1e-6);
        assert!((soft_clip(-0.92) + 0.92).abs() < 1e-6);

        let eps = 1e-4_f32;
        let below = soft_clip(0.92 - eps);
        let at = soft_clip(0.92);
        let above = soft_clip(0.92 + eps);
        assert!((above - at).abs() < 2.0 * eps);
        assert!((at - below - (above - at)).abs() < 1e-5);
        // Strictly monotonic through the knee
        assert!(below < at && at < above && above < soft_clip(1.2));
        assert!(soft_clip(-1.2) < soft_clip(-0.92 - eps) && soft_clip(-0.92 - eps) < -0.92);
    }

    #[test]
    fn nan_inputs_do_not_poison_dsp() {
        let mut dsp = DspProcessor::new(48_000);
        dsp.set_eq(EqSettings {
            enabled: true,
            preset_name: "NaN".into(),
            bands_db: [f32::NAN, f32::INFINITY, f32::NEG_INFINITY, 3.0, -3.0],
        });
        dsp.set_volume(f32::NAN);
        dsp.set_target_lufs(f32::NAN);
        dsp.set_track_loudness(Some(f32::NAN));
        for _ in 0..64 {
            let (l, r) = dsp.process_stereo(f32::NAN, f32::INFINITY);
            assert!(l.is_finite() && r.is_finite());
        }
        dsp.set_volume(0.8);
        for _ in 0..256 {
            let (l, r) = dsp.process_stereo(0.25, -0.25);
            assert!(l.is_finite() && r.is_finite());
        }
        let (l, r) = dsp.process_stereo(0.25, -0.25);
        assert!(l > 0.05 && r < -0.05);
    }

    #[test]
    fn mono_audio_downmixes_l_and_r() {
        let mut dsp = DspProcessor::new(48_000);
        dsp.set_mono_audio(true);
        dsp.set_volume(1.0);
        // Settle gain smoothing
        for _ in 0..4000 {
            let _ = dsp.process_stereo_normalized(0.0, 0.0);
        }
        let (l, r) = dsp.process_stereo_normalized(0.6, -0.2);
        assert!((l - 0.2).abs() < 1e-3);
        assert!((r - 0.2).abs() < 1e-3);
        assert!((l - r).abs() < 1e-6);
    }

    #[test]
    fn eq_update_coefficients_and_reset_work() {
        let mut dsp = DspProcessor::new(48_000);
        dsp.set_volume(1.0);
        dsp.set_eq(EqSettings {
            enabled: true,
            preset_name: "Boost".into(),
            bands_db: [6.0, 0.0, 0.0, 0.0, 0.0],
        });
        for _ in 0..2000 {
            let _ = dsp.process_stereo_normalized(0.2, 0.2);
        }
        // Online retune keeps state continuous (no abrupt drop to zero)
        dsp.set_eq(EqSettings {
            enabled: true,
            preset_name: "Boost2".into(),
            bands_db: [6.5, 0.0, 0.0, 0.0, 0.0],
        });
        let (l_cont, _) = dsp.process_stereo_normalized(0.2, 0.2);
        assert!(l_cont > 0.1 && l_cont.is_finite());

        dsp.reset();
        let (l_reset, r_reset) = dsp.process_stereo_normalized(0.0, 0.0);
        assert!(l_reset.abs() < 1e-6 && r_reset.abs() < 1e-6);
    }
}
