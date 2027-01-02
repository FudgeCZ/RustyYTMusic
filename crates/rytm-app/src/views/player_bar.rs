use crate::app::App;
use crate::i18n;
use crate::icons;
use crate::message::{ActivePopover, ContextMenuTarget, Message, NowPlayingTab, Route};
use crate::theme::{self, TEXT_MUTED, TEXT_PRIMARY, TEXT_SECONDARY};
use crate::widgets::{SeekBar, smooth_scroll};
use iced::border::Radius;
use iced::widget::{button, column, container, image, mouse_area, row, space, text, tooltip};
use iced::{Alignment, Background, Border, Color, ContentFit, Element, Length};
use rytm_audio::PlaybackState;
use rytm_core::{AppLanguage, LikeStatus, MusicVideoType, RepeatMode, format_duration_ms};
use std::time::Duration;

fn tip<'a>(
    content: impl Into<Element<'a, Message>>,
    label: impl Into<String>,
) -> Element<'a, Message> {
    tooltip(
        content,
        container(
            text(label.into())
                .size(11.5)
                .font(theme::font_medium())
                .color(TEXT_PRIMARY),
        )
        .padding([4, 9])
        .style(theme::popover_style),
        tooltip::Position::Top,
    )
    .gap(8.0)
    .delay(Duration::from_millis(420))
    .into()
}

pub fn view(app: &App) -> Element<'_, Message> {
    let pal = app.palette();
    let lang = app.settings.language;
    let is_cs = lang == AppLanguage::Czech;
    let s = i18n::tr(lang);
    let anim = app.settings.animations_enabled;
    let dur = app.duration_ms.max(1);
    let progress = (app.position_ms as f32 / dur as f32).clamp(0.0, 1.0);
    let is_playing = app.playback_state == PlaybackState::Playing;

    let narrow = app.window_width < 1120.0;
    let very_narrow = app.window_width < 980.0;

    // ---- LEFT ----
    let left_inner: Element<'_, Message> = if let Some(track) = &app.queue.current {
        let thumb_sz = if very_narrow { 44.0 } else { 50.0 };
        let thumb: Element<'_, Message> = track
            .thumbnail_url
            .as_ref()
            .and_then(|u| app.art_cache.get(u))
            .map(|h| {
                image(h.clone())
                    .width(thumb_sz)
                    .height(thumb_sz)
                    .border_radius(pal.art_radius.min(8.0))
                    .content_fit(ContentFit::Cover)
                    .into()
            })
            .unwrap_or_else(|| {
                container(icons::music_note(18.0, TEXT_MUTED))
                    .width(thumb_sz)
                    .height(thumb_sz)
                    .align_x(Alignment::Center)
                    .align_y(Alignment::Center)
                    .style(theme::art_placeholder_style)
                    .into()
            });

        let title_cap = if very_narrow { 18 } else if narrow { 22 } else { 28 };
        let artist_cap = if very_narrow { 20 } else if narrow { 24 } else { 30 };

        let info_btn = mouse_area(
            button(
                row![
                    thumb,
                    column![
                        text(theme::truncate_ellipsis(&track.title, title_cap))
                            .size(13)
                            .font(theme::font_semibold())
                            .wrapping(text::Wrapping::None)
                            .color(TEXT_PRIMARY),
                        text(theme::truncate_ellipsis(&track.artist_display(), artist_cap))
                            .size(11.5)
                            .font(theme::font_regular())
                            .wrapping(text::Wrapping::None)
                            .color(TEXT_SECONDARY),
                    ]
                    .spacing(2)
                    .clip(true)
                    .width(Length::Fill),
                ]
                .spacing(if narrow { 8 } else { 12 })
                .align_y(Alignment::Center),
            )
            .on_press(Message::ToggleNowPlaying)
            .style(theme::ghost_button_style)
            .padding([4, 6])
            .width(Length::Fill),
        )
        .on_right_press(Message::OpenContextMenu(ContextMenuTarget::Track(
            track.clone(),
        )));

        let liked = track.like_status == LikeStatus::Liked || app.is_track_liked(&track.video_id);
        let heart_sz =
            16.5 + (app.anim.like_pulse_t * std::f32::consts::PI).sin().max(0.0) * 4.5;
        let like_btn = tip(
            button(
                container(if liked {
                    icons::heart_filled(heart_sz, pal.accent)
                } else {
                    icons::heart(heart_sz, TEXT_SECONDARY)
                })
                .width(30)
                .height(30)
                .align_x(Alignment::Center)
                .align_y(Alignment::Center),
            )
            .on_press(Message::ToggleLike(track.clone()))
            .style(theme::ghost_button_style)
            .padding(0),
            if liked {
                if is_cs { "Odebrat z oblíbených (L)" } else { "Unlike (L)" }
            } else if is_cs {
                "Přidat do oblíbených (L)"
            } else {
                "Like (L)"
            },
        );

        row![
            container(info_btn).width(Length::Fill).clip(true),
            like_btn,
        ]
        .spacing(2)
        .align_y(Alignment::Center)
        .width(Length::Fill)
        .into()
    } else {
        row![
            container(icons::music_note(18.0, TEXT_MUTED))
                .width(46)
                .height(46)
                .align_x(Alignment::Center)
                .align_y(Alignment::Center)
                .style(theme::art_placeholder_style),
            column![
                text(s.nothing_playing)
                    .size(13)
                    .font(theme::font_medium())
                    .wrapping(text::Wrapping::None)
                    .color(TEXT_SECONDARY),
                text(s.pick_song)
                    .size(11)
                    .wrapping(text::Wrapping::None)
                    .color(TEXT_MUTED),
            ]
            .spacing(2)
            .clip(true),
            space::horizontal(),
        ]
        .spacing(10)
        .align_y(Alignment::Center)
        .width(Length::Fill)
        .into()
    };

    let left = container(left_inner)
        .width(Length::FillPortion(1))
        .clip(true)
        .align_y(Alignment::Center);

    // ---- CENTER ----
    let shuffle_btn = tip(
        icon_ctrl_dot(
            icons::shuffle(
                15.0,
                if app.queue.shuffle {
                    pal.accent
                } else {
                    TEXT_SECONDARY
                },
            ),
            Message::ToggleShuffle,
            app.queue.shuffle,
            pal.accent,
        ),
        if is_cs { "Náhodné přehrávání" } else { "Shuffle" },
    );
    let prev_btn = tip(
        icon_ctrl_dot(
            icons::skip_back(16.0, TEXT_PRIMARY),
            Message::PrevTrack,
            false,
            pal.accent,
        ),
        if is_cs { "Předchozí" } else { "Previous" },
    );

    let on_accent = theme::on_color(pal.accent);
    let play_inner: Element<'_, Message> = match app.playback_state {
        PlaybackState::Playing => container(icons::pause(16.0, on_accent))
            .width(Length::Fill)
            .height(Length::Fill)
            .align_x(Alignment::Center)
            .align_y(Alignment::Center)
            .into(),
        PlaybackState::Loading => container(
            text("• • •")
                .size(10)
                .font(theme::font_bold())
                .color(on_accent),
        )
        .width(Length::Fill)
        .height(Length::Fill)
        .align_x(Alignment::Center)
        .align_y(Alignment::Center)
        .into(),
        _ => container(icons::play(16.0, on_accent))
            .width(Length::Fill)
            .height(Length::Fill)
            .align_x(Alignment::Center)
            .align_y(Alignment::Center)
            .into(),
    };

    let play_sz = 36.0 + (app.anim.play_pulse_t * std::f32::consts::PI).sin().max(0.0) * 4.5;
    let play_btn = tip(
        container(
            button(play_inner)
                .on_press(Message::TogglePlayPause)
                .style(theme::play_circle_button_style(pal.accent))
                .width(play_sz)
                .height(play_sz)
                .padding(0),
        )
        .width(41)
        .height(41)
        .align_x(Alignment::Center)
        .align_y(Alignment::Center),
        if is_playing {
            if is_cs { "Pozastavit (Mezerník)" } else { "Pause (Space)" }
        } else if is_cs {
            "Přehrát (Mezerník)"
        } else {
            "Play (Space)"
        },
    );

    let next_btn = tip(
        icon_ctrl_dot(
            icons::skip_forward(16.0, TEXT_PRIMARY),
            Message::NextTrack,
            false,
            pal.accent,
        ),
        if is_cs { "Další" } else { "Next" },
    );
    let repeat_active = app.queue.repeat != RepeatMode::Off;
    let (repeat_icon, repeat_tip) = match app.queue.repeat {
        RepeatMode::Off => (
            icons::repeat(15.0, TEXT_SECONDARY),
            if is_cs { "Opakování: vypnuto" } else { "Repeat: off" },
        ),
        RepeatMode::All => (
            icons::repeat(15.0, pal.accent),
            if is_cs { "Opakování: vše" } else { "Repeat: all" },
        ),
        RepeatMode::One => (
            icons::repeat_one(15.0, pal.accent),
            if is_cs { "Opakování: jedna skladba" } else { "Repeat: one" },
        ),
    };
    let repeat_btn = tip(
        icon_ctrl_dot(repeat_icon, Message::CycleRepeat, repeat_active, pal.accent),
        repeat_tip,
    );

    let transport_spacing = if narrow { 8 } else { 12 };
    let transport_row = row![shuffle_btn, prev_btn, play_btn, next_btn, repeat_btn]
        .spacing(transport_spacing)
        .align_y(Alignment::Center);

    let center: Element<'_, Message> = if app.settings.full_width_top_progress {
        container(
            column![
                transport_row,
                text(format!(
                    "{}  /  {}",
                    format_duration_ms(app.position_ms),
                    format_duration_ms(app.duration_ms)
                ))
                .size(11)
                .font(theme::font_mono())
                .color(TEXT_MUTED),
            ]
            .spacing(1)
            .align_x(Alignment::Center),
        )
        .width(if narrow {
            Length::FillPortion(1)
        } else {
            Length::FillPortion(2)
        })
        .max_width(if narrow { 360.0 } else { 520.0 })
        .align_x(Alignment::Center)
        .into()
    } else {
        container(
            column![
                transport_row,
                row![
                    text(format_duration_ms(app.position_ms))
                        .size(11)
                        .font(theme::font_mono())
                        .color(TEXT_SECONDARY)
                        .align_x(Alignment::End)
                        .width(Length::Fixed(38.0)),
                    SeekBar::new(progress, Color::WHITE, 18.0, Message::SeekRatio)
                        .with_duration(if app.settings.show_seekbar_tooltip {
                            app.duration_ms
                        } else {
                            0
                        })
                        .with_buffered(
                            app.anim.buffer_display_ratio,
                            app.anim.phase,
                            is_playing,
                        )
                        .animated(anim)
                        .view(),
                    text(format_duration_ms(app.duration_ms))
                        .size(11)
                        .font(theme::font_mono())
                        .color(TEXT_SECONDARY)
                        .width(Length::Fixed(38.0)),
                ]
                .spacing(6)
                .align_y(Alignment::Center)
                .width(Length::Fill),
            ]
            .spacing(2)
            .align_x(Alignment::Center),
        )
        .width(if narrow {
            Length::FillPortion(1)
        } else {
            Length::FillPortion(2)
        })
        .max_width(if narrow { 360.0 } else { 520.0 })
        .align_x(Alignment::Center)
        .into()
    };

    // ---- RIGHT ----
    let mut right_row = row![]
        .spacing(if narrow { 1 } else { 2 })
        .align_y(Alignment::Center);
    if !narrow {
        right_row = right_row.push(space::horizontal());
    }

    if let Some(track) = &app.queue.current {
        if track.counterpart_video_id.is_some() {
            let label = if track.video_type == MusicVideoType::OmvVideo {
                s.video
            } else {
                s.song
            };
            let pill_el = button(
                text(label)
                    .size(10.5)
                    .font(theme::font_medium())
                    .color(TEXT_PRIMARY),
            )
            .on_press(Message::SwitchSongVideoVariant)
            .style(theme::pill_button_style(false, pal.accent))
            .padding(if narrow { [2, 5] } else { [3, 8] });
            right_row = right_row.push(tip(
                pill_el,
                if is_cs { "Přepnout skladba / video" } else { "Switch song / video" },
            ));
        }
    }

    if app.settings.show_btn_sleep {
        let sleep_open = app.popover == ActivePopover::SleepTimer;
        let sleep_label_opt = app.sleep_timer_remaining_label();
        let sleep_active = sleep_label_opt.is_some();
        let sleep_tip_text = match &sleep_label_opt {
            Some(lbl) => {
                if is_cs {
                    format!("Časovač vypnutí ({lbl})")
                } else {
                    format!("Sleep timer ({lbl})")
                }
            }
            None => {
                if is_cs {
                    "Časovač vypnutí".to_string()
                } else {
                    "Sleep timer".to_string()
                }
            }
        };
        let sleep_msg = Message::SetPopover(if sleep_open {
            ActivePopover::None
        } else {
            ActivePopover::SleepTimer
        });
        let sleep_btn: Element<'_, Message> = if let Some(lbl) = sleep_label_opt {
            if narrow {
                // Compact icon + active dot badge so narrow bar never clips!
                tip(
                    icon_ctrl_dot(icons::moon(15.0, pal.accent), sleep_msg, true, pal.accent),
                    sleep_tip_text,
                )
            } else {
                tip(
                    button(
                        column![
                            row![
                                icons::moon(14.0, pal.accent),
                                text(lbl)
                                    .size(10.5)
                                    .font(theme::font_mono())
                                    .wrapping(text::Wrapping::None)
                                    .color(pal.accent),
                            ]
                            .spacing(4)
                            .align_y(Alignment::Center),
                            dot_indicator(true, pal.accent),
                        ]
                        .spacing(1)
                        .align_x(Alignment::Center),
                    )
                    .on_press(sleep_msg)
                    .style(theme::ghost_button_style)
                    .padding([3, 6]),
                    sleep_tip_text,
                )
            }
        } else {
            tip(
                icon_ctrl_dot(
                    icons::moon(15.0, if sleep_open { pal.accent } else { TEXT_SECONDARY }),
                    sleep_msg,
                    sleep_active || sleep_open,
                    pal.accent,
                ),
                sleep_tip_text,
            )
        };
        right_row = right_row.push(sleep_btn);
    }

    if app.settings.show_btn_eq {
        let eq_active =
            app.settings.eq.enabled || (app.settings.playback_speed - 1.0).abs() > 0.01;
        let eq_open = app.popover == ActivePopover::AudioDsp;
        right_row = right_row.push(tip(
            icon_ctrl_dot(
                icons::sliders(
                    15.0,
                    if eq_active || eq_open {
                        pal.accent
                    } else {
                        TEXT_SECONDARY
                    },
                ),
                Message::SetPopover(if eq_open {
                    ActivePopover::None
                } else {
                    ActivePopover::AudioDsp
                }),
                eq_active,
                pal.accent,
            ),
            if is_cs { "Ekvalizér a zvuk" } else { "Audio DSP & EQ" },
        ));
    }

    if app.settings.show_btn_lyrics {
        let on_full = !app.now_playing_open && app.route == Route::LyricsFull;
        let active = (app.now_playing_open && app.np_tab == NowPlayingTab::Lyrics) || on_full;
        right_row = right_row.push(tip(
            icon_ctrl_dot(
                icons::mic(15.0, if active { pal.accent } else { TEXT_SECONDARY }),
                if on_full {
                    Message::NavBack
                } else {
                    Message::OpenNowPlayingTab(NowPlayingTab::Lyrics)
                },
                active,
                pal.accent,
            ),
            s.lyrics,
        ));
    }

    if app.settings.show_btn_queue {
        let active = app.now_playing_open && app.np_tab == NowPlayingTab::UpNext;
        right_row = right_row.push(tip(
            icon_ctrl_dot(
                icons::queue(16.0, if active { pal.accent } else { TEXT_SECONDARY }),
                Message::OpenNowPlayingTab(NowPlayingTab::UpNext),
                active,
                pal.accent,
            ),
            if is_cs { "Fronta přehrávání" } else { "Queue" },
        ));
    }

    let vol_icon = if app.settings.muted || app.settings.volume <= 0.01 {
        icons::volume_mute(15.0, TEXT_MUTED)
    } else if app.settings.volume < 0.5 {
        icons::volume_low(15.0, TEXT_SECONDARY)
    } else {
        icons::volume_high(15.0, TEXT_SECONDARY)
    };
    let vol_slider_w = if narrow { 52.0 } else { 86.0 };
    let vol_group = mouse_area(
        row![
            tip(
                icon_ctrl_dot(vol_icon, Message::ToggleMute, false, pal.accent),
                if app.settings.muted {
                    if is_cs { "Zapnout zvuk (M)" } else { "Unmute (M)" }
                } else if is_cs {
                    "Ztlumit (M)"
                } else {
                    "Mute (M)"
                },
            ),
            container(
                SeekBar::new(
                    if app.settings.muted {
                        0.0
                    } else {
                        app.settings.volume.clamp(0.0, 1.0)
                    },
                    TEXT_PRIMARY,
                    14.0,
                    Message::SetVolume,
                )
                .animated(anim)
                .view(),
            )
            .width(Length::Fixed(vol_slider_w)),
        ]
        .spacing(2)
        .align_y(Alignment::Center),
    )
    .on_scroll(|delta| Message::AdjustVolumeWheel(smooth_scroll::wheel_volume_delta(delta)));

    right_row = right_row.push(vol_group);

    if app.settings.show_btn_mini {
        let mini_active = app.mini_window_id.is_some();
        right_row = right_row.push(tip(
            icon_ctrl_dot(
                icons::mini_player(15.0, if mini_active { pal.accent } else { TEXT_SECONDARY }),
                Message::ToggleMiniPlayer,
                mini_active,
                pal.accent,
            ),
            if is_cs { "Mini přehrávač" } else { "Mini player" },
        ));
    }

    right_row = right_row.push(tip(
        icon_ctrl_dot(
            if app.now_playing_open {
                icons::arrow_down(16.0, pal.accent)
            } else {
                icons::arrow_up(16.0, TEXT_SECONDARY)
            },
            Message::ToggleNowPlaying,
            app.now_playing_open,
            pal.accent,
        ),
        if app.now_playing_open {
            if is_cs { "Sbalit přehrávač" } else { "Collapse now playing" }
        } else if is_cs {
            "Rozbalit přehrávač"
        } else {
            "Expand now playing"
        },
    ));

    let right = if narrow {
        container(right_row).width(Length::Shrink).align_y(Alignment::Center)
    } else {
        container(right_row.width(Length::Fill))
            .width(Length::FillPortion(1))
            .clip(true)
            .align_y(Alignment::Center)
    };

    let bar_row = container(
        row![left, center, right]
            .spacing(if narrow { 6 } else { 8 })
            .align_y(Alignment::Center)
            .padding([8, if narrow { 10 } else { 12 }]),
    )
    .width(Length::Fill)
    .height(Length::Fixed(78.0));

    let top_seek = || {
        SeekBar::new(progress, pal.accent, 6.0, Message::SeekRatio)
            .with_duration(if app.settings.show_seekbar_tooltip {
                app.duration_ms
            } else {
                0
            })
            .with_buffered(app.anim.buffer_display_ratio, app.anim.phase, is_playing)
            .animated(anim)
            .view()
    };

    let content: Element<'_, Message> = if app.settings.visualizer_show_in_player_bar
        && app.settings.visualizer_bars_enabled
    {
        let viz_accent = match app.settings.visualizer_color_mode {
            rytm_core::VisualizerColorMode::AppAccent => pal.accent,
            _ => pal.m3.primary,
        };
        let mini_viz = crate::widgets::SpectrumStrip::new(
            app.spectrum_bands,
            app.spectrum_peaks,
            viz_accent,
            is_playing,
            180.0,
            18.0,
        )
        .with_config(
            app.settings.visualizer_style,
            app.settings.visualizer_color_mode,
            app.settings.visualizer_bar_count.min(24),
            app.settings.visualizer_sensitivity,
            false,
        )
        .animated(anim)
        .view();
        if app.settings.full_width_top_progress {
            column![
                top_seek(),
                container(mini_viz)
                    .width(Length::Fill)
                    .align_x(Alignment::Center),
                bar_row,
            ]
            .into()
        } else {
            column![
                container(mini_viz)
                    .width(Length::Fill)
                    .align_x(Alignment::Center),
                bar_row,
            ]
            .into()
        }
    } else if app.settings.full_width_top_progress {
        column![top_seek(), bar_row].into()
    } else {
        bar_row.into()
    };

    container(content)
        .style(theme::player_bar_style(pal))
        .width(Length::Fill)
        .into()
}

fn dot_indicator<'a>(active: bool, color: Color) -> Element<'a, Message> {
    if active {
        container(space::horizontal())
            .width(Length::Fixed(3.5))
            .height(Length::Fixed(3.5))
            .style(move |_| container::Style {
                background: Some(Background::Color(color)),
                border: Border {
                    radius: Radius::from(2.0),
                    ..Default::default()
                },
                ..Default::default()
            })
            .into()
    } else {
        space::vertical().height(Length::Fixed(3.5)).into()
    }
}

fn icon_ctrl_dot<'a>(
    svg_el: iced::widget::Svg<'a, iced::Theme>,
    msg: Message,
    active: bool,
    dot_color: Color,
) -> Element<'a, Message> {
    button(
        column![
            container(svg_el)
                .width(24)
                .height(22)
                .align_x(Alignment::Center)
                .align_y(Alignment::Center),
            dot_indicator(active, dot_color),
        ]
        .spacing(1)
        .align_x(Alignment::Center),
    )
    .on_press(msg)
    .style(theme::ghost_button_style)
    .padding(0)
    .into()
}
