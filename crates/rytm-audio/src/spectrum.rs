use std::f32::consts::PI;
use std::sync::atomic::{AtomicU32, Ordering};

pub const SPECTRUM_BANDS: usize = 24;
pub const FFT_SIZE: usize = 2048;

/// Lock-free shared snapshot of the latest 24-band audio spectrum (0.0 ..= 1.0 per band).
pub struct SharedSpectrum {
    bands: [AtomicU32; SPECTRUM_BANDS],
}

impl Default for SharedSpectrum {
    fn default() -> Self {
        Self::new()
    }
}

impl SharedSpectrum {
    pub fn new() -> Self {
        Self {
            bands: std::array::from_fn(|_| AtomicU32::new(0.0f32.to_bits())),
        }
    }

    pub fn store(&self, levels: &[f32; SPECTRUM_BANDS]) {
        for (dst, &val) in self.bands.iter().zip(levels.iter()) {
            let clean = if val.is_finite() {
                val.clamp(0.0, 1.0)
            } else {
                0.0
            };
            dst.store(clean.to_bits(), Ordering::Relaxed);
        }
    }

    pub fn snapshot(&self) -> [f32; SPECTRUM_BANDS] {
        std::array::from_fn(|i| {
            let v = f32::from_bits(self.bands[i].load(Ordering::Relaxed));
            if v.is_finite() {
                v.clamp(0.0, 1.0)
            } else {
                0.0
            }
        })
    }

    pub fn decay_toward_zero(&self, factor: f32) {
        let f = if factor.is_finite() {
            factor.clamp(0.0, 1.0)
        } else {
            0.0
        };
        for slot in &self.bands {
            let raw = f32::from_bits(slot.load(Ordering::Relaxed));
            let v = if raw.is_finite() { raw * f } else { 0.0 };
            let next = if v < 0.004 || !v.is_finite() {
                0.0
            } else {
                v.clamp(0.0, 1.0)
            };
            slot.store(next.to_bits(), Ordering::Relaxed);
        }
    }
}

/// Pure-Rust Hann-windowed 2048-point radix-2 FFT analyzer mapping PCM mono samples
/// into 24 logarithmically spaced perceptual bands with smooth attack/release ballistics.
pub struct SpectrumAnalyzer {
    sample_rate: f32,
    ring: [f32; FFT_SIZE],
    write_pos: usize,
    samples_since_fft: usize,
    hop_size: usize,
    window: [f32; FFT_SIZE],
    band_edges: [(usize, usize); SPECTRUM_BANDS],
    smoothed: [f32; SPECTRUM_BANDS],
    re: [f32; FFT_SIZE],
    im: [f32; FFT_SIZE],
}

impl SpectrumAnalyzer {
    pub fn new(sample_rate: u32) -> Self {
        let sr = (sample_rate as f32).max(8000.0);
        let window = std::array::from_fn(|i| {
            0.5 * (1.0 - (2.0 * PI * i as f32 / (FFT_SIZE - 1) as f32).cos())
        });

        let nyquist = sr * 0.5;
        let min_freq = 42.0_f32.min(nyquist * 0.1);
        let max_freq = 16_000.0_f32.min(nyquist * 0.96);
        let ratio = (max_freq / min_freq).max(1.1);
        let bin_hz = sr / FFT_SIZE as f32;
        let max_bin = FFT_SIZE / 2 - 1;

        let band_edges = std::array::from_fn(|b| {
            let f0 = min_freq * ratio.powf(b as f32 / SPECTRUM_BANDS as f32);
            let f1 = min_freq * ratio.powf((b + 1) as f32 / SPECTRUM_BANDS as f32);
            let lo = (f0 / bin_hz).floor() as usize;
            let hi = (f1 / bin_hz).ceil() as usize;
            let lo_c = lo.clamp(1, max_bin);
            let hi_c = hi.max(lo_c + 1).min(max_bin + 1);
            (lo_c, hi_c)
        });

        // Guarantee at least 50% Hann overlap (`hop_size <= FFT_SIZE / 2`) so no transients are skipped.
        let hop_size = ((sr * 0.022) as usize).clamp(128, FFT_SIZE / 2);

        Self {
            sample_rate: sr,
            ring: [0.0; FFT_SIZE],
            write_pos: 0,
            samples_since_fft: 0,
            hop_size,
            window,
            band_edges,
            smoothed: [0.0; SPECTRUM_BANDS],
            re: [0.0; FFT_SIZE],
            im: [0.0; FFT_SIZE],
        }
    }

    /// Feeds an interleaved stereo chunk (`[L, R, L, R, ...]`).
    /// Returns `Some(levels)` whenever a fresh FFT hop completes.
    pub fn push_stereo(&mut self, interleaved: &[f32]) -> Option<[f32; SPECTRUM_BANDS]> {
        let mut updated = false;
        let mut idx = 0;
        while idx + 1 < interleaved.len() {
            let l = if interleaved[idx].is_finite() {
                interleaved[idx]
            } else {
                0.0
            };
            let r = if interleaved[idx + 1].is_finite() {
                interleaved[idx + 1]
            } else {
                0.0
            };
            let mono = (l + r) * 0.5;
            self.ring[self.write_pos] = if mono.is_finite() { mono } else { 0.0 };
            self.write_pos = (self.write_pos + 1) % FFT_SIZE;
            self.samples_since_fft += 1;
            idx += 2;
            if self.samples_since_fft >= self.hop_size {
                self.samples_since_fft = 0;
                self.compute_fft();
                updated = true;
            }
        }
        updated.then_some(self.smoothed)
    }

    pub fn sample_rate(&self) -> f32 {
        self.sample_rate
    }

    pub fn hop_size(&self) -> usize {
        self.hop_size
    }

    pub fn reset(&mut self) {
        self.ring.fill(0.0);
        self.write_pos = 0;
        self.samples_since_fft = 0;
        self.smoothed.fill(0.0);
    }

    fn compute_fft(&mut self) {
        // Load ring buffer in chronological order and apply Hann window.
        for i in 0..FFT_SIZE {
            let src = (self.write_pos + i) % FFT_SIZE;
            let sample = self.ring[src];
            self.re[i] = if sample.is_finite() {
                sample * self.window[i]
            } else {
                0.0
            };
            self.im[i] = 0.0;
        }

        fft_in_place(&mut self.re, &mut self.im);

        // Normalize for Hann coherent gain (0.5 * N).
        let norm = 2.0 / FFT_SIZE as f32;

        for b in 0..SPECTRUM_BANDS {
            let (lo, hi) = self.band_edges[b];
            let mut sum_sq = 0.0_f32;
            let mut count = 0usize;
            for k in lo..hi {
                let re = self.re[k] * norm;
                let im = self.im[k] * norm;
                let mag_sq = re * re + im * im;
                if mag_sq.is_finite() {
                    sum_sq += mag_sq;
                }
                count += 1;
            }
            let rms = if count > 0 && sum_sq.is_finite() {
                (sum_sq / count as f32).sqrt()
            } else {
                0.0
            };

            // Gentle perceptual high-frequency tilt so treble stays expressive.
            let tilt_db = (b as f32 / (SPECTRUM_BANDS - 1) as f32) * 7.5;
            let db = 20.0 * (rms.max(0.0) + 1e-6).log10() + tilt_db;
            // Map [-54 dB .. -6 dB] -> [0.0 .. 1.0]
            let target = if db.is_finite() {
                ((db + 54.0) / 48.0).clamp(0.0, 1.0)
            } else {
                0.0
            };

            // Fast attack for crisp transients, smooth exponential release.
            let prev = if self.smoothed[b].is_finite() {
                self.smoothed[b].clamp(0.0, 1.0)
            } else {
                0.0
            };
            let next = if target > prev {
                prev + (target - prev) * 0.68
            } else {
                prev * 0.78 + target * 0.22
            };
            self.smoothed[b] = if next.is_finite() {
                next.clamp(0.0, 1.0)
            } else {
                0.0
            };
        }
    }
}

/// Iterative Cooley-Tukey radix-2 FFT (in-place, `len` must be a power of 2).
fn fft_in_place(re: &mut [f32; FFT_SIZE], im: &mut [f32; FFT_SIZE]) {
    let n = FFT_SIZE;
    // Bit-reversal permutation
    let mut j = 0usize;
    for i in 1..n {
        let mut bit = n >> 1;
        while j & bit != 0 {
            j ^= bit;
            bit >>= 1;
        }
        j ^= bit;
        if i < j {
            re.swap(i, j);
            im.swap(i, j);
        }
    }

    let mut len = 2usize;
    while len <= n {
        let half = len >> 1;
        let angle = -2.0 * PI / len as f32;
        let wlen_r = angle.cos();
        let wlen_i = angle.sin();
        let mut start = 0usize;
        while start < n {
            let mut wr = 1.0_f32;
            let mut wi = 0.0_f32;
            for k in 0..half {
                let u_idx = start + k;
                let v_idx = start + k + half;
                let ur = re[u_idx];
                let ui = im[u_idx];
                let vr = re[v_idx] * wr - im[v_idx] * wi;
                let vi = re[v_idx] * wi + im[v_idx] * wr;
                re[u_idx] = ur + vr;
                im[u_idx] = ui + vi;
                re[v_idx] = ur - vr;
                im[v_idx] = ui - vi;

                let next_wr = wr * wlen_r - wi * wlen_i;
                wi = wr * wlen_i + wi * wlen_r;
                wr = next_wr;
            }
            start += len;
        }
        len <<= 1;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sine_stereo(freq: f32, sr: u32, frames: usize) -> Vec<f32> {
        let mut out = Vec::with_capacity(frames * 2);
        for i in 0..frames {
            let s = (2.0 * PI * freq * i as f32 / sr as f32).sin() * 0.6;
            out.push(s);
            out.push(s);
        }
        out
    }

    fn peak_band(levels: &[f32; SPECTRUM_BANDS]) -> usize {
        levels
            .iter()
            .enumerate()
            .max_by(|a, b| a.1.partial_cmp(b.1).unwrap())
            .unwrap()
            .0
    }

    #[test]
    fn silence_stays_zero() {
        let mut an = SpectrumAnalyzer::new(48_000);
        let silence = vec![0.0f32; 8192];
        let res = an.push_stereo(&silence).expect("should emit at least one frame");
        assert!(res.iter().all(|&v| v < 0.01));
    }

    #[test]
    fn fft_size_and_hop_overlap() {
        assert_eq!(FFT_SIZE, 2048);
        for sr in [8_000, 44_100, 48_000, 96_000, 192_000] {
            let an = SpectrumAnalyzer::new(sr);
            assert!(an.hop_size() <= FFT_SIZE / 2);
        }
    }

    #[test]
    fn bass_and_treble_land_in_distinct_bands() {
        let mut sub_an = SpectrumAnalyzer::new(48_000);
        let sub_levels = sub_an.push_stereo(&sine_stereo(55.0, 48_000, 4096)).unwrap();
        let sub_peak = peak_band(&sub_levels);

        let mut bass_an = SpectrumAnalyzer::new(48_000);
        let bass_levels = bass_an.push_stereo(&sine_stereo(150.0, 48_000, 4096)).unwrap();
        let bass_peak = peak_band(&bass_levels);
        assert!(sub_peak < bass_peak, "expected sub ({sub_peak}) < bass ({bass_peak})");
        assert!(bass_peak <= 7, "expected low band peak, got {bass_peak}");

        let mut treble_an = SpectrumAnalyzer::new(48_000);
        let treble_levels = treble_an.push_stereo(&sine_stereo(4_500.0, 48_000, 4096)).unwrap();
        let treble_peak = peak_band(&treble_levels);
        assert!(
            treble_peak >= 14,
            "expected high band peak, got {treble_peak}"
        );
    }

    #[test]
    fn shared_spectrum_roundtrip_and_nan_guards() {
        let shared = SharedSpectrum::new();
        let mut src = [0.0f32; SPECTRUM_BANDS];
        src[3] = 0.8;
        src[4] = f32::NAN;
        src[5] = f32::INFINITY;
        shared.store(&src);
        let snap = shared.snapshot();
        assert!((snap[3] - 0.8).abs() < 1e-5);
        assert_eq!(snap[4], 0.0);
        assert_eq!(snap[5], 0.0);
        shared.decay_toward_zero(0.5);
        assert!((shared.snapshot()[3] - 0.4).abs() < 1e-5);
        shared.decay_toward_zero(f32::NAN);
        assert!(shared.snapshot().iter().all(|&v| v == 0.0));

        let mut an = SpectrumAnalyzer::new(48_000);
        let poisoned = vec![f32::NAN; 4096];
        let out = an.push_stereo(&poisoned).unwrap();
        assert!(out.iter().all(|&v| v.is_finite() && v >= 0.0 && v <= 1.0));
        let clean = an.push_stereo(&sine_stereo(440.0, 48_000, 4096)).unwrap();
        assert!(clean.iter().all(|&v| v.is_finite()));
        assert!(clean.iter().any(|&v| v > 0.1));
    }
}
