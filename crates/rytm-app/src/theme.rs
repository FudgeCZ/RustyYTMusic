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

pub const BORDER_HAIRLINE: Color = Color::from_rgba(1.0, 1.0, 1.0, 0.065);
pub const YTM_RED: Color = Color::from_rgb(1.0, 0.0, 0.20); // #FF0033
pub const TEXT_PRIMARY: Color = Color::from_rgb(0.98, 0.98, 0.99);
pub const TEXT_SECONDARY: Color = Color::from_rgb(0.66, 0.66, 0.70);
pub const TEXT_MUTED: Color = Color::from_rgb(0.44, 0.44, 0.49);
pub const SPOTIFY_GREEN: Color = Color::from_rgb(0.114, 0.725, 0.329);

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
        // Keep chroma tasteful even on very gray or neon album covers
        let c = if s < 0.08 { 0.14 } else { s.clamp(0.28, 0.88) };
        Self {
            primary: hsl_to_rgb(h, (c * 0.92).clamp(0.32, 0.84), 0.78),
            on_primary: hsl_to_rgb(h, (c * 0.70).clamp(0.22, 0.65), 0.14),
            primary_container: hsl_to_rgb(h, (c * 0.68).clamp(0.24, 0.62), 0.28),
            on_primary_container: hsl_to_rgb(h, (c * 0.85).clamp(0.28, 0.80), 0.92),
            secondary_container: hsl_to_rgb(h, (c * 0.34).clamp(0.10, 0.34), 0.21),
            surface_dim: hsl_to_rgb(h, (c * 0.28).clamp(0.06, 0.20), 0.045),
            surface: hsl_to_rgb(h, (c * 0.24).clamp(0.06, 0.17), 0.075),
            surface_container: hsl_to_rgb(h, (c * 0.22).clamp(0.05, 0.16), 0.115),
            surface_container_high: hsl_to_rgb(h, (c * 0.22).clamp(0.05, 0.16), 0.158),
            outline_variant: {
                let b = hsl_to_rgb(h, (c * 0.28).clamp(0.06, 0.24), 0.36);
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
                    base: blend(s.base, m3.surface_dim, 0.55),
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
        let sat_boost = 1.38;
        let dx = x as f32 - cx;
        let dy = y as f32 - cy;
        let dist = ((dx * dx + dy * dy).sqrt() / max_d).clamp(0.0, 1.0);
        let vignette = 0.64 - dist * 0.30; // Brighter atmospheric center, velvet-dark edges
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
    let bg = match status {
        button::Status::Hovered => Some(Background::Color(Color::from_rgba(1.0, 1.0, 1.0, 0.09))),
        button::Status::Pressed => Some(Background::Color(Color::from_rgba(1.0, 1.0, 1.0, 0.14))),
        _ => None,
    };
    button::Style {
        background: bg,
        text_color: TEXT_PRIMARY,
        border: Border {
            radius: Radius::from(8.0),
            ..Default::default()
        },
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
        let (bg, border_color) = match status {
            button::Status::Hovered => (
                Color::from_rgb(
                    (pal.surfaces.card.r + 0.05).min(1.0),
                    (pal.surfaces.card.g + 0.05).min(1.0),
                    (pal.surfaces.card.b + 0.05).min(1.0),
                ),
                Color::from_rgba(1.0, 1.0, 1.0, 0.10),
            ),
            button::Status::Pressed => (
                Color::from_rgb(
                    (pal.surfaces.card.r + 0.08).min(1.0),
                    (pal.surfaces.card.g + 0.08).min(1.0),
                    (pal.surfaces.card.b + 0.08).min(1.0),
                ),
                Color::from_rgba(1.0, 1.0, 1.0, 0.15),
            ),
            _ => (pal.surfaces.card, Color::from_rgba(1.0, 1.0, 1.0, 0.035)),
        };
        button::Style {
            background: Some(Background::Color(bg)),
            text_color: TEXT_PRIMARY,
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
        let (bg, border_color) = if active {
            (
                Some(Background::Color(Color::from_rgba(
                    pal.m3.secondary_container.r,
                    pal.m3.secondary_container.g,
                    pal.m3.secondary_container.b,
                    if hovered { 0.92 } else { 0.78 },
                ))),
                Color::from_rgba(pal.m3.primary.r, pal.m3.primary.g, pal.m3.primary.b, 0.16),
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
            )
        } else {
            (None, Color::TRANSPARENT)
        };
        button::Style {
            background: bg,
            text_color: if active {
                pal.m3.on_primary_container
            } else {
                TEXT_SECONDARY
            },
            border: Border {
                color: border_color,
                width: if active { 1.0 } else { 0.0 },
                radius: Radius::from(12.0),
            },
            ..Default::default()
        }
    }
}

pub fn nav_button_style(active: bool) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |_theme, status| {
        let bg = if active {
            Some(Background::Color(Color::from_rgba(1.0, 1.0, 1.0, 0.10)))
        } else if matches!(status, button::Status::Hovered) {
            Some(Background::Color(Color::from_rgba(1.0, 1.0, 1.0, 0.06)))
        } else {
            None
        };
        button::Style {
            background: bg,
            text_color: if active { TEXT_PRIMARY } else { TEXT_SECONDARY },
            border: Border {
                radius: Radius::from(9.0),
                ..Default::default()
            },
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
    let (bg, border_alpha) = match status {
        button::Status::Hovered => (Color::from_rgba(1.0, 1.0, 1.0, 0.14), 0.22),
        button::Status::Pressed => (Color::from_rgba(1.0, 1.0, 1.0, 0.20), 0.28),
        _ => (Color::from_rgba(1.0, 1.0, 1.0, 0.08), 0.14),
    };
    button::Style {
        background: Some(Background::Color(bg)),
        text_color: TEXT_PRIMARY,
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
        let (bg, text_color) = if active {
            let c = if hovered {
                Color::from_rgb(
                    (accent.r * 1.10).min(1.0),
                    (accent.g * 1.10).min(1.0),
                    (accent.b * 1.10).min(1.0),
                )
            } else {
                accent
            };
            // Ensure crisp text contrast on bright accents (Cyan, Amber, Spotify Green, DynamicAlbum)
            let lum = 0.2126 * c.r + 0.7152 * c.g + 0.0722 * c.b;
            let fg = if lum > 0.50 {
                Color::from_rgb(0.06, 0.06, 0.07)
            } else {
                TEXT_PRIMARY
            };
            (c, fg)
        } else if hovered {
            (Color::from_rgba(1.0, 1.0, 1.0, 0.14), TEXT_PRIMARY)
        } else {
            (Color::from_rgba(1.0, 1.0, 1.0, 0.08), TEXT_PRIMARY)
        };
        button::Style {
            background: Some(Background::Color(bg)),
            text_color,
            border: Border {
                color: Color::from_rgba(1.0, 1.0, 1.0, if active { 0.14 } else { 0.06 }),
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
        let (bg, fg) = if active {
            (
                if hovered {
                    Color::from_rgb(0.92, 0.92, 0.92)
                } else {
                    Color::WHITE
                },
                Color::from_rgb(0.06, 0.06, 0.06),
            )
        } else {
            (
                if hovered {
                    Color::from_rgba(1.0, 1.0, 1.0, 0.16)
                } else {
                    Color::from_rgba(1.0, 1.0, 1.0, 0.09)
                },
                TEXT_PRIMARY,
            )
        };
        button::Style {
            background: Some(Background::Color(bg)),
            text_color: fg,
            border: Border {
                radius: Radius::from(8.0),
                ..Default::default()
            },
            ..Default::default()
        }
    }
}

pub fn play_circle_button_style(_accent: Color) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |_theme, status| {
        let (bg, border_color) = match status {
            button::Status::Hovered => (Color::WHITE, Color::WHITE),
            button::Status::Pressed => (Color::from_rgb(0.86, 0.86, 0.88), Color::from_rgb(0.86, 0.86, 0.88)),
            _ => (Color::from_rgb(0.96, 0.96, 0.97), Color::from_rgb(0.96, 0.96, 0.97)),
        };
        button::Style {
            background: Some(Background::Color(bg)),
            text_color: Color::from_rgb(0.06, 0.06, 0.07),
            border: Border {
                color: border_color,
                width: 0.0,
                radius: Radius::from(22.0),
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
    let (bg, border_color) = match status {
        text_input::Status::Focused { .. } => (
            Color::from_rgb(0.145, 0.145, 0.165),
            Color::from_rgba(1.0, 1.0, 1.0, 0.34),
        ),
        text_input::Status::Hovered => (
            Color::from_rgb(0.130, 0.130, 0.148),
            Color::from_rgba(1.0, 1.0, 1.0, 0.18),
        ),
        _ => (
            Color::from_rgb(0.105, 0.105, 0.120),
            Color::from_rgba(1.0, 1.0, 1.0, 0.09),
        ),
    };
    text_input::Style {
        background: Background::Color(bg),
        border: Border {
            color: border_color,
            width: 1.0,
            radius: Radius::from(20.0),
        },
        icon: TEXT_SECONDARY,
        placeholder: TEXT_MUTED,
        value: TEXT_PRIMARY,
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
                .add_stop(0.0, Color::from_rgb(0.45, 0.18, 0.85))
                .add_stop(1.0, Color::from_rgb(1.0, 0.10, 0.35)),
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
                .add_stop(0.0, Color::from_rgb(0.06, 0.45, 0.24))
                .add_stop(1.0, SPOTIFY_GREEN),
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
