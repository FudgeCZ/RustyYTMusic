use crate::app::App;
use crate::i18n;
use crate::icons;
use crate::message::{ActivePopover, Message, SettingsCategory};
use crate::theme::{
    self, FS_MICRO, STATUS_ERROR, STATUS_WARNING, TEXT_MUTED, TEXT_PRIMARY, TEXT_SECONDARY,
};
use crate::widgets::{MotionPreview, SeekBar, SpectrumStrip, smooth_h, smooth_v};
use iced::border::Radius;
use iced::widget::{
    button, column, container, row, rule, scrollable, slider, space, text, text_input, toggler,
};
use iced::{Alignment, Background, Border, Color, Element, Length};
use rytm_core::{
    AccentMode, AppLanguage, AudioQuality, DiscordRpcFormat, EqSettings, LyricsAlign,
    LyricsProviderPriority, MiniPlayerMode, MotionPreset, ThemePreset, UiDensity,
    VisualizerColorMode, VisualizerStyle,
};

fn format_bytes_mb(bytes: u64) -> String {
    let mb = bytes as f64 / (1024.0 * 1024.0);
    if mb >= 1024.0 {
        format!("{:.1} GB", mb / 1024.0)
    } else {
        format!("{:.1} MB", mb)
    }
}

fn matches_query(q: &str, keywords: &str) -> bool {
    if q.is_empty() {
        return true;
    }
    let kw = keywords.to_lowercase();
    q.split_whitespace().all(|term| kw.contains(term))
}

fn push_if<'a>(
    items: &mut Vec<Element<'a, Message>>,
    q: &str,
    keywords: &str,
    el: Element<'a, Message>,
) {
    if matches_query(q, keywords) {
        items.push(el);
    }
}

fn push_card<'a>(
    body: iced::widget::Column<'a, Message>,
    pal: theme::Palette,
    title: &'a str,
    items: Vec<Element<'a, Message>>,
    count: &mut usize,
) -> iced::widget::Column<'a, Message> {
    if items.is_empty() {
        return body;
    }
    *count += 1;
    let mut inner = column![].spacing(12).width(Length::Fill);
    for el in items {
        inner = inner.push(el);
    }
    body.push(section_card(pal, title, inner))
}

fn swatch_dot<'a>(color: Color, size: f32) -> Element<'a, Message> {
    container(space::horizontal().width(size).height(size))
        .width(size)
        .height(size)
        .style(move |_| container::Style {
            background: Some(Background::Color(color)),
            border: Border {
                color: Color::from_rgba(1.0, 1.0, 1.0, 0.28),
                width: 1.0,
                radius: Radius::from(size * 0.5),
            },
            ..Default::default()
        })
        .into()
}

fn preset_preview_color(preset: ThemePreset, pal: theme::Palette) -> Color {
    match preset {
        ThemePreset::MaterialYou => pal.m3.primary,
        ThemePreset::Obsidian => Color::from_rgb(0.14, 0.14, 0.18),
        ThemePreset::OledBlack => Color::BLACK,
        ThemePreset::SpotifySlate => Color::from_rgb(0.12, 0.12, 0.12),
        ThemePreset::MidnightBlue => Color::from_rgb(0.10, 0.18, 0.36),
        ThemePreset::WarmCharcoal => Color::from_rgb(0.24, 0.17, 0.14),
    }
}

fn accent_mode_color(mode: AccentMode, pal: theme::Palette) -> Color {
    match mode {
        AccentMode::YtmRed => theme::YTM_RED,
        AccentMode::DynamicAlbum => pal.m3.primary,
        AccentMode::Custom(rgb) => Color::from_rgb(
            ((rgb >> 16) & 0xFF) as f32 / 255.0,
            ((rgb >> 8) & 0xFF) as f32 / 255.0,
            (rgb & 0xFF) as f32 / 255.0,
        ),
    }
}

pub fn view(app: &App) -> Element<'_, Message> {
    let pal = app.palette();
    let s = &app.settings;
    let t = i18n::tr(s.language);
    let is_cs = s.language == AppLanguage::Czech;
    let animated = s.animations_enabled;
    let q = app.settings_filter.trim().to_lowercase();
    let compact_nav = app.window_width < 1100.0;

    let cats = [
        (SettingsCategory::Appearance, t.appearance),
        (SettingsCategory::Layout, t.layout),
        (SettingsCategory::Animations, t.animations),
        (SettingsCategory::AudioEq, t.audio_eq),
        (SettingsCategory::Lyrics, t.lyrics),
        (SettingsCategory::Integrations, t.integrations),
        (SettingsCategory::StorageAccount, t.storage_account),
    ];

    let cat_icon = |cat: SettingsCategory, active: bool| -> Element<'_, Message> {
        let col = if active { pal.accent } else { TEXT_SECONDARY };
        match cat {
            SettingsCategory::Appearance => icons::disc(15.0, col).into(),
            SettingsCategory::Layout => icons::sidebar_toggle(15.0, col).into(),
            SettingsCategory::Animations => icons::radio(15.0, col).into(),
            SettingsCategory::AudioEq => icons::sliders(15.0, col).into(),
            SettingsCategory::Lyrics => icons::mic(15.0, col).into(),
            SettingsCategory::Integrations => icons::link(15.0, col).into(),
            SettingsCategory::StorageAccount => icons::user(15.0, col).into(),
        }
    };

    let mut body = column![].spacing(16).width(Length::Fill);
    let mut cards_shown = 0usize;
    let in_cat = |cat: SettingsCategory| q.is_empty() && app.settings_cat == cat;
    let show_cat = |cat: SettingsCategory| !q.is_empty() || in_cat(cat);

    // ---- 1. APPEARANCE ----
    if show_cat(SettingsCategory::Appearance) {
        let mut items = Vec::new();

        let mut theme_row = row![].spacing(7);
        for preset in ThemePreset::all() {
            let active = s.theme_preset == *preset;
            let dot_col = preset_preview_color(*preset, pal);
            theme_row = theme_row.push(
                button(
                    row![
                        swatch_dot(dot_col, 10.0),
                        text(preset.label()).size(11.5).font(theme::font_medium()),
                    ]
                    .spacing(6)
                    .align_y(Alignment::Center),
                )
                .on_press(Message::SetThemePreset(*preset))
                .style(theme::pill_button_style(active, pal.accent))
                .padding([6, 12]),
            );
        }
        push_if(
            &mut items,
            &q,
            "theme preset obsidian oled slate midnight warm material you motiv vzhled paleta",
            column![
                text(if is_cs { "Motiv vzhledu" } else { "Theme Preset" })
                    .size(12.5)
                    .font(theme::font_semibold())
                    .color(TEXT_PRIMARY),
                theme_row.wrap().vertical_spacing(7),
            ]
            .spacing(8)
            .into(),
        );

        let swatches = [
            ("YTM Red", AccentMode::YtmRed),
            (
                if is_cs {
                    "Dynamická (album)"
                } else {
                    "Dynamic Album"
                },
                AccentMode::DynamicAlbum,
            ),
            ("Spotify Green", AccentMode::Custom(0x1DB954)),
            ("Violet", AccentMode::Custom(0x8B5CF6)),
            ("Cyan", AccentMode::Custom(0x06B6D4)),
            ("Amber", AccentMode::Custom(0xF59E0B)),
        ];
        let mut swatch_row = row![].spacing(6);
        for (lbl, mode) in swatches {
            let active = s.accent_mode == mode;
            swatch_row = swatch_row.push(
                button(
                    row![
                        swatch_dot(accent_mode_color(mode, pal), 10.0),
                        text(lbl).size(11.5).font(theme::font_medium()),
                    ]
                    .spacing(6)
                    .align_y(Alignment::Center),
                )
                .on_press(Message::SetAccentMode(mode))
                .style(theme::pill_button_style(active, pal.accent))
                .padding([5, 11]),
            );
        }
        let hex_preview = theme::parse_hex_color(&s.custom_accent_hex)
            .map(|rgb| {
                Color::from_rgb(
                    ((rgb >> 16) & 0xFF) as f32 / 255.0,
                    ((rgb >> 8) & 0xFF) as f32 / 255.0,
                    (rgb & 0xFF) as f32 / 255.0,
                )
            })
            .unwrap_or(pal.accent);
        push_if(
            &mut items,
            &q,
            "accent color red dynamic green violet cyan amber hex barva akcent",
            column![
                text(if is_cs { "Barva akcentu" } else { "Accent Color" })
                    .size(12.5)
                    .font(theme::font_semibold())
                    .color(TEXT_PRIMARY),
                smooth_h(
                    scrollable(swatch_row)
                        .style(theme::subtle_scrollable_style)
                        .direction(scrollable::Direction::Horizontal(
                            scrollable::Scrollbar::new().width(2).scroller_width(2),
                        )),
                ),
                row![
                    text(if is_cs {
                        "Vlastní hex (#RRGGBB)"
                    } else {
                        "Custom Hex (#RRGGBB)"
                    })
                    .size(13)
                    .color(TEXT_PRIMARY),
                    space::horizontal(),
                    swatch_dot(hex_preview, 18.0),
                    text_input("#FF0033", &s.custom_accent_hex)
                        .on_input(Message::CustomHexAccentChanged)
                        .on_submit(Message::ApplyCustomHexAccent)
                        .style(theme::search_input_style)
                        .padding([5, 10])
                        .size(12)
                        .font(theme::font_mono())
                        .width(Length::Fixed(104.0)),
                    button(
                        text(if is_cs { "Použít" } else { "Apply" })
                            .size(11.5)
                            .font(theme::font_medium()),
                    )
                    .on_press(Message::ApplyCustomHexAccent)
                    .style(theme::pill_button_style(
                        matches!(s.accent_mode, AccentMode::Custom(_)),
                        pal.accent,
                    ))
                    .padding([5, 12]),
                ]
                .spacing(8)
                .align_y(Alignment::Center),
            ]
            .spacing(8)
            .into(),
        );

        push_if(
            &mut items,
            &q,
            "ambient glow intensity jas záře pozadí",
            setting_slider(
                pal.accent,
                if is_cs {
                    format!(
                        "Intenzita ambientní záře ({}%)",
                        (s.ambient_glow_intensity * 100.0).round() as u32
                    )
                } else {
                    format!(
                        "Ambient Glow Intensity ({}%)",
                        (s.ambient_glow_intensity * 100.0).round() as u32
                    )
                },
                0.0_f32..=1.0_f32,
                s.ambient_glow_intensity,
                0.05_f32,
                Message::SetAmbientGlow,
            ),
        );
        push_if(
            &mut items,
            &q,
            "backdrop brightness now playing pozadí jas",
            setting_slider(
                pal.accent,
                if is_cs {
                    format!(
                        "Jas pozadí v Právě hraje ({}%)",
                        (s.backdrop_brightness * 100.0).round() as u32
                    )
                } else {
                    format!(
                        "Now Playing Backdrop Brightness ({}%)",
                        (s.backdrop_brightness * 100.0).round() as u32
                    )
                },
                0.25_f32..=1.0_f32,
                s.backdrop_brightness,
                0.05_f32,
                Message::SetBackdropBrightness,
            ),
        );
        push_if(
            &mut items,
            &q,
            "card corner radius rohy zaoblení karty",
            setting_slider(
                pal.accent,
                if is_cs {
                    format!("Zaoblení rohů karet ({:.0} px)", s.card_corner_radius)
                } else {
                    format!("Card Corner Radius ({:.0} px)", s.card_corner_radius)
                },
                0.0_f32..=20.0_f32,
                s.card_corner_radius,
                1.0_f32,
                Message::SetCardCornerRadius,
            ),
        );
        push_if(
            &mut items,
            &q,
            "artwork corner radius rohy obalů obal",
            setting_slider(
                pal.accent,
                if is_cs {
                    format!("Zaoblení obalů alb ({:.0} px)", s.art_corner_radius)
                } else {
                    format!("Artwork Corner Radius ({:.0} px)", s.art_corner_radius)
                },
                0.0_f32..=18.0_f32,
                s.art_corner_radius,
                1.0_f32,
                Message::SetArtCornerRadius,
            ),
        );
        push_if(
            &mut items,
            &q,
            "ui density compact cozy spacious hustota rozložení kompaktní",
            row![
                text(if is_cs { "Hustota rozhraní" } else { "UI Density" })
                    .size(13)
                    .color(TEXT_PRIMARY),
                space::horizontal(),
                pill_choice(
                    pal.accent,
                    s.ui_density == UiDensity::Compact,
                    if is_cs { "Kompaktní" } else { "Compact" },
                    Message::SetUiDensity(UiDensity::Compact),
                ),
                pill_choice(
                    pal.accent,
                    s.ui_density == UiDensity::Cozy,
                    if is_cs { "Vyvážená" } else { "Cozy" },
                    Message::SetUiDensity(UiDensity::Cozy),
                ),
                pill_choice(
                    pal.accent,
                    s.ui_density == UiDensity::Spacious,
                    if is_cs { "Prostorná" } else { "Spacious" },
                    Message::SetUiDensity(UiDensity::Spacious),
                ),
            ]
            .spacing(6)
            .align_y(Alignment::Center)
            .into(),
        );
        push_if(
            &mut items,
            &q,
            "language jazyk english czech čeština",
            row![
                text("Language / Jazyk").size(13).color(TEXT_PRIMARY),
                space::horizontal(),
                pill_choice(
                    pal.accent,
                    s.language == AppLanguage::English,
                    "English",
                    Message::SetLanguage(AppLanguage::English),
                ),
                pill_choice(
                    pal.accent,
                    s.language == AppLanguage::Czech,
                    "Čeština",
                    Message::SetLanguage(AppLanguage::Czech),
                ),
            ]
            .spacing(6)
            .align_y(Alignment::Center)
            .into(),
        );

        body = push_card(body, pal, t.appearance, items, &mut cards_shown);
    }

    // ---- 2. LAYOUT (now includes Mini Player Mode!) ----
    if show_cat(SettingsCategory::Layout) {
        let mut items = Vec::new();
        push_if(
            &mut items,
            &q,
            "sidebar collapsed icon rail slim boční panel lišta",
            setting_toggle(
                pal.accent,
                if is_cs {
                    "Úzký boční panel (výchozí sbalený)"
                } else {
                    "Icon-rail slim sidebar (collapse by default)"
                },
                s.sidebar_collapsed,
                |_| Message::ToggleSidebar,
            ),
        );
        push_if(
            &mut items,
            &q,
            "mini player mode compact expanded lyric pill minipřehrávač režim",
            row![
                text(if is_cs {
                    "Režim minipřehrávače"
                } else {
                    "Mini Player Mode"
                })
                .size(13)
                .color(TEXT_PRIMARY),
                space::horizontal(),
                pill_choice(
                    pal.accent,
                    s.mini_player_mode == MiniPlayerMode::Compact,
                    if is_cs { "Kompaktní" } else { "Compact" },
                    Message::SetMiniPlayerMode(MiniPlayerMode::Compact),
                ),
                pill_choice(
                    pal.accent,
                    s.mini_player_mode == MiniPlayerMode::Expanded,
                    if is_cs { "Rozšířený" } else { "Expanded" },
                    Message::SetMiniPlayerMode(MiniPlayerMode::Expanded),
                ),
                pill_choice(
                    pal.accent,
                    s.mini_player_mode == MiniPlayerMode::LyricPill,
                    if is_cs { "Textový pruh" } else { "Lyric Pill" },
                    Message::SetMiniPlayerMode(MiniPlayerMode::LyricPill),
                ),
            ]
            .spacing(6)
            .align_y(Alignment::Center)
            .into(),
        );
        push_if(
            &mut items,
            &q,
            "full width top progress line player bar horní lišta průběhu",
            setting_toggle(
                pal.accent,
                if is_cs {
                    "Celopruhová horní čára průběhu (styl YTMusic)"
                } else {
                    "Full-width top progress line on bottom player bar"
                },
                s.full_width_top_progress,
                Message::ToggleFullWidthTopProgress,
            ),
        );
        push_if(
            &mut items,
            &q,
            "double click play track dvojklik přehrát",
            setting_toggle(
                pal.accent,
                if is_cs {
                    "Přehrávat skladbu až na dvojklik"
                } else {
                    "Double-click to play tracks"
                },
                s.double_click_to_play,
                Message::ToggleDoubleClickToPlay,
            ),
        );
        push_if(
            &mut items,
            &q,
            "show eq button equalizer tlačítko",
            setting_toggle(
                pal.accent,
                if is_cs {
                    "Zobrazit tlačítko Ekvalizér / DSP"
                } else {
                    "Show Equalizer / DSP button"
                },
                s.show_btn_eq,
                Message::ToggleShowBtnEq,
            ),
        );
        push_if(
            &mut items,
            &q,
            "show sleep timer button časovač spánku",
            setting_toggle(
                pal.accent,
                if is_cs {
                    "Zobrazit tlačítko Časovač spánku"
                } else {
                    "Show Sleep Timer button"
                },
                s.show_btn_sleep,
                Message::ToggleShowBtnSleep,
            ),
        );
        push_if(
            &mut items,
            &q,
            "show lyrics button texty tlačítko",
            setting_toggle(
                pal.accent,
                if is_cs {
                    "Zobrazit tlačítko Texty"
                } else {
                    "Show Lyrics button"
                },
                s.show_btn_lyrics,
                Message::ToggleShowBtnLyrics,
            ),
        );
        push_if(
            &mut items,
            &q,
            "show queue button fronta tlačítko",
            setting_toggle(
                pal.accent,
                if is_cs {
                    "Zobrazit tlačítko Fronta"
                } else {
                    "Show Queue button"
                },
                s.show_btn_queue,
                Message::ToggleShowBtnQueue,
            ),
        );
        push_if(
            &mut items,
            &q,
            "show mini player button minipřehrávač",
            setting_toggle(
                pal.accent,
                if is_cs {
                    "Zobrazit tlačítko Minipřehrávač"
                } else {
                    "Show Mini-Player button"
                },
                s.show_btn_mini,
                Message::ToggleShowBtnMini,
            ),
        );
        push_if(
            &mut items,
            &q,
            "home greeting pozdrav domů",
            setting_toggle(
                pal.accent,
                if is_cs {
                    "Zobrazit osobní pozdrav na Domů"
                } else {
                    "Show personalized greeting hero on Home"
                },
                s.show_home_greeting,
                Message::ToggleShowHomeGreeting,
            ),
        );
        push_if(
            &mut items,
            &q,
            "home quick jump grid rychlý výběr",
            setting_toggle(
                pal.accent,
                if is_cs {
                    "Zobrazit mřížku Rychlý výběr na Domů"
                } else {
                    "Show Quick Jump grid on Home"
                },
                s.show_home_quick_grid,
                Message::ToggleShowHomeQuickGrid,
            ),
        );
        push_if(
            &mut items,
            &q,
            "card type badges video album single ep odznaky",
            setting_toggle(
                pal.accent,
                if is_cs {
                    "Zobrazit štítky typu na kartách (VIDEO / ALBUM / EP)"
                } else {
                    "Show type badges on cards (VIDEO / ALBUM / EP)"
                },
                s.show_card_type_badges,
                Message::ToggleShowCardTypeBadges,
            ),
        );
        push_if(
            &mut items,
            &q,
            "artist circular art kruhový obal interpret",
            setting_toggle(
                pal.accent,
                if is_cs {
                    "Kruhové obrázky u karet interpretů"
                } else {
                    "Circular covers for Artist cards"
                },
                s.show_artist_circular_art,
                Message::ToggleShowArtistCircularArt,
            ),
        );
        push_if(
            &mut items,
            &q,
            "explore spotlight doporučené vydání",
            setting_toggle(
                pal.accent,
                if is_cs {
                    "Zobrazit doporučené vydání v Prozkoumat"
                } else {
                    "Show Featured Release spotlight on Explore"
                },
                s.show_explore_spotlight,
                Message::ToggleShowExploreSpotlight,
            ),
        );
        push_if(
            &mut items,
            &q,
            "seekbar hover tooltip náhled času lišta",
            setting_toggle(
                pal.accent,
                if is_cs {
                    "Zobrazit náhled času při najetí na posuvník"
                } else {
                    "Show hover timestamp tooltip on seekbar"
                },
                s.show_seekbar_tooltip,
                Message::ToggleShowSeekbarTooltip,
            ),
        );
        push_if(
            &mut items,
            &q,
            "track durations délka skladeb",
            setting_toggle(
                pal.accent,
                if is_cs {
                    "Zobrazit délku skladeb"
                } else {
                    "Show track durations"
                },
                s.show_track_durations,
                Message::ToggleShowTrackDurations,
            ),
        );
        push_if(
            &mut items,
            &q,
            "explicit badges označení E",
            setting_toggle(
                pal.accent,
                if is_cs {
                    "Zobrazit štítky explicitního obsahu (E)"
                } else {
                    "Show explicit badges (E)"
                },
                s.show_explicit_badges,
                Message::ToggleShowExplicitBadges,
            ),
        );

        body = push_card(body, pal, t.layout, items, &mut cards_shown);
    }

    // ---- 3. ANIMATIONS & VISUALIZER ----
    if show_cat(SettingsCategory::Animations) {
        let mut viz_items = Vec::new();
        push_if(
            &mut viz_items,
            &q,
            "visualizer fft spectrum bars eq vizualizér spektrum",
            setting_toggle(
                pal.accent,
                if is_cs {
                    "Povolit živý FFT spektrální vizualizér"
                } else {
                    "Enable real-time FFT spectrum & active EQ bars"
                },
                s.visualizer_bars_enabled,
                Message::ToggleVisualizerBars,
            ),
        );

        let is_playing = app.playback_state == rytm_audio::PlaybackState::Playing;
        let has_signal = app.spectrum_bands.iter().any(|&v| v > 0.03);
        let preview_bands: [f32; rytm_audio::SPECTRUM_BANDS] = if is_playing && has_signal {
            app.spectrum_bands
        } else {
            std::array::from_fn(|i| {
                let x = i as f32 / (rytm_audio::SPECTRUM_BANDS - 1) as f32;
                (0.22 + 0.52 * (x * std::f32::consts::PI).sin() * (0.65 + 0.35 * (x * 11.0).cos()))
                    .clamp(0.12, 0.92)
            })
        };
        let preview_peaks: [f32; rytm_audio::SPECTRUM_BANDS] = if is_playing && has_signal {
            app.spectrum_peaks
        } else {
            std::array::from_fn(|i| (preview_bands[i] + 0.14).min(0.98))
        };
        let viz_accent = match s.visualizer_color_mode {
            VisualizerColorMode::AppAccent => pal.accent,
            _ => pal.m3.primary,
        };
        let preview_box = container(
            SpectrumStrip::new(
                preview_bands,
                preview_peaks,
                viz_accent,
                true,
                320.0,
                s.visualizer_height.clamp(24, 72) as f32,
            )
            .with_config(
                s.visualizer_style,
                s.visualizer_color_mode,
                s.visualizer_bar_count,
                s.visualizer_sensitivity,
                s.visualizer_peak_caps,
            )
            .animated(animated)
            .view(),
        )
        .width(Length::Fill)
        .clip(true)
        .align_x(Alignment::Center)
        .padding([12, 10])
        .style(|_| container::Style {
            background: Some(Background::Color(Color::from_rgba(0.0, 0.0, 0.0, 0.28))),
            border: Border {
                color: Color::from_rgba(1.0, 1.0, 1.0, 0.08),
                width: 1.0,
                radius: Radius::from(12.0),
            },
            ..Default::default()
        });
        push_if(
            &mut viz_items,
            &q,
            "visualizer preview náhled spektrum",
            preview_box.into(),
        );

        let mut style_row = row![].spacing(6).align_y(Alignment::Center);
        for st in VisualizerStyle::all() {
            style_row = style_row.push(pill_choice(
                pal.accent,
                s.visualizer_style == *st,
                st.label(),
                Message::SetVisualizerStyle(*st),
            ));
        }
        push_if(
            &mut viz_items,
            &q,
            "visualizer style bars mirror wave blocks waveform styl",
            column![
                text(if is_cs {
                    "Styl vizualizéru"
                } else {
                    "Visualizer Style"
                })
                .size(12.5)
                .color(TEXT_PRIMARY),
                smooth_h(
                    scrollable(style_row)
                        .style(theme::subtle_scrollable_style)
                        .direction(scrollable::Direction::Horizontal(
                            scrollable::Scrollbar::new().width(2).scroller_width(2),
                        )),
                ),
            ]
            .spacing(6)
            .into(),
        );

        let mut color_row = row![].spacing(6).align_y(Alignment::Center);
        for cm in VisualizerColorMode::all() {
            color_row = color_row.push(pill_choice(
                pal.accent,
                s.visualizer_color_mode == *cm,
                cm.label(),
                Message::SetVisualizerColorMode(*cm),
            ));
        }
        push_if(
            &mut viz_items,
            &q,
            "visualizer color rainbow monochrome barva duha",
            column![
                text(if is_cs {
                    "Barva vizualizéru"
                } else {
                    "Visualizer Color"
                })
                .size(12.5)
                .color(TEXT_PRIMARY),
                smooth_h(
                    scrollable(color_row)
                        .style(theme::subtle_scrollable_style)
                        .direction(scrollable::Direction::Horizontal(
                            scrollable::Scrollbar::new().width(2).scroller_width(2),
                        )),
                ),
            ]
            .spacing(6)
            .into(),
        );

        push_if(
            &mut viz_items,
            &q,
            "visualizer bar count density počet sloupců",
            setting_slider(
                pal.accent,
                if is_cs {
                    format!("Počet sloupců ({})", s.visualizer_bar_count)
                } else {
                    format!("Bar Count / Density ({})", s.visualizer_bar_count)
                },
                12.0_f32..=48.0_f32,
                s.visualizer_bar_count as f32,
                4.0_f32,
                |v| Message::SetVisualizerBarCount(v.round() as u16),
            ),
        );
        push_if(
            &mut viz_items,
            &q,
            "visualizer height výška",
            setting_slider(
                pal.accent,
                if is_cs {
                    format!("Výška vizualizéru ({} px)", s.visualizer_height)
                } else {
                    format!("Visualizer Height ({} px)", s.visualizer_height)
                },
                24.0_f32..=72.0_f32,
                s.visualizer_height as f32,
                4.0_f32,
                |v| Message::SetVisualizerHeight(v.round() as u16),
            ),
        );
        push_if(
            &mut viz_items,
            &q,
            "visualizer sensitivity gain citlivost",
            setting_slider(
                pal.accent,
                if is_cs {
                    format!("Citlivost / zisk ({:.1}×)", s.visualizer_sensitivity)
                } else {
                    format!("Sensitivity / Gain ({:.1}×)", s.visualizer_sensitivity)
                },
                0.5_f32..=2.5_f32,
                s.visualizer_sensitivity,
                0.1_f32,
                Message::SetVisualizerSensitivity,
            ),
        );
        push_if(
            &mut viz_items,
            &q,
            "visualizer peak caps špičky",
            setting_toggle(
                pal.accent,
                if is_cs {
                    "Zobrazit plovoucí indikátory špiček"
                } else {
                    "Show floating peak-hold caps"
                },
                s.visualizer_peak_caps,
                Message::ToggleVisualizerPeakCaps,
            ),
        );
        push_if(
            &mut viz_items,
            &q,
            "visualizer peak decay pád špiček",
            setting_slider(
                pal.accent,
                if is_cs {
                    format!("Rychlost poklesu špiček ({:.2})", s.visualizer_peak_decay)
                } else {
                    format!("Peak Fall Speed ({:.2})", s.visualizer_peak_decay)
                },
                0.2_f32..=1.2_f32,
                s.visualizer_peak_decay,
                0.05_f32,
                Message::SetVisualizerPeakDecay,
            ),
        );
        push_if(
            &mut viz_items,
            &q,
            "visualizer mini player bar spodní lišta",
            setting_toggle(
                pal.accent,
                if is_cs {
                    "Zobrazit mini spektrum i ve spodní liště přehrávače"
                } else {
                    "Also show mini spectrum strip inside bottom player bar"
                },
                s.visualizer_show_in_player_bar,
                Message::ToggleVisualizerPlayerBar,
            ),
        );

        body = push_card(
            body,
            pal,
            if is_cs {
                "Vizualizér (živé FFT spektrum)"
            } else {
                "Equalizer Visualizer (Live FFT)"
            },
            viz_items,
            &mut cards_shown,
        );

        let mut motion_items = Vec::new();
        push_if(
            &mut motion_items,
            &q,
            "animations enabled reduce motion animace pohyb",
            setting_toggle(
                pal.accent,
                if is_cs {
                    "Povolit plynulé animace rozhraní (vypnutím omezíte pohyb)"
                } else {
                    "Enable smooth UI animations (disable to Reduce Motion)"
                },
                s.animations_enabled,
                Message::ToggleAnimationsEnabled,
            ),
        );

        let mut motion_row = row![].spacing(6).align_y(Alignment::Center);
        for mp in MotionPreset::all() {
            motion_row = motion_row.push(pill_choice(
                pal.accent,
                s.motion_preset == *mp,
                mp.label(),
                Message::SetMotionPreset(*mp),
            ));
        }
        motion_row = motion_row.push(
            button(
                text(if is_cs { "Přehrát" } else { "Replay" })
                    .size(11.5)
                    .font(theme::font_medium()),
            )
            .on_press(Message::ReplayMotionDemo)
            .style(theme::pill_button_style(false, pal.m3.primary))
            .padding([5, 11]),
        );
        let motion_preview_box = container(
            MotionPreview::new(s.motion_preset, pal.m3.primary, app.anim.demo_t)
                .animated(animated)
                .view(),
        )
        .width(Length::Fill)
        .padding([10, 12])
        .style(|_| container::Style {
            background: Some(Background::Color(Color::from_rgba(0.0, 0.0, 0.0, 0.24))),
            border: Border {
                color: Color::from_rgba(1.0, 1.0, 1.0, 0.07),
                width: 1.0,
                radius: Radius::from(12.0),
            },
            ..Default::default()
        });
        push_if(
            &mut motion_items,
            &q,
            "motion feel preset crisp snappy lush animace křivka",
            column![
                text(if is_cs { "Charakter pohybu" } else { "Motion Feel" })
                    .size(12.5)
                    .color(TEXT_PRIMARY),
                smooth_h(
                    scrollable(motion_row)
                        .style(theme::subtle_scrollable_style)
                        .direction(scrollable::Direction::Horizontal(
                            scrollable::Scrollbar::new().width(2).scroller_width(2),
                        )),
                ),
                motion_preview_box,
            ]
            .spacing(8)
            .into(),
        );
        push_if(
            &mut motion_items,
            &q,
            "animation speed rychlost animací",
            setting_slider(
                pal.accent,
                if is_cs {
                    format!("Rychlost animací ({:.1}×)", s.animation_speed)
                } else {
                    format!("Animation Speed ({:.1}×)", s.animation_speed)
                },
                0.5_f32..=2.0_f32,
                s.animation_speed,
                0.1_f32,
                Message::SetAnimationSpeed,
            ),
        );
        push_if(
            &mut motion_items,
            &q,
            "ambient color crossfade prolínání barev",
            setting_toggle(
                pal.accent,
                if is_cs {
                    "Plynulé prolínání barvy pozadí při změně skladby"
                } else {
                    "Smooth ambient background color crossfade on track change"
                },
                s.ambient_color_crossfade,
                Message::ToggleAmbientCrossfade,
            ),
        );
        push_if(
            &mut motion_items,
            &q,
            "mesh backdrop drifting color mesh pozadí",
            setting_toggle(
                pal.accent,
                if is_cs {
                    "Plynoucí barevná síť na pozadí Právě hraje"
                } else {
                    "Drifting color mesh backdrop in Now Playing"
                },
                s.mesh_backdrop_enabled,
                Message::ToggleMeshBackdrop,
            ),
        );
        push_if(
            &mut motion_items,
            &q,
            "mesh backdrop intensity intenzita sítě",
            setting_slider(
                pal.accent,
                if is_cs {
                    format!(
                        "Intenzita barevné sítě ({}%)",
                        (s.mesh_backdrop_intensity * 100.0).round() as u32
                    )
                } else {
                    format!(
                        "Mesh Backdrop Intensity ({}%)",
                        (s.mesh_backdrop_intensity * 100.0).round() as u32
                    )
                },
                0.2_f32..=1.0_f32,
                s.mesh_backdrop_intensity,
                0.05_f32,
                Message::SetMeshBackdropIntensity,
            ),
        );
        push_if(
            &mut motion_items,
            &q,
            "bass reactive glow aura basy záře",
            setting_toggle(
                pal.accent,
                if is_cs {
                    "Živá záře reagující na basy za obalem alba"
                } else {
                    "Live bass-reactive aura glow behind album art"
                },
                s.bass_reactive_glow_enabled,
                Message::ToggleBassReactiveGlow,
            ),
        );
        push_if(
            &mut motion_items,
            &q,
            "bass glow intensity intenzita basové záře",
            setting_slider(
                pal.accent,
                if is_cs {
                    format!(
                        "Intenzita basové záře ({}%)",
                        (s.bass_reactive_intensity * 100.0).round() as u32
                    )
                } else {
                    format!(
                        "Bass Glow Intensity ({}%)",
                        (s.bass_reactive_intensity * 100.0).round() as u32
                    )
                },
                0.2_f32..=1.0_f32,
                s.bass_reactive_intensity,
                0.05_f32,
                Message::SetBassReactiveIntensity,
            ),
        );
        push_if(
            &mut motion_items,
            &q,
            "album art breathing dýchání obalu",
            setting_toggle(
                pal.accent,
                if is_cs {
                    "Jemné dýchání obalu alba v Právě hraje"
                } else {
                    "Subtle album art breathing glow in Now Playing"
                },
                s.album_art_breathing,
                Message::ToggleArtBreathing,
            ),
        );
        push_if(
            &mut motion_items,
            &q,
            "smooth scroll inertia damping plynulé posouvání",
            setting_toggle(
                pal.accent,
                if is_cs {
                    "Plynulé setrvačné posouvání všude (myš i touchpad)"
                } else {
                    "Smooth inertia scrolling everywhere (mouse wheel & trackpad)"
                },
                s.smooth_scroll_enabled,
                Message::ToggleSmoothScroll,
            ),
        );
        push_if(
            &mut motion_items,
            &q,
            "smooth scroll speed rychlost posouvání",
            setting_slider(
                pal.accent,
                if is_cs {
                    format!("Rychlost posouvání ({:.1}×)", s.smooth_scroll_speed)
                } else {
                    format!("Scroll Speed ({:.1}×)", s.smooth_scroll_speed)
                },
                0.5_f32..=2.0_f32,
                s.smooth_scroll_speed,
                0.1_f32,
                Message::SetSmoothScrollSpeed,
            ),
        );
        push_if(
            &mut motion_items,
            &q,
            "smooth scroll snappiness damping tlumení posouvání",
            setting_slider(
                pal.accent,
                if is_cs {
                    format!("Ostrost zastavení ({:.1}×)", s.smooth_scroll_damping)
                } else {
                    format!("Scroll Snappiness ({:.1}×)", s.smooth_scroll_damping)
                },
                0.5_f32..=2.0_f32,
                s.smooth_scroll_damping,
                0.1_f32,
                Message::SetSmoothScrollDamping,
            ),
        );

        body = push_card(
            body,
            pal,
            if is_cs {
                "Animace a plynulé posouvání"
            } else {
                "Animations & Smooth Scrolling"
            },
            motion_items,
            &mut cards_shown,
        );
    }

    // ---- 4. AUDIO & EQ ----
    if show_cat(SettingsCategory::AudioEq) {
        let mut items = Vec::new();

        // Audio Output Device Selector
        let mut dev_row = row![
            pill_choice(
                pal.accent,
                app.selected_output_device.is_none(),
                if is_cs {
                    "Výchozí systémový"
                } else {
                    "System Default"
                },
                Message::SetOutputDevice(None),
            ),
        ]
        .spacing(6)
        .align_y(Alignment::Center);
        for dev in &app.output_devices {
            let active = app.selected_output_device.as_deref() == Some(dev.as_str());
            dev_row = dev_row.push(pill_choice(
                pal.accent,
                active,
                dev.as_str(),
                Message::SetOutputDevice(Some(dev.clone())),
            ));
        }
        push_if(
            &mut items,
            &q,
            "audio output device speaker headphones zvukový výstup reproduktory sluchátka",
            column![
                row![
                    icons::speaker(14.0, pal.accent),
                    text(t.audio_output)
                        .size(13)
                        .font(theme::font_semibold())
                        .color(TEXT_PRIMARY),
                    space::horizontal(),
                    button(
                        row![
                            icons::refresh(12.0, TEXT_SECONDARY),
                            text(if is_cs { "Obnovit" } else { "Refresh" })
                                .size(FS_MICRO)
                                .color(TEXT_SECONDARY),
                        ]
                        .spacing(5)
                        .align_y(Alignment::Center),
                    )
                    .on_press(Message::RefreshOutputDevices)
                    .style(theme::secondary_button_style)
                    .padding([4, 10]),
                ]
                .spacing(8)
                .align_y(Alignment::Center),
                smooth_h(
                    scrollable(dev_row)
                        .style(theme::subtle_scrollable_style)
                        .direction(scrollable::Direction::Horizontal(
                            scrollable::Scrollbar::new().width(2).scroller_width(2),
                        )),
                ),
            ]
            .spacing(8)
            .into(),
        );

        push_if(
            &mut items,
            &q,
            "streaming quality low medium high kvalita streamování",
            row![
                text(if is_cs {
                    "Kvalita zvuku"
                } else {
                    "Streaming Quality"
                })
                .size(13)
                .color(TEXT_PRIMARY),
                space::horizontal(),
                pill_choice(
                    pal.accent,
                    s.audio_quality == AudioQuality::Low,
                    if is_cs { "Nízká" } else { "Low" },
                    Message::SetAudioQuality(AudioQuality::Low),
                ),
                pill_choice(
                    pal.accent,
                    s.audio_quality == AudioQuality::Medium,
                    if is_cs { "Střední" } else { "Medium" },
                    Message::SetAudioQuality(AudioQuality::Medium),
                ),
                pill_choice(
                    pal.accent,
                    s.audio_quality == AudioQuality::High,
                    if is_cs { "Vysoká" } else { "High" },
                    Message::SetAudioQuality(AudioQuality::High),
                ),
            ]
            .spacing(6)
            .align_y(Alignment::Center)
            .into(),
        );

        push_if(
            &mut items,
            &q,
            "mono audio single channel earbud mono zvuk",
            setting_toggle(
                pal.accent,
                if is_cs {
                    "Mono zvuk (sloučit levý a pravý kanál)"
                } else {
                    "Mono audio (combine left & right channels)"
                },
                s.mono_audio,
                Message::ToggleMonoAudio,
            ),
        );
        push_if(
            &mut items,
            &q,
            "crossfade prolínání skladeb",
            setting_slider(
                pal.accent,
                if is_cs {
                    format!("Prolínání skladeb ({} s)", s.crossfade_secs)
                } else {
                    format!("Crossfade ({} s)", s.crossfade_secs)
                },
                0.0_f32..=12.0_f32,
                s.crossfade_secs as f32,
                1.0_f32,
                |v| Message::SetCrossfade(v.round() as u8),
            ),
        );
        push_if(
            &mut items,
            &q,
            "sleep timer fade duration časovač spánku ztišení",
            setting_slider(
                pal.accent,
                if is_cs {
                    format!("Ztišení časovače spánku ({} s)", s.sleep_fade_secs)
                } else {
                    format!("Sleep Timer Fade-out ({} s)", s.sleep_fade_secs)
                },
                1.0_f32..=60.0_f32,
                s.sleep_fade_secs as f32,
                1.0_f32,
                |v| Message::SetSleepFadeSecs(v.round() as u8),
            ),
        );
        push_if(
            &mut items,
            &q,
            "gapless playback pre-buffer bez mezer",
            setting_toggle(
                pal.accent,
                if is_cs {
                    "Přehrávání bez mezer (přednahrávat další skladbu)"
                } else {
                    "Gapless playback (pre-buffer next track)"
                },
                s.gapless_enabled,
                Message::ToggleGapless,
            ),
        );
        push_if(
            &mut items,
            &q,
            "fade on pause resume ztišení pauza",
            setting_toggle(
                pal.accent,
                if is_cs {
                    "Jemné ztišení při pozastavení a obnovení"
                } else {
                    "Fade volume gently on pause/resume"
                },
                s.fade_on_pause,
                Message::ToggleFadeOnPause,
            ),
        );
        push_if(
            &mut items,
            &q,
            "loudness normalization lufs hlasitost normalizace",
            setting_toggle(
                pal.accent,
                if is_cs {
                    "Normalizace hlasitosti"
                } else {
                    "Loudness Normalization"
                },
                s.normalize_loudness,
                Message::ToggleNormalize,
            ),
        );
        push_if(
            &mut items,
            &q,
            "target lufs loudness cílová hlasitost",
            setting_slider(
                pal.accent,
                if is_cs {
                    format!("Cílová hlasitost ({:.0} LUFS)", s.target_lufs)
                } else {
                    format!("Target Loudness ({:.0} LUFS)", s.target_lufs)
                },
                -18.0_f32..=-10.0_f32,
                s.target_lufs,
                1.0_f32,
                Message::SetTargetLufs,
            ),
        );

        let speeds = [0.75_f32, 1.0, 1.25, 1.5, 2.0];
        let mut speed_row = row![].spacing(6).align_y(Alignment::Center);
        for sp in speeds {
            speed_row = speed_row.push(
                button(text(format!("{sp}×")).size(11.5).font(theme::font_mono()))
                    .on_press(Message::SetPlaybackSpeed(sp))
                    .style(theme::pill_button_style(
                        (s.playback_speed - sp).abs() < 0.02,
                        pal.accent,
                    ))
                    .padding([5, 11]),
            );
        }
        push_if(
            &mut items,
            &q,
            "default playback speed rychlost přehrávání",
            row![
                text(if is_cs {
                    "Výchozí rychlost"
                } else {
                    "Default Speed"
                })
                .size(13)
                .color(TEXT_PRIMARY),
                space::horizontal(),
                speed_row,
            ]
            .spacing(8)
            .align_y(Alignment::Center)
            .into(),
        );

        push_if(
            &mut items,
            &q,
            "autoplay radio queue ends automatické rádio",
            setting_toggle(
                pal.accent,
                if is_cs {
                    "Automatické rádio po skončení fronty"
                } else {
                    "Autoplay Radio when queue ends"
                },
                s.autoplay_radio,
                Message::ToggleAutoplayRadio,
            ),
        );
        push_if(
            &mut items,
            &q,
            "video audio only ffmpeg skip prompt pouze zvuk",
            setting_toggle(
                pal.accent,
                if is_cs {
                    "Pouze zvuk u videí (přeskočit výzvu k instalaci FFmpeg)"
                } else {
                    "Audio Only (skip FFmpeg prompt for music videos)"
                },
                s.video_audio_only,
                Message::SetVideoAudioOnly,
            ),
        );
        push_if(
            &mut items,
            &q,
            "yt-dlp ytdlp fallback backup stream záložní",
            setting_toggle(
                pal.accent,
                if is_cs {
                    "Automatický záložní přehrávač (yt-dlp) při omezení streamu"
                } else {
                    "Auto-managed yt-dlp backup for restricted streams"
                },
                s.yt_dlp_fallback,
                Message::ToggleYtDlpFallback,
            ),
        );

        // 5-Band EQ — clearly dimmed when bypassed, with zero-center bipolar bars!
        if matches_query(&q, "eq equalizer 5-band preset bass treble flat ekvalizér pásma") {
            let eq_on = s.eq.enabled;
            let eq_accent = if eq_on {
                pal.accent
            } else {
                Color::from_rgba(1.0, 1.0, 1.0, 0.22)
            };
            let eq_label_color = if eq_on {
                TEXT_PRIMARY
            } else {
                Color::from_rgba(TEXT_MUTED.r, TEXT_MUTED.g, TEXT_MUTED.b, 0.48)
            };

            let mut eq_bands = column![].spacing(8).width(Length::Fill);
            for (idx, label) in EqSettings::LABELS.iter().enumerate() {
                let val = s.eq.bands_db[idx];
                let norm = ((val + 12.0) / 24.0).clamp(0.0, 1.0);
                let bar = SeekBar::new(norm, eq_accent, 22.0, move |r| {
                    let snapped = ((r * 24.0 - 12.0) * 2.0).round() / 2.0;
                    Message::SetEqBand(idx, snapped.clamp(-12.0, 12.0))
                })
                .bipolar(true)
                .animated(animated)
                .view();

                eq_bands = eq_bands.push(
                    row![
                        text(*label)
                            .size(12)
                            .font(theme::font_mono())
                            .color(eq_label_color)
                            .width(Length::Fixed(58.0)),
                        container(bar).width(Length::Fill),
                        text(format!("{:+.1} dB", val))
                            .size(11.5)
                            .font(theme::font_mono())
                            .align_x(Alignment::End)
                            .color(if eq_on {
                                TEXT_SECONDARY
                            } else {
                                Color::from_rgba(TEXT_MUTED.r, TEXT_MUTED.g, TEXT_MUTED.b, 0.42)
                            })
                            .width(Length::Fixed(62.0)),
                    ]
                    .spacing(12)
                    .align_y(Alignment::Center),
                );
            }

            let mut preset_row = row![].spacing(6);
            for (name, _) in EqSettings::presets() {
                let is_sel = eq_on && s.eq.preset_name == name;
                preset_row = preset_row.push(
                    button(
                        text(name)
                            .size(11.5)
                            .font(theme::font_medium())
                            .color(if eq_on {
                                if is_sel {
                                    theme::on_color(pal.accent)
                                } else {
                                    TEXT_PRIMARY
                                }
                            } else {
                                Color::from_rgba(TEXT_MUTED.r, TEXT_MUTED.g, TEXT_MUTED.b, 0.50)
                            }),
                    )
                    .on_press(Message::ApplyEqPreset(name.to_string()))
                    .style(move |t, st| {
                        let mut style = theme::pill_button_style(is_sel, pal.accent)(t, st);
                        if !eq_on {
                            style.background =
                                Some(Background::Color(Color::from_rgba(1.0, 1.0, 1.0, 0.03)));
                            style.border.color = Color::from_rgba(1.0, 1.0, 1.0, 0.06);
                        }
                        style
                    })
                    .padding([5, 11]),
                );
            }

            let eq_block = container(
                column![
                    row![
                        column![
                            text(if is_cs {
                                "5pásmový ekvalizér"
                            } else {
                                "5-Band Equalizer"
                            })
                            .size(13.5)
                            .font(theme::font_semibold())
                            .color(TEXT_PRIMARY),
                            text(if eq_on {
                                if is_cs {
                                    format!("Aktivní • Preset: {}", s.eq.preset_name)
                                } else {
                                    format!("Active • Preset: {}", s.eq.preset_name)
                                }
                            } else if is_cs {
                                "Vypnuto (zvuk není upravován)".to_string()
                            } else {
                                "Bypassed (enable toggle to apply EQ)".to_string()
                            })
                            .size(FS_MICRO)
                            .color(if eq_on { TEXT_SECONDARY } else { TEXT_MUTED }),
                        ]
                        .spacing(2),
                        space::horizontal(),
                        button(
                            text(if is_cs { "Rovný" } else { "Reset Flat" })
                                .size(11.5)
                                .font(theme::font_medium())
                                .color(TEXT_SECONDARY),
                        )
                        .on_press(Message::ResetEqFlat)
                        .style(theme::secondary_button_style)
                        .padding([4, 11]),
                        toggler(eq_on)
                            .on_toggle(Message::ToggleEq)
                            .style(theme::accent_toggler_style(pal.accent)),
                    ]
                    .spacing(10)
                    .align_y(Alignment::Center),
                    smooth_h(
                        scrollable(preset_row)
                            .style(theme::subtle_scrollable_style)
                            .direction(scrollable::Direction::Horizontal(
                                scrollable::Scrollbar::new().width(2).scroller_width(2),
                            )),
                    ),
                    eq_bands,
                ]
                .spacing(12),
            )
            .padding(14)
            .width(Length::Fill)
            .style(move |_| container::Style {
                background: Some(Background::Color(Color::from_rgba(
                    0.0,
                    0.0,
                    0.0,
                    if eq_on { 0.22 } else { 0.14 },
                ))),
                border: Border {
                    color: Color::from_rgba(1.0, 1.0, 1.0, if eq_on { 0.10 } else { 0.04 }),
                    width: 1.0,
                    radius: Radius::from(12.0),
                },
                ..Default::default()
            });

            items.push(rule::horizontal(1).style(theme::hairline_rule_style).into());
            items.push(eq_block.into());
        }

        body = push_card(body, pal, t.audio_eq, items, &mut cards_shown);
    }

    // ---- 5. LYRICS ----
    if show_cat(SettingsCategory::Lyrics) {
        let mut items = Vec::new();
        push_if(
            &mut items,
            &q,
            "lyrics font size velikost písma texty",
            setting_slider(
                pal.accent,
                if is_cs {
                    format!("Velikost písma textů ({} px)", s.lyrics_font_size)
                } else {
                    format!("Lyrics Font Size ({} px)", s.lyrics_font_size)
                },
                16.0_f32..=40.0_f32,
                s.lyrics_font_size as f32,
                1.0_f32,
                |v| Message::SetLyricsFontSize(v.round() as u16),
            ),
        );
        push_if(
            &mut items,
            &q,
            "lyrics align left center zarovnání textu",
            row![
                text(if is_cs {
                    "Zarovnání textu"
                } else {
                    "Text Alignment"
                })
                .size(13)
                .color(TEXT_PRIMARY),
                space::horizontal(),
                pill_choice(
                    pal.accent,
                    s.lyrics_align == LyricsAlign::Left,
                    if is_cs { "Vlevo" } else { "Left" },
                    Message::SetLyricsAlign(LyricsAlign::Left),
                ),
                pill_choice(
                    pal.accent,
                    s.lyrics_align == LyricsAlign::Center,
                    if is_cs { "Na střed" } else { "Center" },
                    Message::SetLyricsAlign(LyricsAlign::Center),
                ),
            ]
            .spacing(6)
            .align_y(Alignment::Center)
            .into(),
        );
        push_if(
            &mut items,
            &q,
            "lyrics provider priority youtube lrclib zdroj textů",
            row![
                text(if is_cs {
                    "Priorita zdroje"
                } else {
                    "Provider Priority"
                })
                .size(13)
                .color(TEXT_PRIMARY),
                space::horizontal(),
                pill_choice(
                    pal.accent,
                    s.lyrics_provider_priority == LyricsProviderPriority::YouTubeFirst,
                    "YouTube Music",
                    Message::SetLyricsProviderPriority(LyricsProviderPriority::YouTubeFirst),
                ),
                pill_choice(
                    pal.accent,
                    s.lyrics_provider_priority == LyricsProviderPriority::LrcLibFirst,
                    "LRCLIB",
                    Message::SetLyricsProviderPriority(LyricsProviderPriority::LrcLibFirst),
                ),
            ]
            .spacing(6)
            .align_y(Alignment::Center)
            .into(),
        );

        // Bipolar Global Sync Offset SeekBar (fixes pink fill from left-to-50%!)
        let offset_norm = ((s.lyrics_global_offset_ms as f32 + 3000.0) / 6000.0).clamp(0.0, 1.0);
        push_if(
            &mut items,
            &q,
            "lyrics global sync offset posun synchronizace",
            row![
                text(if is_cs {
                    format!(
                        "Globální posun ({:+.2} s)",
                        s.lyrics_global_offset_ms as f32 / 1000.0
                    )
                } else {
                    format!(
                        "Global Sync Offset ({:+.2} s)",
                        s.lyrics_global_offset_ms as f32 / 1000.0
                    )
                })
                .size(13)
                .font(theme::font_mono())
                .color(TEXT_PRIMARY)
                .width(Length::Fill),
                container(
                    SeekBar::new(offset_norm, pal.accent, 22.0, |r| {
                        let ms = (((r * 6000.0) - 3000.0) / 100.0).round() as i64 * 100;
                        Message::SetLyricsGlobalOffset(ms.clamp(-3000, 3000))
                    })
                    .bipolar(true)
                    .animated(animated)
                    .view(),
                )
                .width(Length::Fixed(180.0)),
            ]
            .spacing(12)
            .align_y(Alignment::Center)
            .into(),
        );

        push_if(
            &mut items,
            &q,
            "lyrics past dim opacity ztmavení řádků",
            setting_slider(
                pal.accent,
                if is_cs {
                    format!(
                        "Průhlednost minulých řádků ({}%)",
                        (s.lyrics_past_dim_opacity * 100.0).round() as u32
                    )
                } else {
                    format!(
                        "Past Line Dim Opacity ({}%)",
                        (s.lyrics_past_dim_opacity * 100.0).round() as u32
                    )
                },
                0.15_f32..=0.75_f32,
                s.lyrics_past_dim_opacity,
                0.05_f32,
                Message::SetLyricsPastDimOpacity,
            ),
        );
        push_if(
            &mut items,
            &q,
            "lyrics timestamps časové značky",
            setting_toggle(
                pal.accent,
                if is_cs {
                    "Zobrazovat časové značky u synchronizovaných řádků"
                } else {
                    "Show timestamps next to synced lines"
                },
                s.lyrics_show_timestamps,
                Message::ToggleLyricsShowTimestamps,
            ),
        );
        push_if(
            &mut items,
            &q,
            "lyrics glow halo záře aktivního řádku",
            setting_toggle(
                pal.accent,
                if is_cs {
                    "Záře kolem aktivního řádku"
                } else {
                    "Active lyric glow halo"
                },
                s.lyrics_glow_enabled,
                Message::ToggleLyricsGlow,
            ),
        );
        push_if(
            &mut items,
            &q,
            "lyrics crossfade prolínání řádků",
            setting_toggle(
                pal.accent,
                if is_cs {
                    "Plynulé prolínání mezi řádky textu"
                } else {
                    "Smooth cross-fade between lyric lines"
                },
                s.lyrics_crossfade_enabled,
                Message::ToggleLyricsCrossfade,
            ),
        );
        push_if(
            &mut items,
            &q,
            "lyrics spring speed pružnost posouvání textu",
            setting_slider(
                pal.accent,
                if is_cs {
                    format!("Rychlost pružiny textů ({:.1}×)", s.lyrics_spring_speed)
                } else {
                    format!("Lyrics Spring Speed ({:.1}×)", s.lyrics_spring_speed)
                },
                0.5_f32..=2.0_f32,
                s.lyrics_spring_speed,
                0.1_f32,
                Message::SetLyricsSpringSpeed,
            ),
        );

        body = push_card(body, pal, t.lyrics, items, &mut cards_shown);
    }

    // ---- 6. INTEGRATIONS & WINDOWS ----
    if show_cat(SettingsCategory::Integrations) {
        let mut items = Vec::new();
        push_if(
            &mut items,
            &q,
            "resume last session obnovit poslední relaci",
            setting_toggle(
                pal.accent,
                if is_cs {
                    "Obnovit poslední relaci přehrávání po spuštění"
                } else {
                    "Resume last playback session on startup"
                },
                s.resume_last_session,
                Message::ToggleResumeLastSession,
            ),
        );
        push_if(
            &mut items,
            &q,
            "private session soukromá relace historie",
            setting_toggle(
                pal.accent,
                if is_cs {
                    "Soukromá relace (neukládat do historie ani přehledu)"
                } else {
                    "Private Session (pause history & recap logging)"
                },
                s.private_session,
                Message::TogglePrivateSession,
            ),
        );
        push_if(
            &mut items,
            &q,
            "start with windows autostart spouštění",
            setting_toggle(
                pal.accent,
                if is_cs {
                    "Spouštět RustyYTMusic společně s Windows"
                } else {
                    "Start RustyYTMusic with Windows"
                },
                s.start_with_windows,
                Message::ToggleStartWithWindows,
            ),
        );
        push_if(
            &mut items,
            &q,
            "start minimized system tray minimalizovat",
            setting_toggle(
                pal.accent,
                if is_cs {
                    "Spustit minimalizovaně v oznamovací oblasti"
                } else {
                    "Start minimized to System Tray"
                },
                s.start_minimized_to_tray,
                Message::ToggleStartMinimized,
            ),
        );
        push_if(
            &mut items,
            &q,
            "minimize to tray close zavřít do lišty",
            setting_toggle(
                pal.accent,
                if is_cs {
                    "Při zavření okna minimalizovat do oznamovací oblasti"
                } else {
                    "Minimize to System Tray on close"
                },
                s.minimize_to_tray,
                Message::ToggleMinimizeToTray,
            ),
        );
        push_if(
            &mut items,
            &q,
            "track change notifications toast oznámení změny skladby",
            setting_toggle(
                pal.accent,
                if is_cs {
                    "Oznámení Windows při změně skladby (když je okno skryté)"
                } else {
                    "Track change notifications (when window is hidden)"
                },
                s.track_change_notifications,
                Message::ToggleTrackChangeNotifications,
            ),
        );
        push_if(
            &mut items,
            &q,
            "discord rpc rich presence formát",
            setting_toggle(
                pal.accent,
                "Discord Rich Presence",
                s.discord_rpc_enabled,
                Message::ToggleDiscordRpc,
            ),
        );
        push_if(
            &mut items,
            &q,
            "discord display format zobrazení",
            row![
                text(if is_cs {
                    "Formát na Discordu"
                } else {
                    "Discord Display Format"
                })
                .size(13)
                .color(TEXT_PRIMARY),
                space::horizontal(),
                pill_choice(
                    pal.accent,
                    s.discord_rpc_format == DiscordRpcFormat::TitleAndArtist,
                    if is_cs {
                        "Název + interpret"
                    } else {
                        "Title + Artist"
                    },
                    Message::SetDiscordRpcFormat(DiscordRpcFormat::TitleAndArtist),
                ),
                pill_choice(
                    pal.accent,
                    s.discord_rpc_format == DiscordRpcFormat::TitleAlbumArtist,
                    if is_cs { "Úplný" } else { "Full" },
                    Message::SetDiscordRpcFormat(DiscordRpcFormat::TitleAlbumArtist),
                ),
                pill_choice(
                    pal.accent,
                    s.discord_rpc_format == DiscordRpcFormat::Compact,
                    if is_cs { "Kompaktní" } else { "Compact" },
                    Message::SetDiscordRpcFormat(DiscordRpcFormat::Compact),
                ),
            ]
            .spacing(6)
            .align_y(Alignment::Center)
            .into(),
        );
        push_if(
            &mut items,
            &q,
            "fluentflyout http bridge port token 26539 pear 26538 most",
            column![
                setting_toggle(
                    pal.accent,
                    format!("FluentFlyout HTTP Bridge (127.0.0.1:{})", s.bridge_port),
                    s.bridge_enabled,
                    Message::ToggleBridgeEnabled,
                ),
                row![
                    text(if is_cs {
                        "Port HTTP mostu"
                    } else {
                        "Bridge Port"
                    })
                    .size(13)
                    .color(TEXT_PRIMARY),
                    space::horizontal(),
                    button(text("−").size(13).font(theme::font_mono()))
                        .on_press(Message::SetBridgePort(s.bridge_port.saturating_sub(1).max(1024)))
                        .style(theme::secondary_button_style)
                        .padding([3, 10]),
                    text(format!("{}", s.bridge_port))
                        .size(12.5)
                        .font(theme::font_mono())
                        .color(TEXT_PRIMARY)
                        .width(Length::Fixed(52.0))
                        .align_x(Alignment::Center),
                    button(text("+").size(13).font(theme::font_mono()))
                        .on_press(Message::SetBridgePort(s.bridge_port.saturating_add(1).min(65535)))
                        .style(theme::secondary_button_style)
                        .padding([3, 10]),
                    button(
                        row![
                            icons::copy(12.0, TEXT_PRIMARY),
                            text(if is_cs {
                                "Kopírovat token"
                            } else {
                                "Copy Token"
                            })
                            .size(FS_MICRO)
                            .color(TEXT_PRIMARY),
                        ]
                        .spacing(5)
                        .align_y(Alignment::Center),
                    )
                    .on_press(Message::CopyBridgeToken)
                    .style(theme::secondary_button_style)
                    .padding([5, 11]),
                ]
                .spacing(6)
                .align_y(Alignment::Center),
                setting_toggle(
                    pal.accent,
                    if is_cs {
                        "Kompatibilita s Pear/th-ch na portu 26538"
                    } else {
                        "Also bind Pear/th-ch compat port (26538)"
                    },
                    s.pear_compat_bridge,
                    Message::TogglePearCompat,
                ),
            ]
            .spacing(10)
            .into(),
        );
        push_if(
            &mut items,
            &q,
            "auto update github aktualizace",
            setting_toggle(
                pal.accent,
                if is_cs {
                    "Automaticky stahovat aktualizace z GitHub Releases"
                } else {
                    "Automatically download updates from GitHub Releases"
                },
                s.auto_update_enabled,
                Message::ToggleAutoUpdate,
            ),
        );

        let mut hotkey_col = column![
            setting_toggle(
                pal.accent,
                if is_cs {
                    "Klávesové zkratky v aplikaci (Space, Šipky, M, L, Ctrl+K)"
                } else {
                    "In-app keyboard shortcuts (Space, Arrows, M, L, Ctrl+K)"
                },
                s.keyboard_shortcuts_enabled,
                Message::ToggleKeyboardShortcuts,
            ),
            setting_toggle(
                pal.accent,
                if is_cs {
                    "Globální klávesové zkratky (Ctrl+Alt+P/←/→/L/M)"
                } else {
                    "Global hotkeys (Ctrl+Alt+P/←/→/L/M)"
                },
                s.global_hotkeys_enabled,
                Message::ToggleGlobalHotkeys,
            ),
        ]
        .spacing(10);

        if !app.hotkey_conflicts.is_empty() {
            hotkey_col = hotkey_col.push(
                container(
                    row![
                        icons::warning(14.0, STATUS_WARNING),
                        text(if is_cs {
                            format!(
                                "Kolize zkratek: {}",
                                app.hotkey_conflicts.join(", ")
                            )
                        } else {
                            format!(
                                "Hotkey conflict: {}",
                                app.hotkey_conflicts.join(", ")
                            )
                        })
                        .size(FS_MICRO)
                        .color(STATUS_WARNING),
                    ]
                    .spacing(7)
                    .align_y(Alignment::Center),
                )
                .padding([6, 10])
                .style(|_| container::Style {
                    background: Some(Background::Color(Color::from_rgba(
                        STATUS_WARNING.r,
                        STATUS_WARNING.g,
                        STATUS_WARNING.b,
                        0.12,
                    ))),
                    border: Border {
                        color: Color::from_rgba(
                            STATUS_WARNING.r,
                            STATUS_WARNING.g,
                            STATUS_WARNING.b,
                            0.35,
                        ),
                        width: 1.0,
                        radius: Radius::from(8.0),
                    },
                    ..Default::default()
                }),
            );
        }

        hotkey_col = hotkey_col.push(
            button(
                row![
                    icons::keyboard(13.5, TEXT_PRIMARY),
                    text(t.shortcuts_title)
                        .size(12)
                        .font(theme::font_medium())
                        .color(TEXT_PRIMARY),
                ]
                .spacing(7)
                .align_y(Alignment::Center),
            )
            .on_press(Message::ShowShortcuts)
            .style(theme::secondary_button_style)
            .padding([6, 12]),
        );

        push_if(
            &mut items,
            &q,
            "keyboard shortcuts global hotkeys conflict klávesové zkratky přehled",
            hotkey_col.into(),
        );

        body = push_card(body, pal, t.integrations, items, &mut cards_shown);
    }

    // ---- 7. STORAGE & ACCOUNT + DANGER ZONE ----
    if show_cat(SettingsCategory::StorageAccount) {
        let mut acc_items = Vec::new();
        push_if(
            &mut acc_items,
            &q,
            "account google sign in login cookie dpapi účet přihlášení",
            row![
                column![
                    text(if app.account.signed_in {
                        if is_cs {
                            format!(
                                "Přihlášen jako {}",
                                app.account.display_name.as_deref().unwrap_or("Google účet")
                            )
                        } else {
                            format!(
                                "Signed in as {}",
                                app.account.display_name.as_deref().unwrap_or("Google Account")
                            )
                        }
                    } else if is_cs {
                        "Prohlížíte anonymně (přehrávání i texty fungují i bez přihlášení)"
                            .to_string()
                    } else {
                        "Browsing anonymously (all playback & synced lyrics work logged out)"
                            .to_string()
                    })
                    .size(13)
                    .color(TEXT_PRIMARY),
                    text(if is_cs {
                        "Cookies jsou lokálně šifrovány pomocí Windows DPAPI (auth.dpapi)."
                    } else {
                        "Cookies are encrypted locally with Windows DPAPI (auth.dpapi)."
                    })
                    .size(FS_MICRO)
                    .color(TEXT_SECONDARY),
                ]
                .spacing(2)
                .clip(true)
                .width(Length::Fill),
                if !app.account.signed_in {
                    button(
                        text(if is_cs {
                            "Přihlásit / Import"
                        } else {
                            "Sign In / Import"
                        })
                        .size(12)
                        .font(theme::font_semibold())
                        .color(theme::on_color(pal.accent)),
                    )
                    .on_press(Message::SetPopover(ActivePopover::AuthModal))
                    .style(theme::pill_button_style(true, pal.accent))
                    .padding([6, 14])
                } else {
                    button(text(if is_cs { "Účet aktivní" } else { "Signed In" }).size(12))
                        .style(theme::secondary_button_style)
                        .padding([6, 14])
                },
            ]
            .spacing(10)
            .align_y(Alignment::Center)
            .into(),
        );
        body = push_card(
            body,
            pal,
            if is_cs {
                "Účet YouTube Music"
            } else {
                "YouTube Music Account"
            },
            acc_items,
            &mut cards_shown,
        );

        let mut stor_items = Vec::new();
        let offline_path = s
            .offline_dir
            .as_ref()
            .map(|p| p.display().to_string())
            .unwrap_or_else(|| app.paths.default_offline_dir.display().to_string());
        push_if(
            &mut stor_items,
            &q,
            "streaming cache lru offline storage library mb složka úložiště mezipaměť",
            column![
                row![
                    column![
                        text(format!(
                            "{}: {} / {} MB",
                            t.streaming_cache,
                            format_bytes_mb(app.audio_cache_bytes),
                            s.cache_max_mb
                        ))
                        .size(13)
                        .font(theme::font_mono())
                        .color(TEXT_PRIMARY),
                        text(format!(
                            "{}: {} ({})",
                            t.offline_storage,
                            format_bytes_mb(app.offline_size_bytes),
                            i18n::tracks_label(s.language, app.offline_tracks.len())
                        ))
                        .size(12.5)
                        .font(theme::font_mono())
                        .color(TEXT_SECONDARY),
                    ]
                    .spacing(3)
                    .width(Length::Fill),
                ],
                row![
                    button(
                        row![
                            icons::folder(13.0, TEXT_PRIMARY),
                            text(if is_cs {
                                "Vybrat složku offline"
                            } else {
                                "Choose Offline Folder"
                            })
                            .size(11.5)
                            .font(theme::font_medium())
                            .color(TEXT_PRIMARY),
                        ]
                        .spacing(6)
                        .align_y(Alignment::Center),
                    )
                    .on_press(Message::PickOfflineDir)
                    .style(theme::secondary_button_style)
                    .padding([6, 12]),
                    button(
                        row![
                            icons::folder(13.0, TEXT_PRIMARY),
                            text(t.open_data_folder)
                                .size(11.5)
                                .font(theme::font_medium())
                                .color(TEXT_PRIMARY),
                        ]
                        .spacing(6)
                        .align_y(Alignment::Center),
                    )
                    .on_press(Message::OpenDataFolder)
                    .style(theme::secondary_button_style)
                    .padding([6, 12]),
                ]
                .spacing(8),
                text(format!(
                    "{}: {}",
                    if is_cs {
                        "Offline složka"
                    } else {
                        "Offline folder"
                    },
                    offline_path
                ))
                .size(FS_MICRO)
                .color(TEXT_MUTED),
            ]
            .spacing(10)
            .into(),
        );
        push_if(
            &mut stor_items,
            &q,
            "keep liked songs offline automaticky stahovat oblíbené",
            setting_toggle(
                pal.accent,
                if is_cs {
                    "Udržovat oblíbené skladby stažené offline"
                } else {
                    "Keep Liked Songs downloaded offline"
                },
                s.keep_liked_offline,
                Message::ToggleKeepLikedOffline,
            ),
        );
        push_if(
            &mut stor_items,
            &q,
            "max lru cache cap mb limit mezipaměť",
            setting_slider(
                pal.accent,
                if is_cs {
                    format!("Maximální velikost mezipaměti ({} MB)", s.cache_max_mb)
                } else {
                    format!("Max Streaming Cache Cap ({} MB)", s.cache_max_mb)
                },
                256.0_f32..=8192.0_f32,
                s.cache_max_mb as f32,
                256.0_f32,
                |v| Message::SetCacheMaxMb(v.round() as u64),
            ),
        );
        push_if(
            &mut stor_items,
            &q,
            "export import json settings záloha nastavení",
            column![
                row![
                    button(
                        text(t.export_json)
                            .size(12)
                            .font(theme::font_medium())
                            .color(TEXT_PRIMARY),
                    )
                    .on_press(Message::ExportSettingsJson)
                    .style(theme::secondary_button_style)
                    .padding([6, 14]),
                    button(
                        text(t.import_json)
                            .size(12)
                            .font(theme::font_medium())
                            .color(TEXT_PRIMARY),
                    )
                    .on_press(Message::ImportSettingsJson)
                    .style(theme::secondary_button_style)
                    .padding([6, 14]),
                ]
                .spacing(8),
                text(if is_cs {
                    "Ukládá / načítá settings_export.json ve složce s daty aplikace."
                } else {
                    "Reads / writes settings_export.json inside the app data folder."
                })
                .size(FS_MICRO)
                .color(TEXT_MUTED),
            ]
            .spacing(6)
            .into(),
        );
        body = push_card(
            body,
            pal,
            if is_cs {
                "Mezipaměť a offline úložiště"
            } else {
                "Cache & Offline Storage"
            },
            stor_items,
            &mut cards_shown,
        );

        let mut upd_items = Vec::new();
        let status_text = if !app.update_status.is_empty() {
            app.update_status.clone()
        } else {
            format!(
                "v{} • MIT License",
                env!("CARGO_PKG_VERSION")
            )
        };
        let update_action_row: Element<'_, Message> = if let Some(upd) = &app.ready_update {
            row![
                button(
                    text(if is_cs { "Poznámky" } else { "Release Notes" })
                        .size(12)
                        .color(TEXT_PRIMARY),
                )
                .on_press(Message::OpenUpdatePage(upd.html_url.clone()))
                .style(theme::secondary_button_style)
                .padding([6, 12]),
                button(
                    text(format!(
                        "{} v{}{}",
                        if is_cs {
                            "Restartovat a instalovat"
                        } else {
                            "Restart & Install"
                        },
                        upd.version,
                        if upd.sha256_verified { " ✓" } else { "" }
                    ))
                    .size(12)
                    .font(theme::font_semibold())
                    .color(theme::on_color(pal.accent)),
                )
                .on_press(Message::RestartToInstallUpdate)
                .style(theme::pill_button_style(true, pal.accent))
                .padding([6, 14]),
            ]
            .spacing(8)
            .align_y(Alignment::Center)
            .into()
        } else if let Some(url) = &app.available_update_url {
            button(
                text(if is_cs {
                    "Otevřít vydání"
                } else {
                    "Open Release"
                })
                .size(12)
                .font(theme::font_semibold())
                .color(theme::on_color(pal.accent)),
            )
            .on_press(Message::OpenUpdatePage(url.clone()))
            .style(theme::pill_button_style(true, pal.accent))
            .padding([6, 14])
            .into()
        } else {
            button(
                text(if app.update_checking {
                    if is_cs { "Kontroluji…" } else { "Checking…" }
                } else if is_cs {
                    "Zkontrolovat aktualizace"
                } else {
                    "Check for Updates"
                })
                .size(12)
                .color(TEXT_PRIMARY),
            )
            .on_press_maybe((!app.update_checking).then_some(Message::CheckForUpdates))
            .style(theme::secondary_button_style)
            .padding([6, 14])
            .into()
        };
        push_if(
            &mut upd_items,
            &q,
            "updates about version github aktualizace verze",
            column![
                row![
                    column![
                        text(format!("RustyYTMusic v{}", env!("CARGO_PKG_VERSION")))
                            .size(14)
                            .font(theme::font_semibold())
                            .color(TEXT_PRIMARY),
                        text(status_text).size(11.5).color(TEXT_SECONDARY),
                    ]
                    .spacing(2),
                    space::horizontal(),
                    update_action_row,
                ]
                .align_y(Alignment::Center),
                row![
                    button(
                        text("GitHub Repository")
                            .size(11.5)
                            .color(TEXT_SECONDARY),
                    )
                    .on_press(Message::OpenUpdatePage(
                        "https://github.com/FudgeCZ/RustyYTMusic".into(),
                    ))
                    .style(theme::ghost_button_style)
                    .padding([4, 10]),
                    button(text("All Releases").size(11.5).color(TEXT_SECONDARY))
                        .on_press(Message::OpenUpdatePage(
                            "https://github.com/FudgeCZ/RustyYTMusic/releases".into(),
                        ))
                        .style(theme::ghost_button_style)
                        .padding([4, 10]),
                ]
                .spacing(6),
            ]
            .spacing(10)
            .into(),
        );
        body = push_card(
            body,
            pal,
            if is_cs {
                "Aktualizace a o aplikaci"
            } else {
                "Updates & About"
            },
            upd_items,
            &mut cards_shown,
        );

        // Danger Zone — all destructive actions require explicit confirmation popover!
        let mut danger_items = Vec::new();
        push_if(
            &mut danger_items,
            &q,
            "clear cache vymazat mezipaměť danger nebezpečná",
            danger_row(
                if is_cs {
                    "Vymazat mezipaměť streamování"
                } else {
                    "Clear Streaming Cache"
                },
                if is_cs {
                    "Smaže dočasně uložené streamy. Offline skladby zůstanou nedotčeny."
                } else {
                    "Removes cached streams. Offline downloads are preserved."
                },
                if is_cs { "Vymazat" } else { "Clear Cache" },
                Message::ConfirmClearCache,
            ),
        );
        push_if(
            &mut danger_items,
            &q,
            "reset defaults obnovit výchozí nastavení danger",
            danger_row(
                t.reset_defaults,
                if is_cs {
                    "Obnoví všechna nastavení aplikace na výchozí hodnoty."
                } else {
                    "Restores every setting back to factory defaults."
                },
                t.reset_defaults,
                Message::ConfirmResetSettings,
            ),
        );
        if app.account.signed_in {
            push_if(
                &mut danger_items,
                &q,
                "sign out logout odhlásit účet danger",
                danger_row(
                    if is_cs {
                        "Odhlásit se z YouTube Music"
                    } else {
                        "Sign Out of YouTube Music"
                    },
                    if is_cs {
                        "Smaže lokálně uložené cookies pro tento účet."
                    } else {
                        "Deletes locally encrypted account cookies."
                    },
                    if is_cs { "Odhlásit se" } else { "Sign Out" },
                    Message::ConfirmSignOut,
                ),
            );
        }
        if !danger_items.is_empty() {
            cards_shown += 1;
            let mut inner = column![].spacing(12).width(Length::Fill);
            for el in danger_items {
                inner = inner.push(el);
            }
            body = body.push(
                container(
                    column![
                        row![
                            icons::warning(15.0, STATUS_ERROR),
                            text(if is_cs {
                                "Nebezpečná zóna"
                            } else {
                                "Danger Zone"
                            })
                            .size(16)
                            .font(theme::font_bold())
                            .color(STATUS_ERROR),
                        ]
                        .spacing(8)
                        .align_y(Alignment::Center),
                        inner,
                    ]
                    .spacing(12),
                )
                .padding(18)
                .width(Length::Fill)
                .style(|_| container::Style {
                    background: Some(Background::Color(Color::from_rgba(
                        STATUS_ERROR.r,
                        STATUS_ERROR.g,
                        STATUS_ERROR.b,
                        0.07,
                    ))),
                    border: Border {
                        color: Color::from_rgba(
                            STATUS_ERROR.r,
                            STATUS_ERROR.g,
                            STATUS_ERROR.b,
                            0.28,
                        ),
                        width: 1.0,
                        radius: Radius::from(12.0),
                    },
                    ..Default::default()
                }),
            );
        }
    }

    if !q.is_empty() && cards_shown == 0 {
        body = body.push(
            container(
                column![
                    icons::search(24.0, TEXT_MUTED),
                    text(if is_cs {
                        "Žádná odpovídající nastavení"
                    } else {
                        "No matching settings"
                    })
                    .size(15)
                    .font(theme::font_semibold())
                    .color(TEXT_PRIMARY),
                    text(if is_cs {
                        "Zkuste jiné klíčové slovo nebo vymažte hledání."
                    } else {
                        "Try another keyword or clear your search filter."
                    })
                    .size(12.5)
                    .color(TEXT_SECONDARY),
                    button(
                        text(if is_cs {
                            "Vymazat hledání"
                        } else {
                            "Clear Search"
                        })
                        .size(12)
                        .font(theme::font_medium())
                        .color(TEXT_PRIMARY),
                    )
                    .on_press(Message::SettingsFilterChanged(String::new()))
                    .style(theme::secondary_button_style)
                    .padding([6, 14]),
                ]
                .spacing(10)
                .align_x(Alignment::Center),
            )
            .width(Length::Fill)
            .padding(36)
            .align_x(Alignment::Center)
            .style(theme::card_style_default),
        );
    }

    // Center body with max_width(860.0) so ultra-wide screens never strand toggles 2,000px away!
    let centered_body = container(
        container(body)
            .max_width(860.0)
            .width(Length::Fill),
    )
    .padding([22, 24])
    .width(Length::Fill)
    .align_x(Alignment::Center);

    let scroll_body = smooth_v(
        scrollable(centered_body)
            .style(theme::subtle_scrollable_style)
            .height(Length::Fill)
            .width(Length::Fill),
    );

    if compact_nav {
        let mut top_tabs = row![].spacing(6).align_y(Alignment::Center);
        for (cat, label) in cats {
            let active = q.is_empty() && app.settings_cat == cat;
            top_tabs = top_tabs.push(
                button(
                    row![
                        cat_icon(cat, active),
                        text(label)
                            .size(12)
                            .font(if active {
                                theme::font_semibold()
                            } else {
                                theme::font_medium()
                            })
                            .wrapping(text::Wrapping::None)
                            .color(if active { TEXT_PRIMARY } else { TEXT_SECONDARY }),
                    ]
                    .spacing(6)
                    .align_y(Alignment::Center),
                )
                .on_press(Message::SelectSettingsCategory(cat))
                .style(theme::nav_button_style(active))
                .padding([7, 11]),
            );
        }
        column![
            container(
                column![
                    row![
                        text(t.settings)
                            .size(22)
                            .font(theme::font_bold())
                            .color(TEXT_PRIMARY),
                        space::horizontal(),
                        text_input(t.filter_settings, &app.settings_filter)
                            .on_input(Message::SettingsFilterChanged)
                            .style(theme::search_input_style)
                            .padding([6, 12])
                            .size(12)
                            .width(Length::Fixed(210.0)),
                    ]
                    .align_y(Alignment::Center),
                    top_tabs.wrap().vertical_spacing(6),
                ]
                .spacing(10),
            )
            .padding([16, 18]),
            rule::horizontal(1).style(theme::hairline_rule_style),
            scroll_body,
        ]
        .height(Length::Fill)
        .width(Length::Fill)
        .into()
    } else {
        let mut cat_col = column![
            text(t.settings)
                .size(26)
                .font(theme::font_bold())
                .color(TEXT_PRIMARY),
            space::vertical().height(6),
            text_input(t.filter_settings, &app.settings_filter)
                .on_input(Message::SettingsFilterChanged)
                .style(theme::search_input_style)
                .padding([7, 12])
                .size(12)
                .width(Length::Fill),
            space::vertical().height(8),
        ]
        .spacing(4)
        .width(Length::Fixed(204.0));

        for (cat, label) in cats {
            let active = q.is_empty() && app.settings_cat == cat;
            cat_col = cat_col.push(
                button(
                    row![
                        cat_icon(cat, active),
                        text(label)
                            .size(13)
                            .font(if active {
                                theme::font_semibold()
                            } else {
                                theme::font_medium()
                            })
                            .color(if active { TEXT_PRIMARY } else { TEXT_SECONDARY }),
                    ]
                    .spacing(10)
                    .align_y(Alignment::Center),
                )
                .on_press(Message::SelectSettingsCategory(cat))
                .style(theme::nav_button_style(active))
                .padding([9, 12])
                .width(Length::Fill),
            );
        }

        cat_col = cat_col
            .push(space::vertical())
            .push(rule::horizontal(1).style(theme::hairline_rule_style))
            .push(space::vertical().height(6))
            .push(
                button(
                    row![
                        icons::keyboard(13.0, TEXT_SECONDARY),
                        text(t.shortcuts_title)
                            .size(11.5)
                            .font(theme::font_medium())
                            .color(TEXT_SECONDARY),
                    ]
                    .spacing(7)
                    .align_y(Alignment::Center),
                )
                .on_press(Message::ShowShortcuts)
                .style(theme::ghost_button_style)
                .padding([6, 10])
                .width(Length::Fill),
            );

        row![
            container(cat_col)
                .padding([22, 16])
                .height(Length::Fill),
            rule::vertical(1).style(theme::hairline_rule_style),
            scroll_body,
        ]
        .height(Length::Fill)
        .width(Length::Fill)
        .into()
    }
}

fn danger_row<'a>(
    title: &'a str,
    subtitle: &'a str,
    btn_label: &'a str,
    msg: Message,
) -> Element<'a, Message> {
    row![
        column![
            text(title)
                .size(13)
                .font(theme::font_semibold())
                .color(TEXT_PRIMARY),
            text(subtitle).size(FS_MICRO).color(TEXT_SECONDARY),
        ]
        .spacing(2)
        .width(Length::Fill),
        button(
            text(btn_label)
                .size(12)
                .font(theme::font_semibold())
                .color(STATUS_ERROR),
        )
        .on_press(msg)
        .style(|_, status| {
            let alpha = match status {
                button::Status::Hovered => 0.24,
                button::Status::Pressed => 0.32,
                _ => 0.14,
            };
            button::Style {
                background: Some(Background::Color(Color::from_rgba(
                    STATUS_ERROR.r,
                    STATUS_ERROR.g,
                    STATUS_ERROR.b,
                    alpha,
                ))),
                text_color: STATUS_ERROR,
                border: Border {
                    color: Color::from_rgba(STATUS_ERROR.r, STATUS_ERROR.g, STATUS_ERROR.b, 0.45),
                    width: 1.0,
                    radius: Radius::from(16.0),
                },
                ..Default::default()
            }
        })
        .padding([6, 14]),
    ]
    .spacing(12)
    .align_y(Alignment::Center)
    .into()
}

fn section_card<'a>(
    pal: theme::Palette,
    title: &'a str,
    inner: iced::widget::Column<'a, Message>,
) -> Element<'a, Message> {
    container(
        column![
            text(title)
                .size(16.5)
                .font(theme::font_bold())
                .color(TEXT_PRIMARY),
            inner
        ]
        .spacing(12),
    )
    .style(theme::card_style(pal))
    .padding(18)
    .width(Length::Fill)
    .into()
}

fn setting_toggle<'a>(
    accent: Color,
    label: impl Into<std::borrow::Cow<'a, str>>,
    value: bool,
    on_toggle: impl Fn(bool) -> Message + 'a,
) -> Element<'a, Message> {
    row![
        text(label.into()).size(13).color(TEXT_PRIMARY).width(Length::Fill),
        toggler(value)
            .on_toggle(on_toggle)
            .style(theme::accent_toggler_style(accent)),
    ]
    .spacing(12)
    .align_y(Alignment::Center)
    .into()
}

fn setting_slider<'a>(
    accent: Color,
    label: String,
    range: std::ops::RangeInclusive<f32>,
    value: f32,
    step: f32,
    on_change: impl Fn(f32) -> Message + 'a,
) -> Element<'a, Message> {
    row![
        text(label).size(13).color(TEXT_PRIMARY).width(Length::Fill),
        slider(range, value, on_change)
            .step(step)
            .style(theme::accent_slider_style(accent))
            .width(Length::Fixed(160.0)),
    ]
    .spacing(12)
    .align_y(Alignment::Center)
    .into()
}

fn pill_choice<'a>(
    accent: Color,
    active: bool,
    label: &'a str,
    msg: Message,
) -> Element<'a, Message> {
    button(text(label).size(11.5).font(theme::font_medium()))
        .on_press(msg)
        .style(theme::pill_button_style(active, accent))
        .padding([5, 12])
        .into()
}
