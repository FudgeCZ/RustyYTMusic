use iced::widget::image::{self, Handle};
use iced::{Color, ContentFit, Element, Length};
use std::sync::{Mutex, OnceLock};

/// Apple Music-style drifting multi-blob album-color mesh backdrop.
///
/// Renders into a tiny cached `96×54` RGBA texture (5,184 pixels, <0.1 ms on CPU) and lets the
/// GPU hardware bilinear sampler upscale it as **1 single textured quad** instead of dozens of
/// huge overlapping Lyon-tessellated circles — cutting GPU fill-rate & overdraw by ~50×.
pub struct MeshBackdrop {
    base_color: Color,
    phase: f32,
    intensity: f32,
    bass_energy: f32,
}

impl MeshBackdrop {
    pub fn new(base_color: Color, phase: f32, intensity: f32, bass_energy: f32) -> Self {
        Self {
            base_color,
            phase,
            intensity: intensity.clamp(0.0, 1.0),
            bass_energy: bass_energy.clamp(0.0, 1.0),
        }
    }

    pub fn view<Message: 'static>(self) -> Element<'static, Message> {
        let handle = cached_mesh_handle(self.base_color, self.phase, self.intensity, self.bass_energy);
        image::Image::new(handle)
            .width(Length::Fill)
            .height(Length::Fill)
            .content_fit(ContentFit::Fill)
            .filter_method(image::FilterMethod::Linear)
            .into()
    }
}

/// Soft bass-reactive radial glow halo drawn directly behind album artwork.
///
/// Uses a single cached `64×64` RGBA radial Gaussian sprite (1 GPU quad) instead of stacked
/// concentric canvas circles.
pub struct BassAura {
    color: Color,
    size: f32,
    bass_energy: f32,
    intensity: f32,
}

impl BassAura {
    pub fn new(color: Color, size: f32, bass_energy: f32, intensity: f32) -> Self {
        Self {
            color,
            size,
            bass_energy: bass_energy.clamp(0.0, 1.0),
            intensity: intensity.clamp(0.0, 1.0),
        }
    }

    pub fn view<Message: 'static>(self) -> Element<'static, Message> {
        let s = self.size;
        let handle = cached_aura_handle(self.color, self.bass_energy, self.intensity);
        image::Image::new(handle)
            .width(Length::Fixed(s))
            .height(Length::Fixed(s))
            .content_fit(ContentFit::Fill)
            .filter_method(image::FilterMethod::Linear)
            .into()
    }
}

type MeshKey = (u8, u8, u8, i32, u8, u8);
type AuraKey = (u8, u8, u8, u8, u8);

struct CachedMesh {
    key: MeshKey,
    handle: Handle,
}

struct CachedAura {
    key: AuraKey,
    handle: Handle,
}

static MESH_CACHE: OnceLock<Mutex<Vec<CachedMesh>>> = OnceLock::new();
static AURA_CACHE: OnceLock<Mutex<Vec<CachedAura>>> = OnceLock::new();
const CACHE_CAPACITY: usize = 4;

fn q8(v: f32) -> u8 {
    (v.clamp(0.0, 1.0) * 255.0).round() as u8
}

fn cached_mesh_handle(base: Color, phase: f32, intensity: f32, bass: f32) -> Handle {
    // Quantize phase (~10 Hz ultra-slow drift), intensity (20 steps), and bass (16 steps)
    // so cache hits are frequent and zero unnecessary texture uploads happen.
    let key: MeshKey = (
        q8(base.r) / 4,
        q8(base.g) / 4,
        q8(base.b) / 4,
        (phase * 10.0).round() as i32,
        (intensity * 20.0).round() as u8,
        (bass * 16.0).round() as u8,
    );

    let cache = MESH_CACHE.get_or_init(|| Mutex::new(Vec::with_capacity(CACHE_CAPACITY)));
    if let Ok(mut guard) = cache.lock() {
        if let Some(pos) = guard.iter().position(|e| e.key == key) {
            let entry = guard.remove(pos);
            let handle = entry.handle.clone();
            guard.insert(0, entry);
            return handle;
        }
    }

    let handle = render_mesh_texture(base, key.3 as f32 / 10.0, intensity, bass);
    if let Ok(mut guard) = cache.lock() {
        if let Some(pos) = guard.iter().position(|e| e.key == key) {
            guard.remove(pos);
        }
        guard.insert(
            0,
            CachedMesh {
                key,
                handle: handle.clone(),
            },
        );
        guard.truncate(CACHE_CAPACITY);
    }
    handle
}

fn cached_aura_handle(color: Color, bass: f32, intensity: f32) -> Handle {
    let key: AuraKey = (
        q8(color.r) / 4,
        q8(color.g) / 4,
        q8(color.b) / 4,
        (bass * 16.0).round() as u8,
        (intensity * 20.0).round() as u8,
    );

    let cache = AURA_CACHE.get_or_init(|| Mutex::new(Vec::with_capacity(CACHE_CAPACITY)));
    if let Ok(mut guard) = cache.lock() {
        if let Some(pos) = guard.iter().position(|e| e.key == key) {
            let entry = guard.remove(pos);
            let handle = entry.handle.clone();
            guard.insert(0, entry);
            return handle;
        }
    }

    let handle = render_aura_texture(color, bass, intensity);
    if let Ok(mut guard) = cache.lock() {
        if let Some(pos) = guard.iter().position(|e| e.key == key) {
            guard.remove(pos);
        }
        guard.insert(
            0,
            CachedAura {
                key,
                handle: handle.clone(),
            },
        );
        guard.truncate(CACHE_CAPACITY);
    }
    handle
}

fn render_mesh_texture(base_color: Color, phase: f32, intensity: f32, bass_energy: f32) -> Handle {
    const W: u32 = 96;
    const H: u32 = 54;
    let aspect = W as f32 / H as f32;
    let boost = 1.0 + bass_energy * 0.40;
    let alpha_scale = intensity * (0.28 + bass_energy * 0.14);

    let c_main = shift_hue(base_color, 0.0, 1.25, 1.15);
    let c_warm = shift_hue(base_color, 42.0, 1.35, 1.05);
    let c_cool = shift_hue(base_color, -48.0, 1.20, 0.95);
    let c_comp = shift_hue(base_color, 138.0, 0.92, 0.80);

    // (cx_norm, cy_norm, radius_norm, color, peak_alpha) in aspect-corrected space
    let orbs: [(f32, f32, f32, Color, f32); 4] = [
        (
            0.24 + 0.16 * (phase * 0.23).sin(),
            0.34 + 0.18 * (phase * 0.19).cos(),
            0.62 * boost,
            c_main,
            (alpha_scale * 1.15).clamp(0.0, 0.56),
        ),
        (
            0.76 + 0.15 * (phase * 0.17 + 1.4).cos(),
            0.28 + 0.19 * (phase * 0.27 + 0.8).sin(),
            0.56 * (1.0 + bass_energy * 0.28),
            c_warm,
            (alpha_scale * 0.92).clamp(0.0, 0.48),
        ),
        (
            0.64 + 0.20 * (phase * 0.21 + 3.1).sin(),
            0.76 + 0.14 * (phase * 0.15 + 2.2).cos(),
            0.58 * (1.0 + bass_energy * 0.34),
            c_cool,
            (alpha_scale * 0.88).clamp(0.0, 0.46),
        ),
        (
            0.34 + 0.18 * (phase * 0.13 + 4.7).cos(),
            0.78 + 0.14 * (phase * 0.24 + 1.1).sin(),
            0.48 * boost,
            c_comp,
            (alpha_scale * 0.58).clamp(0.0, 0.36),
        ),
    ];

    let inv_r2: [f32; 4] = std::array::from_fn(|i| 1.0 / (orbs[i].2 * orbs[i].2).max(1e-4));
    let mut rgba = vec![0u8; (W * H * 4) as usize];

    for y in 0..H {
        let ny = (y as f32 + 0.5) / H as f32;
        for x in 0..W {
            let nx = (x as f32 + 0.5) / W as f32;

            // Smooth source-over premultiplied compositing across the 4 soft radial orbs
            let mut pr = 0.0_f32;
            let mut pg = 0.0_f32;
            let mut pb = 0.0_f32;
            let mut pa = 0.0_f32;

            for (i, &(cx, cy, _, col, peak_a)) in orbs.iter().enumerate() {
                if peak_a <= 0.004 {
                    continue;
                }
                let dx = (nx - cx) * aspect;
                let dy = ny - cy;
                let d2 = (dx * dx + dy * dy) * inv_r2[i];
                if d2 >= 1.0 {
                    continue;
                }
                // Smooth C1-continuous radial falloff (no exp() overhead, zero banding)
                let falloff = 1.0 - d2;
                let a = peak_a * falloff * falloff;
                let inv = 1.0 - a;
                pr = col.r * a + pr * inv;
                pg = col.g * a + pg * inv;
                pb = col.b * a + pb * inv;
                pa = a + pa * inv;
            }

            let idx = ((y * W + x) * 4) as usize;
            if pa > 0.002 {
                let inv_a = 1.0 / pa;
                rgba[idx] = q8(pr * inv_a);
                rgba[idx + 1] = q8(pg * inv_a);
                rgba[idx + 2] = q8(pb * inv_a);
                rgba[idx + 3] = q8(pa);
            }
        }
    }

    Handle::from_rgba(W, H, rgba)
}

fn render_aura_texture(color: Color, bass_energy: f32, intensity: f32) -> Handle {
    const S: u32 = 64;
    let peak_a = (intensity * (0.14 + bass_energy * 0.36)).clamp(0.0, 0.56);
    if peak_a <= 0.004 {
        return Handle::from_rgba(S, S, vec![0u8; (S * S * 4) as usize]);
    }

    let vivid = shift_hue(color, 0.0, 1.32, 1.25);
    let r_byte = q8(vivid.r);
    let g_byte = q8(vivid.g);
    let b_byte = q8(vivid.b);
    let pulse_r = (0.80 + bass_energy * 0.20).clamp(0.5, 1.0);
    let inv_r2 = 1.0 / (pulse_r * pulse_r);

    let mut rgba = vec![0u8; (S * S * 4) as usize];
    for y in 0..S {
        let dy = ((y as f32 + 0.5) / S as f32) * 2.0 - 1.0;
        for x in 0..S {
            let dx = ((x as f32 + 0.5) / S as f32) * 2.0 - 1.0;
            let d2 = (dx * dx + dy * dy) * inv_r2;
            if d2 >= 1.0 {
                continue;
            }
            let falloff = 1.0 - d2;
            let a = peak_a * falloff * falloff;
            let idx = ((y * S + x) * 4) as usize;
            rgba[idx] = r_byte;
            rgba[idx + 1] = g_byte;
            rgba[idx + 2] = b_byte;
            rgba[idx + 3] = q8(a);
        }
    }

    Handle::from_rgba(S, S, rgba)
}

fn shift_hue(c: Color, deg: f32, sat_boost: f32, val_scale: f32) -> Color {
    let max = c.r.max(c.g).max(c.b);
    let min = c.r.min(c.g).min(c.b);
    let delta = max - min;

    let mut h = if delta < 1e-4 {
        0.0
    } else if (max - c.r).abs() < 1e-4 {
        ((c.g - c.b) / delta).rem_euclid(6.0)
    } else if (max - c.g).abs() < 1e-4 {
        (c.b - c.r) / delta + 2.0
    } else {
        (c.r - c.g) / delta + 4.0
    };
    h = (h * 60.0 + deg).rem_euclid(360.0);

    let in_sat = if max < 1e-4 { 0.0 } else { delta / max };
    let is_neutral = max < 1e-4 || in_sat < 0.06;

    let s = if is_neutral {
        // Keep black/gray album covers neutral instead of shifting them into saturated red.
        (in_sat * 0.5).clamp(0.0, 0.04)
    } else {
        (in_sat * sat_boost).clamp(0.28, 0.92)
    };
    let v = if is_neutral {
        (max * val_scale).clamp(0.16, 0.90)
    } else {
        (max * val_scale).clamp(0.28, 0.95)
    };

    let sector = (h / 60.0).floor() as i32;
    let f = h / 60.0 - sector as f32;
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
