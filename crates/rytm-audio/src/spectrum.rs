use std::f32::consts::PI;
use std::sync::atomic::{AtomicU32, Ordering};

pub const SPECTRUM_BANDS: usize = 24;
pub const FFT_SIZE: usize = 512;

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
            dst.store(val.clamp(0.0, 1.0).to_bits(), Ordering::Relaxed);
        }
    }

    pub fn snapshot(&self) -> [f32; SPECTRUM_BANDS] {
        std::array::from_fn(|i| f32::from_bits(self.bands[i].load(Ordering::Relaxed)))
    }

    pub fn decay_toward_zero(&self, factor: f32) {
        for slot in &self.bands {
            let v = f32::from_bits(slot.load(Ordering::Relaxed)) * factor;
            let next = if v < 0.004 { 0.0 } else { v };
            slot.store(next.to_bits(), Ordering::Relaxed);
        }
    }
}

/// Pure-Rust Hann-windowed 512-point radix-2 FFT analyzer mapping PCM mono samples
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

        Self {
            sample_rate: sr,
            ring: [0.0; FFT_SIZE],
            write_pos: 0,
            samples_since_fft: 0,
            hop_size: ((sr * 0.022) as usize).clamp(256, 2048), // ~45 updates/sec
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
            let mono = (interleaved[idx] + interleaved[idx + 1]) * 0.5;
            self.ring[self.write_pos] = mono;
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
            self.re[i] = self.ring[src] * self.window[i];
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
                sum_sq += re * re + im * im;
                count += 1;
            }
            let rms = if count > 0 {
                (sum_sq / count as f32).sqrt()
            } else {
                0.0
            };

            // Gentle perceptual high-frequency tilt so treble stays expressive.
            let tilt_db = (b as f32 / (SPECTRUM_BANDS - 1) as f32) * 7.5;
            let db = 20.0 * (rms + 1e-6).log10() + tilt_db;
            // Map [-54 dB .. -6 dB] -> [0.0 .. 1.0]
            let target = ((db + 54.0) / 48.0).clamp(0.0, 1.0);

            // Fast attack for crisp transients, smooth exponential release.
            let prev = self.smoothed[b];
            self.smoothed[b] = if target > prev {
                prev + (target - prev) * 0.68
            } else {
                prev * 0.78 + target * 0.22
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

    #[test]
    fn silence_stays_zero() {
        let mut an = SpectrumAnalyzer::new(48_000);
        let silence = vec![0.0f32; 4096];
        let res = an.push_stereo(&silence).expect("should emit at least one frame");
        assert!(res.iter().all(|&v| v < 0.01));
    }

    #[test]
    fn bass_and_treble_land_in_distinct_bands() {
        let mut bass_an = SpectrumAnalyzer::new(48_000);
        let bass = sine_stereo(120.0, 48_000, 4096);
        let bass_levels = bass_an.push_stereo(&bass).unwrap();
        let bass_peak_idx = bass_levels
            .iter()
            .enumerate()
            .max_by(|a, b| a.1.partial_cmp(b.1).unwrap())
            .unwrap()
            .0;
        assert!(bass_peak_idx <= 6, "expected low band peak, got {bass_peak_idx}");

        let mut treble_an = SpectrumAnalyzer::new(48_000);
        let treble = sine_stereo(4_500.0, 48_000, 4096);
        let treble_levels = treble_an.push_stereo(&treble).unwrap();
        let treble_peak_idx = treble_levels
            .iter()
            .enumerate()
            .max_by(|a, b| a.1.partial_cmp(b.1).unwrap())
            .unwrap()
            .0;
        assert!(
            treble_peak_idx >= 14,
            "expected high band peak, got {treble_peak_idx}"
        );
    }

    #[test]
    fn shared_spectrum_roundtrip_and_decay() {
        let shared = SharedSpectrum::new();
        let mut src = [0.0f32; SPECTRUM_BANDS];
        src[3] = 0.8;
        shared.store(&src);
        assert!((shared.snapshot()[3] - 0.8).abs() < 1e-5);
        shared.decay_toward_zero(0.5);
        assert!((shared.snapshot()[3] - 0.4).abs() < 1e-5);
    }
}
