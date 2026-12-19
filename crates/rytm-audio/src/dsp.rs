use biquad::{Biquad, Coefficients, DirectForm2Transposed, ToHertz, Type};
use rytm_core::EqSettings;

/// Stereo 5-band parametric Equalizer + Loudness Normalization + Soft Limiter.
pub struct DspProcessor {
    sample_rate: f32,
    eq_settings: EqSettings,
    filters_l: [DirectForm2Transposed<f32>; 5],
    filters_r: [DirectForm2Transposed<f32>; 5],
    pub normalize_enabled: bool,
    pub track_loudness_db: Option<f32>,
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
            track_loudness_db: None,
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
            .unwrap_or_else(|_| {
                Coefficients::<f32>::from_params(Type::AllPass, sr.hz(), 1000.0.hz(), 0.707)
                    .unwrap()
            });
            DirectForm2Transposed::<f32>::new(coeffs)
        };
        [make(0), make(1), make(2), make(3), make(4)]
    }

    /// Computes linear loudness gain targeting -14 LUFS from YouTube's `loudnessDb`.
    /// YouTube's `loudnessDb` is relative to -14 LUFS (positive = louder than -14 LUFS).
    pub fn normalization_gain(&self) -> f32 {
        if !self.normalize_enabled {
            return 1.0;
        }
        let Some(ldb) = self.track_loudness_db else {
            return 1.0;
        };
        let delta_db = (-ldb).clamp(-12.0, 6.0);
        10.0_f32.powf(delta_db / 20.0)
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

        let gain = self.normalization_gain() * self.volume.clamp(0.0, 1.5);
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
        dsp.normalize_enabled = true;
        dsp.track_loudness_db = Some(6.0); // 6 dB louder than -14 LUFS
        let g = dsp.normalization_gain();
        assert!((g - 0.501187).abs() < 0.01);
    }

    #[test]
    fn soft_clip_caps_peaks() {
        assert!(soft_clip(5.0) <= 1.0);
        assert!(soft_clip(-5.0) >= -1.0);
        assert!((soft_clip(0.5) - 0.5).abs() < 1e-6);
    }
}
