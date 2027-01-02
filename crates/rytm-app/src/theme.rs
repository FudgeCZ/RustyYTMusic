use iced::border::Radius;
use iced::font::{Family, Weight};
use iced::gradient::Linear;
use iced::widget::{button, container, rule, scrollable, slider, text_input, toggler};
use iced::{Background, Border, Color, Font, Gradient, Radians, Shadow, Theme, Vector};
use rytm_core::{AccentMode, ThemePreset};

// Crisp native Windows 11 typography (full Czech + CJK fallback via DirectWrite)
pub const UI_FONT_NAME: &str = "Segoe UI Variable Text";
pub const DISPLAY_FONT_NAME: &str = "Segoe UI Variable Display";

pub fn font_regular() -> Font {
    Font {
        family: Family::Name(UI_FONT_NAME),
        weight: Weight::Normal,
        ..Font::DEFAULT
    }
}

pub fn font_medium() -> Font {
    Font {
        family: Family::Name(UI_FONT_NAME),
        weight: Weight::Medium,
        ..Font::DEFAULT
    }
}

pub fn font_semibold() -> Font {
    Font {
        family: Family::Name(UI_FONT_NAME),
        weight: Weight::Semibold,
        ..Font::DEFAULT
    }
}

pub fn font_bold() -> Font {
    Font {
        family: Family::Name(DISPLAY_FONT_NAME),
        weight: Weight::Bold,
        ..Font::DEFAULT
    }
}

/// Monospace font for jitter-free tabular timestamps, stats, ranks & sync offsets.
#[allow(dead_code)]
pub fn font_mono() -> Font {
    Font {
        family: Family::Monospace,
        weight: Weight::Medium,
        ..Font::DEFAULT
    }
}

// Type-scale tokens (px) — enforce >= 11px floor across UI labels.
#[allow(dead_code)]
pub const FS_MICRO: f32 = 11.0;
#[allow(dead_code)]
pub const FS_SM: f32 = 12.0;
#[allow(dead_code)]
pub const FS_BODY: f32 = 13.0;
#[allow(dead_code)]
pub const FS_LG: f32 = 16.0;
#[allow(dead_code)]
pub const FS_TITLE: f32 = 24.0;
#[allow(dead_code)]
pub const FS_HERO: f32 = 32.0;

// Corner-radius tokens (px)
#[allow(dead_code)]
pub const RAD_SM: f32 = 8.0;
#[allow(dead_code)]
pub const RAD_MD: f32 = 12.0;
#[allow(dead_code)]
pub const RAD_LG: f32 = 16.0;
#[allow(dead_code)]
pub const RAD_PILL: f32 = 999.0;

// Spacing scale tokens (4px grid)
#[allow(dead_code)]
pub const SPACE_XS: f32 = 4.0;
#[allow(dead_code)]
pub const SPACE_SM: f32 = 8.0;
#[allow(dead_code)]
pub const SPACE_MD: f32 = 12.0;
#[allow(dead_code)]
pub const SPACE_LG: f32 = 16.0;
#[allow(dead_code)]
pub const SPACE_XL: f32 = 24.0;

pub const BORDER_HAIRLINE: Color = Color::from_rgba(1.0, 1.0, 1.0, 0.065);
pub const YTM_RED: Color = Color::from_rgb(1.0, 0.0, 0.20); // #FF0033
pub const TEXT_PRIMARY: Color = Color::from_rgb(0.98, 0.98, 0.99);
pub const TEXT_SECONDARY: Color = Color::from_rgb(0.66, 0.66, 0.70);
pub const TEXT_MUTED: Color = Color::from_rgb(0.60, 0.60, 0.65);
pub const SPOTIFY_GREEN: Color = Color::from_rgb(0.114, 0.725, 0.329);

// High-contrast foreground candidates for `on_color()` (#0F0F12 / #FAFAFC)
pub const ON_DARK: Color = Color::from_rgb(15.0 / 255.0, 15.0 / 255.0, 18.0 / 255.0);
pub const ON_LIGHT: Color = Color::from_rgb(250.0 / 255.0, 250.0 / 255.0, 252.0 / 255.0);

// Semantic status & focus tokens
pub const STATUS_SUCCESS: Color = Color::from_rgb(0.133, 0.773, 0.369); // #22C55E
pub const STATUS_WARNING: Color = Color::from_rgb(0.961, 0.620, 0.043); // #F59E0B
pub const STATUS_ERROR: Color = Color::from_rgb(0.937, 0.267, 0.267); // #EF4444
pub const FOCUS_RING: Color = Color::from_rgba(0.92, 0.94, 1.0, 0.78);

/// Semantic toast variants for clear status differentiation.
#[allow(dead_code)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ToastKind {
    #[default]
    Info,
    Success,
    Warning,
    Error,
}

#[allow(dead_code)]
pub fn toast_accent(kind: ToastKind, pal: Palette) -> Color {
    match kind {
        ToastKind::Info => pal.m3.primary,
        ToastKind::Success => STATUS_SUCCESS,
        ToastKind::Warning => STATUS_WARNING,
        ToastKind::Error => STATUS_ERROR,
    }
}

#[allow(dead_code)]
pub fn toast_style(kind: ToastKind, pal: Palette) -> impl Fn(&Theme) -> container::Style {
    let accent = toast_accent(kind, pal);
    move |_| container::Style {
        background: Some(Background::Color(Color::from_rgba(
            0.095, 0.095, 0.112, 0.97,
        ))),
        border: Border {
            color: Color::from_rgba(accent.r, accent.g, accent.b, 0.55),
            width: 1.25,
            radius: Radius::from(RAD_MD),
        },
        shadow: Shadow {
            color: Color::from_rgba(0.0, 0.0, 0.0, 0.72),
            offset: Vector::new(0.0, 10.0),
            blur_radius: 26.0,
        },
        ..Default::default()
    }
}

/// Linearizes a single sRGB channel `[0.0..=1.0]` per WCAG 2.1.
#[inline]
fn srgb_to_linear(channel: f32) -> f32 {
    let c = channel.clamp(0.0, 1.0);
    if c <= 0.04045 {
        c / 12.92
    } else {
        ((c + 0.055) / 1.055).powf(2.4)
    }
}

/// True WCAG 2.1 relative luminance using linearized sRGB channels.
pub fn relative_luminance(c: Color) -> f32 {
    0.2126 * srgb_to_linear(c.r) + 0.7152 * srgb_to_linear(c.g) + 0.0722 * srgb_to_linear(c.b)
}

/// WCAG 2.1 contrast ratio between two opaque colors (`1.0 ..= 21.0`).
pub fn contrast_ratio(a: Color, b: Color) -> f32 {
    let la = relative_luminance(a);
    let lb = relative_luminance(b);
    let (hi, lo) = if la >= lb { (la, lb) } else { (lb, la) };
    (hi + 0.05) / (lo + 0.05)
}

/// Selects `#0F0F12` or `#FAFAFC`, whichever achieves the higher WCAG 2.1 contrast ratio on `bg`.
pub fn on_color(bg: Color) -> Color {
    if contrast_ratio(bg, ON_DARK) >= contrast_ratio(bg, ON_LIGHT) {
        ON_DARK
    } else {
        ON_LIGHT
    }
}

/// Returns `(bg, fg)` for solid accent badges/pills, lifting overly dark accents off dark
/// surfaces and nudging mid-tone dead-zone colors so `contrast_ratio(bg, fg) >= 4.5`.
#[allow(dead_code)]
pub fn contrast_badge_colors(accent: Color) -> (Color, Color) {
    let (h, s, mut l) = rgb_to_hsl(accent);
    let mut bg = accent;

    // Lift near-black / ultra-dark covers so badges stay distinguishable on dark surfaces.
    if relative_luminance(bg) < 0.045 {
        for _ in 0..40 {
            if relative_luminance(bg) >= 0.045 || l >= 0.42 {
                break;
            }
            l = (l + 0.015).min(0.42);
            bg = hsl_to_rgb(h, s, l);
        }
    }

    let fg = on_color(bg);
    if contrast_ratio(bg, fg) >= 4.5 {
        return (bg, fg);
    }

    // Mid-tone dead zone (~0.17..0.20 luminance) where neither #0F0F12 nor #FAFAFC clears 4.5:1.
    // Nudge lightly away from crossover toward whichever side wins cleanly.
    let go_lighter = relative_luminance(bg) >= 0.183;
    for _ in 0..60 {
        if go_lighter {
            l = (l + 0.015).min(0.95);
        } else {
            l = (l - 0.015).max(0.05);
        }
        bg = hsl_to_rgb(h, s, l);
        let candidate_fg = if go_lighter { ON_DARK } else { ON_LIGHT };
        if contrast_ratio(bg, candidate_fg) >= 4.5 {
            return (bg, candidate_fg);
        }
    }

    let final_fg = on_color(bg);
    (bg, final_fg)
}

/// Centralized vertical dark gradient scrim preventing bright/white artwork from ruining legibility.
#[allow(dead_code)]
pub fn scrim_bg(top_alpha: f32, bottom_alpha: f32) -> Background {
    let top = top_alpha.clamp(0.0, 1.0);
    let bot = bottom_alpha.clamp(0.0, 1.0);
    let mid = (top + bot) * 0.5;
    Background::Gradient(Gradient::Linear(
        Linear::new(Radians(std::f32::consts::PI))
            .add_stop(0.0, Color::from_rgba(0.0, 0.0, 0.0, top))
            .add_stop(0.55, Color::from_rgba(0.0, 0.0, 0.0, mid))
            .add_stop(1.0, Color::from_rgba(0.0, 0.0, 0.0, bot)),
    ))
}

/// Reusable crisp focus ring border for focused input containers & keyboard-focusable wrappers.
#[allow(dead_code)]
pub fn focus_ring_border(radius: f32) -> Border {
    Border {
        color: FOCUS_RING,
        width: 2.0,
        radius: Radius::from(radius),
    }
}

/// Reusable container style wrapping a focused widget with a visible 2px focus ring.
#[allow(dead_code)]
pub fn focus_ring_style(
    focused: bool,
    accent: Color,
    radius: f32,
) -> impl Fn(&Theme) -> container::Style {
    let ring = if contrast_ratio(accent, Color::from_rgb(0.06, 0.06, 0.08)) >= 4.5 {
        Color::from_rgba(accent.r, accent.g, accent.b, 0.90)
    } else {
        FOCUS_RING
    };
    move |_| container::Style {
        border: Border {
            color: if focused { ring } else { Color::TRANSPARENT },
            width: if focused { 2.0 } else { 0.0 },
            radius: Radius::from(radius),
        },
        ..Default::default()
    }
}

/// Material 3 / Material You dark tonal roles derived dynamically from a seed color.
#[derive(Debug, Clone, Copy)]
#[allow(dead_code)]
pub struct M3Palette {
    pub primary: Color,
    pub on_primary: Color,
    pub primary_container: Color,
    pub on_primary_container: Color,
    pub secondary_container: Color,
    pub surface_dim: Color,
    pub surface: Color,
    pub surface_container: Color,
    pub surface_container_high: Color,
    pub outline_variant: Color,
}

impl M3Palette {
    pub fn from_seed(seed: Color) -> Self {
        let (h, s, _l) = rgb_to_hsl(seed);
        // Preserve neutral graphite tones on grayscale covers instead of clamping hue=0 to dusty pink.
        let is_neutral = s < 0.06;
        let c_hi = if is_neutral { 0.0 } else { s.clamp(0.28, 0.88) };
        let sat = |mult: f32, lo: f32, hi: f32| {
            if is_neutral {
                0.0
            } else {
                (c_hi * mult).clamp(lo, hi)
            }
        };
        Self {
            primary: hsl_to_rgb(h, sat(0.92, 0.32, 0.84), 0.78),
            on_primary: hsl_to_rgb(h, sat(0.70, 0.22, 0.65), 0.14),
            primary_container: hsl_to_rgb(h, sat(0.68, 0.24, 0.62), 0.28),
            on_primary_container: hsl_to_rgb(h, sat(0.85, 0.28, 0.80), 0.92),
            secondary_container: hsl_to_rgb(h, sat(0.34, 0.10, 0.34), 0.21),
            surface_dim: hsl_to_rgb(h, sat(0.28, 0.06, 0.20), 0.045),
            surface: hsl_to_rgb(h, sat(0.24, 0.06, 0.17), 0.075),
            surface_container: hsl_to_rgb(h, sat(0.22, 0.05, 0.16), 0.115),
            surface_container_high: hsl_to_rgb(h, sat(0.22, 0.05, 0.16), 0.158),
            outline_variant: {
                let b = hsl_to_rgb(h, sat(0.28, 0.06, 0.24), 0.36);
                Color::from_rgba(b.r, b.g, b.b, 0.30)
            },
        }
    }
}

fn rgb_to_hsl(c: Color) -> (f32, f32, f32) {
    let max = c.r.max(c.g).max(c.b);
    let min = c.r.min(c.g).min(c.b);
    let l = (max + min) * 0.5;
    let d = max - min;
    if d < 1e-5 {
        return (0.0, 0.0, l);
    }
    let s = if l > 0.5 {
        d / (2.0 - max - min)
    } else {
        d / (max + min)
    };
    let h = if (max - c.r).abs() < 1e-5 {
        ((c.g - c.b) / d + if c.g < c.b { 6.0 } else { 0.0 }) / 6.0
    } else if (max - c.g).abs() < 1e-5 {
        ((c.b - c.r) / d + 2.0) / 6.0
    } else {
        ((c.r - c.g) / d + 4.0) / 6.0
    };
    (h, s.clamp(0.0, 1.0), l.clamp(0.0, 1.0))
}

fn hsl_to_rgb(h: f32, s: f32, l: f32) -> Color {
    if s < 1e-5 {
        return Color::from_rgb(l, l, l);
    }
    let q = if l < 0.5 {
        l * (1.0 + s)
    } else {
        l + s - l * s
    };
    let p = 2.0 * l - q;
    let hue2rgb = |mut t: f32| {
        if t < 0.0 {
            t += 1.0;
        }
        if t > 1.0 {
            t -= 1.0;
        }
        if t < 1.0 / 6.0 {
            p + (q - p) * 6.0 * t
        } else if t < 1.0 / 2.0 {
            q
        } else if t < 2.0 / 3.0 {
            p + (q - p) * (2.0 / 3.0 - t) * 6.0
        } else {
            p
        }
    };
    Color::from_rgb(
        hue2rgb(h + 1.0 / 3.0).clamp(0.0, 1.0),
        hue2rgb(h).clamp(0.0, 1.0),
        hue2rgb(h - 1.0 / 3.0).clamp(0.0, 1.0),
    )
}

#[derive(Debug, Clone, Copy)]
pub struct ThemeSurfaces {
    pub base: Color,
    pub surface: Color,
    pub card: Color,
}

impl ThemeSurfaces {
    pub fn from_preset(preset: ThemePreset) -> Self {
        match preset {
            ThemePreset::MaterialYou => {
                let m = M3Palette::from_seed(Color::from_rgb(0.55, 0.36, 0.85));
                Self {
                    base: m.surface_dim,
                    surface: m.surface,
                    card: m.surface_container,
                }
            }
            ThemePreset::Obsidian => Self {
                base: Color::from_rgb(0.018, 0.018, 0.022),
                surface: Color::from_rgb(0.055, 0.055, 0.063),
                card: Color::from_rgb(0.098, 0.098, 0.110),
            },
            ThemePreset::OledBlack => Self {
                base: Color::from_rgb(0.0, 0.0, 0.0),
                surface: Color::from_rgb(0.024, 0.024, 0.028),
                card: Color::from_rgb(0.065, 0.065, 0.072),
            },
            ThemePreset::SpotifySlate => Self {
                base: Color::from_rgb(0.0, 0.0, 0.0),
                surface: Color::from_rgb(0.071, 0.071, 0.071), // #121212
                card: Color::from_rgb(0.118, 0.118, 0.118),    // #1E1E1E
            },
            ThemePreset::MidnightBlue => Self {
                base: Color::from_rgb(0.015, 0.022, 0.042),
                surface: Color::from_rgb(0.038, 0.052, 0.088),
                card: Color::from_rgb(0.072, 0.094, 0.145),
            },
            ThemePreset::WarmCharcoal => Self {
                base: Color::from_rgb(0.032, 0.026, 0.024),
                surface: Color::from_rgb(0.072, 0.060, 0.056),
                card: Color::from_rgb(0.118, 0.098, 0.092),
            },
        }
    }
}

#[derive(Debug, Clone, Copy)]
pub struct Palette {
    pub accent: Color,
    pub ambient: Color,
    pub surfaces: ThemeSurfaces,
    pub m3: M3Palette,
    pub glow_intensity: f32,
    pub card_radius: f32,
    pub art_radius: f32,
}

impl Default for Palette {
    fn default() -> Self {
        let ambient = Color::from_rgb(0.28, 0.08, 0.11);
        let m3 = M3Palette::from_seed(ambient);
        Self {
            accent: m3.primary,
            ambient,
            surfaces: ThemeSurfaces::from_preset(ThemePreset::Obsidian),
            m3,
            glow_intensity: 0.36,
            card_radius: 12.0,
            art_radius: 10.0,
        }
    }
}

impl Palette {
    pub fn resolve(
        preset: ThemePreset,
        mode: AccentMode,
        crossfaded_ambient: Color,
        glow_intensity: f32,
        card_radius: f32,
        art_radius: f32,
    ) -> Self {
        let seed = match mode {
            AccentMode::YtmRed => YTM_RED,
            AccentMode::DynamicAlbum => crossfaded_ambient,
            AccentMode::Custom(rgb) => Color::from_rgb(
                ((rgb >> 16) & 0xFF) as f32 / 255.0,
                ((rgb >> 8) & 0xFF) as f32 / 255.0,
                (rgb & 0xFF) as f32 / 255.0,
            ),
        };
        let m3 = M3Palette::from_seed(seed);
        let accent = match mode {
            AccentMode::YtmRed => YTM_RED,
            AccentMode::DynamicAlbum => m3.primary,
            AccentMode::Custom(_) => {
                if preset == ThemePreset::MaterialYou {
                    m3.primary
                } else {
                    boost_for_accent(seed)
                }
            }
        };
        // Full Material You tonal surfaces on MaterialYou preset, plus gentle tonal wash with DynamicAlbum!
        let surfaces = match preset {
            ThemePreset::MaterialYou => ThemeSurfaces {
                base: m3.surface_dim,
                surface: m3.surface,
                card: m3.surface_container,
            },
            _ if mode == AccentMode::DynamicAlbum => {
                let s = ThemeSurfaces::from_preset(preset);
                ThemeSurfaces {
                    base: if preset == ThemePreset::OledBlack {
                        Color::BLACK
                    } else {
                        blend(s.base, m3.surface_dim, 0.55)
                    },
                    surface: blend(s.surface, m3.surface, 0.52),
                    card: blend(s.card, m3.surface_container, 0.48),
                }
            }
            _ => ThemeSurfaces::from_preset(preset),
        };
        Self {
            accent,
            ambient: crossfaded_ambient,
            surfaces,
            m3,
            glow_intensity: glow_intensity.clamp(0.0, 1.0),
            card_radius: card_radius.clamp(0.0, 20.0),
            art_radius: art_radius.clamp(0.0, 20.0),
        }
    }

    /// Deep ambient watch/now-playing gradient inspired by real YTMusic Watch + Spotify Canvas.
    pub fn now_playing_bg(&self, breathe_boost: f32) -> Background {
        let g = (self.glow_intensity * (0.85 + breathe_boost * 0.25)).clamp(0.05, 0.90);
        let top = Color::from_rgb(
            (self.surfaces.base.r + self.ambient.r * g * 0.52).clamp(0.0, 0.42),
            (self.surfaces.base.g + self.ambient.g * g * 0.52).clamp(0.0, 0.36),
            (self.surfaces.base.b + self.ambient.b * g * 0.52).clamp(0.0, 0.42),
        );
        let mid = Color::from_rgb(
            (self.surfaces.base.r + self.ambient.r * g * 0.26).clamp(0.0, 0.22),
            (self.surfaces.base.g + self.ambient.g * g * 0.26).clamp(0.0, 0.20),
            (self.surfaces.base.b + self.ambient.b * g * 0.26).clamp(0.0, 0.22),
        );
        let bot = self.surfaces.base;
        Background::Gradient(Gradient::Linear(
            Linear::new(Radians(std::f32::consts::PI * 0.92))
                .add_stop(0.0, top)
                .add_stop(0.55, mid)
                .add_stop(1.0, bot),
        ))
    }

    /// Ambient top hero gradient fading seamlessly into the theme surface.
    pub fn hero_gradient(&self, scale: f32) -> Background {
        let intensity = (self.glow_intensity * scale).clamp(0.0, 0.68);
        let c = Color::from_rgba(self.ambient.r, self.ambient.g, self.ambient.b, intensity);
        let mid = Color::from_rgba(
            self.ambient.r * 0.45,
            self.ambient.g * 0.45,
            self.ambient.b * 0.45,
            intensity * 0.42,
        );
        Background::Gradient(Gradient::Linear(
            Linear::new(Radians(std::f32::consts::PI))
                .add_stop(0.0, c)
                .add_stop(0.58, mid)
                .add_stop(1.0, self.surfaces.surface),
        ))
    }
}

pub fn parse_hex_color(hex: &str) -> Option<u32> {
    let cleaned = hex.trim().trim_start_matches('#');
    if cleaned.len() != 6 {
        return None;
    }
    u32::from_str_radix(cleaned, 16).ok()
}

fn blend(a: Color, b: Color, t: f32) -> Color {
    let t = t.clamp(0.0, 1.0);
    Color::from_rgb(
        a.r + (b.r - a.r) * t,
        a.g + (b.g - a.g) * t,
        a.b + (b.b - a.b) * t,
    )
}

fn boost_for_accent(c: Color) -> Color {
    let max_c = c.r.max(c.g).max(c.b).max(0.01);
    let scale = (0.94 / max_c).clamp(1.0, 2.2);
    Color::from_rgb(
        (c.r * scale).clamp(0.28, 1.0),
        (c.g * scale).clamp(0.28, 1.0),
        (c.b * scale).clamp(0.28, 1.0),
    )
}

pub fn extract_dominant_color(bytes: &[u8]) -> Option<Color> {
    let img = image::load_from_memory(bytes).ok()?;
    let small = img.thumbnail(28, 28).to_rgb8();

    let mut best_r = 0.0f64;
    let mut best_g = 0.0f64;
    let mut best_b = 0.0f64;
    let mut weight_sum = 0.0f64;

    for px in small.pixels() {
        let r = px[0] as f64 / 255.0;
        let g = px[1] as f64 / 255.0;
        let b = px[2] as f64 / 255.0;
        let max_c = r.max(g).max(b);
        let min_c = r.min(g).min(b);
        let sat = if max_c > 0.001 {
            (max_c - min_c) / max_c
        } else {
            0.0
        };
        let lum = 0.2126 * r + 0.7152 * g + 0.0722 * b;
        if lum < 0.08 || lum > 0.90 {
            continue;
        }
        let w = 0.15 + sat * sat * 3.5;
        best_r += r * w;
        best_g += g * w;
        best_b += b * w;
        weight_sum += w;
    }

    if weight_sum < 0.01 {
        return None;
    }

    Some(Color::from_rgb(
        (best_r / weight_sum) as f32,
        (best_g / weight_sum) as f32,
        (best_b / weight_sum) as f32,
    ))
}

/// Generates a silky-smooth, heavily Gaussian-blurred RGBA image (zero banding/noise)
/// for the full-bleed ambient backdrop behind the Now Playing screen.
pub fn generate_blurred_backdrop(bytes: &[u8]) -> Option<(u32, u32, Vec<u8>)> {
    let img = image::load_from_memory(bytes).ok()?;
    let small = img.resize_to_fill(180, 180, image::imageops::FilterType::Triangle);
    let pass1 = image::imageops::blur(&small, 16.0);
    let pass2 = image::imageops::blur(&pass1, 16.0);
    let mut pass3 = image::imageops::blur(&pass2, 10.0);

    let (w, h) = pass3.dimensions();
    let cx = w as f32 * 0.5;
    let cy = h as f32 * 0.45;
    let max_d = (cx * cx + cy * cy).sqrt().max(1.0);

    // Rich saturation lift + silky radial vignette so foreground artwork & lyrics glow cleanly
    for (x, y, px) in pass3.enumerate_pixels_mut() {
        let r = px[0] as f32 / 255.0;
        let g = px[1] as f32 / 255.0;
        let b = px[2] as f32 / 255.0;
        let lum = 0.2126 * r + 0.7152 * g + 0.0722 * b;
        let sat_boost = 1.28;
        let dx = x as f32 - cx;
        let dy = y as f32 - cy;
        let dist = ((dx * dx + dy * dy).sqrt() / max_d).clamp(0.0, 1.0);
        // Stronger velvet vignette floor keeps bright/white covers reliably readable under lyrics.
        let vignette = 0.50 - dist * 0.26;
        let dr = (lum + (r - lum) * sat_boost).clamp(0.0, 1.0) * vignette;
        let dg = (lum + (g - lum) * sat_boost).clamp(0.0, 1.0) * vignette;
        let db = (lum + (b - lum) * sat_boost).clamp(0.0, 1.0) * vignette;
        px[0] = (dr * 255.0) as u8;
        px[1] = (dg * 255.0) as u8;
        px[2] = (db * 255.0) as u8;
        px[3] = 255;
    }

    Some((w, h, pass3.into_raw()))
}

pub fn shell_panel_style(pal: Palette) -> impl Fn(&Theme) -> container::Style {
    move |_| container::Style {
        background: Some(Background::Color(pal.surfaces.surface)),
        border: Border {
            color: pal.m3.outline_variant,
            width: 1.0,
            radius: Radius::from(14.0),
        },
        ..Default::default()
    }
}

pub fn card_style(pal: Palette) -> impl Fn(&Theme) -> container::Style {
    move |_| container::Style {
        background: Some(Background::Color(pal.surfaces.card)),
        border: Border {
            color: Color::from_rgba(pal.m3.primary.r, pal.m3.primary.g, pal.m3.primary.b, 0.08),
            width: 1.0,
            radius: Radius::from(pal.card_radius),
        },
        ..Default::default()
    }
}

pub fn card_style_default(_theme: &Theme) -> container::Style {
    container::Style {
        background: Some(Background::Color(Color::from_rgb(0.098, 0.098, 0.110))),
        border: Border {
            color: Color::from_rgba(1.0, 1.0, 1.0, 0.045),
            width: 1.0,
            radius: Radius::from(10.0),
        },
        ..Default::default()
    }
}

pub fn art_placeholder_style(_theme: &Theme) -> container::Style {
    container::Style {
        background: Some(Background::Gradient(Gradient::Linear(
            Linear::new(Radians(std::f32::consts::FRAC_PI_4))
                .add_stop(0.0, Color::from_rgb(0.16, 0.16, 0.19))
                .add_stop(1.0, Color::from_rgb(0.10, 0.10, 0.12)),
        ))),
        border: Border {
            color: BORDER_HAIRLINE,
            width: 1.0,
            radius: Radius::from(8.0),
        },
        ..Default::default()
    }
}

pub fn popover_style(_theme: &Theme) -> container::Style {
    container::Style {
        background: Some(Background::Color(Color::from_rgba(0.105, 0.105, 0.120, 0.98))),
        border: Border {
            color: Color::from_rgba(1.0, 1.0, 1.0, 0.12),
            width: 1.0,
            radius: Radius::from(14.0),
        },
        shadow: Shadow {
            color: Color::from_rgba(0.0, 0.0, 0.0, 0.72),
            offset: Vector::new(0.0, 10.0),
            blur_radius: 28.0,
        },
        ..Default::default()
    }
}

pub fn player_bar_style(pal: Palette) -> impl Fn(&Theme) -> container::Style {
    move |_| container::Style {
        background: Some(Background::Color(pal.surfaces.base)),
        border: Border {
            color: BORDER_HAIRLINE,
            width: 1.0,
            radius: Radius::from(0.0),
        },
        ..Default::default()
    }
}

pub fn ghost_button_style(_theme: &Theme, status: button::Status) -> button::Style {
    let (bg, text_color, border) = match status {
        button::Status::Hovered => (
            Some(Background::Color(Color::from_rgba(1.0, 1.0, 1.0, 0.09))),
            TEXT_PRIMARY,
            Border {
                radius: Radius::from(RAD_SM),
                ..Default::default()
            },
        ),
        button::Status::Pressed => (
            Some(Background::Color(Color::from_rgba(1.0, 1.0, 1.0, 0.14))),
            TEXT_PRIMARY,
            Border {
                color: Color::from_rgba(1.0, 1.0, 1.0, 0.12),
                width: 1.0,
                radius: Radius::from(RAD_SM),
            },
        ),
        button::Status::Disabled => (
            None,
            Color::from_rgba(TEXT_MUTED.r, TEXT_MUTED.g, TEXT_MUTED.b, 0.46),
            Border {
                radius: Radius::from(RAD_SM),
                ..Default::default()
            },
        ),
        button::Status::Active => (
            None,
            TEXT_PRIMARY,
            Border {
                radius: Radius::from(RAD_SM),
                ..Default::default()
            },
        ),
    };
    button::Style {
        background: bg,
        text_color,
        border,
        ..Default::default()
    }
}

pub fn row_button_style(is_active: bool) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |_theme, status| {
        let bg = if matches!(status, button::Status::Hovered) {
            Some(Background::Color(Color::from_rgba(1.0, 1.0, 1.0, 0.08)))
        } else if matches!(status, button::Status::Pressed) {
            Some(Background::Color(Color::from_rgba(1.0, 1.0, 1.0, 0.12)))
        } else if is_active {
            Some(Background::Color(Color::from_rgba(1.0, 1.0, 1.0, 0.06)))
        } else {
            None
        };
        button::Style {
            background: bg,
            text_color: TEXT_PRIMARY,
            border: Border {
                radius: Radius::from(6.0),
                ..Default::default()
            },
            ..Default::default()
        }
    }
}

pub fn media_card_button_style(pal: Palette) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |_theme, status| {
        let tonal_hover = blend(
            blend(pal.surfaces.card, pal.m3.surface_container_high, 0.55),
            Color::WHITE,
            0.045,
        );
        let tonal_pressed = blend(tonal_hover, Color::WHITE, 0.05);
        let (bg, border_color, text_color) = match status {
            button::Status::Hovered => (
                tonal_hover,
                Color::from_rgba(1.0, 1.0, 1.0, 0.12),
                TEXT_PRIMARY,
            ),
            button::Status::Pressed => (
                tonal_pressed,
                Color::from_rgba(1.0, 1.0, 1.0, 0.18),
                TEXT_PRIMARY,
            ),
            button::Status::Disabled => (
                Color::from_rgba(pal.surfaces.card.r, pal.surfaces.card.g, pal.surfaces.card.b, 0.52),
                Color::from_rgba(1.0, 1.0, 1.0, 0.02),
                Color::from_rgba(TEXT_MUTED.r, TEXT_MUTED.g, TEXT_MUTED.b, 0.48),
            ),
            button::Status::Active => (
                pal.surfaces.card,
                Color::from_rgba(1.0, 1.0, 1.0, 0.04),
                TEXT_PRIMARY,
            ),
        };
        button::Style {
            background: Some(Background::Color(bg)),
            text_color,
            border: Border {
                color: border_color,
                width: 1.0,
                radius: Radius::from(pal.card_radius),
            },
            shadow: if matches!(status, button::Status::Hovered) {
                Shadow {
                    color: Color::from_rgba(0.0, 0.0, 0.0, 0.45),
                    offset: Vector::new(0.0, 6.0),
                    blur_radius: 16.0,
                }
            } else {
                Shadow::default()
            },
            ..Default::default()
        }
    }
}

pub fn m3_nav_button_style(
    active: bool,
    pal: Palette,
) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |_theme, status| {
        let hovered = matches!(status, button::Status::Hovered);
        let pressed = matches!(status, button::Status::Pressed);
        let disabled = matches!(status, button::Status::Disabled);
        let (bg, border_color, border_w, text_color) = if disabled {
            (
                if active {
                    Some(Background::Color(Color::from_rgba(
                        pal.m3.secondary_container.r,
                        pal.m3.secondary_container.g,
                        pal.m3.secondary_container.b,
                        0.32,
                    )))
                } else {
                    None
                },
                Color::TRANSPARENT,
                0.0,
                Color::from_rgba(TEXT_MUTED.r, TEXT_MUTED.g, TEXT_MUTED.b, 0.46),
            )
        } else if active {
            (
                Some(Background::Color(Color::from_rgba(
                    pal.m3.secondary_container.r,
                    pal.m3.secondary_container.g,
                    pal.m3.secondary_container.b,
                    if pressed {
                        0.98
                    } else if hovered {
                        0.92
                    } else {
                        0.78
                    },
                ))),
                Color::from_rgba(pal.m3.primary.r, pal.m3.primary.g, pal.m3.primary.b, if pressed { 0.30 } else { 0.16 }),
                1.0,
                pal.m3.on_primary_container,
            )
        } else if pressed {
            (
                Some(Background::Color(Color::from_rgba(
                    pal.m3.surface_container_high.r,
                    pal.m3.surface_container_high.g,
                    pal.m3.surface_container_high.b,
                    0.92,
                ))),
                Color::from_rgba(1.0, 1.0, 1.0, 0.08),
                1.0,
                TEXT_PRIMARY,
            )
        } else if hovered {
            (
                Some(Background::Color(Color::from_rgba(
                    pal.m3.surface_container_high.r,
                    pal.m3.surface_container_high.g,
                    pal.m3.surface_container_high.b,
                    0.75,
                ))),
                Color::TRANSPARENT,
                0.0,
                TEXT_PRIMARY,
            )
        } else {
            (None, Color::TRANSPARENT, 0.0, TEXT_SECONDARY)
        };
        button::Style {
            background: bg,
            text_color,
            border: Border {
                color: border_color,
                width: border_w,
                radius: Radius::from(RAD_MD),
            },
            ..Default::default()
        }
    }
}

pub fn nav_button_style(active: bool) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |_theme, status| {
        let (bg, text_color, border) = match status {
            button::Status::Disabled => (
                if active {
                    Some(Background::Color(Color::from_rgba(1.0, 1.0, 1.0, 0.04)))
                } else {
                    None
                },
                Color::from_rgba(TEXT_MUTED.r, TEXT_MUTED.g, TEXT_MUTED.b, 0.46),
                Border {
                    radius: Radius::from(9.0),
                    ..Default::default()
                },
            ),
            button::Status::Pressed => (
                Some(Background::Color(Color::from_rgba(1.0, 1.0, 1.0, if active { 0.16 } else { 0.11 }))),
                TEXT_PRIMARY,
                Border {
                    color: Color::from_rgba(1.0, 1.0, 1.0, 0.12),
                    width: 1.0,
                    radius: Radius::from(9.0),
                },
            ),
            button::Status::Hovered => (
                Some(Background::Color(Color::from_rgba(1.0, 1.0, 1.0, if active { 0.13 } else { 0.07 }))),
                TEXT_PRIMARY,
                Border {
                    radius: Radius::from(9.0),
                    ..Default::default()
                },
            ),
            button::Status::Active => (
                if active {
                    Some(Background::Color(Color::from_rgba(1.0, 1.0, 1.0, 0.10)))
                } else {
                    None
                },
                if active { TEXT_PRIMARY } else { TEXT_SECONDARY },
                Border {
                    radius: Radius::from(9.0),
                    ..Default::default()
                },
            ),
        };
        button::Style {
            background: bg,
            text_color,
            border,
            ..Default::default()
        }
    }
}

/// Truncates a string to at most `max_chars` characters, appending `…` cleanly.
pub fn truncate_ellipsis(s: &str, max_chars: usize) -> String {
    let mut chars = s.chars();
    let prefix: String = chars.by_ref().take(max_chars).collect();
    if chars.next().is_some() {
        format!("{}…", prefix.trim_end())
    } else {
        prefix
    }
}

/// Subtle hairline divider matching `BORDER_HAIRLINE`.
pub fn hairline_rule_style(_theme: &Theme) -> rule::Style {
    rule::Style {
        color: BORDER_HAIRLINE,
        radius: Radius::from(0.0),
        fill_mode: rule::FillMode::Full,
        snap: true,
    }
}

/// Quiet bordered secondary action button (distinct from selected pills/chips).
pub fn secondary_button_style(_theme: &Theme, status: button::Status) -> button::Style {
    let (bg, border_alpha, text_color) = match status {
        button::Status::Hovered => (Color::from_rgba(1.0, 1.0, 1.0, 0.14), 0.22, TEXT_PRIMARY),
        button::Status::Pressed => (Color::from_rgba(1.0, 1.0, 1.0, 0.20), 0.30, TEXT_PRIMARY),
        button::Status::Disabled => (
            Color::from_rgba(1.0, 1.0, 1.0, 0.03),
            0.06,
            Color::from_rgba(TEXT_MUTED.r, TEXT_MUTED.g, TEXT_MUTED.b, 0.46),
        ),
        button::Status::Active => (Color::from_rgba(1.0, 1.0, 1.0, 0.08), 0.14, TEXT_PRIMARY),
    };
    button::Style {
        background: Some(Background::Color(bg)),
        text_color,
        border: Border {
            color: Color::from_rgba(1.0, 1.0, 1.0, border_alpha),
            width: 1.0,
            radius: Radius::from(18.0),
        },
        ..Default::default()
    }
}

pub fn pill_button_style(
    active: bool,
    accent: Color,
) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |_theme, status| {
        let hovered = matches!(status, button::Status::Hovered);
        let pressed = matches!(status, button::Status::Pressed);
        let disabled = matches!(status, button::Status::Disabled);
        let (bg, text_color, border_color) = if disabled {
            (
                Color::from_rgba(
                    if active { accent.r } else { 1.0 },
                    if active { accent.g } else { 1.0 },
                    if active { accent.b } else { 1.0 },
                    if active { 0.24 } else { 0.04 },
                ),
                Color::from_rgba(TEXT_MUTED.r, TEXT_MUTED.g, TEXT_MUTED.b, 0.48),
                Color::from_rgba(1.0, 1.0, 1.0, 0.05),
            )
        } else if active {
            let base_fg = on_color(accent);
            let c = if pressed {
                blend(accent, Color::BLACK, 0.12)
            } else if hovered {
                // Shift gently toward the side that boosts contrast even further on hover.
                if base_fg == ON_DARK {
                    blend(accent, Color::WHITE, 0.09)
                } else {
                    blend(accent, Color::BLACK, 0.09)
                }
            } else {
                accent
            };
            let fg = on_color(c);
            (c, fg, Color::from_rgba(1.0, 1.0, 1.0, if pressed { 0.26 } else { 0.14 }))
        } else if pressed {
            (
                Color::from_rgba(1.0, 1.0, 1.0, 0.20),
                TEXT_PRIMARY,
                Color::from_rgba(1.0, 1.0, 1.0, 0.16),
            )
        } else if hovered {
            (
                Color::from_rgba(1.0, 1.0, 1.0, 0.14),
                TEXT_PRIMARY,
                Color::from_rgba(1.0, 1.0, 1.0, 0.10),
            )
        } else {
            (
                Color::from_rgba(1.0, 1.0, 1.0, 0.08),
                TEXT_PRIMARY,
                Color::from_rgba(1.0, 1.0, 1.0, 0.06),
            )
        };
        button::Style {
            background: Some(Background::Color(bg)),
            text_color,
            border: Border {
                color: border_color,
                width: 1.0,
                radius: Radius::from(18.0),
            },
            ..Default::default()
        }
    }
}

/// Crisp white active chip matching the real YouTube Music Watch screen reference!
pub fn white_chip_style(active: bool) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |_theme, status| {
        let hovered = matches!(status, button::Status::Hovered);
        let pressed = matches!(status, button::Status::Pressed);
        let disabled = matches!(status, button::Status::Disabled);
        let (bg, fg, border_color) = if disabled {
            (
                Color::from_rgba(1.0, 1.0, 1.0, if active { 0.22 } else { 0.04 }),
                Color::from_rgba(TEXT_MUTED.r, TEXT_MUTED.g, TEXT_MUTED.b, 0.46),
                Color::TRANSPARENT,
            )
        } else if active {
            (
                if pressed {
                    Color::from_rgb(0.84, 0.84, 0.86)
                } else if hovered {
                    Color::from_rgb(0.92, 0.92, 0.92)
                } else {
                    Color::WHITE
                },
                ON_DARK,
                Color::TRANSPARENT,
            )
        } else {
            (
                if pressed {
                    Color::from_rgba(1.0, 1.0, 1.0, 0.22)
                } else if hovered {
                    Color::from_rgba(1.0, 1.0, 1.0, 0.16)
                } else {
                    Color::from_rgba(1.0, 1.0, 1.0, 0.09)
                },
                TEXT_PRIMARY,
                if pressed {
                    Color::from_rgba(1.0, 1.0, 1.0, 0.16)
                } else {
                    Color::TRANSPARENT
                },
            )
        };
        button::Style {
            background: Some(Background::Color(bg)),
            text_color: fg,
            border: Border {
                color: border_color,
                width: if pressed && !active { 1.0 } else { 0.0 },
                radius: Radius::from(RAD_SM),
            },
            ..Default::default()
        }
    }
}

pub fn play_circle_button_style(accent: Color) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |_theme, status| {
        let (base_bg, _base_fg) = contrast_badge_colors(accent);
        let (bg, border_color, border_w) = match status {
            button::Status::Hovered => (
                blend(base_bg, Color::WHITE, 0.12),
                Color::from_rgba(1.0, 1.0, 1.0, 0.22),
                1.0,
            ),
            button::Status::Pressed => (
                blend(base_bg, Color::BLACK, 0.14),
                Color::from_rgba(1.0, 1.0, 1.0, 0.28),
                1.0,
            ),
            button::Status::Disabled => (
                Color::from_rgba(base_bg.r, base_bg.g, base_bg.b, 0.28),
                Color::TRANSPARENT,
                0.0,
            ),
            button::Status::Active => (base_bg, base_bg, 0.0),
        };
        let text_color = if matches!(status, button::Status::Disabled) {
            Color::from_rgba(TEXT_MUTED.r, TEXT_MUTED.g, TEXT_MUTED.b, 0.48)
        } else {
            on_color(bg)
        };
        button::Style {
            background: Some(Background::Color(bg)),
            text_color,
            border: Border {
                color: border_color,
                width: border_w,
                radius: Radius::from(RAD_PILL),
            },
            ..Default::default()
        }
    }
}

#[allow(dead_code)]
pub fn accent_circle_button_style(accent: Color) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |_theme, status| {
        let hovered = matches!(status, button::Status::Hovered);
        let bg = if hovered {
            Color::from_rgb(
                (accent.r * 1.14).min(1.0),
                (accent.g * 1.14).min(1.0),
                (accent.b * 1.14).min(1.0),
            )
        } else {
            accent
        };
        button::Style {
            background: Some(Background::Color(bg)),
            text_color: TEXT_PRIMARY,
            border: Border {
                radius: Radius::from(22.0),
                ..Default::default()
            },
            ..Default::default()
        }
    }
}

pub fn search_input_style(_theme: &Theme, status: text_input::Status) -> text_input::Style {
    let (bg, border_color, border_w, value_color, placeholder_color) = match status {
        text_input::Status::Focused { .. } => (
            Color::from_rgb(0.145, 0.145, 0.165),
            FOCUS_RING,
            2.0,
            TEXT_PRIMARY,
            TEXT_MUTED,
        ),
        text_input::Status::Hovered => (
            Color::from_rgb(0.130, 0.130, 0.148),
            Color::from_rgba(1.0, 1.0, 1.0, 0.22),
            1.0,
            TEXT_PRIMARY,
            TEXT_MUTED,
        ),
        text_input::Status::Disabled => (
            Color::from_rgba(0.085, 0.085, 0.098, 0.65),
            Color::from_rgba(1.0, 1.0, 1.0, 0.05),
            1.0,
            Color::from_rgba(TEXT_MUTED.r, TEXT_MUTED.g, TEXT_MUTED.b, 0.46),
            Color::from_rgba(TEXT_MUTED.r, TEXT_MUTED.g, TEXT_MUTED.b, 0.36),
        ),
        text_input::Status::Active => (
            Color::from_rgb(0.105, 0.105, 0.120),
            Color::from_rgba(1.0, 1.0, 1.0, 0.09),
            1.0,
            TEXT_PRIMARY,
            TEXT_MUTED,
        ),
    };
    text_input::Style {
        background: Background::Color(bg),
        border: Border {
            color: border_color,
            width: border_w,
            radius: Radius::from(20.0),
        },
        icon: TEXT_SECONDARY,
        placeholder: placeholder_color,
        value: value_color,
        selection: Color::from_rgba(1.0, 0.15, 0.25, 0.38),
    }
}

pub fn inner_search_input_style(_theme: &Theme, _status: text_input::Status) -> text_input::Style {
    text_input::Style {
        background: Background::Color(Color::TRANSPARENT),
        border: Border::default(),
        icon: TEXT_SECONDARY,
        placeholder: TEXT_MUTED,
        value: TEXT_PRIMARY,
        selection: Color::from_rgba(1.0, 0.15, 0.25, 0.38),
    }
}

pub fn liked_badge_style(_theme: &Theme) -> container::Style {
    container::Style {
        background: Some(Background::Gradient(Gradient::Linear(
            Linear::new(Radians(std::f32::consts::FRAC_PI_4))
                .add_stop(0.0, Color::from_rgb(0.38, 0.14, 0.72))
                .add_stop(1.0, Color::from_rgb(0.72, 0.08, 0.28)),
        ))),
        border: Border {
            radius: Radius::from(6.0),
            ..Default::default()
        },
        ..Default::default()
    }
}

pub fn offline_badge_style(_theme: &Theme) -> container::Style {
    container::Style {
        background: Some(Background::Gradient(Gradient::Linear(
            Linear::new(Radians(std::f32::consts::FRAC_PI_4))
                .add_stop(0.0, Color::from_rgb(0.04, 0.34, 0.18))
                .add_stop(1.0, Color::from_rgb(0.055, 0.478, 0.235)),
        ))),
        border: Border {
            radius: Radius::from(6.0),
            ..Default::default()
        },
        ..Default::default()
    }
}

pub fn accent_toggler_style(accent: Color) -> impl Fn(&Theme, toggler::Status) -> toggler::Style {
    move |_theme, status| {
        let is_on = matches!(
            status,
            toggler::Status::Active { is_toggled: true }
                | toggler::Status::Hovered { is_toggled: true }
        );
        let hovered = matches!(status, toggler::Status::Hovered { .. });
        let bg = if is_on {
            if hovered {
                Color::from_rgb(
                    (accent.r * 1.12).min(1.0),
                    (accent.g * 1.12).min(1.0),
                    (accent.b * 1.12).min(1.0),
                )
            } else {
                accent
            }
        } else if hovered {
            Color::from_rgba(1.0, 1.0, 1.0, 0.22)
        } else {
            Color::from_rgba(1.0, 1.0, 1.0, 0.14)
        };
        toggler::Style {
            background: Background::Color(bg),
            background_border_width: 0.0,
            background_border_color: Color::TRANSPARENT,
            foreground: Background::Color(TEXT_PRIMARY),
            foreground_border_width: 0.0,
            foreground_border_color: Color::TRANSPARENT,
            text_color: Some(TEXT_PRIMARY),
            border_radius: Some(Radius::from(12.0)),
            padding_ratio: 0.14,
        }
    }
}

pub fn accent_slider_style(accent: Color) -> impl Fn(&Theme, slider::Status) -> slider::Style {
    move |_theme, status| {
        let active = matches!(status, slider::Status::Hovered | slider::Status::Dragged);
        slider::Style {
            rail: slider::Rail {
                backgrounds: (
                    Background::Color(accent),
                    Background::Color(Color::from_rgba(1.0, 1.0, 1.0, 0.18)),
                ),
                width: if active { 5.0 } else { 4.0 },
                border: Border {
                    radius: Radius::from(3.0),
                    ..Default::default()
                },
            },
            handle: slider::Handle {
                shape: slider::HandleShape::Circle {
                    radius: if active { 7.0 } else { 5.5 },
                },
                background: Background::Color(TEXT_PRIMARY),
                border_width: 1.5,
                border_color: accent,
            },
        }
    }
}

pub fn subtle_scrollable_style(_theme: &Theme, status: scrollable::Status) -> scrollable::Style {
    let scroller_color = match status {
        scrollable::Status::Hovered { .. } | scrollable::Status::Dragged { .. } => {
            Color::from_rgba(1.0, 1.0, 1.0, 0.28)
        }
        _ => Color::from_rgba(1.0, 1.0, 1.0, 0.12),
    };
    let rail = scrollable::Rail {
        background: None,
        border: Border::default(),
        scroller: scrollable::Scroller {
            background: Background::Color(scroller_color),
            border: Border {
                radius: Radius::from(4.0),
                ..Default::default()
            },
        },
    };
    scrollable::Style {
        container: container::Style::default(),
        vertical_rail: rail,
        horizontal_rail: rail,
        gap: None,
        auto_scroll: scrollable::AutoScroll {
            background: Background::Color(Color::TRANSPARENT),
            border: Border::default(),
            shadow: Shadow::default(),
            icon: TEXT_SECONDARY,
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wcag_relative_luminance_anchors() {
        assert!((relative_luminance(Color::BLACK) - 0.0).abs() < 1e-5);
        assert!((relative_luminance(Color::WHITE) - 1.0).abs() < 1e-5);
        assert!((contrast_ratio(Color::BLACK, Color::WHITE) - 21.0).abs() < 0.05);
    }

    #[test]
    fn on_color_picks_highest_contrast_for_flagship_accents() {
        let cases = [
            ("YTM_RED", YTM_RED),
            ("SpotifyGreen", SPOTIFY_GREEN),
            ("Cyan", Color::from_rgb8(0x06, 0xB6, 0xD4)),
            ("Amber", Color::from_rgb8(0xF5, 0x9E, 0x0B)),
            ("Violet", Color::from_rgb8(0x8B, 0x5C, 0xF6)),
            ("Navy", Color::from_rgb8(0x1E, 0x3A, 0x8A)),
            ("DeepPurple", Color::from_rgb8(0x4C, 0x1D, 0x95)),
        ];
        for (name, bg) in cases {
            let chosen = on_color(bg);
            let other = if chosen == ON_DARK { ON_LIGHT } else { ON_DARK };
            let cr_chosen = contrast_ratio(bg, chosen);
            let cr_other = contrast_ratio(bg, other);
            assert!(
                cr_chosen >= cr_other,
                "{name}: expected chosen {chosen:?} ({cr_chosen:.2}) >= other ({cr_other:.2})"
            );
            assert!(
                cr_chosen >= 4.49,
                "{name}: expected AA contrast >= 4.5, got {cr_chosen:.2}"
            );
        }
        assert_eq!(on_color(YTM_RED), ON_DARK);
        assert_eq!(on_color(SPOTIFY_GREEN), ON_DARK);
        assert_eq!(on_color(Color::from_rgb8(0x06, 0xB6, 0xD4)), ON_DARK);
        assert_eq!(on_color(Color::from_rgb8(0xF5, 0x9E, 0x0B)), ON_DARK);
        assert_eq!(on_color(Color::from_rgb8(0x8B, 0x5C, 0xF6)), ON_DARK);
        assert_eq!(on_color(Color::from_rgb8(0x1E, 0x3A, 0x8A)), ON_LIGHT);
        assert_eq!(on_color(Color::from_rgb8(0x4C, 0x1D, 0x95)), ON_LIGHT);
    }

    #[test]
    fn contrast_badge_colors_always_clears_aa_and_lifts_darks() {
        let accents = [
            Color::from_rgb8(0x05, 0x05, 0x08),
            Color::from_rgb8(0x1E, 0x3A, 0x8A),
            Color::from_rgb8(0x4C, 0x1D, 0x95),
            Color::from_rgb8(0xE8, 0x28, 0x50),
            Color::from_rgb8(0x78, 0x78, 0x78),
            YTM_RED,
            SPOTIFY_GREEN,
            Color::WHITE,
        ];
        for acc in accents {
            let (bg, fg) = contrast_badge_colors(acc);
            let cr = contrast_ratio(bg, fg);
            assert!(cr >= 4.5, "accent {acc:?} -> bg {bg:?} fg {fg:?} CR {cr:.2} < 4.5");
            assert!(
                relative_luminance(bg) >= 0.044,
                "accent {acc:?} was not lifted off dark background: L={:.4}",
                relative_luminance(bg)
            );
        }
    }

    #[test]
    fn neutral_seed_stays_neutral_in_m3_palette() {
        let m3 = M3Palette::from_seed(Color::from_rgb8(0x40, 0x40, 0x40));
        assert!((m3.primary.r - m3.primary.g).abs() < 1e-4);
        assert!((m3.primary.g - m3.primary.b).abs() < 1e-4);
        assert!((m3.surface.r - m3.surface.b).abs() < 1e-4);
    }
}
