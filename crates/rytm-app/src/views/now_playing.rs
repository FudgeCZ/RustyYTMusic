use crate::app::App;
use crate::i18n;
use crate::icons;
use crate::message::{ContextMenuTarget, Message, NowPlayingTab, QueueFilterChip};
use crate::theme::{self, SPOTIFY_GREEN, TEXT_MUTED, TEXT_PRIMARY, TEXT_SECONDARY};
use crate::widgets::{BassAura, EqBars, MeshBackdrop, SpectrumStrip, smooth_h, smooth_v};
use iced::border::Radius;
use iced::mouse;
use iced::widget::canvas::{self, Canvas, Geometry, Path};
use iced::widget::{
    button, column, container, image, mouse_area, row, rule, scrollable, space, stack, text,
};
use iced::gradient::Linear;
use iced::{
    Alignment, Background, Border, Color, ContentFit, Element, Gradient, Length, Point, Radians,
    Rectangle, Renderer, Shadow, Size, Theme, Vector,
};
use rytm_audio::PlaybackState;
use rytm_core::{LikeStatus, LyricsAlign, MusicVideoType, Track, format_duration_ms};

/// Super-clean slide-up Full Now Playing / Watch screen modeled directly on the user's reference:
/// - Left: Large ambient-lit album cover with `[Song | Video]` segmented pill above it.
/// - Right: Minimal underline tab bar (`UP NEXT` | `LYRICS` | `RELATED`) with animated sliding
///   indicator, context title + `Save` pill, white active filter chips, and borderless track list.
pub fn view(app: &App) -> Element<'_, Message> {
    let pal = app.palette();
    let s = i18n::tr(app.settings.language);
    let bg = pal.now_playing_bg(0.0);

    // Full-bleed Gaussian-blurred album cover backdrop (zero speckles/noise!)
    let blurred_handle = app
        .queue
        .current
        .as_ref()
        .and_then(|t| t.thumbnail_url.as_ref())
        .and_then(|u| app.art_blurred.get(u))
        .cloned();

    // ---- Close / Zen Theater bar at top-right ----
    let zen_btn = button(
        row![
            icons::expand(14.0, TEXT_PRIMARY),
            text("Zen")
                .size(11.5)
                .font(theme::font_medium())
                .color(TEXT_PRIMARY),
        ]
        .spacing(6)
        .align_y(Alignment::Center),
    )
    .on_press(Message::ToggleZenMode)
    .style(move |_, status| button::Style {
        background: Some(Background::Color(if matches!(status, button::Status::Hovered) {
            Color::from_rgba(1.0, 1.0, 1.0, 0.16)
        } else {
            Color::from_rgba(1.0, 1.0, 1.0, 0.08)
        })),
        text_color: TEXT_PRIMARY,
        border: Border {
            color: Color::from_rgba(1.0, 1.0, 1.0, 0.12),
            width: 1.0,
            radius: Radius::from(16.0),
        },
        ..Default::default()
    })
    .padding([6, 12]);

    let collapse_btn = button(
        container(icons::arrow_down(18.0, TEXT_SECONDARY))
            .width(34)
            .height(34)
            .align_x(Alignment::Center)
            .align_y(Alignment::Center),
    )
    .on_press(Message::CloseNowPlaying)
    .style(theme::ghost_button_style)
    .padding(0);

    // ---- LEFT COLUMN: [Song | Video] segmented pill + huge album cover ----
    let left_col: Element<'_, Message> = if let Some(track) = &app.queue.current {
        let is_video = track.video_type == MusicVideoType::OmvVideo;
        let has_counterpart = track.counterpart_video_id.is_some();

        let song_video_pill = container(
            row![
                button(
                    text(s.song)
                        .size(12)
                        .font(theme::font_medium())
                        .color(if !is_video { TEXT_PRIMARY } else { TEXT_SECONDARY }),
                )
                .on_press_maybe((has_counterpart && is_video).then_some(Message::SwitchSongVideoVariant))
                .style(move |_, status| {
                    let active = !is_video;
                    button::Style {
                        background: Some(Background::Color(if active {
                            Color::from_rgba(1.0, 1.0, 1.0, 0.16)
                        } else if matches!(status, button::Status::Hovered) {
                            Color::from_rgba(1.0, 1.0, 1.0, 0.08)
                        } else {
                            Color::TRANSPARENT
                        })),
                        text_color: if active { TEXT_PRIMARY } else { TEXT_SECONDARY },
                        border: Border {
                            radius: Radius::from(16.0),
                            ..Default::default()
                        },
                        ..Default::default()
                    }
                })
                .padding([6, 18]),
                button(
                    text(s.video)
                        .size(12)
                        .font(theme::font_medium())
                        .color(if is_video {
                            TEXT_PRIMARY
                        } else if has_counterpart {
                            TEXT_SECONDARY
                        } else {
                            Color::from_rgba(1.0, 1.0, 1.0, 0.28)
                        }),
                )
                .on_press_maybe((has_counterpart && !is_video).then_some(Message::SwitchSongVideoVariant))
                .style(move |_, status| {
                    let active = is_video;
                    button::Style {
                        background: Some(Background::Color(if active {
                            Color::from_rgba(1.0, 1.0, 1.0, 0.16)
                        } else if matches!(status, button::Status::Hovered) {
                            Color::from_rgba(1.0, 1.0, 1.0, 0.08)
                        } else {
                            Color::TRANSPARENT
                        })),
                        text_color: if active { TEXT_PRIMARY } else { TEXT_SECONDARY },
                        border: Border {
                            radius: Radius::from(16.0),
                            ..Default::default()
                        },
                        ..Default::default()
                    }
                })
                .padding([6, 18]),
            ]
            .spacing(2)
            .align_y(Alignment::Center),
        )
        .padding(3)
        .style(|_| container::Style {
            background: Some(Background::Color(Color::from_rgba(0.0, 0.0, 0.0, 0.42))),
            border: Border {
                color: Color::from_rgba(1.0, 1.0, 1.0, 0.09),
                width: 1.0,
                radius: Radius::from(20.0),
            },
            ..Default::default()
        });

        let has_live_video = is_video && app.video_frame.is_some();
        let stage_max_w = if has_live_video { 576.0_f32 } else { 420.0_f32 };
        let stage_max_h = if has_live_video { 324.0_f32 } else { 420.0_f32 };
        let art_widget: Element<'_, Message> = if is_video {
            if let Some(vf) = &app.video_frame {
                image(vf.clone())
                    .width(Length::Fill)
                    .height(Length::Fill)
                    .border_radius(pal.art_radius.max(12.0))
                    .content_fit(ContentFit::Contain)
                    .into()
            } else {
                let bg_thumb: Element<'_, Message> = track
                    .thumbnail_url
                    .as_ref()
                    .and_then(|u| app.art_cache.get(u))
                    .map(|h| {
                        image(h.clone())
                            .width(Length::Fill)
                            .height(Length::Fill)
                            .border_radius(pal.art_radius.max(10.0))
                            .content_fit(ContentFit::Contain)
                            .into()
                    })
                    .unwrap_or_else(|| {
                        container(icons::disc(72.0, Color::from_rgba(1.0, 1.0, 1.0, 0.25)))
                            .width(Length::Fill)
                            .height(Length::Fill)
                            .align_x(Alignment::Center)
                            .align_y(Alignment::Center)
                            .style(theme::art_placeholder_style)
                            .into()
                    });
                if app.video_loading {
                    stack![
                        bg_thumb,
                        container(
                            container(
                                text("Loading video…")
                                    .size(12)
                                    .font(theme::font_semibold())
                                    .color(TEXT_PRIMARY),
                            )
                            .padding([6, 14])
                            .style(|_| container::Style {
                                background: Some(Background::Color(Color::from_rgba(0.0, 0.0, 0.0, 0.68))),
                                border: Border {
                                    color: Color::from_rgba(1.0, 1.0, 1.0, 0.14),
                                    width: 1.0,
                                    radius: Radius::from(14.0),
                                },
                                ..Default::default()
                            }),
                        )
                        .width(Length::Fill)
                        .height(Length::Fill)
                        .align_x(Alignment::Center)
                        .align_y(Alignment::Center),
                    ]
                    .width(Length::Fill)
                    .height(Length::Fill)
                    .into()
                } else {
                    bg_thumb
                }
            }
        } else {
            track
                .thumbnail_url
                .as_ref()
                .and_then(|u| app.art_cache.get(u))
                .map(|h| {
                    image(h.clone())
                        .width(Length::Fill)
                        .height(Length::Fill)
                        .border_radius(pal.art_radius.max(10.0))
                        .content_fit(ContentFit::Contain)
                        .into()
                })
                .unwrap_or_else(|| {
                    container(icons::disc(72.0, Color::from_rgba(1.0, 1.0, 1.0, 0.25)))
                        .width(Length::Fill)
                        .height(Length::Fill)
                        .align_x(Alignment::Center)
                        .align_y(Alignment::Center)
                        .style(theme::art_placeholder_style)
                        .into()
                })
        };

        // Responsive artwork/video stage: scales cleanly from 960x620 up to 1920x1080 without
        // clipping or cropping video (`ContentFit::Contain`).
        let art_frame = container(art_widget)
            .width(Length::Fill)
            .height(Length::Fill)
            .max_width(stage_max_w)
            .max_height(stage_max_h)
            .align_x(Alignment::Center)
            .align_y(Alignment::Center);

        let art_stage: Element<'_, Message> = if app.settings.bass_reactive_glow_enabled {
            let aura_tex_size = if has_live_video { 320.0 } else { 300.0 };
            container(
                stack![
                    container(
                        BassAura::new(
                            pal.m3.primary,
                            aura_tex_size,
                            app.anim.bass_energy,
                            app.settings.bass_reactive_intensity,
                        )
                        .view(),
                    )
                    .width(Length::Fill)
                    .height(Length::Fill)
                    .clip(true)
                    .align_x(Alignment::Center)
                    .align_y(Alignment::Center),
                    container(art_frame)
                        .width(Length::Fill)
                        .height(Length::Fill)
                        .padding([8, 12])
                        .align_x(Alignment::Center)
                        .align_y(Alignment::Center),
                ]
                .width(Length::Fill)
                .height(Length::Fill),
            )
            .width(Length::Fill)
            .height(Length::Fill)
            .clip(true)
            .into()
        } else {
            container(art_frame)
                .width(Length::Fill)
                .height(Length::Fill)
                .padding([8, 12])
                .align_x(Alignment::Center)
                .align_y(Alignment::Center)
                .into()
        };

        let liked = track.like_status == LikeStatus::Liked;
        let heart_sz = 19.0 + (app.anim.like_pulse_t * std::f32::consts::PI).sin().max(0.0) * 5.0;
        let is_offline = app.is_track_offline(&track.video_id);
        let meta_row = container(
            row![
                column![
                    text(theme::truncate_ellipsis(&track.title, 34))
                        .size(19)
                        .wrapping(text::Wrapping::None)
                        .font(theme::font_bold())
                        .color(TEXT_PRIMARY),
                    text(theme::truncate_ellipsis(&track.artist_display(), 42))
                        .size(13)
                        .wrapping(text::Wrapping::None)
                        .font(theme::font_medium())
                        .color(Color::from_rgba(1.0, 1.0, 1.0, 0.74)),
                ]
                .spacing(2)
                .clip(true)
                .width(Length::Fill),
                button(if liked {
                    icons::heart_filled(heart_sz, pal.accent)
                } else {
                    icons::heart(heart_sz, TEXT_SECONDARY)
                })
                .on_press(Message::ToggleLike(track.clone()))
                .style(theme::ghost_button_style)
                .padding([6, 8]),
                button(if is_offline {
                    icons::check(18.0, SPOTIFY_GREEN)
                } else {
                    icons::download(18.0, TEXT_SECONDARY)
                })
                .on_press(Message::DownloadOffline(track.clone()))
                .style(theme::ghost_button_style)
                .padding([6, 8]),
            ]
            .align_y(Alignment::Center)
            .width(Length::Fill),
        )
        .width(Length::Fill)
        .max_width(stage_max_w)
        .padding([0, 8]);

        let track_lift = (1.0 - app.anim.eased_track_change()) * 16.0;
        let mut left_stack = column![
            space::vertical().height(Length::Fixed(track_lift)),
            song_video_pill,
            art_stage,
            meta_row
        ]
        .spacing(6)
        .padding([0, 8])
        .align_x(Alignment::Center)
        .width(Length::FillPortion(6))
        .height(Length::Fill);

        if app.settings.visualizer_bars_enabled {
            let is_playing = app.playback_state == PlaybackState::Playing;
            let viz_accent = match app.settings.visualizer_color_mode {
                rytm_core::VisualizerColorMode::AppAccent => pal.accent,
                _ => pal.m3.primary,
            };
            let viz_h = app.settings.visualizer_height.clamp(20, 60) as f32;
            left_stack = left_stack.push(
                container(
                    SpectrumStrip::new(
                        app.spectrum_bands,
                        app.spectrum_peaks,
                        viz_accent,
                        is_playing,
                        320.0,
                        viz_h,
                    )
                    .with_config(
                        app.settings.visualizer_style,
                        app.settings.visualizer_color_mode,
                        app.settings.visualizer_bar_count,
                        app.settings.visualizer_sensitivity,
                        app.settings.visualizer_peak_caps,
                    )
                    .view(),
                )
                .width(Length::Fill)
                .max_width(stage_max_w)
                .clip(true)
                .align_x(Alignment::Center)
                .padding(iced::Padding {
                    top: 0.0,
                    right: 0.0,
                    bottom: 8.0,
                    left: 0.0,
                }),
            );
        } else {
            left_stack = left_stack.push(space::vertical().height(8));
        }

        left_stack.into()
    } else {
        column![
            container(icons::music_note(68.0, Color::from_rgba(1.0, 1.0, 1.0, 0.16)))
                .width(340)
                .height(340)
                .align_x(Alignment::Center)
                .align_y(Alignment::Center)
                .style(|_| container::Style {
                    background: Some(Background::Color(Color::from_rgba(1.0, 1.0, 1.0, 0.04))),
                    border: Border {
                        color: Color::from_rgba(1.0, 1.0, 1.0, 0.08),
                        width: 1.0,
                        radius: Radius::from(14.0),
                    },
                    ..Default::default()
                }),
            text(s.nothing_playing)
                .size(22)
                .font(theme::font_bold())
                .color(TEXT_PRIMARY),
            text(s.pick_song)
                .size(13)
                .font(theme::font_regular())
                .color(TEXT_SECONDARY),
        ]
        .spacing(14)
        .align_x(Alignment::Center)
        .width(Length::FillPortion(6))
        .into()
    };

    // ---- RIGHT COLUMN: Material 3 Segmented Pill Tab Bar (UP NEXT | LYRICS | SIMILAR) ----
    let m3_prim = pal.m3.primary;
    let m3_sc = pal.m3.secondary_container;

    let tab_icon_col = |tab: NowPlayingTab| {
        if app.np_tab == tab {
            m3_prim
        } else {
            Color::from_rgba(1.0, 1.0, 1.0, 0.56)
        }
    };

    let tab_bar = container(
        row![
            np_tab_btn(
                app.np_tab == NowPlayingTab::UpNext,
                NowPlayingTab::UpNext,
                s.up_next,
                icons::queue(14.0, tab_icon_col(NowPlayingTab::UpNext)),
                pal,
            ),
            np_tab_btn(
                app.np_tab == NowPlayingTab::Lyrics,
                NowPlayingTab::Lyrics,
                if app.settings.language == rytm_core::AppLanguage::Czech {
                    "TEXTY"
                } else {
                    "LYRICS"
                },
                icons::mic(13.5, tab_icon_col(NowPlayingTab::Lyrics)),
                pal,
            ),
            np_tab_btn(
                app.np_tab == NowPlayingTab::Related,
                NowPlayingTab::Related,
                if app.settings.language == rytm_core::AppLanguage::Czech {
                    "PODOBNÉ"
                } else {
                    "SIMILAR"
                },
                icons::radio(14.0, tab_icon_col(NowPlayingTab::Related)),
                pal,
            ),
        ]
        .spacing(4)
        .width(Length::Fill),
    )
    .padding(4)
    .width(Length::Fill)
    .style(move |_| container::Style {
        background: Some(Background::Color(Color::from_rgba(
            m3_sc.r * 0.45,
            m3_sc.g * 0.45,
            m3_sc.b * 0.45,
            0.52,
        ))),
        border: Border {
            color: Color::from_rgba(m3_prim.r, m3_prim.g, m3_prim.b, 0.14),
            width: 1.0,
            radius: Radius::from(22.0),
        },
        ..Default::default()
    });

    let underline = SlidingUnderline {
        pos: app.anim.np_tab_pos,
        count: 3,
        color: pal.m3.primary,
    }
    .view();

    let tab_body: Element<'_, Message> = match app.np_tab {
        NowPlayingTab::UpNext => up_next_tab(app),
        NowPlayingTab::Lyrics => lyrics_tab(app),
        NowPlayingTab::Related => related_tab(app),
    };

    let right_col = column![
        tab_bar,
        container(underline).padding([0, 14]),
        space::vertical().height(6),
        tab_body,
    ]
    .spacing(4)
    .width(Length::FillPortion(5))
    .height(Length::Fill);

    let top_row = row![space::horizontal(), zen_btn, collapse_btn]
        .spacing(8)
        .align_y(Alignment::Center)
        .padding([8, 22])
        .width(Length::Fill);

    let main_split = row![
        container(left_col)
            .width(Length::FillPortion(6))
            .height(Length::Fill)
            .clip(true)
            .align_x(Alignment::Center)
            .align_y(Alignment::Center),
        container(right_col)
            .width(Length::FillPortion(5))
            .height(Length::Fill)
            .padding([0, 14]),
    ]
    .spacing(8)
    .height(Length::Fill)
    .width(Length::Fill);

    // Silky sheet open/close slide scaled by the selected Motion Preset (mounted over main_view!)
    let eased = app.anim.eased_np_open();
    let slide_px = app.settings.motion_preset.slide_px();
    let top_offset = (1.0 - eased) * slide_px;
    let fade_cover_a = (1.0 - eased).powi(2) * 0.65;

    let foreground = container(
        column![
            space::vertical().height(Length::Fixed(top_offset)),
            top_row,
            main_split,
        ]
        .height(Length::Fill)
        .width(Length::Fill),
    )
    .width(Length::Fill)
    .height(Length::Fill);

    let scrim_bg = Background::Gradient(Gradient::Linear(
        Linear::new(Radians(std::f32::consts::PI))
            .add_stop(0.0, Color::from_rgba(0.0, 0.0, 0.0, 0.34))
            .add_stop(0.55, Color::from_rgba(0.0, 0.0, 0.0, 0.48))
            .add_stop(1.0, Color::from_rgba(0.0, 0.0, 0.0, 0.72)),
    ));

    let mesh_layer: Element<'_, Message> = if app.settings.mesh_backdrop_enabled {
        MeshBackdrop::new(
            pal.ambient,
            app.anim.mesh_phase,
            app.settings.mesh_backdrop_intensity,
            if app.settings.bass_reactive_glow_enabled {
                app.anim.bass_energy * app.settings.bass_reactive_intensity
            } else {
                0.0
            },
        )
        .view()
    } else {
        space::horizontal().into()
    };

    // Constant 6-slot stack so blurred art arrival never remounts `foreground` or resets scroll.
    let has_blurred = blurred_handle.is_some();
    let bg_layer: Element<'_, Message> = if let Some(h) = blurred_handle {
        image(h)
            .width(Length::Fill)
            .height(Length::Fill)
            .content_fit(ContentFit::Cover)
            .into()
    } else {
        container(space::horizontal())
            .width(Length::Fill)
            .height(Length::Fill)
            .style(move |_| container::Style {
                background: Some(bg),
                ..Default::default()
            })
            .into()
    };

    let scrim_layer = container(space::horizontal())
        .width(Length::Fill)
        .height(Length::Fill)
        .style(move |_| container::Style {
            background: has_blurred.then_some(scrim_bg),
            ..Default::default()
        });

    let brightness_layer = container(space::horizontal())
        .width(Length::Fill)
        .height(Length::Fill)
        .style(move |_| container::Style {
            background: has_blurred.then_some(Background::Color(Color::from_rgba(
                0.0,
                0.0,
                0.0,
                ((1.0 - app.settings.backdrop_brightness.clamp(0.25, 1.0)) * 0.72)
                    .clamp(0.0, 0.58),
            ))),
            ..Default::default()
        });

    let sheet_content: Element<'_, Message> = container(
        stack![
            bg_layer,
            mesh_layer,
            scrim_layer,
            brightness_layer,
            foreground,
            container(space::horizontal())
                .width(Length::Fill)
                .height(Length::Fill)
                .style(move |_| container::Style {
                    background: Some(Background::Color(Color::from_rgba(0.04, 0.04, 0.06, fade_cover_a))),
                    ..Default::default()
                }),
        ]
        .width(Length::Fill)
        .height(Length::Fill),
    )
    .width(Length::Fill)
    .height(Length::Fill)
    .clip(true)
    .style(|_| container::Style {
        border: Border {
            radius: Radius::from(12.0),
            ..Default::default()
        },
        ..Default::default()
    })
    .into();

    // `top_offset` is already applied inside `foreground`; return `sheet_content` directly
    // to avoid double-sliding and widget-tree identity swaps.
    sheet_content
}

fn up_next_tab(app: &App) -> Element<'_, Message> {
    let pal = app.palette();
    let s = i18n::tr(app.settings.language);
    let ctx_name = app
        .queue
        .context_label
        .as_deref()
        .unwrap_or("Autoplay Mix");
    let queue_count = app.queue.priority_queue.len() + app.queue.context_queue.len();

    let m3_prim = pal.m3.primary;
    let m3_pc = pal.m3.primary_container;
    let m3_on_pc = pal.m3.on_primary_container;

    let header = row![
        column![
            row![
                text(s.playing_from.to_uppercase())
                    .size(10)
                    .font(theme::font_semibold())
                    .color(Color::from_rgba(m3_on_pc.r, m3_on_pc.g, m3_on_pc.b, 0.56)),
                container(
                    text(format!("{queue_count}"))
                        .size(9.5)
                        .font(theme::font_semibold())
                        .color(m3_on_pc),
                )
                .padding([1, 6])
                .style(move |_| container::Style {
                    background: Some(Background::Color(Color::from_rgba(
                        m3_pc.r, m3_pc.g, m3_pc.b, 0.55,
                    ))),
                    border: Border {
                        radius: Radius::from(8.0),
                        ..Default::default()
                    },
                    ..Default::default()
                }),
            ]
            .spacing(6)
            .align_y(Alignment::Center),
            text(ctx_name)
                .size(15)
                .font(theme::font_bold())
                .color(TEXT_PRIMARY),
        ]
        .spacing(2)
        .width(Length::Fill),
        button(
            row![
                icons::plus(13.0, m3_on_pc),
                text(s.save)
                    .size(12)
                    .font(theme::font_semibold())
                    .color(m3_on_pc),
            ]
            .spacing(6)
            .align_y(Alignment::Center),
        )
        .on_press(Message::SaveQueueAsLocalPlaylist)
        .style(move |_, status| {
            let hovered = matches!(status, button::Status::Hovered);
            button::Style {
                background: Some(Background::Color(Color::from_rgba(
                    m3_pc.r,
                    m3_pc.g,
                    m3_pc.b,
                    if hovered { 0.90 } else { 0.65 },
                ))),
                text_color: m3_on_pc,
                border: Border {
                    color: Color::from_rgba(m3_prim.r, m3_prim.g, m3_prim.b, 0.25),
                    width: 1.0,
                    radius: Radius::from(18.0),
                },
                ..Default::default()
            }
        })
        .padding([7, 15]),
    ]
    .align_y(Alignment::Center)
    .padding([6, 8]);

    // Material 3 tonal filter chips matching the album's palette!
    let chips_def = [
        (QueueFilterChip::All, s.all),
        (QueueFilterChip::Familiar, s.familiar),
        (QueueFilterChip::Discover, s.discover),
        (QueueFilterChip::Chill, s.chill),
        (QueueFilterChip::Energetic, s.energetic),
    ];
    let mut chips = row![].spacing(7);
    for (chip, lbl) in chips_def {
        let active = app.queue_filter == chip;
        chips = chips.push(
            button(
                text(lbl)
                    .size(11.5)
                    .font(if active {
                        theme::font_semibold()
                    } else {
                        theme::font_medium()
                    })
                    .color(if active {
                        pal.m3.on_primary
                    } else {
                        Color::from_rgba(1.0, 1.0, 1.0, 0.80)
                    }),
            )
            .on_press(Message::SelectQueueFilter(chip))
            .style(move |_, status| {
                let hovered = matches!(status, button::Status::Hovered);
                let bg = if active {
                    Color::from_rgba(m3_prim.r, m3_prim.g, m3_prim.b, if hovered { 1.0 } else { 0.92 })
                } else if hovered {
                    Color::from_rgba(1.0, 1.0, 1.0, 0.16)
                } else {
                    Color::from_rgba(1.0, 1.0, 1.0, 0.08)
                };
                button::Style {
                    background: Some(Background::Color(bg)),
                    text_color: if active { pal.m3.on_primary } else { TEXT_PRIMARY },
                    border: Border {
                        radius: Radius::from(16.0),
                        ..Default::default()
                    },
                    ..Default::default()
                }
            })
            .padding([6, 13]),
        );
    }

    let mut list = column![]
        .spacing(2)
        .padding(iced::Padding {
            top: 0.0,
            right: 16.0,
            bottom: 8.0,
            left: 0.0,
        });

    // Previously played tracks (history before current song, chronological top-to-bottom)
    if !app.queue.history.is_empty() {
        let total_hist = app.queue.history.len();
        let start_idx = total_hist.saturating_sub(20);
        let shown_count = total_hist - start_idx;
        list = list.push(
            container(
                text(format!("{} ({})", s.previously_played, shown_count))
                    .size(10)
                    .font(theme::font_semibold())
                    .color(TEXT_MUTED),
            )
            .padding([6, 6]),
        );
        for idx in start_idx..total_hist {
            if let Some(t) = app.queue.history.get(idx) {
                list = list.push(
                    row![
                        queue_track_row(app, t, false, Some(Message::JumpToHistory(idx))),
                        space::horizontal().width(Length::Fixed(22.0)),
                    ]
                    .spacing(2)
                    .align_y(Alignment::Center),
                );
            }
        }
        list = list.push(rule::horizontal(1).style(theme::hairline_rule_style));
    }

    // Current track row highlighted cleanly
    if let Some(cur) = &app.queue.current {
        list = list.push(
            container(
                text(s.now_playing_label)
                    .size(10)
                    .font(theme::font_semibold())
                    .color(pal.m3.primary),
            )
            .padding([6, 6]),
        );
        list = list.push(
            row![
                queue_track_row(app, cur, true, None),
                space::horizontal().width(Length::Fixed(22.0)),
            ]
            .spacing(2)
            .align_y(Alignment::Center),
        );
        list = list.push(rule::horizontal(1).style(theme::hairline_rule_style));
    }

    // Tier 1 Priority Queue ("Next in Queue")
    if !app.queue.priority_queue.is_empty() {
        list = list.push(
            container(
                row![
                    text(format!("{} ({})", s.next_in_queue, app.queue.priority_queue.len()))
                        .size(10)
                        .color(TEXT_MUTED),
                    space::horizontal(),
                    button(text(s.clear_queue).size(10).color(TEXT_SECONDARY))
                        .on_press(Message::ClearPriorityQueue)
                        .style(theme::ghost_button_style)
                        .padding([2, 6]),
                ]
                .align_y(Alignment::Center),
            )
            .padding([8, 6]),
        );
        for (idx, t) in app.queue.priority_queue.iter().enumerate() {
            list = list.push(
                row![
                    queue_track_row(app, t, false, Some(Message::JumpToPriority(idx))),
                    button(icons::arrow_up(12.0, TEXT_SECONDARY))
                        .on_press(Message::MovePriorityUp(idx))
                        .style(theme::ghost_button_style)
                        .padding([4, 4]),
                    button(icons::arrow_down(12.0, TEXT_SECONDARY))
                        .on_press(Message::MovePriorityDown(idx))
                        .style(theme::ghost_button_style)
                        .padding([4, 4]),
                    button(icons::close(11.0, TEXT_MUTED))
                        .on_press(Message::RemovePriority(idx))
                        .style(theme::ghost_button_style)
                        .padding([4, 4]),
                ]
                .spacing(2)
                .align_y(Alignment::Center),
            );
        }
        list = list.push(rule::horizontal(1).style(theme::hairline_rule_style));
    }

    // Tier 2 Context Queue / Radio
    for (idx, t) in app.queue.context_queue.iter().enumerate() {
        let include = match app.queue_filter {
            QueueFilterChip::All => true,
            QueueFilterChip::Familiar => idx % 2 == 0,
            QueueFilterChip::Discover => idx % 2 == 1,
            QueueFilterChip::Chill => idx % 3 != 0,
            QueueFilterChip::Energetic => idx % 3 == 0,
        };
        if include {
            list = list.push(
                row![
                    queue_track_row(app, t, false, Some(Message::JumpToContext(idx))),
                    button(icons::close(11.0, TEXT_MUTED))
                        .on_press(Message::RemoveContext(idx))
                        .style(theme::ghost_button_style)
                        .padding([4, 4]),
                ]
                .spacing(2)
                .align_y(Alignment::Center),
            );
        }
    }

    column![
        header,
        space::vertical().height(10),
        smooth_h(
            scrollable(container(chips).padding(iced::Padding {
                top: 0.0,
                right: 8.0,
                bottom: 8.0,
                left: 8.0,
            }))
            .style(theme::subtle_scrollable_style)
            .direction(scrollable::Direction::Horizontal(
                scrollable::Scrollbar::new().width(3).scroller_width(3),
            )),
        ),
        space::vertical().height(8),
        smooth_v(
            scrollable(list)
                .style(theme::subtle_scrollable_style)
                .height(Length::Fill)
                .width(Length::Fill),
        ),
    ]
    .spacing(2)
    .height(Length::Fill)
    .into()
}

fn queue_track_row<'a>(
    app: &'a App,
    track: &Track,
    is_current: bool,
    on_click: Option<Message>,
) -> Element<'a, Message> {
    let pal = app.palette();
    let is_playing = app.playback_state == PlaybackState::Playing;

    let thumb: Element<'a, Message> = if is_current && app.settings.visualizer_bars_enabled {
        let levels = app.eq_three_bands();
        container(
            EqBars::new(app.anim.phase, is_playing, Color::WHITE, 18.0)
                .with_levels(levels)
                .view(),
        )
            .width(44)
            .height(44)
            .align_x(Alignment::Center)
            .align_y(Alignment::Center)
            .style(|_| container::Style {
                background: Some(Background::Color(Color::from_rgba(1.0, 1.0, 1.0, 0.10))),
                border: Border {
                    radius: Radius::from(6.0),
                    ..Default::default()
                },
                ..Default::default()
            })
            .into()
    } else {
        track
            .thumbnail_url
            .as_ref()
            .and_then(|u| app.art_cache.get(u))
            .map(|h| {
                image(h.clone())
                    .width(44)
                    .height(44)
                    .border_radius(5.0)
                    .content_fit(ContentFit::Cover)
                    .into()
            })
            .unwrap_or_else(|| {
                container(icons::music_note(14.0, TEXT_MUTED))
                    .width(44)
                    .height(44)
                    .align_x(Alignment::Center)
                    .align_y(Alignment::Center)
                    .style(theme::art_placeholder_style)
                    .into()
            })
    };

    let inner = row![
        thumb,
        column![
            text(track.title.clone())
                .size(13)
                .font(if is_current {
                    theme::font_semibold()
                } else {
                    theme::font_medium()
                })
                .wrapping(text::Wrapping::None)
                .color(if is_current { Color::WHITE } else { TEXT_PRIMARY }),
            text(track.artist_display())
                .size(12)
                .font(theme::font_regular())
                .wrapping(text::Wrapping::None)
                .color(TEXT_SECONDARY),
        ]
        .spacing(2)
        .clip(true)
        .width(Length::Fill),
        if app.settings.show_track_durations {
            let ms = if track.duration_ms > 0 {
                track.duration_ms
            } else if is_current {
                app.duration_ms
            } else {
                0
            };
            if ms > 0 {
                text(format_duration_ms(ms))
                    .size(12)
                    .color(Color::from_rgba(1.0, 1.0, 1.0, 0.62))
            } else {
                text("").size(12)
            }
        } else {
            text("").size(12)
        },
    ]
    .spacing(12)
    .align_y(Alignment::Center);

    let btn = button(inner)
        .on_press_maybe(on_click)
        .style(move |_, status| {
            let bg = if is_current {
                Some(Background::Color(Color::from_rgba(1.0, 1.0, 1.0, 0.09)))
            } else if matches!(status, button::Status::Hovered) {
                Some(Background::Color(Color::from_rgba(1.0, 1.0, 1.0, 0.06)))
            } else {
                None
            };
            button::Style {
                background: bg,
                text_color: if is_current { pal.accent } else { TEXT_PRIMARY },
                border: Border {
                    radius: Radius::from(6.0),
                    ..Default::default()
                },
                ..Default::default()
            }
        })
        .padding([7, 8])
        .width(Length::Fill);

    mouse_area(btn)
        .on_right_press(Message::OpenContextMenu(ContextMenuTarget::Track(
            track.clone(),
        )))
        .into()
}

fn lyrics_tab(app: &App) -> Element<'_, Message> {
    let pal = app.palette();
    let s = i18n::tr(app.settings.language);
    let align_x = if app.settings.lyrics_align == LyricsAlign::Center {
        Alignment::Center
    } else {
        Alignment::Start
    };
    let text_align = if app.settings.lyrics_align == LyricsAlign::Center {
        iced::alignment::Horizontal::Center
    } else {
        iced::alignment::Horizontal::Left
    };

    let m3_prim = pal.m3.primary;
    let m3_pc = pal.m3.primary_container;
    let m3_on_pc = pal.m3.on_primary_container;
    let m3_sc = pal.m3.secondary_container;
    let line_ease = app.anim.eased_lyric_transition();
    let prev_active = app.anim.prev_active_lyric_idx;

    let offset_total = app.lyrics_offset_ms + app.settings.lyrics_global_offset_ms;
    let source_hdr = row![
        container(
            text(theme::truncate_ellipsis(
                app.current_lyrics
                    .as_ref()
                    .map(|l| l.source.label())
                    .unwrap_or(if app.lyrics_loading { "Loading..." } else { s.lyrics }),
                18,
            ))
            .size(11)
            .wrapping(text::Wrapping::None)
            .font(theme::font_medium())
            .color(Color::from_rgba(m3_on_pc.r, m3_on_pc.g, m3_on_pc.b, 0.72)),
        )
        .width(Length::Fill)
        .clip(true),
        container(
            row![
                text(format!("{:+.2}s", offset_total as f32 / 1000.0))
                    .size(10.5)
                    .font(theme::font_medium())
                    .color(m3_on_pc),
                button(text("−").size(11).font(theme::font_bold()).color(TEXT_PRIMARY))
                    .on_press(Message::AdjustLyricsOffset(-250))
                    .style(theme::ghost_button_style)
                    .padding([2, 6]),
                button(text("0").size(10.5).font(theme::font_medium()).color(TEXT_PRIMARY))
                    .on_press(Message::ResetLyricsOffset)
                    .style(theme::ghost_button_style)
                    .padding([2, 6]),
                button(text("+").size(11).font(theme::font_bold()).color(TEXT_PRIMARY))
                    .on_press(Message::AdjustLyricsOffset(250))
                    .style(theme::ghost_button_style)
                    .padding([2, 6]),
            ]
            .spacing(1)
            .align_y(Alignment::Center),
        )
        .padding([2, 6])
        .style(move |_| container::Style {
            background: Some(Background::Color(Color::from_rgba(
                m3_sc.r, m3_sc.g, m3_sc.b, 0.52,
            ))),
            border: Border {
                color: Color::from_rgba(m3_prim.r, m3_prim.g, m3_prim.b, 0.18),
                width: 1.0,
                radius: Radius::from(16.0),
            },
            ..Default::default()
        }),
    ]
    .spacing(6)
    .align_y(Alignment::Center)
    .padding([4, 4]);

    // True half-viewport spacer so FIRST and LAST lyric lines can sit DEAD-CENTER vertically!
    let half_vp = (app.lyrics_viewport_h * 0.5).max(200.0);
    let mut lines_col = column![]
        .spacing(12)
        .padding(iced::Padding {
            top: 12.0,
            right: 18.0,
            bottom: 12.0,
            left: 6.0,
        })
        .align_x(align_x)
        .push(space::vertical().height(Length::Fixed(half_vp)));
    let base_sz = app.settings.lyrics_font_size.clamp(16, 36);
    let dim_alpha = app.settings.lyrics_past_dim_opacity.clamp(0.15, 0.75);

    if let Some(lyrics) = &app.current_lyrics {
        let adjusted_ms = app.position_ms as i64 + offset_total;
        let active_idx = lyrics.active_line_index(adjusted_ms);

        for (i, line) in lyrics.lines.iter().enumerate() {
            let is_active = active_idx == Some(i);
            let is_leaving = prev_active == Some(i) && !is_active && line_ease < 0.995;
            let active_strength = if is_active {
                line_ease
            } else if is_leaving {
                1.0 - line_ease
            } else {
                0.0
            };
            let is_past = active_idx.map(|a| i < a).unwrap_or(false);
            let dist = active_idx.map(|a| (i as isize - a as isize).unsigned_abs()).unwrap_or(99);

            // Smooth Material 3 depth falloff + cross-fade between previous & current active line!
            let base_alpha = if !lyrics.is_synced {
                0.90
            } else if dist == 1 {
                if is_past { (dim_alpha + 0.14).min(0.72) } else { 0.76 }
            } else if dist == 2 {
                if is_past { dim_alpha } else { 0.56 }
            } else {
                if is_past { (dim_alpha * 0.75).max(0.22) } else { 0.38 }
            };
            let color = if !lyrics.is_synced {
                Color::from_rgba(m3_on_pc.r, m3_on_pc.g, m3_on_pc.b, 0.90)
            } else {
                let a = base_alpha + (1.0 - base_alpha) * active_strength;
                Color::from_rgba(m3_on_pc.r, m3_on_pc.g, m3_on_pc.b, a.clamp(0.20, 1.0))
            };

            let label_str = if app.settings.lyrics_show_timestamps && lyrics.is_synced {
                format!("[{}]  {}", format_duration_ms(line.start_ms), line.text)
            } else {
                line.text.clone()
            };

            let is_instrumental = line.text.trim() == "♪" || line.text.trim().is_empty();
            let size = (if is_active { base_sz + 3 } else { base_sz.saturating_sub(3) }) as f32;
            let font = if is_active {
                theme::font_bold()
            } else {
                theme::font_medium()
            };
            let el: Element<'_, Message> = if lyrics.is_synced {
                button(
                    text(label_str)
                        .size(size)
                        .font(font)
                        .align_x(text_align)
                        .width(if is_instrumental {
                            Length::Shrink
                        } else {
                            Length::Fill
                        })
                        .color(color),
                )
                .on_press(Message::SeekMs(line.start_ms))
                .style(move |_, status| {
                    let bg = if active_strength > 0.01 {
                        Some(Background::Color(Color::from_rgba(
                            m3_pc.r,
                            m3_pc.g,
                            m3_pc.b,
                            0.60 * active_strength,
                        )))
                    } else if matches!(status, button::Status::Hovered) {
                        Some(Background::Color(Color::from_rgba(
                            m3_sc.r, m3_sc.g, m3_sc.b, 0.34,
                        )))
                    } else {
                        None
                    };
                    button::Style {
                        background: bg,
                        text_color: color,
                        border: Border {
                            color: if active_strength > 0.01 {
                                Color::from_rgba(m3_prim.r, m3_prim.g, m3_prim.b, 0.28 * active_strength)
                            } else {
                                Color::TRANSPARENT
                            },
                            width: if active_strength > 0.01 { 1.0 } else { 0.0 },
                            radius: Radius::from(14.0),
                        },
                        shadow: if active_strength > 0.01 && app.settings.lyrics_glow_enabled {
                            Shadow {
                                color: Color::from_rgba(
                                    m3_prim.r,
                                    m3_prim.g,
                                    m3_prim.b,
                                    0.26 * active_strength,
                                ),
                                offset: Vector::ZERO,
                                blur_radius: 16.0,
                            }
                        } else {
                            Shadow::default()
                        },
                        ..Default::default()
                    }
                })
                .padding([8, 16])
                .width(if is_instrumental {
                    Length::Shrink
                } else {
                    Length::Fill
                })
                .into()
            } else {
                container(
                    text(label_str)
                        .size(base_sz.saturating_sub(4) as f32)
                        .font(theme::font_medium())
                        .align_x(text_align)
                        .width(Length::Fill)
                        .color(color),
                )
                .padding([2, 14])
                .into()
            };

            lines_col = lines_col.push(el);
        }
    } else if !app.lyrics_loading {
        lines_col = lines_col.push(
            text(s.no_lyrics)
                .size(16)
                .font(theme::font_medium())
                .color(TEXT_SECONDARY),
        );
    }

    lines_col = lines_col.push(space::vertical().height(Length::Fixed(half_vp)));

    column![
        source_hdr,
        smooth_v(
            scrollable(lines_col)
                .id(crate::app::np_lyrics_scroll_id())
                .on_scroll(|vp| Message::LyricsViewportChanged {
                    height: vp.bounds().height,
                    width: vp.bounds().width,
                    content_height: vp.content_bounds().height,
                    scroll_y: vp.absolute_offset().y,
                })
                .style(theme::subtle_scrollable_style)
                .height(Length::Fill)
                .width(Length::Fill),
        ),
    ]
    .height(Length::Fill)
    .into()
}

fn related_tab(app: &App) -> Element<'_, Message> {
    let pal = app.palette();
    let m3_prim = pal.m3.primary;
    let m3_pc = pal.m3.primary_container;
    let m3_on_pc = pal.m3.on_primary_container;

    // Prefer real YouTube Music MPTRt_* related recommendations; show loading state instead of
    // misleading reversed context_queue while related tracks are still fetching.
    let items: Vec<Track> = if !app.related_tracks.is_empty() {
        app.related_tracks.clone()
    } else if app.related_loading {
        Vec::new()
    } else {
        app.queue
            .context_queue
            .iter()
            .rev()
            .take(20)
            .cloned()
            .collect()
    };

    let heading = app
        .queue
        .current
        .as_ref()
        .map(|t| {
            if app.settings.language == rytm_core::AppLanguage::Czech {
                format!("Podobné jako {}", theme::truncate_ellipsis(&t.title, 26))
            } else {
                format!("Similar to {}", theme::truncate_ellipsis(&t.title, 26))
            }
        })
        .unwrap_or_else(|| "Similar Tracks".into());

    let play_all_items = items.clone();
    let header = row![
        column![
            text(if app.settings.language == rytm_core::AppLanguage::Czech {
                "DOPORUČENO PRO VÁS"
            } else {
                "RECOMMENDED FOR THIS TRACK"
            })
            .size(10)
            .font(theme::font_semibold())
            .color(Color::from_rgba(m3_on_pc.r, m3_on_pc.g, m3_on_pc.b, 0.56)),
            text(heading)
                .size(14.5)
                .font(theme::font_bold())
                .color(TEXT_PRIMARY),
        ]
        .spacing(2)
        .width(Length::Fill),
        button(
            row![
                icons::play(12.0, m3_on_pc),
                text(if app.settings.language == rytm_core::AppLanguage::Czech {
                    "Přehrát vše"
                } else {
                    "Play All"
                })
                .size(11.5)
                .font(theme::font_semibold())
                .color(m3_on_pc),
            ]
            .spacing(6)
            .align_y(Alignment::Center),
        )
        .on_press_maybe((!play_all_items.is_empty()).then_some(Message::PlayContext {
            tracks: play_all_items,
            start_index: 0,
            label: Some("Similar Tracks".into()),
        }))
        .style(move |_, status| {
            let hovered = matches!(status, button::Status::Hovered);
            button::Style {
                background: Some(Background::Color(Color::from_rgba(
                    m3_pc.r,
                    m3_pc.g,
                    m3_pc.b,
                    if hovered { 0.90 } else { 0.65 },
                ))),
                text_color: m3_on_pc,
                border: Border {
                    color: Color::from_rgba(m3_prim.r, m3_prim.g, m3_prim.b, 0.25),
                    width: 1.0,
                    radius: Radius::from(18.0),
                },
                ..Default::default()
            }
        })
        .padding([7, 14]),
    ]
    .align_y(Alignment::Center)
    .padding([6, 8]);

    let mut list = column![]
        .spacing(3)
        .padding(iced::Padding {
            top: 4.0,
            right: 16.0,
            bottom: 8.0,
            left: 0.0,
        });

    if app.related_loading && items.is_empty() {
        list = list.push(
            container(
                text(if app.settings.language == rytm_core::AppLanguage::Czech {
                    "Načítám podobné skladby..."
                } else {
                    "Loading similar tracks..."
                })
                .size(13)
                .color(Color::from_rgba(1.0, 1.0, 1.0, 0.65)),
            )
            .padding([12, 8]),
        );
    } else if items.is_empty() {
        list = list.push(
            container(
                text("Start playing any song to load similar recommendations.")
                    .size(13)
                    .color(TEXT_MUTED),
            )
            .padding([12, 8]),
        );
    } else {
        for (idx, t) in items.iter().enumerate() {
            list = list.push(queue_track_row(
                app,
                t,
                false,
                Some(Message::PlayContext {
                    tracks: items.clone(),
                    start_index: idx,
                    label: Some("Similar Tracks".into()),
                }),
            ));
        }
    }

    column![
        header,
        space::vertical().height(6),
        smooth_v(
            scrollable(list)
                .style(theme::subtle_scrollable_style)
                .height(Length::Fill)
                .width(Length::Fill),
        ),
    ]
    .height(Length::Fill)
    .into()
}

/// Material 3 segmented pill tab button for `UP NEXT | LYRICS | SIMILAR`.
fn np_tab_btn<'a>(
    active: bool,
    tab: NowPlayingTab,
    label: &'static str,
    icon_el: iced::widget::Svg<'a, iced::Theme>,
    pal: theme::Palette,
) -> Element<'a, Message> {
    let m3_prim = pal.m3.primary;
    let m3_pc = pal.m3.primary_container;
    let m3_on_pc = pal.m3.on_primary_container;
    button(
        container(
            row![
                icon_el,
                text(label)
                    .size(12)
                    .font(if active {
                        theme::font_semibold()
                    } else {
                        theme::font_medium()
                    })
                    .color(if active {
                        m3_on_pc
                    } else {
                        Color::from_rgba(1.0, 1.0, 1.0, 0.68)
                    }),
            ]
            .spacing(6)
            .align_y(Alignment::Center),
        )
        .width(Length::Fill)
        .align_x(Alignment::Center)
        .padding([9, 8]),
    )
    .on_press(Message::OpenNowPlayingTab(tab))
    .style(move |_, status| {
        let hovered = matches!(status, button::Status::Hovered);
        let bg = if active {
            Some(Background::Color(Color::from_rgba(
                m3_pc.r, m3_pc.g, m3_pc.b, 0.72,
            )))
        } else if hovered {
            Some(Background::Color(Color::from_rgba(1.0, 1.0, 1.0, 0.08)))
        } else {
            None
        };
        button::Style {
            background: bg,
            text_color: if active { m3_on_pc } else { TEXT_SECONDARY },
            border: Border {
                color: if active {
                    Color::from_rgba(m3_prim.r, m3_prim.g, m3_prim.b, 0.28)
                } else {
                    Color::TRANSPARENT
                },
                width: if active { 1.0 } else { 0.0 },
                radius: Radius::from(18.0),
            },
            ..Default::default()
        }
    })
    .padding(0)
    .width(Length::Fill)
    .into()
}

/// Crisp sliding underline indicator directly beneath `UP NEXT | LYRICS | SIMILAR`.
struct SlidingUnderline {
    pos: f32,
    count: usize,
    color: Color,
}

impl SlidingUnderline {
    fn view(self) -> Element<'static, Message> {
        Canvas::new(self)
            .width(Length::Fill)
            .height(Length::Fixed(2.5))
            .into()
    }
}

impl canvas::Program<Message> for SlidingUnderline {
    type State = ();

    fn draw(
        &self,
        _state: &Self::State,
        renderer: &Renderer,
        _theme: &Theme,
        bounds: Rectangle,
        _cursor: mouse::Cursor,
    ) -> Vec<Geometry> {
        let mut frame = canvas::Frame::new(renderer, bounds.size());
        let track = Path::rectangle(Point::new(0.0, 1.0), Size::new(bounds.width, 1.0));
        frame.fill(&track, Color::from_rgba(1.0, 1.0, 1.0, 0.14));

        let seg_w = bounds.width / self.count.max(1) as f32;
        let x = (self.pos * seg_w).clamp(0.0, (bounds.width - seg_w).max(0.0));
        let bar = Path::rounded_rectangle(Point::new(x, 0.0), Size::new(seg_w, 2.5), 1.25.into());
        frame.fill(&bar, self.color);

        vec![frame.into_geometry()]
    }
}

/// Distraction-free Zen / Karaoke Theater overlay: vivid drifting album-color mesh backdrop,
/// bass-reactive glowing cover art, giant centered synced lyrics, live FFT strip, and minimal controls.
pub fn zen_view(app: &App) -> Element<'_, Message> {
    let pal = app.palette();
    let s = i18n::tr(app.settings.language);
    let is_playing = app.playback_state == PlaybackState::Playing;

    let blurred_handle = app
        .queue
        .current
        .as_ref()
        .and_then(|t| t.thumbnail_url.as_ref())
        .and_then(|u| app.art_blurred.get(u))
        .cloned();

    let exit_btn = button(
        row![
            icons::shrink(14.0, TEXT_PRIMARY),
            text(if app.settings.language == rytm_core::AppLanguage::Czech {
                "Ukončit Zen (F11)"
            } else {
                "Exit Zen (F11)"
            })
            .size(12)
            .font(theme::font_medium())
            .color(TEXT_PRIMARY),
        ]
        .spacing(7)
        .align_y(Alignment::Center),
    )
    .on_press(Message::ToggleZenMode)
    .style(move |_, status| button::Style {
        background: Some(Background::Color(if matches!(status, button::Status::Hovered) {
            Color::from_rgba(1.0, 1.0, 1.0, 0.20)
        } else {
            Color::from_rgba(0.0, 0.0, 0.0, 0.42)
        })),
        text_color: TEXT_PRIMARY,
        border: Border {
            color: Color::from_rgba(1.0, 1.0, 1.0, 0.14),
            width: 1.0,
            radius: Radius::from(18.0),
        },
        ..Default::default()
    })
    .padding([7, 14]);

    let top_bar = row![
        text("ZEN THEATER")
            .size(10.5)
            .font(theme::font_semibold())
            .color(Color::from_rgba(1.0, 1.0, 1.0, 0.45)),
        space::horizontal(),
        exit_btn,
    ]
    .align_y(Alignment::Center)
    .padding([10, 22])
    .width(Length::Fill);

    // Center cover / live video + bass aura (compact sizing so 960x620 fits without clipping)
    let zen_is_video = app
        .queue
        .current
        .as_ref()
        .map(|t| t.video_type == MusicVideoType::OmvVideo)
        .unwrap_or(false)
        && app.video_frame.is_some();
    let (art_w, art_h) = if zen_is_video {
        (460.0_f32, 240.0_f32)
    } else {
        (196.0_f32, 196.0_f32)
    };
    let aura_w = art_w + 44.0;
    let aura_h = art_h + 36.0;
    let aura_tex_size = art_h + 44.0;
    let art_content: Element<'_, Message> = if zen_is_video {
        if let Some(vf) = &app.video_frame {
            image(vf.clone())
                .width(art_w)
                .height(art_h)
                .border_radius(16.0)
                .content_fit(ContentFit::Contain)
                .into()
        } else {
            space::horizontal().width(art_w).into()
        }
    } else {
        app.queue
            .current
            .as_ref()
            .and_then(|t| t.thumbnail_url.as_ref())
            .and_then(|u| app.art_cache.get(u))
            .map(|h| {
                image(h.clone())
                    .width(art_w)
                    .height(art_h)
                    .border_radius(16.0)
                    .content_fit(ContentFit::Cover)
                    .into()
            })
            .unwrap_or_else(|| {
                container(icons::disc(60.0, Color::from_rgba(1.0, 1.0, 1.0, 0.22)))
                    .width(art_w)
                    .height(art_h)
                    .align_x(Alignment::Center)
                    .align_y(Alignment::Center)
                    .style(theme::art_placeholder_style)
                    .into()
            })
    };

    let framed_art = container(art_content).style(|_| container::Style {
        border: Border {
            color: Color::from_rgba(1.0, 1.0, 1.0, 0.18),
            width: 1.0,
            radius: Radius::from(18.0),
        },
        ..Default::default()
    });

    let hero_art = stack![
        container(
            BassAura::new(
                pal.m3.primary,
                aura_tex_size,
                app.anim.bass_energy,
                if app.settings.bass_reactive_glow_enabled {
                    (app.settings.bass_reactive_intensity * 1.2).min(1.0)
                } else {
                    0.35
                },
            )
            .view(),
        )
        .width(aura_w)
        .height(aura_h)
        .align_x(Alignment::Center)
        .align_y(Alignment::Center),
        container(framed_art)
            .width(aura_w)
            .height(aura_h)
            .align_x(Alignment::Center)
            .align_y(Alignment::Center),
    ]
    .width(aura_w)
    .height(aura_h);

    let (title, artist) = if let Some(t) = &app.queue.current {
        (t.title.clone(), t.artist_display())
    } else {
        (s.nothing_playing.to_string(), s.pick_song.to_string())
    };

    // Giant centered Karaoke lyric block (prev / active / next) — hide duplicate title when no lyrics exist
    let lyric_col: Element<'_, Message> = if let Some(lyrics) = &app.current_lyrics {
        let (prev_line, active_line, next_line) = if lyrics.is_synced && !lyrics.lines.is_empty() {
            let eff_pos = app.position_ms as i64 + app.lyrics_offset_ms + app.settings.lyrics_global_offset_ms;
            let idx = lyrics.active_line_index(eff_pos).unwrap_or(0);
            let prev = idx
                .checked_sub(1)
                .and_then(|i| lyrics.lines.get(i))
                .map(|l| l.text.clone())
                .unwrap_or_default();
            let cur = lyrics.lines.get(idx).map(|l| l.text.clone()).unwrap_or_default();
            let nxt = lyrics.lines.get(idx + 1).map(|l| l.text.clone()).unwrap_or_default();
            (prev, cur, nxt)
        } else {
            (
                String::new(),
                lyrics.lines.first().map(|l| l.text.clone()).unwrap_or_default(),
                lyrics.lines.get(1).map(|l| l.text.clone()).unwrap_or_default(),
            )
        };

        let ease = app.anim.eased_lyric_transition();
        let glide_y = (1.0 - ease) * 14.0;
        let prev_alpha = (1.0 - ease) * 0.42 + 0.34;
        let prev_size = 18.0 - ease * 3.0;
        let active_alpha = 0.48 + ease * 0.52;
        let active_size = 24.0 + ease * 6.0;
        let glow_alpha = if app.settings.lyrics_glow_enabled {
            0.03 + ease * 0.12
        } else {
            0.0
        };
        let next_alpha = 0.28 + ease * 0.24;

        container(
            column![
                space::vertical().height(Length::Fixed(glide_y)),
                text(if prev_line.is_empty() { " ".to_string() } else { prev_line })
                    .size(prev_size)
                    .font(theme::font_medium())
                    .align_x(Alignment::Center)
                    .color(Color::from_rgba(1.0, 1.0, 1.0, prev_alpha)),
                container(
                    text(if active_line.is_empty() { "♪".to_string() } else { active_line })
                        .size(active_size)
                        .font(theme::font_bold())
                        .align_x(Alignment::Center)
                        .color(Color::from_rgba(1.0, 1.0, 1.0, active_alpha)),
                )
                .padding([6, 20])
                .style(move |_| container::Style {
                    background: Some(Background::Color(Color::from_rgba(
                        pal.m3.primary.r,
                        pal.m3.primary.g,
                        pal.m3.primary.b,
                        glow_alpha,
                    ))),
                    border: Border {
                        radius: Radius::from(16.0),
                        ..Default::default()
                    },
                    ..Default::default()
                }),
                text(if next_line.is_empty() { " ".to_string() } else { next_line })
                    .size(16.5)
                    .font(theme::font_medium())
                    .align_x(Alignment::Center)
                    .color(Color::from_rgba(1.0, 1.0, 1.0, next_alpha)),
            ]
            .spacing(6)
            .max_width(820.0)
            .align_x(Alignment::Center),
        )
        .height(Length::Fixed(138.0))
        .clip(true)
        .align_x(Alignment::Center)
        .align_y(Alignment::Center)
        .into()
    } else {
        container(
            text(if app.lyrics_loading {
                if app.settings.language == rytm_core::AppLanguage::Czech {
                    "Načítám synchronizované texty..."
                } else {
                    "Loading synced lyrics..."
                }
            } else if app.settings.language == rytm_core::AppLanguage::Czech {
                "Texty nejsou pro tuto skladbu k dispozici"
            } else {
                "No synced lyrics for this track"
            })
            .size(14)
            .font(theme::font_medium())
            .color(Color::from_rgba(1.0, 1.0, 1.0, 0.44)),
        )
        .padding([14, 22])
        .into()
    };

    let viz_accent = match app.settings.visualizer_color_mode {
        rytm_core::VisualizerColorMode::AppAccent => pal.accent,
        _ => pal.m3.primary,
    };
    let viz_el: Element<'_, Message> = if app.settings.visualizer_bars_enabled {
        container(
            SpectrumStrip::new(
                app.spectrum_bands,
                app.spectrum_peaks,
                viz_accent,
                is_playing,
                480.0,
                app.settings.visualizer_height.clamp(24, 52) as f32,
            )
            .with_config(
                app.settings.visualizer_style,
                app.settings.visualizer_color_mode,
                app.settings.visualizer_bar_count.max(24),
                app.settings.visualizer_sensitivity,
                app.settings.visualizer_peak_caps,
            )
            .view(),
        )
        .width(Length::Fill)
        .max_width(520.0)
        .clip(true)
        .align_x(Alignment::Center)
        .into()
    } else {
        space::vertical().height(10).into()
    };

    let progress = (app.position_ms as f32 / app.duration_ms.max(1) as f32).clamp(0.0, 1.0);
    let seek = container(
        row![
            text(format_duration_ms(app.position_ms))
                .size(11.5)
                .color(Color::from_rgba(1.0, 1.0, 1.0, 0.65)),
            crate::widgets::SeekBar::new(progress, pal.m3.primary, 14.0, Message::SeekRatio)
                .with_duration(if app.settings.show_seekbar_tooltip { app.duration_ms } else { 0 })
                .with_buffered(app.anim.buffer_display_ratio, app.anim.phase, is_playing)
                .view(),
            text(format_duration_ms(app.duration_ms))
                .size(11.5)
                .color(Color::from_rgba(1.0, 1.0, 1.0, 0.65)),
        ]
        .spacing(12)
        .align_y(Alignment::Center)
        .width(Length::Fill),
    )
    .width(Length::Fill)
    .max_width(520.0);

    let play_icon = if is_playing {
        icons::pause(22.0, Color::from_rgb(0.05, 0.05, 0.06))
    } else {
        icons::play(22.0, Color::from_rgb(0.05, 0.05, 0.06))
    };

    let controls = row![
        button(
            container(icons::skip_back(20.0, TEXT_PRIMARY))
                .width(42)
                .height(42)
                .align_x(Alignment::Center)
                .align_y(Alignment::Center),
        )
        .on_press(Message::PrevTrack)
        .style(theme::ghost_button_style)
        .padding(0),
        button(
            container(play_icon)
                .width(Length::Fill)
                .height(Length::Fill)
                .align_x(Alignment::Center)
                .align_y(Alignment::Center),
        )
        .on_press(Message::TogglePlayPause)
        .style(theme::play_circle_button_style(Color::WHITE))
        .width(56)
        .height(56)
        .padding(0),
        button(
            container(icons::skip_forward(20.0, TEXT_PRIMARY))
                .width(42)
                .height(42)
                .align_x(Alignment::Center)
                .align_y(Alignment::Center),
        )
        .on_press(Message::NextTrack)
        .style(theme::ghost_button_style)
        .padding(0),
    ]
    .spacing(18)
    .align_y(Alignment::Center);

    let center_stage = column![
        hero_art,
        column![
            text(title)
                .size(21)
                .font(theme::font_bold())
                .align_x(Alignment::Center)
                .color(TEXT_PRIMARY),
            text(artist)
                .size(13)
                .font(theme::font_medium())
                .align_x(Alignment::Center)
                .color(Color::from_rgba(1.0, 1.0, 1.0, 0.68)),
        ]
        .spacing(2)
        .align_x(Alignment::Center),
        lyric_col,
        viz_el,
        seek,
        controls,
    ]
    .spacing(8)
    .align_x(Alignment::Center)
    .padding([4, 24]);

    let foreground = column![
        top_bar,
        smooth_v(
            scrollable(
                container(center_stage)
                    .width(Length::Fill)
                    .align_x(Alignment::Center)
                    .align_y(Alignment::Center)
                    .padding([0, 0]),
            )
            .style(theme::subtle_scrollable_style)
            .height(Length::Fill)
            .width(Length::Fill),
        ),
    ]
    .width(Length::Fill)
    .height(Length::Fill);

    let mesh = MeshBackdrop::new(
        pal.ambient,
        app.anim.mesh_phase,
        (app.settings.mesh_backdrop_intensity * 1.35).clamp(0.45, 1.0),
        app.anim.bass_energy * app.settings.bass_reactive_intensity,
    )
    .view();

    let dark_scrim = container(space::horizontal())
        .width(Length::Fill)
        .height(Length::Fill)
        .style(|_| container::Style {
            background: Some(Background::Color(Color::from_rgba(0.02, 0.02, 0.04, 0.56))),
            ..Default::default()
        });

    // Constant 4-slot stack so blurred art arrival never remounts `foreground`.
    let bg_layer: Element<'_, Message> = if let Some(h) = blurred_handle {
        image(h)
            .width(Length::Fill)
            .height(Length::Fill)
            .content_fit(ContentFit::Cover)
            .into()
    } else {
        container(space::horizontal())
            .width(Length::Fill)
            .height(Length::Fill)
            .style(move |_| container::Style {
                background: Some(pal.now_playing_bg(0.0)),
                ..Default::default()
            })
            .into()
    };

    container(
        stack![bg_layer, mesh, dark_scrim, foreground]
            .width(Length::Fill)
            .height(Length::Fill),
    )
    .width(Length::Fill)
    .height(Length::Fill)
    .clip(true)
    .into()
}
