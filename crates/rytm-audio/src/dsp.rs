use biquad::{Biquad, Coefficients, DirectForm2Transposed, ToHertz, Type};
use rytm_core::EqSettings;

/// Stereo 5-band parametric Equalizer + Loudness Normalization + Soft Limiter.
pub struct DspProcessor {
    sample_rate: f32,
    eq_settings: EqSettings,
    filters_l: [DirectForm2Transposed<f32>; 5],
    filters_r: [DirectForm2Transposed<f32>; 5],
    normalize_enabled: bool,
    target_lufs: f32,
    track_loudness_db: Option<f32>,
    cached_norm_gain: f32,
    pub volume: f32,
    pub muted: bool,
}

impl DspProcessor {
    pub fn new(sample_rate: u32) -> Self {
        let sr = (sample_rate.max(8000)) as f32;
        let eq = EqSettings::default();
        let filters_l = Self::build_filters(sr, &eq.bands_db);
        let filters_r = Self::build_filters(sr, &eq.bands_db);
        Self {
            sample_rate: sr,
            eq_settings: eq,
            filters_l,
            filters_r,
            normalize_enabled: true,
            target_lufs: -14.0,
            track_loudness_db: None,
            cached_norm_gain: 1.0,
            volume: 0.85,
            muted: false,
        }
    }

    pub fn set_sample_rate(&mut self, sample_rate: u32) {
        let sr = (sample_rate.max(8000)) as f32;
        if (sr - self.sample_rate).abs() > 1.0 {
            self.sample_rate = sr;
            self.rebuild_filters();
        }
    }

    pub fn set_eq(&mut self, eq: EqSettings) {
        if self.eq_settings != eq {
            self.eq_settings = eq;
            self.rebuild_filters();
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

    fn recompute_norm_gain(&mut self) {
        self.cached_norm_gain = if !self.normalize_enabled {
            1.0
        } else if let Some(ldb) = self.track_loudness_db {
            // YouTube's `loudnessDb` is relative to -14 LUFS (positive = louder than -14 LUFS).
            let delta_db = ((self.target_lufs + 14.0) - ldb).clamp(-18.0, 9.0);
            10.0_f32.powf(delta_db / 20.0)
        } else {
            1.0
        };
    }

    fn rebuild_filters(&mut self) {
        self.filters_l = Self::build_filters(self.sample_rate, &self.eq_settings.bands_db);
        self.filters_r = Self::build_filters(self.sample_rate, &self.eq_settings.bands_db);
    }

    fn build_filters(sr: f32, bands_db: &[f32; 5]) -> [DirectForm2Transposed<f32>; 5] {
        let make = |idx: usize| {
            let freq = EqSettings::FREQUENCIES[idx].min(sr * 0.45);
            let gain = bands_db[idx].clamp(-12.0, 12.0);
            let coeffs = Coefficients::<f32>::from_params(
                Type::PeakingEQ(gain),
                sr.hz(),
                freq.hz(),
                1.0, // musical Q
            )
            .or_else(|_| Coefficients::<f32>::from_params(Type::AllPass, sr.hz(), 1000.0.hz(), 0.707))
            .unwrap_or(Coefficients {
                a1: 0.0,
                a2: 0.0,
                b0: 1.0,
                b1: 0.0,
                b2: 0.0,
            });
            DirectForm2Transposed::<f32>::new(coeffs)
        };
        [make(0), make(1), make(2), make(3), make(4)]
    }

    /// Returns cached linear loudness gain targeting `target_lufs` from YouTube's `loudnessDb`.
    #[inline]
    pub fn normalization_gain(&self) -> f32 {
        self.cached_norm_gain
    }

    /// Processes a single stereo sample pair `(l, r)` through EQ, loudness normalization, volume, and soft limiter.
    #[inline]
    pub fn process_stereo(&mut self, mut l: f32, mut r: f32) -> (f32, f32) {
        if self.muted || self.volume <= 0.0001 {
            return (0.0, 0.0);
        }

        if self.eq_settings.enabled {
            for i in 0..5 {
                l = self.filters_l[i].run(l);
                r = self.filters_r[i].run(r);
            }
        }

        let gain = self.cached_norm_gain * self.volume.clamp(0.0, 1.5);
        l *= gain;
        r *= gain;

        // Soft limiter prevents digital clipping when EQ + gain boost exceed 1.0
        (soft_clip(l), soft_clip(r))
    }
}

#[inline]
pub fn soft_clip(x: f32) -> f32 {
    if x.abs() <= 0.92 {
        x
    } else {
        x.tanh()
    }
}

/// Equal-power crossfade weights `(outgoing, incoming)` for progress `t` in `[0.0, 1.0]`.
#[inline]
pub fn equal_power_crossfade(t: f32) -> (f32, f32) {
    let clamped = t.clamp(0.0, 1.0);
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
    }

    #[test]
    fn normalization_reduces_loud_tracks() {
        let mut dsp = DspProcessor::new(48_000);
        dsp.set_normalize_enabled(true);
        dsp.set_track_loudness(Some(6.0)); // 6 dB louder than -14 LUFS
        let g = dsp.normalization_gain();
        assert!((g - 0.501187).abs() < 0.01);

        dsp.set_target_lufs(-18.0); // 4 dB quieter target => -10 dB total
        assert!((dsp.normalization_gain() - 10.0_f32.powf(-10.0 / 20.0)).abs() < 1e-4);

        dsp.set_target_lufs(-100.0); // clamped to -30
        assert!((dsp.target_lufs() - (-30.0)).abs() < 1e-5);
        dsp.set_target_lufs(5.0); // clamped to -5
        assert!((dsp.target_lufs() - (-5.0)).abs() < 1e-5);
    }

    #[test]
    fn soft_clip_caps_peaks() {
        assert!(soft_clip(5.0) <= 1.0);
        assert!(soft_clip(-5.0) >= -1.0);
        assert!((soft_clip(0.5) - 0.5).abs() < 1e-6);
    }
}
