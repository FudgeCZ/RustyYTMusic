use crate::app::App;
use crate::i18n;
use crate::icons;
use crate::message::{ActivePopover, Message, SettingsCategory};
use crate::theme::{self, TEXT_MUTED, TEXT_PRIMARY, TEXT_SECONDARY};
use iced::widget::{
    button, column, container, row, rule, scrollable, slider, space, text, text_input, toggler,
};
use iced::{Alignment, Element, Length};
use rytm_core::{
    AccentMode, AppLanguage, AudioQuality, DiscordRpcFormat, EqSettings, LyricsAlign,
    LyricsProviderPriority, ThemePreset, UiDensity,
};

pub fn view(app: &App) -> Element<'_, Message> {
    let pal = app.palette();
    let s = &app.settings;
    let t = i18n::tr(s.language);
    let q = app.settings_filter.trim().to_lowercase();

    // Left category rail
    let cats = [
        (SettingsCategory::Appearance, t.appearance, icons::disc(15.0, if app.settings_cat == SettingsCategory::Appearance { pal.accent } else { TEXT_SECONDARY })),
        (SettingsCategory::Layout, t.layout, icons::sidebar_toggle(15.0, if app.settings_cat == SettingsCategory::Layout { pal.accent } else { TEXT_SECONDARY })),
        (SettingsCategory::Animations, t.animations, icons::radio(15.0, if app.settings_cat == SettingsCategory::Animations { pal.accent } else { TEXT_SECONDARY })),
        (SettingsCategory::AudioEq, t.audio_eq, icons::sliders(15.0, if app.settings_cat == SettingsCategory::AudioEq { pal.accent } else { TEXT_SECONDARY })),
        (SettingsCategory::Lyrics, t.lyrics, icons::mic(15.0, if app.settings_cat == SettingsCategory::Lyrics { pal.accent } else { TEXT_SECONDARY })),
        (SettingsCategory::Integrations, t.integrations, icons::link(15.0, if app.settings_cat == SettingsCategory::Integrations { pal.accent } else { TEXT_SECONDARY })),
        (SettingsCategory::StorageAccount, t.storage_account, icons::user(15.0, if app.settings_cat == SettingsCategory::StorageAccount { pal.accent } else { TEXT_SECONDARY })),
    ];

    let mut cat_col = column![
        text(t.settings)
            .size(28)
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
    .width(Length::Fixed(200.0));

    for (cat, label, icon_el) in cats {
        let active = q.is_empty() && app.settings_cat == cat;
        cat_col = cat_col.push(
            button(
                row![
                    icon_el,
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
            row![
                button(
                    text(t.export_json)
                        .size(11.5)
                        .font(theme::font_medium())
                        .align_x(Alignment::Center)
                        .width(Length::Fill),
                )
                .on_press(Message::ExportSettingsJson)
                .style(theme::secondary_button_style)
                .padding([6, 8])
                .width(Length::FillPortion(1)),
                button(
                    text(t.import_json)
                        .size(11.5)
                        .font(theme::font_medium())
                        .align_x(Alignment::Center)
                        .width(Length::Fill),
                )
                .on_press(Message::ImportSettingsJson)
                .style(theme::secondary_button_style)
                .padding([6, 8])
                .width(Length::FillPortion(1)),
            ]
            .spacing(6)
            .width(Length::Fill),
        )
        .push(
            button(
                text(t.reset_defaults)
                    .size(11.5)
                    .font(theme::font_medium())
                    .align_x(Alignment::Center)
                    .color(TEXT_SECONDARY)
                    .width(Length::Fill),
            )
            .on_press(Message::ResetSettingsDefaults)
            .style(theme::secondary_button_style)
            .padding([6, 10])
            .width(Length::Fill),
        );

    let show = |cat: SettingsCategory, keywords: &str| {
        if q.is_empty() {
            app.settings_cat == cat
        } else {
            keywords.contains(q.as_str())
        }
    };

    let mut body = column![].spacing(16).width(Length::Fill);

    // ---- 1. APPEARANCE ----
    if show(
        SettingsCategory::Appearance,
        "theme preset obsidian oled slate midnight warm accent color red dynamic green violet cyan amber hex glow radius density language czech english čeština",
    ) {
        let mut theme_row = row![].spacing(7);
        for preset in ThemePreset::all() {
            theme_row = theme_row.push(
                button(text(preset.label()).size(11.5).font(theme::font_medium()))
                    .on_press(Message::SetThemePreset(*preset))
                    .style(theme::pill_button_style(s.theme_preset == *preset, pal.accent))
                    .padding([6, 12]),
            );
        }

        let swatches = [
            ("YTM Red", AccentMode::YtmRed),
            ("Dynamic Album", AccentMode::DynamicAlbum),
            ("Spotify Green", AccentMode::Custom(0x1DB954)),
            ("Violet", AccentMode::Custom(0x8B5CF6)),
            ("Cyan", AccentMode::Custom(0x06B6D4)),
            ("Amber", AccentMode::Custom(0xF59E0B)),
        ];
        let mut swatch_row = row![].spacing(6);
        for (lbl, mode) in swatches {
            swatch_row = swatch_row.push(
                button(text(lbl).size(11.5).font(theme::font_medium()))
                    .on_press(Message::SetAccentMode(mode))
                    .style(theme::pill_button_style(s.accent_mode == mode, pal.accent))
                    .padding([5, 11]),
            );
        }

        body = body.push(section_card(
            pal,
            t.appearance,
            column![
                text("Theme Preset").size(12).font(theme::font_semibold()).color(TEXT_SECONDARY),
                crate::widgets::smooth_h(
                    scrollable(theme_row)
                        .style(theme::subtle_scrollable_style)
                        .direction(scrollable::Direction::Horizontal(scrollable::Scrollbar::new().width(2).scroller_width(2))),
                ),
                rule::horizontal(1).style(theme::hairline_rule_style),
                text("Accent Color").size(12).font(theme::font_semibold()).color(TEXT_SECONDARY),
                crate::widgets::smooth_h(
                    scrollable(swatch_row)
                        .style(theme::subtle_scrollable_style)
                        .direction(scrollable::Direction::Horizontal(scrollable::Scrollbar::new().width(2).scroller_width(2))),
                ),
                row![
                    text("Custom Hex (#RRGGBB)").size(13).color(TEXT_SECONDARY),
                    space::horizontal(),
                    text_input("#FF0033", &s.custom_accent_hex)
                        .on_input(Message::CustomHexAccentChanged)
                        .on_submit(Message::ApplyCustomHexAccent)
                        .style(theme::search_input_style)
                        .padding([5, 12])
                        .size(12)
                        .width(Length::Fixed(110.0)),
                    button(text("Apply").size(11.5).font(theme::font_medium()))
                        .on_press(Message::ApplyCustomHexAccent)
                        .style(theme::pill_button_style(
                            matches!(s.accent_mode, AccentMode::Custom(_)),
                            pal.accent,
                        ))
                        .padding([5, 12]),
                ]
                .spacing(8)
                .align_y(Alignment::Center),
                rule::horizontal(1).style(theme::hairline_rule_style),
                setting_slider(
                    pal.accent,
                    format!("Ambient Glow Intensity ({}%)", (s.ambient_glow_intensity * 100.0).round() as u32),
                    0.0_f32..=1.0_f32,
                    s.ambient_glow_intensity,
                    0.05_f32,
                    Message::SetAmbientGlow,
                ),
                setting_slider(
                    pal.accent,
                    format!("Now Playing Backdrop Brightness ({}%)", (s.backdrop_brightness * 100.0).round() as u32),
                    0.25_f32..=1.0_f32,
                    s.backdrop_brightness,
                    0.05_f32,
                    Message::SetBackdropBrightness,
                ),
                setting_slider(
                    pal.accent,
                    format!("Card Corner Radius ({:.0} px)", s.card_corner_radius),
                    0.0_f32..=20.0_f32,
                    s.card_corner_radius,
                    1.0_f32,
                    Message::SetCardCornerRadius,
                ),
                setting_slider(
                    pal.accent,
                    format!("Artwork Corner Radius ({:.0} px)", s.art_corner_radius),
                    0.0_f32..=18.0_f32,
                    s.art_corner_radius,
                    1.0_f32,
                    Message::SetArtCornerRadius,
                ),
                row![
                    text("UI Density").size(13).color(TEXT_SECONDARY),
                    space::horizontal(),
                    pill_choice(pal.accent, s.ui_density == UiDensity::Compact, "Compact", Message::SetUiDensity(UiDensity::Compact)),
                    pill_choice(pal.accent, s.ui_density == UiDensity::Cozy, "Cozy", Message::SetUiDensity(UiDensity::Cozy)),
                    pill_choice(pal.accent, s.ui_density == UiDensity::Spacious, "Spacious", Message::SetUiDensity(UiDensity::Spacious)),
                ]
                .spacing(6)
                .align_y(Alignment::Center),
                row![
                    text("Language / Jazyk").size(13).color(TEXT_SECONDARY),
                    space::horizontal(),
                    pill_choice(pal.accent, s.language == AppLanguage::English, "English", Message::SetLanguage(AppLanguage::English)),
                    pill_choice(pal.accent, s.language == AppLanguage::Czech, "Čeština", Message::SetLanguage(AppLanguage::Czech)),
                ]
                .spacing(6)
                .align_y(Alignment::Center),
            ]
            .spacing(12),
        ));
    }

    // ---- 2. LAYOUT ----
    if show(
        SettingsCategory::Layout,
        "layout sidebar collapsed expanded bottom bar progress top eq sleep lyrics queue mini player duration explicit badges",
    ) {
        body = body.push(section_card(
            pal,
            t.layout,
            column![
                setting_toggle(pal.accent, "Icon-rail slim sidebar (collapse by default)", s.sidebar_collapsed, |_| Message::ToggleSidebar),
                setting_toggle(pal.accent, "Full-width top progress line on bottom player bar (YTMusic style)", s.full_width_top_progress, Message::ToggleFullWidthTopProgress),
                rule::horizontal(1).style(theme::hairline_rule_style),
                text("Bottom Player Bar Buttons").size(12).font(theme::font_semibold()).color(TEXT_SECONDARY),
                setting_toggle(pal.accent, "Show Equalizer / DSP button", s.show_btn_eq, Message::ToggleShowBtnEq),
                setting_toggle(pal.accent, "Show Sleep Timer button", s.show_btn_sleep, Message::ToggleShowBtnSleep),
                setting_toggle(pal.accent, "Show Lyrics button", s.show_btn_lyrics, Message::ToggleShowBtnLyrics),
                setting_toggle(pal.accent, "Show Queue button", s.show_btn_queue, Message::ToggleShowBtnQueue),
                setting_toggle(pal.accent, "Show Mini-Player button", s.show_btn_mini, Message::ToggleShowBtnMini),
                rule::horizontal(1).style(theme::hairline_rule_style),
                text("Home & Explore").size(12).font(theme::font_semibold()).color(TEXT_SECONDARY),
                setting_toggle(pal.accent, "Show personalized greeting hero on Home", s.show_home_greeting, Message::ToggleShowHomeGreeting),
                setting_toggle(pal.accent, "Show 2×3 Quick Jump grid on Home", s.show_home_quick_grid, Message::ToggleShowHomeQuickGrid),
                setting_toggle(pal.accent, "Show type badges on cards (VIDEO / ALBUM / SINGLE / EP)", s.show_card_type_badges, Message::ToggleShowCardTypeBadges),
                setting_toggle(pal.accent, "Circular covers for Artist cards", s.show_artist_circular_art, Message::ToggleShowArtistCircularArt),
                setting_toggle(pal.accent, "Show Featured Release spotlight on Explore", s.show_explore_spotlight, Message::ToggleShowExploreSpotlight),
                setting_toggle(pal.accent, "Show hover timestamp tooltip on seekbar", s.show_seekbar_tooltip, Message::ToggleShowSeekbarTooltip),
                rule::horizontal(1).style(theme::hairline_rule_style),
                text("Track Lists").size(12).font(theme::font_semibold()).color(TEXT_SECONDARY),
                setting_toggle(pal.accent, "Show track durations", s.show_track_durations, Message::ToggleShowTrackDurations),
                setting_toggle(pal.accent, "Show explicit badges", s.show_explicit_badges, Message::ToggleShowExplicitBadges),
            ]
            .spacing(11),
        ));
    }

    // ---- 3. ANIMATIONS, VISUALIZER & SMOOTH SCROLL ----
    if show(
        SettingsCategory::Animations,
        "animation motion reduce speed crossfade ambient breathing album art visualizer eq spectrum bars mirror wave blocks rainbow sensitivity peak decay player bar smooth scroll inertia damping",
    ) {
        let mut style_row = row![].spacing(6).align_y(Alignment::Center);
        for st in rytm_core::VisualizerStyle::all() {
            style_row = style_row.push(pill_choice(
                pal.accent,
                s.visualizer_style == *st,
                st.label(),
                Message::SetVisualizerStyle(*st),
            ));
        }

        let mut color_row = row![].spacing(6).align_y(Alignment::Center);
        for cm in rytm_core::VisualizerColorMode::all() {
            color_row = color_row.push(pill_choice(
                pal.accent,
                s.visualizer_color_mode == *cm,
                cm.label(),
                Message::SetVisualizerColorMode(*cm),
            ));
        }

        // Live preview spectrum (shows gentle demo curve when idle/paused so users see changes instantly!)
        let is_playing = app.playback_state == rytm_audio::PlaybackState::Playing;
        let has_signal = app.spectrum_bands.iter().any(|&v| v > 0.03);
        let preview_bands: [f32; rytm_audio::SPECTRUM_BANDS] = if is_playing && has_signal {
            app.spectrum_bands
        } else {
            std::array::from_fn(|i| {
                let x = i as f32 / (rytm_audio::SPECTRUM_BANDS - 1) as f32;
                (0.22 + 0.52 * (x * std::f32::consts::PI).sin() * (0.65 + 0.35 * (x * 11.0).cos())).clamp(0.12, 0.92)
            })
        };
        let preview_peaks: [f32; rytm_audio::SPECTRUM_BANDS] = if is_playing && has_signal {
            app.spectrum_peaks
        } else {
            std::array::from_fn(|i| (preview_bands[i] + 0.14).min(0.98))
        };
        let viz_accent = match s.visualizer_color_mode {
            rytm_core::VisualizerColorMode::AppAccent => pal.accent,
            _ => pal.m3.primary,
        };
        let preview_box = container(
            crate::widgets::SpectrumStrip::new(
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
            .view(),
        )
        .width(Length::Fill)
        .clip(true)
        .align_x(Alignment::Center)
        .padding([12, 10])
        .style(|_| container::Style {
            background: Some(iced::Background::Color(iced::Color::from_rgba(0.0, 0.0, 0.0, 0.28))),
            border: iced::Border {
                color: iced::Color::from_rgba(1.0, 1.0, 1.0, 0.08),
                width: 1.0,
                radius: iced::border::Radius::from(12.0),
            },
            ..Default::default()
        });

        body = body.push(section_card(
            pal,
            "Equalizer Visualizer (Live FFT)",
            column![
                setting_toggle(pal.accent, "Enable real-time FFT spectrum & active EQ bars", s.visualizer_bars_enabled, Message::ToggleVisualizerBars),
                preview_box,
                text("Visualizer Style").size(12.5).color(TEXT_SECONDARY),
                crate::widgets::smooth_h(
                    scrollable(style_row)
                        .style(theme::subtle_scrollable_style)
                        .direction(scrollable::Direction::Horizontal(scrollable::Scrollbar::new().width(2).scroller_width(2))),
                ),
                text("Visualizer Color").size(12.5).color(TEXT_SECONDARY),
                crate::widgets::smooth_h(
                    scrollable(color_row)
                        .style(theme::subtle_scrollable_style)
                        .direction(scrollable::Direction::Horizontal(scrollable::Scrollbar::new().width(2).scroller_width(2))),
                ),
                setting_slider(
                    pal.accent,
                    format!("Bar Count / Density ({})", s.visualizer_bar_count),
                    12.0_f32..=48.0_f32,
                    s.visualizer_bar_count as f32,
                    4.0_f32,
                    |v| Message::SetVisualizerBarCount(v.round() as u16),
                ),
                setting_slider(
                    pal.accent,
                    format!("Visualizer Height ({} px)", s.visualizer_height),
                    24.0_f32..=72.0_f32,
                    s.visualizer_height as f32,
                    4.0_f32,
                    |v| Message::SetVisualizerHeight(v.round() as u16),
                ),
                setting_slider(
                    pal.accent,
                    format!("Sensitivity / Gain ({:.1}×)", s.visualizer_sensitivity),
                    0.5_f32..=2.5_f32,
                    s.visualizer_sensitivity,
                    0.1_f32,
                    Message::SetVisualizerSensitivity,
                ),
                setting_toggle(pal.accent, "Show floating peak-hold caps", s.visualizer_peak_caps, Message::ToggleVisualizerPeakCaps),
                setting_slider(
                    pal.accent,
                    format!("Peak Fall Speed ({:.2})", s.visualizer_peak_decay),
                    0.2_f32..=1.2_f32,
                    s.visualizer_peak_decay,
                    0.05_f32,
                    Message::SetVisualizerPeakDecay,
                ),
                setting_toggle(pal.accent, "Also show mini spectrum strip inside bottom player bar", s.visualizer_show_in_player_bar, Message::ToggleVisualizerPlayerBar),
            ]
            .spacing(12),
        ));

        let mut motion_row = row![].spacing(6).align_y(Alignment::Center);
        for mp in rytm_core::MotionPreset::all() {
            motion_row = motion_row.push(pill_choice(
                pal.accent,
                s.motion_preset == *mp,
                mp.label(),
                Message::SetMotionPreset(*mp),
            ));
        }
        motion_row = motion_row.push(
            button(text("Replay").size(11).font(theme::font_medium()))
                .on_press(Message::ReplayMotionDemo)
                .style(theme::pill_button_style(false, pal.m3.primary))
                .padding([5, 11]),
        );

        let motion_preview_box = container(
            crate::widgets::MotionPreview::new(s.motion_preset, pal.m3.primary, app.anim.demo_t).view(),
        )
        .width(Length::Fill)
        .padding([10, 12])
        .style(|_| container::Style {
            background: Some(iced::Background::Color(iced::Color::from_rgba(0.0, 0.0, 0.0, 0.24))),
            border: iced::Border {
                color: iced::Color::from_rgba(1.0, 1.0, 1.0, 0.07),
                width: 1.0,
                radius: iced::border::Radius::from(12.0),
            },
            ..Default::default()
        });

        body = body.push(section_card(
            pal,
            "Animations & Smooth Scrolling",
            column![
                setting_toggle(pal.accent, "Enable smooth UI animations (disable to Reduce Motion)", s.animations_enabled, Message::ToggleAnimationsEnabled),
                text("Motion Feel").size(12.5).color(TEXT_SECONDARY),
                crate::widgets::smooth_h(
                    scrollable(motion_row)
                        .style(theme::subtle_scrollable_style)
                        .direction(scrollable::Direction::Horizontal(scrollable::Scrollbar::new().width(2).scroller_width(2))),
                ),
                motion_preview_box,
                setting_slider(
                    pal.accent,
                    format!("Animation Speed ({:.1}×)", s.animation_speed),
                    0.5_f32..=2.0_f32,
                    s.animation_speed,
                    0.1_f32,
                    Message::SetAnimationSpeed,
                ),
                setting_toggle(pal.accent, "Smooth ambient background color crossfade on track change", s.ambient_color_crossfade, Message::ToggleAmbientCrossfade),
                setting_toggle(pal.accent, "Apple Music-style drifting color mesh backdrop in Now Playing", s.mesh_backdrop_enabled, Message::ToggleMeshBackdrop),
                setting_slider(
                    pal.accent,
                    format!("Mesh Backdrop Intensity ({}%)", (s.mesh_backdrop_intensity * 100.0).round() as u32),
                    0.2_f32..=1.0_f32,
                    s.mesh_backdrop_intensity,
                    0.05_f32,
                    Message::SetMeshBackdropIntensity,
                ),
                setting_toggle(pal.accent, "Live bass-reactive aura glow & beat pulse behind album art", s.bass_reactive_glow_enabled, Message::ToggleBassReactiveGlow),
                setting_slider(
                    pal.accent,
                    format!("Bass Glow Intensity ({}%)", (s.bass_reactive_intensity * 100.0).round() as u32),
                    0.2_f32..=1.0_f32,
                    s.bass_reactive_intensity,
                    0.05_f32,
                    Message::SetBassReactiveIntensity,
                ),
                text("Mini Player Mode").size(12.5).color(TEXT_SECONDARY),
                crate::widgets::smooth_h(
                    scrollable(
                        row![
                            pill_choice(pal.accent, s.mini_player_mode == rytm_core::MiniPlayerMode::Compact, "Compact", Message::SetMiniPlayerMode(rytm_core::MiniPlayerMode::Compact)),
                            pill_choice(pal.accent, s.mini_player_mode == rytm_core::MiniPlayerMode::Expanded, "Expanded", Message::SetMiniPlayerMode(rytm_core::MiniPlayerMode::Expanded)),
                            pill_choice(pal.accent, s.mini_player_mode == rytm_core::MiniPlayerMode::LyricPill, "Lyric Pill", Message::SetMiniPlayerMode(rytm_core::MiniPlayerMode::LyricPill)),
                        ]
                        .spacing(6)
                        .align_y(Alignment::Center),
                    )
                    .style(theme::subtle_scrollable_style)
                    .direction(scrollable::Direction::Horizontal(scrollable::Scrollbar::new().width(2).scroller_width(2))),
                ),
                setting_toggle(pal.accent, "Subtle album art breathing glow in Now Playing", s.album_art_breathing, Message::ToggleArtBreathing),
                rule::horizontal(1).style(theme::hairline_rule_style),
                setting_toggle(pal.accent, "Smooth inertia scrolling everywhere (mouse wheel & trackpad)", s.smooth_scroll_enabled, Message::ToggleSmoothScroll),
                setting_slider(
                    pal.accent,
                    format!("Scroll Speed ({:.1}×)", s.smooth_scroll_speed),
                    0.5_f32..=2.0_f32,
                    s.smooth_scroll_speed,
                    0.1_f32,
                    Message::SetSmoothScrollSpeed,
                ),
                setting_slider(
                    pal.accent,
                    format!("Scroll Snappiness ({:.1}×)", s.smooth_scroll_damping),
                    0.5_f32..=2.0_f32,
                    s.smooth_scroll_damping,
                    0.1_f32,
                    Message::SetSmoothScrollDamping,
                ),
            ]
            .spacing(12),
        ));
    }

    // ---- 4. AUDIO & EQ ----
    if show(
        SettingsCategory::AudioEq,
        "audio eq equalizer quality crossfade gapless loudness lufs normalize speed fade pause autoplay radio ytdlp yt-dlp",
    ) {
        let eq_accent = if s.eq.enabled {
            pal.accent
        } else {
            iced::Color::from_rgba(1.0, 1.0, 1.0, 0.28)
        };
        let eq_label_color = if s.eq.enabled { TEXT_PRIMARY } else { TEXT_MUTED };

        let mut eq_bands = column![].spacing(10).width(Length::Fill);
        for (idx, label) in EqSettings::LABELS.iter().enumerate() {
            let val = s.eq.bands_db[idx];
            eq_bands = eq_bands.push(
                row![
                    text(*label).size(12).font(theme::font_medium()).color(eq_label_color).width(Length::Fixed(58.0)),
                    slider(-12.0_f32..=12.0_f32, val, move |v| Message::SetEqBand(idx, v))
                        .step(0.5_f32)
                        .style(theme::accent_slider_style(eq_accent))
                        .width(Length::Fill),
                    text(format!("{:+.1} dB", val))
                        .size(11.5)
                        .font(theme::font_medium())
                        .align_x(Alignment::End)
                        .color(if s.eq.enabled { TEXT_SECONDARY } else { TEXT_MUTED })
                        .width(Length::Fixed(58.0)),
                ]
                .spacing(12)
                .align_y(Alignment::Center),
            );
        }

        let mut preset_row = row![].spacing(6);
        for (name, _) in EqSettings::presets() {
            preset_row = preset_row.push(
                pill_choice(
                    eq_accent,
                    s.eq.preset_name == name,
                    name,
                    Message::ApplyEqPreset(name.to_string()),
                ),
            );
        }

        let speeds = [0.75_f32, 1.0, 1.25, 1.5, 2.0];
        let mut speed_row = row![].spacing(6).align_y(Alignment::Center);
        for sp in speeds {
            speed_row = speed_row.push(
                button(text(format!("{sp}×")).size(11.5).font(theme::font_medium()))
                    .on_press(Message::SetPlaybackSpeed(sp))
                    .style(theme::pill_button_style((s.playback_speed - sp).abs() < 0.02, pal.accent))
                    .padding([5, 11]),
            );
        }

        body = body.push(section_card(
            pal,
            t.audio_eq,
            column![
                row![
                    text("Streaming Quality").size(13).color(TEXT_SECONDARY),
                    space::horizontal(),
                    pill_choice(pal.accent, s.audio_quality == AudioQuality::Low, "Low", Message::SetAudioQuality(AudioQuality::Low)),
                    pill_choice(pal.accent, s.audio_quality == AudioQuality::Medium, "Medium", Message::SetAudioQuality(AudioQuality::Medium)),
                    pill_choice(pal.accent, s.audio_quality == AudioQuality::High, "High", Message::SetAudioQuality(AudioQuality::High)),
                ]
                .spacing(6)
                .align_y(Alignment::Center),
                setting_slider(
                    pal.accent,
                    format!("Crossfade ({} s)", s.crossfade_secs),
                    0.0_f32..=12.0_f32,
                    s.crossfade_secs as f32,
                    1.0_f32,
                    |v| Message::SetCrossfade(v.round() as u8),
                ),
                setting_toggle(pal.accent, "Gapless playback (pre-buffer next track)", s.gapless_enabled, Message::ToggleGapless),
                setting_toggle(pal.accent, "Fade volume gently on pause/resume", s.fade_on_pause, Message::ToggleFadeOnPause),
                setting_toggle(pal.accent, "Loudness Normalization", s.normalize_loudness, Message::ToggleNormalize),
                setting_slider(
                    pal.accent,
                    format!("Target Loudness ({:.0} LUFS)", s.target_lufs),
                    -18.0_f32..=-10.0_f32,
                    s.target_lufs,
                    1.0_f32,
                    Message::SetTargetLufs,
                ),
                text("Default Speed").size(12.5).color(TEXT_SECONDARY),
                crate::widgets::smooth_h(
                    scrollable(speed_row)
                        .style(theme::subtle_scrollable_style)
                        .direction(scrollable::Direction::Horizontal(scrollable::Scrollbar::new().width(2).scroller_width(2))),
                ),
                setting_toggle(pal.accent, "Autoplay Radio when queue ends", s.autoplay_radio, Message::ToggleAutoplayRadio),
                setting_toggle(pal.accent, "Auto-managed yt-dlp Fallback (fixes HTTP 403 PO-token gates)", s.yt_dlp_fallback, Message::ToggleYtDlpFallback),
                rule::horizontal(1).style(theme::hairline_rule_style),
                row![
                    text("5-Band Equalizer").size(13).font(theme::font_semibold()).color(TEXT_PRIMARY),
                    space::horizontal(),
                    button(text("Reset Flat").size(11.5).font(theme::font_medium()).color(TEXT_SECONDARY))
                        .on_press(Message::ResetEqFlat)
                        .style(theme::secondary_button_style)
                        .padding([4, 11]),
                    toggler(s.eq.enabled)
                        .on_toggle(Message::ToggleEq)
                        .style(theme::accent_toggler_style(pal.accent)),
                ]
                .spacing(10)
                .align_y(Alignment::Center),
                crate::widgets::smooth_h(
                    scrollable(preset_row)
                        .style(theme::subtle_scrollable_style)
                        .direction(scrollable::Direction::Horizontal(scrollable::Scrollbar::new().width(2).scroller_width(2))),
                ),
                eq_bands,
            ]
            .spacing(12),
        ));
    }

    // ---- 5. LYRICS ----
    if show(
        SettingsCategory::Lyrics,
        "lyrics synced font size align left center provider lrclib youtube offset dim opacity timestamps",
    ) {
        body = body.push(section_card(
            pal,
            t.lyrics,
            column![
                setting_slider(
                    pal.accent,
                    format!("Lyrics Font Size ({} px)", s.lyrics_font_size),
                    16.0_f32..=40.0_f32,
                    s.lyrics_font_size as f32,
                    1.0_f32,
                    |v| Message::SetLyricsFontSize(v.round() as u16),
                ),
                row![
                    text("Text Alignment").size(13).color(TEXT_SECONDARY),
                    space::horizontal(),
                    pill_choice(pal.accent, s.lyrics_align == LyricsAlign::Left, "Left", Message::SetLyricsAlign(LyricsAlign::Left)),
                    pill_choice(pal.accent, s.lyrics_align == LyricsAlign::Center, "Center", Message::SetLyricsAlign(LyricsAlign::Center)),
                ]
                .spacing(6)
                .align_y(Alignment::Center),
                text("Provider Priority").size(12.5).color(TEXT_SECONDARY),
                crate::widgets::smooth_h(
                    scrollable(
                        row![
                            pill_choice(pal.accent, s.lyrics_provider_priority == LyricsProviderPriority::YouTubeFirst, "YouTube Music First", Message::SetLyricsProviderPriority(LyricsProviderPriority::YouTubeFirst)),
                            pill_choice(pal.accent, s.lyrics_provider_priority == LyricsProviderPriority::LrcLibFirst, "LRCLIB First", Message::SetLyricsProviderPriority(LyricsProviderPriority::LrcLibFirst)),
                        ]
                        .spacing(6)
                        .align_y(Alignment::Center),
                    )
                    .style(theme::subtle_scrollable_style)
                    .direction(scrollable::Direction::Horizontal(scrollable::Scrollbar::new().width(2).scroller_width(2))),
                ),
                setting_slider(
                    pal.accent,
                    format!("Global Sync Offset ({:+.2} s)", s.lyrics_global_offset_ms as f32 / 1000.0),
                    -3000.0_f32..=3000.0_f32,
                    s.lyrics_global_offset_ms as f32,
                    100.0_f32,
                    |v| Message::SetLyricsGlobalOffset(v.round() as i64),
                ),
                setting_slider(
                    pal.accent,
                    format!("Past Line Dim Opacity ({}%)", (s.lyrics_past_dim_opacity * 100.0).round() as u32),
                    0.15_f32..=0.75_f32,
                    s.lyrics_past_dim_opacity,
                    0.05_f32,
                    Message::SetLyricsPastDimOpacity,
                ),
                setting_toggle(pal.accent, "Show timestamps next to synced lines", s.lyrics_show_timestamps, Message::ToggleLyricsShowTimestamps),
                rule::horizontal(1).style(theme::hairline_rule_style),
                setting_toggle(pal.accent, "Active lyric glow halo", s.lyrics_glow_enabled, Message::ToggleLyricsGlow),
                setting_toggle(pal.accent, "Smooth cross-fade between lyric lines", s.lyrics_crossfade_enabled, Message::ToggleLyricsCrossfade),
                setting_slider(
                    pal.accent,
                    format!("Lyrics Spring Speed ({:.1}×)", s.lyrics_spring_speed),
                    0.5_f32..=2.0_f32,
                    s.lyrics_spring_speed,
                    0.1_f32,
                    Message::SetLyricsSpringSpeed,
                ),
            ]
            .spacing(12),
        ));
    }

    // ---- 6. INTEGRATIONS & WINDOWS ----
    if show(
        SettingsCategory::Integrations,
        "windows startup tray discord rpc rich presence fluentflyout bridge port 26539 26538 pear hotkeys",
    ) {
        body = body.push(section_card(
            pal,
            t.integrations,
            column![
                setting_toggle(pal.accent, "Start RustyYTMusic with Windows", s.start_with_windows, Message::ToggleStartWithWindows),
                setting_toggle(pal.accent, "Start minimized to System Tray", s.start_minimized_to_tray, Message::ToggleStartMinimized),
                setting_toggle(pal.accent, "Minimize to System Tray on close", s.minimize_to_tray, Message::ToggleMinimizeToTray),
                rule::horizontal(1).style(theme::hairline_rule_style),
                setting_toggle(pal.accent, "Discord Rich Presence", s.discord_rpc_enabled, Message::ToggleDiscordRpc),
                text("Discord Display Format").size(12.5).color(TEXT_SECONDARY),
                crate::widgets::smooth_h(
                    scrollable(
                        row![
                            pill_choice(pal.accent, s.discord_rpc_format == DiscordRpcFormat::TitleAndArtist, "Title + Artist", Message::SetDiscordRpcFormat(DiscordRpcFormat::TitleAndArtist)),
                            pill_choice(pal.accent, s.discord_rpc_format == DiscordRpcFormat::TitleAlbumArtist, "Full", Message::SetDiscordRpcFormat(DiscordRpcFormat::TitleAlbumArtist)),
                            pill_choice(pal.accent, s.discord_rpc_format == DiscordRpcFormat::Compact, "Compact", Message::SetDiscordRpcFormat(DiscordRpcFormat::Compact)),
                        ]
                        .spacing(6)
                        .align_y(Alignment::Center),
                    )
                    .style(theme::subtle_scrollable_style)
                    .direction(scrollable::Direction::Horizontal(scrollable::Scrollbar::new().width(2).scroller_width(2))),
                ),
                rule::horizontal(1).style(theme::hairline_rule_style),
                setting_toggle(pal.accent, format!("FluentFlyout HTTP Bridge (127.0.0.1:{})", s.bridge_port), s.bridge_enabled, Message::ToggleBridgeEnabled),
                setting_toggle(pal.accent, "Also bind Pear/th-ch compat port (26538)", s.pear_compat_bridge, Message::TogglePearCompat),
                rule::horizontal(1).style(theme::hairline_rule_style),
                setting_toggle(pal.accent, "Automatically download updates from GitHub Releases", s.auto_update_enabled, Message::ToggleAutoUpdate),
                setting_toggle(pal.accent, "Enable in-app keyboard shortcuts (Space, Arrows, M, L, Ctrl+K)", s.keyboard_shortcuts_enabled, Message::ToggleKeyboardShortcuts),
                text("Global Hotkeys: Ctrl+Alt+P (Play/Pause) • Ctrl+Alt+←/→ (Prev/Next) • Ctrl+Alt+L (Like) • Ctrl+Alt+M (Mini-Player)")
                    .size(11)
                    .color(TEXT_MUTED),
            ]
            .spacing(12),
        ));
    }

    // ---- 7. STORAGE & ACCOUNT ----
    if show(
        SettingsCategory::StorageAccount,
        "account google sign in logout cookie dpapi cache lru clear offline folder storage",
    ) {
        let cache_mb = app.audio_cache_bytes as f64 / (1024.0 * 1024.0);
        body = body.push(section_card(
            pal,
            "YouTube Music Account",
            column![
                row![
                    column![
                        text(theme::truncate_ellipsis(
                            &if app.account.signed_in {
                                format!(
                                    "Signed in as {}",
                                    app.account.display_name.as_deref().unwrap_or("Google Account")
                                )
                            } else {
                                "Browsing anonymously (all playback & synced lyrics work logged out)".to_string()
                            },
                            64,
                        ))
                        .size(13)
                        .color(TEXT_SECONDARY),
                        text("Cookies are encrypted locally with Windows DPAPI (auth.dpapi).")
                            .size(11)
                            .color(TEXT_MUTED),
                    ]
                    .spacing(2)
                    .clip(true)
                    .width(Length::Fill),
                    if app.account.signed_in {
                        button(text("Sign Out").size(12).color(TEXT_PRIMARY))
                            .on_press(Message::SignOut)
                            .style(theme::pill_button_style(false, pal.accent))
                            .padding([6, 14])
                    } else {
                        button(text("Sign In / Import").size(12).color(TEXT_PRIMARY))
                            .on_press(Message::SetPopover(ActivePopover::AuthModal))
                            .style(theme::pill_button_style(true, pal.accent))
                            .padding([6, 14])
                    },
                ]
                .spacing(10)
                .align_y(Alignment::Center),
            ]
            .spacing(10),
        ));

        let data_folder = format!("Data folder: {}", app.paths.root.display());
        body = body.push(section_card(
            pal,
            "Cache & Offline Storage",
            column![
                row![
                    column![
                        text(format!("LRU Audio Cache: {:.1} MB / {} MB", cache_mb, s.cache_max_mb))
                            .size(13)
                            .color(TEXT_SECONDARY),
                        text(theme::truncate_ellipsis(&data_folder, 54))
                            .size(11)
                            .wrapping(text::Wrapping::None)
                            .color(TEXT_MUTED),
                    ]
                    .spacing(2)
                    .clip(true)
                    .width(Length::Fill),
                    button(text("Clear Cache").size(12).color(TEXT_PRIMARY))
                        .on_press(Message::ClearAudioCache)
                        .style(theme::pill_button_style(false, pal.accent))
                        .padding([6, 14]),
                ]
                .spacing(10)
                .align_y(Alignment::Center),
                setting_slider(
                    pal.accent,
                    format!("Max LRU Cache Cap ({} MB)", s.cache_max_mb),
                    256.0_f32..=8192.0_f32,
                    s.cache_max_mb as f32,
                    256.0_f32,
                    |v| Message::SetCacheMaxMb(v.round() as u64),
                ),
            ]
            .spacing(12),
        ));

        let status_text = if !app.update_status.is_empty() {
            app.update_status.clone()
        } else {
            format!(
                "Current version: v{} • Open-source (MIT License)",
                env!("CARGO_PKG_VERSION")
            )
        };
        let update_action_row: Element<'_, Message> = if let Some(upd) = &app.ready_update {
            row![
                button(text("Release Notes").size(12).color(TEXT_PRIMARY))
                    .on_press(Message::OpenUpdatePage(upd.html_url.clone()))
                    .style(theme::secondary_button_style)
                    .padding([6, 12]),
                button(
                    text(format!(
                        "Restart & Install v{}{}",
                        upd.version,
                        if upd.sha256_verified { " ✓" } else { "" }
                    ))
                    .size(12)
                    .font(theme::font_semibold()),
                )
                .on_press(Message::RestartToInstallUpdate)
                .style(theme::pill_button_style(true, pal.accent))
                .padding([6, 14]),
            ]
            .spacing(8)
            .align_y(Alignment::Center)
            .into()
        } else if let Some(url) = &app.available_update_url {
            button(text("Open Release").size(12).font(theme::font_semibold()))
                .on_press(Message::OpenUpdatePage(url.clone()))
                .style(theme::pill_button_style(true, pal.accent))
                .padding([6, 14])
                .into()
        } else {
            button(
                text(if app.update_checking {
                    "Checking…"
                } else {
                    "Check for Updates"
                })
                .size(12)
                .color(TEXT_PRIMARY),
            )
            .on_press_maybe((!app.update_checking).then_some(Message::CheckForUpdates))
            .style(theme::pill_button_style(false, pal.accent))
            .padding([6, 14])
            .into()
        };

        body = body.push(section_card(
            pal,
            "Updates & About",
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
                    button(
                        text("All Releases")
                            .size(11.5)
                            .color(TEXT_SECONDARY),
                    )
                    .on_press(Message::OpenUpdatePage(
                        "https://github.com/FudgeCZ/RustyYTMusic/releases".into(),
                    ))
                    .style(theme::ghost_button_style)
                    .padding([4, 10]),
                ]
                .spacing(6),
            ]
            .spacing(10),
        ));
    }

    row![
        container(cat_col)
            .padding([22, 16])
            .height(Length::Fill),
        rule::vertical(1).style(theme::hairline_rule_style),
        crate::widgets::smooth_v(
            scrollable(container(body).padding([22, 26]).width(Length::Fill))
                .style(theme::subtle_scrollable_style)
                .height(Length::Fill)
                .width(Length::Fill),
        ),
    ]
    .height(Length::Fill)
    .width(Length::Fill)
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
    accent: iced::Color,
    label: impl Into<std::borrow::Cow<'a, str>>,
    value: bool,
    on_toggle: impl Fn(bool) -> Message + 'a,
) -> Element<'a, Message> {
    row![
        text(label.into()).size(13).color(TEXT_SECONDARY),
        space::horizontal(),
        toggler(value)
            .on_toggle(on_toggle)
            .style(theme::accent_toggler_style(accent)),
    ]
    .align_y(Alignment::Center)
    .into()
}

fn setting_slider<'a>(
    accent: iced::Color,
    label: String,
    range: std::ops::RangeInclusive<f32>,
    value: f32,
    step: f32,
    on_change: impl Fn(f32) -> Message + 'a,
) -> Element<'a, Message> {
    row![
        text(label).size(13).color(TEXT_SECONDARY).width(Length::Fill),
        slider(range, value, on_change)
            .step(step)
            .style(theme::accent_slider_style(accent))
            .width(Length::Fixed(150.0)),
    ]
    .spacing(12)
    .align_y(Alignment::Center)
    .into()
}

fn pill_choice<'a>(
    accent: iced::Color,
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
