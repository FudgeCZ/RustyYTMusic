use crate::app::App;
use crate::i18n;
use crate::icons;
use crate::message::{ContextMenuTarget, Message, NowPlayingTab};
use crate::theme::{self, TEXT_MUTED, TEXT_PRIMARY, TEXT_SECONDARY};
use crate::widgets::{BassAura, EqBars, MeshBackdrop, ShimmerBox, SpectrumStrip, smooth_v};
use iced::border::Radius;
use iced::mouse;
use iced::widget::canvas::{self, Canvas, Geometry, Path};
use iced::widget::{
    button, column, container, image, mouse_area, row, rule, scrollable, space, stack, text,
    text_input,
};
use iced::{
    Alignment, Background, Border, Color, ContentFit, Element, Length, Point, Rectangle, Renderer,
    Shadow, Size, Theme, Vector,
};
use rytm_audio::PlaybackState;
use rytm_core::{AppLanguage, LikeStatus, LyricsAlign, MusicVideoType, Track, format_duration_ms};

/// Full-screen Now Playing / Watch stage:
/// - Left: Responsive ambient-lit cover art / true 16:9 live video with bass-reactive outer halo,
///   subtle breathing motion, `[Song | Video]` segmented switch, metadata + quick actions, and
///   matched-width live FFT spectrum strip.
/// - Right: Single-indicator segmented pill tab bar (`QUEUE` | `LYRICS` | `SIMILAR`) with
///   real queue filter, synced lyrics with offset-aware click-to-seek + manual-scroll recovery,
///   and honest similar-track recommendations.
pub fn view(app: &App) -> Element<'_, Message> {
    let pal = app.palette();
    let s = i18n::tr(app.settings.language);
    let anim_on = app.settings.animations_enabled;
    let is_playing = app.playback_state == PlaybackState::Playing;
    let bg = pal.now_playing_bg(if app.settings.album_art_breathing && anim_on && is_playing {
        app.anim.breathe() * 0.14
    } else {
        0.0
    });

    // Dynamic viewport bounds from tracked window size (supports 960x620 → 2560x1440).
    let win_w = app.window_width.max(960.0);
    let win_h = app.window_height.max(620.0);
    let left_pane_w = ((win_w - 44.0) * (6.0 / 11.0)).max(420.0);
    let avail_stage_h = (win_h - 280.0).clamp(210.0, 560.0);

    // Full-bleed Gaussian-blurred album cover backdrop (zero speckles/noise)
    let blurred_handle = app
        .queue
        .current
        .as_ref()
        .and_then(|t| t.thumbnail_url.as_ref())
        .and_then(|u| app.art_blurred.get(u))
        .cloned();

    // ---- Top bar: Zen Theater + Collapse ----
    let zen_label = "Zen";
    let zen_btn = button(
        row![
            icons::expand(14.0, TEXT_PRIMARY),
            text(zen_label)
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
            Color::from_rgba(1.0, 1.0, 1.0, 0.18)
        } else {
            Color::from_rgba(1.0, 1.0, 1.0, 0.09)
        })),
        text_color: TEXT_PRIMARY,
        border: Border {
            color: Color::from_rgba(1.0, 1.0, 1.0, 0.14),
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

    // ---- LEFT COLUMN: [Song | Video] pill + responsive cover/16:9 video + outer BassAura ----
    let left_col: Element<'_, Message> = if let Some(track) = &app.queue.current {
        let is_video = track.video_type == MusicVideoType::OmvVideo;
        let has_counterpart = track.counterpart_video_id.is_some();
        let has_live_video = is_video && app.video_frame.is_some();
        let is_ugc = track.video_type == MusicVideoType::Ugc;

        let song_active = !is_video && !is_ugc;
        let video_active = is_video;

        let song_video_pill = container(
            row![
                button(
                    text(s.song)
                        .size(12)
                        .font(theme::font_medium())
                        .color(if song_active {
                            TEXT_PRIMARY
                        } else if has_counterpart && is_video {
                            TEXT_SECONDARY
                        } else {
                            Color::from_rgba(1.0, 1.0, 1.0, 0.45)
                        }),
                )
                .on_press_maybe(
                    (has_counterpart && is_video).then_some(Message::SwitchSongVideoVariant),
                )
                .style(move |_, status| {
                    button::Style {
                        background: Some(Background::Color(if song_active {
                            Color::from_rgba(1.0, 1.0, 1.0, 0.17)
                        } else if matches!(status, button::Status::Hovered) && has_counterpart {
                            Color::from_rgba(1.0, 1.0, 1.0, 0.08)
                        } else {
                            Color::TRANSPARENT
                        })),
                        text_color: if song_active {
                            TEXT_PRIMARY
                        } else {
                            TEXT_SECONDARY
                        },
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
                        .color(if video_active {
                            TEXT_PRIMARY
                        } else if has_counterpart {
                            TEXT_SECONDARY
                        } else {
                            Color::from_rgba(1.0, 1.0, 1.0, 0.36)
                        }),
                )
                .on_press_maybe(
                    (has_counterpart && !is_video).then_some(Message::SwitchSongVideoVariant),
                )
                .style(move |_, status| {
                    button::Style {
                        background: Some(Background::Color(if video_active {
                            Color::from_rgba(1.0, 1.0, 1.0, 0.17)
                        } else if matches!(status, button::Status::Hovered) && has_counterpart {
                            Color::from_rgba(1.0, 1.0, 1.0, 0.08)
                        } else {
                            Color::TRANSPARENT
                        })),
                        text_color: if video_active {
                            TEXT_PRIMARY
                        } else {
                            TEXT_SECONDARY
                        },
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
            background: Some(Background::Color(Color::from_rgba(0.0, 0.0, 0.0, 0.44))),
            border: Border {
                color: Color::from_rgba(1.0, 1.0, 1.0, 0.10),
                width: 1.0,
                radius: Radius::from(20.0),
            },
            ..Default::default()
        });

        // Compute exact rendered frame bounds from viewport height & left pane width.
        // Song art: square 220..480px. Video: exact 16:9 keeping ContentFit::Contain.
        let (frame_w, frame_h) = if is_video {
            let max_w = (left_pane_w - 64.0).clamp(320.0, 840.0);
            let max_h = avail_stage_h.clamp(190.0, 472.0);
            let w = max_w.min(max_h * (16.0 / 9.0));
            let h = w * (9.0 / 16.0);
            (w.round(), h.round())
        } else {
            let side = (left_pane_w - 110.0)
                .min(avail_stage_h)
                .clamp(220.0, 480.0);
            (side.round(), side.round())
        };

        // Subtle breathing expansion when album_art_breathing is enabled and playing.
        let breathe_px = if app.settings.album_art_breathing && anim_on && is_playing && !has_live_video {
            app.anim.breathe() * 7.0
        } else {
            0.0
        };
        let render_w = frame_w + breathe_px;
        let render_h = frame_h + breathe_px;

        // P0 BassAura fix: ALWAYS larger than the rendered cover/video frame so bloom is visible!
        let aura_tex_size = (render_w.max(render_h) + 140.0).max(340.0);
        let art_radius = pal.art_radius.max(12.0);

        let art_widget: Element<'_, Message> = if is_video {
            if let Some(vf) = &app.video_frame {
                image(vf.clone())
                    .width(Length::Fill)
                    .height(Length::Fill)
                    .border_radius(art_radius)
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
                            .border_radius(art_radius)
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
                    let loading_label = if app.settings.language == AppLanguage::Czech {
                        "Načítám video…"
                    } else {
                        "Loading video…"
                    };
                    stack![
                        bg_thumb,
                        container(
                            container(
                                text(loading_label)
                                    .size(12)
                                    .font(theme::font_semibold())
                                    .color(TEXT_PRIMARY),
                            )
                            .padding([6, 14])
                            .style(|_| container::Style {
                                background: Some(Background::Color(Color::from_rgba(0.0, 0.0, 0.0, 0.72))),
                                border: Border {
                                    color: Color::from_rgba(1.0, 1.0, 1.0, 0.16),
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
                        .border_radius(art_radius)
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

        let art_frame = mouse_area(
            container(art_widget)
                .width(Length::Fixed(render_w))
                .height(Length::Fixed(render_h))
                .align_x(Alignment::Center)
                .align_y(Alignment::Center)
                .style(move |_| container::Style {
                    border: Border {
                        color: Color::from_rgba(1.0, 1.0, 1.0, if has_live_video { 0.14 } else { 0.10 }),
                        width: 1.0,
                        radius: Radius::from(art_radius),
                    },
                    shadow: Shadow {
                        color: Color::from_rgba(0.0, 0.0, 0.0, 0.56),
                        offset: Vector::new(0.0, 16.0),
                        blur_radius: 36.0,
                    },
                    ..Default::default()
                }),
        )
        .on_right_press(Message::OpenContextMenu(ContextMenuTarget::Track(
            track.clone(),
        )));

        let stage_box_w = frame_w + 120.0;
        let stage_box_h = frame_h + 72.0;

        let art_stage: Element<'_, Message> = if app.settings.bass_reactive_glow_enabled {
            let aura_intensity = if anim_on && is_playing {
                app.settings.bass_reactive_intensity
            } else {
                app.settings.bass_reactive_intensity * 0.55
            };
            container(
                stack![
                    container(
                        BassAura::new(
                            pal.m3.primary,
                            aura_tex_size,
                            app.anim.bass_energy,
                            aura_intensity,
                        )
                        .animated(anim_on)
                        .view(),
                    )
                    .width(Length::Fill)
                    .height(Length::Fill)
                    .align_x(Alignment::Center)
                    .align_y(Alignment::Center),
                    container(art_frame)
                        .width(Length::Fill)
                        .height(Length::Fill)
                        .align_x(Alignment::Center)
                        .align_y(Alignment::Center),
                ]
                .width(Length::Fixed(stage_box_w))
                .height(Length::Fixed(stage_box_h)),
            )
            .width(Length::Fill)
            .height(Length::Fill)
            .align_x(Alignment::Center)
            .align_y(Alignment::Center)
            .clip(true)
            .into()
        } else {
            container(art_frame)
                .width(Length::Fill)
                .height(Length::Fill)
                .align_x(Alignment::Center)
                .align_y(Alignment::Center)
                .into()
        };

        let liked = app.is_track_liked(&track.video_id) || track.like_status == LikeStatus::Liked;
        let disliked = track.like_status == LikeStatus::Disliked;
        let heart_sz = if anim_on {
            19.0 + (app.anim.like_pulse_t * std::f32::consts::PI).sin().max(0.0) * 4.5
        } else {
            19.0
        };
        let is_offline = app.is_track_offline(&track.video_id);
        let subtitle = match &track.album {
            Some(alb) if !alb.name.is_empty() => {
                format!("{} • {}", track.artist_display(), alb.name)
            }
            _ => track.artist_display(),
        };

        let title_row: Element<'_, Message> = if track.is_explicit {
            row![
                text(track.title.clone())
                    .size(20)
                    .wrapping(text::Wrapping::None)
                    .font(theme::font_bold())
                    .color(TEXT_PRIMARY),
                container(
                    text("E")
                        .size(10)
                        .font(theme::font_bold())
                        .color(theme::ON_DARK),
                )
                .padding([1, 5])
                .style(|_| container::Style {
                    background: Some(Background::Color(Color::from_rgba(1.0, 1.0, 1.0, 0.78))),
                    border: Border {
                        radius: Radius::from(4.0),
                        ..Default::default()
                    },
                    ..Default::default()
                }),
            ]
            .spacing(8)
            .align_y(Alignment::Center)
            .clip(true)
            .into()
        } else {
            text(track.title.clone())
                .size(20)
                .wrapping(text::Wrapping::None)
                .font(theme::font_bold())
                .color(TEXT_PRIMARY)
                .into()
        };

        let meta_inner = row![
            column![
                title_row,
                text(subtitle)
                    .size(13)
                    .wrapping(text::Wrapping::None)
                    .font(theme::font_medium())
                    .color(Color::from_rgba(1.0, 1.0, 1.0, 0.76)),
            ]
            .spacing(2)
            .clip(true)
            .width(Length::Fill),
            // Fixed 34×34 boxes so Like heart pulse never shifts neighboring controls
            button(
                container(if liked {
                    icons::heart_filled(heart_sz, pal.accent)
                } else {
                    icons::heart(heart_sz, TEXT_SECONDARY)
                })
                .width(Length::Fill)
                .height(Length::Fill)
                .align_x(Alignment::Center)
                .align_y(Alignment::Center),
            )
            .on_press(Message::ToggleLike(track.clone()))
            .style(theme::ghost_button_style)
            .width(34)
            .height(34)
            .padding(0),
            button(
                container(icons::thumbs_down(
                    16.5,
                    if disliked {
                        theme::STATUS_ERROR
                    } else {
                        TEXT_SECONDARY
                    },
                ))
                .width(Length::Fill)
                .height(Length::Fill)
                .align_x(Alignment::Center)
                .align_y(Alignment::Center),
            )
            .on_press(Message::ToggleDislike(track.clone()))
            .style(theme::ghost_button_style)
            .width(34)
            .height(34)
            .padding(0),
            button(
                container(if is_offline {
                    icons::check(18.0, pal.m3.primary)
                } else {
                    icons::download(18.0, TEXT_SECONDARY)
                })
                .width(Length::Fill)
                .height(Length::Fill)
                .align_x(Alignment::Center)
                .align_y(Alignment::Center),
            )
            .on_press(Message::DownloadOffline(track.clone()))
            .style(theme::ghost_button_style)
            .width(34)
            .height(34)
            .padding(0),
            button(
                container(icons::more(17.0, TEXT_SECONDARY))
                    .width(Length::Fill)
                    .height(Length::Fill)
                    .align_x(Alignment::Center)
                    .align_y(Alignment::Center),
            )
            .on_press(Message::OpenContextMenu(ContextMenuTarget::Track(
                track.clone(),
            )))
            .style(theme::ghost_button_style)
            .width(34)
            .height(34)
            .padding(0),
        ]
        .spacing(2)
        .align_y(Alignment::Center)
        .width(Length::Fill);

        let meta_row = mouse_area(
            container(meta_inner)
                .width(Length::Fixed(frame_w))
                .padding([0, 2]),
        )
        .on_right_press(Message::OpenContextMenu(ContextMenuTarget::Track(
            track.clone(),
        )));

        let track_lift = if anim_on {
            (1.0 - app.anim.eased_track_change()) * 14.0
        } else {
            0.0
        };
        let mut left_stack = column![
            song_video_pill,
            space::vertical().height(Length::Fixed(track_lift)),
            art_stage,
            meta_row,
        ]
        .spacing(6)
        .padding([0, 8])
        .align_x(Alignment::Center)
        .width(Length::Fill)
        .height(Length::Fill);

        if app.settings.visualizer_bars_enabled {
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
                        frame_w,
                        viz_h,
                    )
                    .with_config(
                        app.settings.visualizer_style,
                        app.settings.visualizer_color_mode,
                        app.settings.visualizer_bar_count,
                        app.settings.visualizer_sensitivity,
                        app.settings.visualizer_peak_caps,
                    )
                    .animated(anim_on)
                    .view(),
                )
                .width(Length::Fixed(frame_w))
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
        let placeholder_side = (avail_stage_h * 0.85).clamp(220.0, 340.0);
        column![
            container(icons::music_note(68.0, Color::from_rgba(1.0, 1.0, 1.0, 0.16)))
                .width(placeholder_side)
                .height(placeholder_side)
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
        .width(Length::Fill)
        .into()
    };

    // ---- RIGHT COLUMN: Single-indicator Segmented Pill Tab Bar (QUEUE | LYRICS | SIMILAR) ----
    let m3_prim = pal.m3.primary;
    let m3_sc = pal.m3.secondary_container;

    let tab_icon_col = |tab: NowPlayingTab| {
        if app.np_tab == tab {
            pal.m3.on_primary_container
        } else {
            Color::from_rgba(1.0, 1.0, 1.0, 0.60)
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
                s.lyrics,
                icons::mic(13.5, tab_icon_col(NowPlayingTab::Lyrics)),
                pal,
            ),
            np_tab_btn(
                app.np_tab == NowPlayingTab::Related,
                NowPlayingTab::Related,
                if app.settings.language == AppLanguage::Czech {
                    "Podobné"
                } else {
                    "Similar"
                },
                icons::radio(14.0, tab_icon_col(NowPlayingTab::Related)),
                pal,
            ),
        ]
        .spacing(2)
        .width(Length::Fill),
    )
    .padding(3)
    .width(Length::Fill)
    .style(move |_| container::Style {
        background: Some(Background::Color(Color::from_rgba(
            m3_sc.r * 0.45,
            m3_sc.g * 0.45,
            m3_sc.b * 0.45,
            0.54,
        ))),
        border: Border {
            color: Color::from_rgba(m3_prim.r, m3_prim.g, m3_prim.b, 0.14),
            width: 1.0,
            radius: Radius::from(22.0),
        },
        ..Default::default()
    });

    // Single crisp sliding pill indicator layered behind transparent tab buttons (no double line).
    let tab_header = stack![
        container(
            SlidingPill {
                pos: app.anim.np_tab_pos,
                count: 3,
                fill: Color::from_rgba(
                    pal.m3.primary_container.r,
                    pal.m3.primary_container.g,
                    pal.m3.primary_container.b,
                    0.82,
                ),
                border: Color::from_rgba(m3_prim.r, m3_prim.g, m3_prim.b, 0.32),
            }
            .view(),
        )
        .padding(3)
        .width(Length::Fill),
        tab_bar,
    ]
    .width(Length::Fill);

    let tab_body: Element<'_, Message> = match app.np_tab {
        NowPlayingTab::UpNext => up_next_tab(app),
        NowPlayingTab::Lyrics => lyrics_tab(app),
        NowPlayingTab::Related => related_tab(app),
    };

    let right_col = column![tab_header, space::vertical().height(6), tab_body]
        .spacing(4)
        .width(Length::Fill)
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

    let eased = if anim_on {
        app.anim.eased_np_open()
    } else {
        app.anim.now_playing_target
    };
    let slide_px = if anim_on {
        app.settings.motion_preset.slide_px()
    } else {
        0.0
    };
    let top_offset = (1.0 - eased) * slide_px;
    let fade_cover_a = if anim_on {
        (1.0 - eased).powi(2) * 0.65
    } else {
        0.0
    };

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

    let scrim_bg = theme::scrim_bg(0.38, 0.78);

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
        .animated(anim_on)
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

    container(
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
                    background: Some(Background::Color(Color::from_rgba(
                        0.04,
                        0.04,
                        0.06,
                        fade_cover_a,
                    ))),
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
    .into()
}

fn track_matches_query(track: &Track, query_lower: &str) -> bool {
    if query_lower.is_empty() {
        return true;
    }
    track.title.to_lowercase().contains(query_lower)
        || track.artist_display().to_lowercase().contains(query_lower)
        || track
            .album
            .as_ref()
            .map(|a| a.name.to_lowercase().contains(query_lower))
            .unwrap_or(false)
}

fn up_next_tab(app: &App) -> Element<'_, Message> {
    let pal = app.palette();
    let s = i18n::tr(app.settings.language);
    let is_cs = app.settings.language == AppLanguage::Czech;
    let ctx_name = app
        .queue
        .context_label
        .as_deref()
        .unwrap_or(if is_cs { "Automatické přehrávání" } else { "Autoplay Mix" });

    let query_lower = app.queue_filter_text.trim().to_lowercase();
    let total_upcoming = app.queue.priority_queue.len() + app.queue.context_queue.len();
    let rem_ms = app.queue_remaining_duration_ms();
    let eta_label = if rem_ms > 0 {
        format!(
            "{} • {} {}",
            i18n::tracks_label(app.settings.language, total_upcoming),
            format_duration_ms(rem_ms),
            if is_cs { "zbývá" } else { "left" }
        )
    } else {
        i18n::tracks_label(app.settings.language, total_upcoming)
    };

    let m3_prim = pal.m3.primary;
    let m3_pc = pal.m3.primary_container;
    let m3_on_pc = pal.m3.on_primary_container;

    let clear_all_btn: Element<'_, Message> = if total_upcoming > 0 {
        button(
            text(if is_cs { "Vymazat vše" } else { "Clear All" })
                .size(11.5)
                .font(theme::font_medium())
                .color(TEXT_SECONDARY),
        )
        .on_press(Message::ClearFullQueue)
        .style(theme::secondary_button_style)
        .padding([6, 12])
        .into()
    } else {
        space::horizontal().width(0).into()
    };

    let header = column![
        row![
            column![
                text(s.playing_from.to_uppercase())
                    .size(10.5)
                    .font(theme::font_semibold())
                    .color(Color::from_rgba(m3_on_pc.r, m3_on_pc.g, m3_on_pc.b, 0.62)),
                text(ctx_name)
                    .size(15)
                    .wrapping(text::Wrapping::None)
                    .font(theme::font_bold())
                    .color(TEXT_PRIMARY),
            ]
            .spacing(1)
            .clip(true)
            .width(Length::Fill),
            clear_all_btn,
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
                        color: Color::from_rgba(m3_prim.r, m3_prim.g, m3_prim.b, 0.28),
                        width: 1.0,
                        radius: Radius::from(18.0),
                    },
                    ..Default::default()
                }
            })
            .padding([6, 14]),
        ]
        .spacing(8)
        .align_y(Alignment::Center),
        container(
            text(eta_label)
                .size(10.5)
                .wrapping(text::Wrapping::None)
                .font(theme::font_mono())
                .color(m3_on_pc),
        )
        .padding([2, 8])
        .style(move |_| container::Style {
            background: Some(Background::Color(Color::from_rgba(
                m3_pc.r, m3_pc.g, m3_pc.b, 0.48,
            ))),
            border: Border {
                radius: Radius::from(9.0),
                ..Default::default()
            },
            ..Default::default()
        }),
    ]
    .spacing(6)
    .padding([6, 8]);

    // Real queue search/filter input (replaces fake modulo QueueFilterChip math).
    let filter_bar = container(
        row![
            icons::search(14.0, TEXT_MUTED),
            text_input(
                if is_cs {
                    "Filtrovat frontu podle názvu nebo interpreta…"
                } else {
                    "Filter queue by title or artist…"
                },
                &app.queue_filter_text,
            )
            .on_input(Message::QueueFilterTextChanged)
            .size(12.5)
            .font(theme::font_regular())
            .style(theme::inner_search_input_style)
            .padding([6, 4])
            .width(Length::Fill),
            if !app.queue_filter_text.is_empty() {
                Element::from(
                    button(icons::close(12.0, TEXT_SECONDARY))
                        .on_press(Message::QueueFilterTextChanged(String::new()))
                        .style(theme::ghost_button_style)
                        .padding([4, 6]),
                )
            } else {
                space::horizontal().width(0).into()
            },
        ]
        .spacing(6)
        .align_y(Alignment::Center),
    )
    .padding([2, 10])
    .width(Length::Fill)
    .style(|_| container::Style {
        background: Some(Background::Color(Color::from_rgba(1.0, 1.0, 1.0, 0.06))),
        border: Border {
            color: Color::from_rgba(1.0, 1.0, 1.0, 0.10),
            width: 1.0,
            radius: Radius::from(18.0),
        },
        ..Default::default()
    });

    let mut list = column![].spacing(2).padding(iced::Padding {
        top: 0.0,
        right: 14.0,
        bottom: 10.0,
        left: 0.0,
    });

    // Previously played tracks (hidden while actively filtering)
    if query_lower.is_empty() && !app.queue.history.is_empty() {
        let total_hist = app.queue.history.len();
        let start_idx = total_hist.saturating_sub(20);
        let shown_count = total_hist - start_idx;
        list = list.push(
            container(
                text(format!(
                    "{} ({})",
                    s.previously_played,
                    i18n::tracks_label(app.settings.language, shown_count)
                ))
                .size(10.5)
                .font(theme::font_semibold())
                .color(TEXT_MUTED),
            )
            .padding([6, 8]),
        );
        for idx in start_idx..total_hist {
            if let Some(t) = app.queue.history.get(idx) {
                list = list.push(queue_track_row(
                    app,
                    t,
                    false,
                    Some(Message::JumpToHistory(idx)),
                    None,
                ));
            }
        }
        list = list.push(rule::horizontal(1).style(theme::hairline_rule_style));
    }

    // Current track row — flush full width matching queue rows below, crisp white title
    if let Some(cur) = &app.queue.current {
        list = list.push(
            container(
                text(s.now_playing_label)
                    .size(10.5)
                    .font(theme::font_semibold())
                    .color(pal.m3.primary),
            )
            .padding([6, 8]),
        );
        list = list.push(queue_track_row(app, cur, true, None, None));
        list = list.push(rule::horizontal(1).style(theme::hairline_rule_style));
    }

    let mut matched_any = false;

    // Tier 1 Priority Queue ("Next in Queue")
    let matching_priority: Vec<(usize, &Track)> = app
        .queue
        .priority_queue
        .iter()
        .enumerate()
        .filter(|(_, t)| track_matches_query(t, &query_lower))
        .collect();
    if !matching_priority.is_empty() {
        matched_any = true;
        list = list.push(
            container(
                row![
                    text(format!(
                        "{} ({})",
                        s.next_in_queue,
                        matching_priority.len()
                    ))
                    .size(10.5)
                    .font(theme::font_semibold())
                    .color(TEXT_MUTED),
                    space::horizontal(),
                    button(
                        text(if is_cs { "Vymazat přidané" } else { "Clear Added" })
                            .size(10.5)
                            .font(theme::font_medium())
                            .color(TEXT_SECONDARY),
                    )
                    .on_press(Message::ClearPriorityQueue)
                    .style(theme::ghost_button_style)
                    .padding([2, 6]),
                ]
                .align_y(Alignment::Center),
            )
            .padding([8, 8]),
        );
        for (idx, t) in matching_priority {
            let controls: Element<'_, Message> = row![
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
            .spacing(1)
            .align_y(Alignment::Center)
            .into();
            list = list.push(queue_track_row(
                app,
                t,
                false,
                Some(Message::JumpToPriority(idx)),
                Some(controls),
            ));
        }
        list = list.push(rule::horizontal(1).style(theme::hairline_rule_style));
    }

    // Tier 2 Context Queue / Radio
    let matching_context: Vec<(usize, &Track)> = app
        .queue
        .context_queue
        .iter()
        .enumerate()
        .filter(|(_, t)| track_matches_query(t, &query_lower))
        .collect();
    if !matching_context.is_empty() {
        matched_any = true;
        for (idx, t) in matching_context {
            let remove_btn: Element<'_, Message> = button(icons::close(11.0, TEXT_MUTED))
                .on_press(Message::RemoveContext(idx))
                .style(theme::ghost_button_style)
                .padding([4, 4])
                .into();
            list = list.push(queue_track_row(
                app,
                t,
                false,
                Some(Message::JumpToContext(idx)),
                Some(remove_btn),
            ));
        }
    }

    if !query_lower.is_empty() && !matched_any {
        list = list.push(
            container(
                text(s.no_tracks_match)
                    .size(13)
                    .font(theme::font_medium())
                    .color(TEXT_MUTED),
            )
            .padding([16, 8]),
        );
    }

    column![
        header,
        container(filter_bar).padding([4, 8]),
        space::vertical().height(6),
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
    trailing_actions: Option<Element<'a, Message>>,
) -> Element<'a, Message> {
    let pal = app.palette();
    let is_playing = app.playback_state == PlaybackState::Playing;
    let anim_on = app.settings.animations_enabled;

    let thumb: Element<'a, Message> = if is_current && app.settings.visualizer_bars_enabled {
        let levels = app.eq_three_bands();
        container(
            EqBars::new(app.anim.phase, is_playing, Color::WHITE, 18.0)
                .with_levels(levels)
                .animated(anim_on)
                .view(),
        )
        .width(44)
        .height(44)
        .align_x(Alignment::Center)
        .align_y(Alignment::Center)
        .style(|_| container::Style {
            background: Some(Background::Color(Color::from_rgba(1.0, 1.0, 1.0, 0.12))),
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

    let dur_ms = if track.duration_ms > 0 {
        track.duration_ms
    } else if is_current {
        app.duration_ms
    } else {
        0
    };

    let mut inner = row![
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
                .color(if is_current {
                    Color::from_rgba(1.0, 1.0, 1.0, 0.80)
                } else {
                    TEXT_SECONDARY
                }),
        ]
        .spacing(2)
        .clip(true)
        .width(Length::Fill),
    ]
    .spacing(12)
    .align_y(Alignment::Center);

    if app.settings.show_track_durations && dur_ms > 0 {
        inner = inner.push(
            text(format_duration_ms(dur_ms))
                .size(11.5)
                .font(theme::font_mono())
                .color(Color::from_rgba(1.0, 1.0, 1.0, 0.66)),
        );
    }

    let bg_active = is_current;
    let accent = pal.m3.primary;
    let mut row_content = row![
        button(inner)
            .on_press_maybe(on_click)
            .style(move |_, status| {
                let bg = if bg_active {
                    Some(Background::Color(Color::from_rgba(
                        accent.r, accent.g, accent.b, 0.14,
                    )))
                } else if matches!(status, button::Status::Hovered) {
                    Some(Background::Color(Color::from_rgba(1.0, 1.0, 1.0, 0.06)))
                } else {
                    None
                };
                button::Style {
                    background: bg,
                    text_color: if bg_active { Color::WHITE } else { TEXT_PRIMARY },
                    border: Border {
                        color: if bg_active {
                            Color::from_rgba(accent.r, accent.g, accent.b, 0.28)
                        } else {
                            Color::TRANSPARENT
                        },
                        width: if bg_active { 1.0 } else { 0.0 },
                        radius: Radius::from(8.0),
                    },
                    ..Default::default()
                }
            })
            .padding([7, 8])
            .width(Length::Fill),
    ]
    .spacing(2)
    .align_y(Alignment::Center)
    .width(Length::Fill);

    if let Some(actions) = trailing_actions {
        row_content = row_content.push(actions);
    }

    mouse_area(container(row_content).width(Length::Fill))
        .on_right_press(Message::OpenContextMenu(ContextMenuTarget::Track(
            track.clone(),
        )))
        .into()
}

fn lyrics_tab(app: &App) -> Element<'_, Message> {
    let pal = app.palette();
    let s = i18n::tr(app.settings.language);
    let anim_on = app.settings.animations_enabled;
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
    let line_ease = if anim_on {
        app.anim.eased_lyric_transition()
    } else {
        1.0
    };
    let prev_active = app.anim.prev_active_lyric_idx;
    let offset_total = app.lyrics_offset_ms + app.settings.lyrics_global_offset_ms;

    let source_text = app
        .current_lyrics
        .as_ref()
        .map(|l| l.source.label())
        .unwrap_or(if app.lyrics_loading {
            s.loading_lyrics
        } else if app.queue.current.is_some() {
            s.no_lyrics_available
        } else {
            s.lyrics
        });

    let reset_label = "Reset";

    let source_hdr = row![
        container(
            text(source_text)
                .size(11)
                .wrapping(text::Wrapping::None)
                .font(theme::font_medium())
                .color(Color::from_rgba(m3_on_pc.r, m3_on_pc.g, m3_on_pc.b, 0.78)),
        )
        .width(Length::Fill)
        .clip(true),
        button(icons::refresh(13.0, TEXT_SECONDARY))
            .on_press(Message::RefetchLyrics)
            .style(theme::ghost_button_style)
            .padding([4, 6]),
        container(
            row![
                text(format!("{:+.2}s", offset_total as f32 / 1000.0))
                    .size(10.5)
                    .font(theme::font_mono())
                    .color(m3_on_pc),
                button(text("−").size(11).font(theme::font_bold()).color(TEXT_PRIMARY))
                    .on_press(Message::AdjustLyricsOffset(-250))
                    .style(theme::ghost_button_style)
                    .padding([2, 6]),
                button(
                    text(reset_label)
                        .size(10.5)
                        .font(theme::font_medium())
                        .color(TEXT_PRIMARY),
                )
                .on_press(Message::ResetLyricsOffset)
                .style(theme::ghost_button_style)
                .padding([2, 6]),
                button(text("+").size(11).font(theme::font_bold()).color(TEXT_PRIMARY))
                    .on_press(Message::AdjustLyricsOffset(250))
                    .style(theme::ghost_button_style)
                    .padding([2, 6]),
            ]
            .spacing(2)
            .align_y(Alignment::Center),
        )
        .padding([2, 8])
        .style(move |_| container::Style {
            background: Some(Background::Color(Color::from_rgba(
                m3_sc.r, m3_sc.g, m3_sc.b, 0.56,
            ))),
            border: Border {
                color: Color::from_rgba(m3_prim.r, m3_prim.g, m3_prim.b, 0.20),
                width: 1.0,
                radius: Radius::from(16.0),
            },
            ..Default::default()
        }),
    ]
    .spacing(6)
    .align_y(Alignment::Center)
    .padding([4, 6]);

    // P0 empty-state fix: distinguish "nothing playing" vs "track playing with no lyrics".
    let body: Element<'_, Message> = if app.queue.current.is_none() {
        container(
            column![
                icons::mic(34.0, Color::from_rgba(1.0, 1.0, 1.0, 0.30)),
                text(s.play_song_for_lyrics)
                    .size(14.5)
                    .font(theme::font_medium())
                    .align_x(Alignment::Center)
                    .color(TEXT_SECONDARY),
            ]
            .spacing(10)
            .align_x(Alignment::Center),
        )
        .width(Length::Fill)
        .height(Length::Fill)
        .align_x(Alignment::Center)
        .align_y(Alignment::Center)
        .into()
    } else if app.lyrics_loading && app.current_lyrics.is_none() {
        let mut skel = column![].spacing(16).padding([20, 14]);
        for w in [210.0, 270.0, 190.0, 250.0, 160.0, 230.0] {
            skel = skel.push(
                ShimmerBox::new(w, 22.0, 8.0, app.anim.phase)
                    .animated(anim_on)
                    .view(),
            );
        }
        container(skel)
            .width(Length::Fill)
            .height(Length::Fill)
            .into()
    } else if let Some(lyrics) = &app.current_lyrics {
        let half_vp = (app.lyrics_viewport_h * 0.5).max(200.0);
        let base_sz = app.settings.lyrics_font_size.clamp(16, 36);
        let dim_alpha = app.settings.lyrics_past_dim_opacity.clamp(0.15, 0.75);
        let adjusted_ms = app.position_ms as i64 + offset_total;
        let active_idx = lyrics.active_line_index(adjusted_ms);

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
            let dist = active_idx
                .map(|a| (i as isize - a as isize).unsigned_abs())
                .unwrap_or(99);

            // Smooth alpha/glow spotlight without wild font-size/weight reflow jumps.
            let base_alpha = if !lyrics.is_synced {
                0.92
            } else if dist == 1 {
                if is_past {
                    (dim_alpha + 0.16).min(0.74)
                } else {
                    0.78
                }
            } else if dist == 2 {
                if is_past { dim_alpha } else { 0.56 }
            } else if is_past {
                (dim_alpha * 0.78).max(0.26)
            } else {
                0.42
            };
            let color = if !lyrics.is_synced {
                Color::from_rgba(m3_on_pc.r, m3_on_pc.g, m3_on_pc.b, 0.92)
            } else {
                let a = base_alpha + (1.0 - base_alpha) * active_strength;
                Color::from_rgba(1.0, 1.0, 1.0, a.clamp(0.26, 1.0))
            };

            let label_str = if app.settings.lyrics_show_timestamps && lyrics.is_synced {
                format!("[{}]  {}", format_duration_ms(line.start_ms), line.text)
            } else {
                line.text.clone()
            };

            let is_instrumental = line.text.trim() == "♪" || line.text.trim().is_empty();
            // Steady consistent font size keeps line wrapping stable during crossfades!
            let line_sz = base_sz as f32;
            let seek_target = (line.start_ms as i64 - offset_total).max(0) as u64;

            let el: Element<'_, Message> = if lyrics.is_synced {
                button(
                    text(label_str)
                        .size(line_sz)
                        .font(theme::font_semibold())
                        .align_x(text_align)
                        .width(if is_instrumental {
                            Length::Shrink
                        } else {
                            Length::Fill
                        })
                        .color(color),
                )
                .on_press(Message::SeekMs(seek_target))
                .style(move |_, status| {
                    let bg = if active_strength > 0.01 {
                        Some(Background::Color(Color::from_rgba(
                            m3_pc.r,
                            m3_pc.g,
                            m3_pc.b,
                            0.52 * active_strength,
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
                                    0.28 * active_strength,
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
                        .size(base_sz.saturating_sub(3) as f32)
                        .font(theme::font_medium())
                        .align_x(text_align)
                        .width(Length::Fill)
                        .color(color),
                )
                .padding([3, 14])
                .into()
            };

            lines_col = lines_col.push(el);
        }

        lines_col = lines_col.push(space::vertical().height(Length::Fixed(half_vp)));

        let scroll_view = smooth_v(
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
        );

        let sync_chip: Element<'_, Message> = if lyrics.is_synced && app.lyrics_manual_scroll {
            container(
                button(
                    row![
                        icons::arrow_down(12.0, theme::on_color(m3_prim)),
                        text(s.sync_to_playing)
                            .size(11.5)
                            .font(theme::font_semibold())
                            .color(theme::on_color(m3_prim)),
                    ]
                    .spacing(5)
                    .align_y(Alignment::Center),
                )
                .on_press(Message::JumpToCurrentLyric)
                .style(theme::pill_button_style(true, m3_prim))
                .padding([6, 12]),
            )
            .width(Length::Fill)
            .height(Length::Fill)
            .padding([12, 16])
            .align_x(Alignment::Center)
            .align_y(Alignment::End)
            .into()
        } else {
            space::horizontal().width(0).into()
        };

        stack![scroll_view, sync_chip]
            .width(Length::Fill)
            .height(Length::Fill)
            .into()
    } else {
        // Song IS playing, but no lyrics were found — honest empty state + RefetchLyrics button.
        container(
            column![
                icons::mic(34.0, Color::from_rgba(1.0, 1.0, 1.0, 0.30)),
                text(s.no_lyrics_available)
                    .size(15.5)
                    .font(theme::font_semibold())
                    .color(TEXT_PRIMARY),
                button(
                    row![
                        icons::refresh(13.0, TEXT_PRIMARY),
                        text(s.retry)
                            .size(12)
                            .font(theme::font_medium())
                            .color(TEXT_PRIMARY),
                    ]
                    .spacing(6)
                    .align_y(Alignment::Center),
                )
                .on_press(Message::RefetchLyrics)
                .style(theme::secondary_button_style)
                .padding([7, 14]),
            ]
            .spacing(12)
            .align_x(Alignment::Center),
        )
        .width(Length::Fill)
        .height(Length::Fill)
        .align_x(Alignment::Center)
        .align_y(Alignment::Center)
        .into()
    };

    column![source_hdr, body]
        .spacing(4)
        .height(Length::Fill)
        .into()
}

fn related_tab(app: &App) -> Element<'_, Message> {
    let pal = app.palette();
    let s = i18n::tr(app.settings.language);
    let is_cs = app.settings.language == AppLanguage::Czech;
    let anim_on = app.settings.animations_enabled;
    let m3_prim = pal.m3.primary;
    let m3_pc = pal.m3.primary_container;
    let m3_on_pc = pal.m3.on_primary_container;

    // Never fall back to reversed context_queue — show honest empty/loading states only.
    let items: &[Track] = &app.related_tracks;

    let heading = app
        .queue
        .current
        .as_ref()
        .map(|t| {
            if is_cs {
                format!("Podobné jako {}", t.title)
            } else {
                format!("Similar to {}", t.title)
            }
        })
        .unwrap_or_else(|| {
            if is_cs {
                "Podobné skladby".into()
            } else {
                "Similar Tracks".into()
            }
        });

    let play_all_items = items.to_vec();
    let header = row![
        column![
            text(if is_cs {
                "DOPORUČENO PRO VÁS"
            } else {
                "RECOMMENDED FOR THIS TRACK"
            })
            .size(10.5)
            .font(theme::font_semibold())
            .color(Color::from_rgba(m3_on_pc.r, m3_on_pc.g, m3_on_pc.b, 0.62)),
            text(heading)
                .size(14.5)
                .wrapping(text::Wrapping::None)
                .font(theme::font_bold())
                .color(TEXT_PRIMARY),
        ]
        .spacing(2)
        .clip(true)
        .width(Length::Fill),
        button(
            row![
                icons::play(12.0, m3_on_pc),
                text(if is_cs { "Přehrát vše" } else { "Play All" })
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
            label: Some(if is_cs {
                "Podobné skladby".into()
            } else {
                "Similar Tracks".into()
            }),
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
    .spacing(8)
    .align_y(Alignment::Center)
    .padding([6, 8]);

    let body: Element<'_, Message> = if app.related_loading && items.is_empty() {
        let mut skel = column![].spacing(10).padding([8, 8]);
        for _ in 0..7 {
            skel = skel.push(
                row![
                    ShimmerBox::new(44.0, 44.0, 6.0, app.anim.phase)
                        .animated(anim_on)
                        .view(),
                    column![
                        ShimmerBox::new(190.0, 13.0, 5.0, app.anim.phase)
                            .animated(anim_on)
                            .view(),
                        ShimmerBox::new(130.0, 11.0, 5.0, app.anim.phase)
                            .animated(anim_on)
                            .view(),
                    ]
                    .spacing(6),
                ]
                .spacing(12)
                .align_y(Alignment::Center),
            );
        }
        container(skel).width(Length::Fill).height(Length::Fill).into()
    } else if items.is_empty() {
        let empty_msg = if app.queue.current.is_none() {
            if is_cs {
                "Pusťte skladbu pro načtení podobných doporučení."
            } else {
                "Start playing any song to load similar recommendations."
            }
        } else if is_cs {
            "Pro tuto skladbu nebyly nalezeny žádné podobné skladby."
        } else {
            "No similar tracks found for this song."
        };
        container(
            column![
                icons::radio(32.0, Color::from_rgba(1.0, 1.0, 1.0, 0.26)),
                text(empty_msg)
                    .size(13.5)
                    .align_x(Alignment::Center)
                    .color(TEXT_MUTED),
                text(s.no_results_found)
                    .size(11.5)
                    .color(Color::from_rgba(1.0, 1.0, 1.0, 0.35)),
            ]
            .spacing(8)
            .align_x(Alignment::Center),
        )
        .width(Length::Fill)
        .height(Length::Fill)
        .align_x(Alignment::Center)
        .align_y(Alignment::Center)
        .into()
    } else {
        let mut list = column![].spacing(3).padding(iced::Padding {
            top: 4.0,
            right: 14.0,
            bottom: 8.0,
            left: 0.0,
        });
        let ctx_label = if is_cs {
            "Podobné skladby".to_string()
        } else {
            "Similar Tracks".to_string()
        };
        let shared_tracks: std::sync::Arc<[Track]> = items.to_vec().into();
        for (idx, t) in items.iter().enumerate() {
            let more_btn: Element<'_, Message> = button(icons::more(15.0, TEXT_SECONDARY))
                .on_press(Message::OpenContextMenu(ContextMenuTarget::Track(
                    t.clone(),
                )))
                .style(theme::ghost_button_style)
                .padding([6, 6])
                .into();
            list = list.push(queue_track_row(
                app,
                t,
                false,
                Some(Message::PlayContextArc {
                    tracks: std::sync::Arc::clone(&shared_tracks),
                    start_index: idx,
                    label: Some(ctx_label.clone()),
                }),
                Some(more_btn),
            ));
        }
        smooth_v(
            scrollable(list)
                .style(theme::subtle_scrollable_style)
                .height(Length::Fill)
                .width(Length::Fill),
        )
    };

    column![header, space::vertical().height(6), body]
        .height(Length::Fill)
        .into()
}

/// Transparent tab button placed over `SlidingPill` (single unified active indicator).
fn np_tab_btn<'a>(
    active: bool,
    tab: NowPlayingTab,
    label: &'static str,
    icon_el: iced::widget::Svg<'a, iced::Theme>,
    pal: theme::Palette,
) -> Element<'a, Message> {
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
                        Color::from_rgba(1.0, 1.0, 1.0, 0.72)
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
        let bg = if !active && hovered {
            Some(Background::Color(Color::from_rgba(1.0, 1.0, 1.0, 0.08)))
        } else {
            None
        };
        button::Style {
            background: bg,
            text_color: if active { m3_on_pc } else { TEXT_SECONDARY },
            border: Border {
                radius: Radius::from(18.0),
                ..Default::default()
            },
            ..Default::default()
        }
    })
    .padding(0)
    .width(Length::Fill)
    .into()
}

/// Single sliding pill indicator backing `QUEUE | LYRICS | SIMILAR`.
struct SlidingPill {
    pos: f32,
    count: usize,
    fill: Color,
    border: Color,
}

impl SlidingPill {
    fn view(self) -> Element<'static, Message> {
        Canvas::new(self)
            .width(Length::Fill)
            .height(Length::Fixed(34.0))
            .into()
    }
}

impl canvas::Program<Message> for SlidingPill {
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
        let seg_w = bounds.width / self.count.max(1) as f32;
        let x = (self.pos * seg_w).clamp(0.0, (bounds.width - seg_w).max(0.0));
        let pill = Path::rounded_rectangle(
            Point::new(x + 1.0, 0.0),
            Size::new((seg_w - 2.0).max(4.0), bounds.height),
            18.0.into(),
        );
        frame.fill(&pill, self.fill);
        frame.stroke(
            &pill,
            canvas::Stroke::default().with_color(self.border).with_width(1.0),
        );
        vec![frame.into_geometry()]
    }
}

/// Distraction-free Zen / Karaoke Theater overlay: responsive hero cover or true 16:9 video,
/// outer bass-reactive glow halo, vertically centered stage across 960x620 → 2560x1440,
/// unclipped karaoke lyrics, circular Play/Pause button matching app chrome, and clean quick actions.
pub fn zen_view(app: &App) -> Element<'_, Message> {
    let pal = app.palette();
    let s = i18n::tr(app.settings.language);
    let is_cs = app.settings.language == AppLanguage::Czech;
    let anim_on = app.settings.animations_enabled;
    let is_playing = app.playback_state == PlaybackState::Playing;

    let win_w = app.window_width.max(960.0);
    let win_h = app.window_height.max(620.0);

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
            text(if is_cs {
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
            Color::from_rgba(1.0, 1.0, 1.0, 0.22)
        } else {
            Color::from_rgba(0.0, 0.0, 0.0, 0.48)
        })),
        text_color: TEXT_PRIMARY,
        border: Border {
            color: Color::from_rgba(1.0, 1.0, 1.0, 0.16),
            width: 1.0,
            radius: Radius::from(18.0),
        },
        ..Default::default()
    })
    .padding([7, 14]);

    let top_bar = row![
        container(
            text("ZEN THEATER")
                .size(11)
                .font(theme::font_semibold())
                .color(Color::from_rgba(1.0, 1.0, 1.0, 0.78)),
        )
        .padding([4, 10])
        .style(|_| container::Style {
            background: Some(Background::Color(Color::from_rgba(0.0, 0.0, 0.0, 0.34))),
            border: Border {
                color: Color::from_rgba(1.0, 1.0, 1.0, 0.12),
                width: 1.0,
                radius: Radius::from(12.0),
            },
            ..Default::default()
        }),
        space::horizontal(),
        exit_btn,
    ]
    .align_y(Alignment::Center)
    .padding([12, 22])
    .width(Length::Fill);

    // Responsive cover art (min(36vw, 40vh), ~196..460px) and TRUE 16:9 video (480x270 → 896x504)
    let zen_is_video = app
        .queue
        .current
        .as_ref()
        .map(|t| t.video_type == MusicVideoType::OmvVideo)
        .unwrap_or(false)
        && app.video_frame.is_some();

    let short_win = win_h < 720.0;
    let zen_viz_h = if app.settings.visualizer_bars_enabled {
        app.settings.visualizer_height.clamp(24, if short_win { 30 } else { 44 }) as f32
    } else {
        10.0
    };
    let zen_chrome_h = if short_win {
        // top bar (54) + title/artist (44) + lyrics (108) + seek (24) + controls (56) + gaps (44)
        330.0 + zen_viz_h
    } else {
        // top bar (60) + title/artist (50) + lyrics (128) + seek (24) + controls (58) + gaps (56)
        376.0 + zen_viz_h
    };
    let avail_art_h = (win_h - zen_chrome_h - 48.0).max(140.0);

    let (base_w, base_h) = if zen_is_video {
        let max_w = (win_w * 0.64).clamp(420.0, 896.0);
        let max_h = (win_h * 0.46).min(avail_art_h).clamp(180.0, 504.0);
        let w = max_w.min(max_h * (16.0 / 9.0));
        let h = w * (9.0 / 16.0);
        (w.round(), h.round())
    } else {
        let side = (win_w * 0.34).min(avail_art_h).clamp(140.0, 400.0);
        (side.round(), side.round())
    };

    let breathe_px = if app.settings.album_art_breathing && anim_on && is_playing && !zen_is_video {
        app.anim.breathe() * 8.0
    } else {
        0.0
    };
    let art_w = base_w + breathe_px;
    let art_h = base_h + breathe_px;

    // P0 BassAura fix: aura larger than artwork so it blooms visibly around every edge.
    let aura_pad_w = if short_win { 84.0 } else { 112.0 };
    let aura_pad_h = if short_win { 28.0 } else { 44.0 };
    let aura_tex_size = art_w.max(art_h) + aura_pad_w;
    let aura_w = base_w + aura_pad_w;
    let aura_h = base_h + aura_pad_h;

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
                container(icons::disc(64.0, Color::from_rgba(1.0, 1.0, 1.0, 0.22)))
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
            radius: Radius::from(16.0),
        },
        shadow: Shadow {
            color: Color::from_rgba(0.0, 0.0, 0.0, 0.60),
            offset: Vector::new(0.0, 18.0),
            blur_radius: 40.0,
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
                    (app.settings.bass_reactive_intensity * 1.15).min(1.0)
                } else {
                    0.28
                },
            )
            .animated(anim_on)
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

    // Unclipped karaoke lyric stage: handles Option<usize> (shows "♪" on instrumental intros!)
    // and drives outgoing line from prev_active_lyric_idx with zero reflow jump.
    let lyric_col: Element<'_, Message> = if let Some(lyrics) = &app.current_lyrics {
        let ease = if anim_on {
            app.anim.eased_lyric_transition()
        } else {
            1.0
        };
        let eff_pos = app.position_ms as i64
            + app.lyrics_offset_ms
            + app.settings.lyrics_global_offset_ms;

        let (prev_line, active_line, next_line, is_intro) =
            if lyrics.is_synced && !lyrics.lines.is_empty() {
                match lyrics.active_line_index(eff_pos) {
                    Some(idx) => {
                        let prev = app
                            .anim
                            .prev_active_lyric_idx
                            .filter(|&p| p != idx)
                            .and_then(|p| lyrics.lines.get(p))
                            .or_else(|| idx.checked_sub(1).and_then(|i| lyrics.lines.get(i)))
                            .map(|l| l.text.clone())
                            .unwrap_or_default();
                        let cur = lyrics
                            .lines
                            .get(idx)
                            .map(|l| l.text.clone())
                            .unwrap_or_default();
                        let nxt = lyrics
                            .lines
                            .get(idx + 1)
                            .map(|l| l.text.clone())
                            .unwrap_or_default();
                        (prev, cur, nxt, false)
                    }
                    None => (
                        String::new(),
                        "♪".to_string(),
                        lyrics
                            .lines
                            .first()
                            .map(|l| l.text.clone())
                            .unwrap_or_default(),
                        true,
                    ),
                }
            } else {
                (
                    String::new(),
                    lyrics
                        .lines
                        .first()
                        .map(|l| l.text.clone())
                        .unwrap_or_default(),
                    lyrics
                        .lines
                        .get(1)
                        .map(|l| l.text.clone())
                        .unwrap_or_default(),
                    false,
                )
            };

        let prev_alpha = (1.0 - ease) * 0.30 + 0.36;
        let active_alpha = if is_intro {
            0.78
        } else {
            0.60 + ease * 0.40
        };
        let next_alpha = 0.38 + ease * 0.20;
        let glow_alpha = if app.settings.lyrics_glow_enabled && !is_intro {
            0.05 + ease * 0.14
        } else {
            0.0
        };
        let active_sz = (win_h * 0.032).clamp(22.0, 30.0);

        container(
            column![
                text(if prev_line.is_empty() {
                    " ".to_string()
                } else {
                    prev_line
                })
                .size((active_sz - 6.0).max(15.0))
                .font(theme::font_medium())
                .align_x(Alignment::Center)
                .color(Color::from_rgba(1.0, 1.0, 1.0, prev_alpha)),
                container(
                    text(if active_line.is_empty() {
                        "♪".to_string()
                    } else {
                        active_line
                    })
                    .size(active_sz)
                    .font(theme::font_bold())
                    .align_x(Alignment::Center)
                    .color(Color::from_rgba(1.0, 1.0, 1.0, active_alpha)),
                )
                .padding([8, 22])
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
                text(if next_line.is_empty() {
                    " ".to_string()
                } else {
                    next_line
                })
                .size((active_sz - 6.0).max(15.0))
                .font(theme::font_medium())
                .align_x(Alignment::Center)
                .color(Color::from_rgba(1.0, 1.0, 1.0, next_alpha)),
            ]
            .spacing(6)
            .max_width((win_w * 0.72).clamp(520.0, 920.0))
            .align_x(Alignment::Center),
        )
        .padding([8, 18])
        .align_x(Alignment::Center)
        .align_y(Alignment::Center)
        .into()
    } else if app.queue.current.is_none() {
        container(
            text(s.play_song_for_lyrics)
                .size(14)
                .font(theme::font_medium())
                .color(Color::from_rgba(1.0, 1.0, 1.0, 0.56)),
        )
        .padding([10, 22])
        .into()
    } else if app.lyrics_loading {
        container(
            text(s.loading_lyrics)
                .size(14)
                .font(theme::font_medium())
                .color(Color::from_rgba(1.0, 1.0, 1.0, 0.62)),
        )
        .padding([10, 22])
        .into()
    } else {
        container(
            row![
                text(s.no_lyrics_available)
                    .size(14)
                    .font(theme::font_medium())
                    .color(Color::from_rgba(1.0, 1.0, 1.0, 0.58)),
                button(
                    row![
                        icons::refresh(12.5, TEXT_PRIMARY),
                        text(s.retry)
                            .size(11.5)
                            .font(theme::font_medium())
                            .color(TEXT_PRIMARY),
                    ]
                    .spacing(5)
                    .align_y(Alignment::Center),
                )
                .on_press(Message::RefetchLyrics)
                .style(theme::secondary_button_style)
                .padding([5, 11]),
            ]
            .spacing(12)
            .align_y(Alignment::Center),
        )
        .padding([10, 22])
        .into()
    };

    let viz_accent = match app.settings.visualizer_color_mode {
        rytm_core::VisualizerColorMode::AppAccent => pal.accent,
        _ => pal.m3.primary,
    };
    let strip_w = base_w.clamp(380.0, 640.0);
    let viz_el: Element<'_, Message> = if app.settings.visualizer_bars_enabled {
        container(
            SpectrumStrip::new(
                app.spectrum_bands,
                app.spectrum_peaks,
                viz_accent,
                is_playing,
                strip_w,
                zen_viz_h,
            )
            .with_config(
                app.settings.visualizer_style,
                app.settings.visualizer_color_mode,
                app.settings.visualizer_bar_count.max(24),
                app.settings.visualizer_sensitivity,
                app.settings.visualizer_peak_caps,
            )
            .animated(anim_on)
            .view(),
        )
        .width(Length::Fixed(strip_w))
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
                .font(theme::font_mono())
                .color(Color::from_rgba(1.0, 1.0, 1.0, 0.72)),
            crate::widgets::SeekBar::new(progress, pal.m3.primary, 16.0, Message::SeekRatio)
                .with_duration(if app.settings.show_seekbar_tooltip {
                    app.duration_ms
                } else {
                    0
                })
                .with_buffered(app.anim.buffer_display_ratio, app.anim.phase, is_playing)
                .animated(anim_on)
                .view(),
            text(format_duration_ms(app.duration_ms))
                .size(11.5)
                .font(theme::font_mono())
                .color(Color::from_rgba(1.0, 1.0, 1.0, 0.72)),
        ]
        .spacing(12)
        .align_y(Alignment::Center)
        .width(Length::Fill),
    )
    .width(Length::Fixed(strip_w));

    let play_fg = theme::on_color(Color::WHITE);
    let play_icon = if is_playing {
        icons::pause(22.0, play_fg)
    } else {
        icons::play(22.0, play_fg)
    };

    // Quick Zen actions: Like + Song/Video switch (when counterpart exists)
    let like_btn: Element<'_, Message> = if let Some(track) = &app.queue.current {
        let liked = app.is_track_liked(&track.video_id) || track.like_status == LikeStatus::Liked;
        button(
            container(if liked {
                icons::heart_filled(18.0, pal.accent)
            } else {
                icons::heart(18.0, TEXT_SECONDARY)
            })
            .width(Length::Fill)
            .height(Length::Fill)
            .align_x(Alignment::Center)
            .align_y(Alignment::Center),
        )
        .on_press(Message::ToggleLike(track.clone()))
        .style(theme::ghost_button_style)
        .width(38)
        .height(38)
        .padding(0)
        .into()
    } else {
        space::horizontal().width(38).into()
    };

    let mode_btn: Element<'_, Message> = if let Some(track) = &app.queue.current {
        if track.counterpart_video_id.is_some() {
            let label = if track.video_type == MusicVideoType::OmvVideo {
                s.song
            } else {
                s.video
            };
            button(
                row![
                    icons::mode_switch(14.0, TEXT_PRIMARY),
                    text(label)
                        .size(11.5)
                        .font(theme::font_medium())
                        .color(TEXT_PRIMARY),
                ]
                .spacing(5)
                .align_y(Alignment::Center),
            )
            .on_press(Message::SwitchSongVideoVariant)
            .style(theme::secondary_button_style)
            .padding([6, 12])
            .into()
        } else {
            space::horizontal().width(38).into()
        }
    } else {
        space::horizontal().width(38).into()
    };

    // Circular Play/Pause button matching the rest of the app (fixes squircle clash)
    let controls = row![
        like_btn,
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
        .style(move |_, status| {
            let bg = match status {
                button::Status::Hovered => Color::from_rgb(0.92, 0.92, 0.95),
                button::Status::Pressed => Color::from_rgb(0.84, 0.84, 0.88),
                _ => Color::WHITE,
            };
            button::Style {
                background: Some(Background::Color(bg)),
                text_color: play_fg,
                border: Border {
                    radius: Radius::from(theme::RAD_PILL),
                    ..Default::default()
                },
                shadow: Shadow {
                    color: Color::from_rgba(0.0, 0.0, 0.0, 0.38),
                    offset: Vector::new(0.0, 8.0),
                    blur_radius: 22.0,
                },
                ..Default::default()
            }
        })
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
        mode_btn,
    ]
    .spacing(16)
    .align_y(Alignment::Center);

    let center_stage = column![
        hero_art,
        column![
            text(title)
                .size(22)
                .font(theme::font_bold())
                .align_x(Alignment::Center)
                .color(TEXT_PRIMARY),
            text(artist)
                .size(13.5)
                .font(theme::font_medium())
                .align_x(Alignment::Center)
                .color(Color::from_rgba(1.0, 1.0, 1.0, 0.72)),
        ]
        .spacing(2)
        .align_x(Alignment::Center),
        lyric_col,
        viz_el,
        seek,
        controls,
    ]
    .spacing(if short_win { 6 } else { 8 })
    .align_x(Alignment::Center)
    .padding([4, 24]);

    let est_zen_content_h = aura_h + (zen_chrome_h - 54.0);
    let zen_fits = est_zen_content_h <= (win_h - 56.0);
    let inner_stage: Element<'_, Message> = if zen_fits {
        container(center_stage)
            .width(Length::Fill)
            .height(Length::Fill)
            .align_x(Alignment::Center)
            .align_y(Alignment::Center)
            .into()
    } else {
        container(center_stage)
            .width(Length::Fill)
            .align_x(Alignment::Center)
            .align_y(Alignment::Center)
            .padding([8, 0])
            .into()
    };

    let foreground = column![
        top_bar,
        smooth_v(
            scrollable(inner_stage)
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
    .animated(anim_on)
    .view();

    let dark_scrim = container(space::horizontal())
        .width(Length::Fill)
        .height(Length::Fill)
        .style(|_| container::Style {
            background: Some(theme::scrim_bg(0.48, 0.78)),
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
