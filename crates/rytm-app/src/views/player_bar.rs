use crate::app::App;
use crate::i18n;
use crate::icons;
use crate::message::{ActivePopover, Message, NowPlayingTab, Route};
use crate::theme::{self, TEXT_MUTED, TEXT_PRIMARY, TEXT_SECONDARY};
use crate::widgets::SeekBar;
use iced::widget::{button, column, container, image, row, space, text};
use iced::{Alignment, Color, ContentFit, Element, Length};
use rytm_audio::PlaybackState;
use rytm_core::{LikeStatus, MusicVideoType, RepeatMode, format_duration_ms};

pub fn view(app: &App) -> Element<'_, Message> {
    let pal = app.palette();
    let s = i18n::tr(app.settings.language);
    let dur = app.duration_ms.max(1);
    let progress = (app.position_ms as f32 / dur as f32).clamp(0.0, 1.0);

    // ---- LEFT (FillPortion(1) — guaranteed symmetric with RIGHT!) ----
    let left_inner: Element<'_, Message> = if let Some(track) = &app.queue.current {
        let thumb: Element<'_, Message> = track
            .thumbnail_url
            .as_ref()
            .and_then(|u| app.art_cache.get(u))
            .map(|h| {
                image(h.clone())
                    .width(50)
                    .height(50)
                    .border_radius(pal.art_radius.min(8.0))
                    .content_fit(ContentFit::Cover)
                    .into()
            })
            .unwrap_or_else(|| {
                container(icons::music_note(18.0, TEXT_MUTED))
                    .width(50)
                    .height(50)
                    .align_x(Alignment::Center)
                    .align_y(Alignment::Center)
                    .style(theme::art_placeholder_style)
                    .into()
            });

        let info_btn = button(
            row![
                thumb,
                column![
                    text(theme::truncate_ellipsis(&track.title, 26))
                        .size(13)
                        .font(theme::font_semibold())
                        .wrapping(text::Wrapping::None)
                        .color(TEXT_PRIMARY),
                    text(theme::truncate_ellipsis(&track.artist_display(), 28))
                        .size(11.5)
                        .font(theme::font_regular())
                        .wrapping(text::Wrapping::None)
                        .color(TEXT_SECONDARY),
                ]
                .spacing(2)
                .clip(true),
            ]
            .spacing(12)
            .align_y(Alignment::Center),
        )
        .on_press(Message::ToggleNowPlaying)
        .style(theme::ghost_button_style)
        .padding([4, 6]);

        let liked = track.like_status == LikeStatus::Liked;
        let heart_sz = 17.0 + (app.anim.like_pulse_t * std::f32::consts::PI).sin().max(0.0) * 5.0;
        let like_btn = button(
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
        .padding(0);

        row![info_btn, like_btn, space::horizontal()]
            .spacing(4)
            .align_y(Alignment::Center)
            .width(Length::Fill)
            .into()
    } else {
        row![
            container(icons::music_note(18.0, TEXT_MUTED))
                .width(48)
                .height(48)
                .align_x(Alignment::Center)
                .align_y(Alignment::Center)
                .style(theme::art_placeholder_style),
            column![
                text(s.nothing_playing)
                    .size(13)
                    .font(theme::font_medium())
                    .color(TEXT_SECONDARY),
                text(s.pick_song).size(11).color(TEXT_MUTED),
            ]
            .spacing(2),
            space::horizontal(),
        ]
        .spacing(12)
        .align_y(Alignment::Center)
        .width(Length::Fill)
        .into()
    };

    let left = container(left_inner)
        .width(Length::FillPortion(1))
        .clip(true)
        .align_y(Alignment::Center);

    // ---- CENTER (Fixed 520px — ALWAYS dead-center horizontally because left == right!) ----
    let shuffle_btn = icon_ctrl(
        icons::shuffle(
            15.0,
            if app.queue.shuffle {
                pal.accent
            } else {
                TEXT_SECONDARY
            },
        ),
        Message::ToggleShuffle,
    );
    let prev_btn = icon_ctrl(icons::skip_back(16.0, TEXT_PRIMARY), Message::PrevTrack);

    let dark_fg = Color::from_rgb(0.05, 0.05, 0.06);
    let play_inner: Element<'_, Message> = match app.playback_state {
        PlaybackState::Playing => container(icons::pause(16.0, dark_fg))
            .width(Length::Fill)
            .height(Length::Fill)
            .align_x(Alignment::Center)
            .align_y(Alignment::Center)
            .into(),
        PlaybackState::Loading => container(text("• • •").size(10).font(theme::font_bold()).color(dark_fg))
            .width(Length::Fill)
            .height(Length::Fill)
            .align_x(Alignment::Center)
            .align_y(Alignment::Center)
            .into(),
        _ => container(icons::play(16.0, dark_fg))
            .width(Length::Fill)
            .height(Length::Fill)
            .align_x(Alignment::Center)
            .align_y(Alignment::Center)
            .into(),
    };

    let play_sz = 36.0 + (app.anim.play_pulse_t * std::f32::consts::PI).sin().max(0.0) * 4.5;
    let play_btn = container(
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
    .align_y(Alignment::Center);

    let next_btn = icon_ctrl(icons::skip_forward(16.0, TEXT_PRIMARY), Message::NextTrack);
    let repeat_icon = match app.queue.repeat {
        RepeatMode::Off => icons::repeat(15.0, TEXT_SECONDARY),
        RepeatMode::All => icons::repeat(15.0, pal.accent),
        RepeatMode::One => icons::repeat_one(15.0, pal.accent),
    };
    let repeat_btn = icon_ctrl(repeat_icon, Message::CycleRepeat);

    let center: Element<'_, Message> = if app.settings.full_width_top_progress {
        container(
            column![
                row![shuffle_btn, prev_btn, play_btn, next_btn, repeat_btn]
                    .spacing(14)
                    .align_y(Alignment::Center),
                text(format!(
                    "{}  /  {}",
                    format_duration_ms(app.position_ms),
                    format_duration_ms(app.duration_ms)
                ))
                .size(11)
                .font(theme::font_medium())
                .color(TEXT_MUTED),
            ]
            .spacing(2)
            .align_x(Alignment::Center),
        )
        .width(Length::FillPortion(2))
        .max_width(520.0)
        .align_x(Alignment::Center)
        .into()
    } else {
        container(
            column![
                row![shuffle_btn, prev_btn, play_btn, next_btn, repeat_btn]
                    .spacing(12)
                    .align_y(Alignment::Center),
                row![
                    text(format_duration_ms(app.position_ms))
                        .size(11)
                        .font(theme::font_medium())
                        .color(TEXT_SECONDARY)
                        .align_x(Alignment::End)
                        .width(Length::Fixed(36.0)),
                    SeekBar::new(progress, Color::WHITE, 18.0, Message::SeekRatio)
                        .with_duration(if app.settings.show_seekbar_tooltip {
                            app.duration_ms
                        } else {
                            0
                        })
                        .with_buffered(
                            app.anim.buffer_display_ratio,
                            app.anim.phase,
                            app.playback_state == PlaybackState::Playing,
                        )
                        .view(),
                    text(format_duration_ms(app.duration_ms))
                        .size(11)
                        .font(theme::font_medium())
                        .color(TEXT_SECONDARY)
                        .width(Length::Fixed(36.0)),
                ]
                .spacing(8)
                .align_y(Alignment::Center)
                .width(Length::Fill),
            ]
            .spacing(4)
            .align_x(Alignment::Center),
        )
        .width(Length::FillPortion(2))
        .max_width(520.0)
        .align_x(Alignment::Center)
        .into()
    };

    // ---- RIGHT (FillPortion(1) — symmetric with LEFT!) ----
    let mut right_row = row![space::horizontal()]
        .spacing(2)
        .align_y(Alignment::Center)
        .width(Length::Fill);

    if let Some(track) = &app.queue.current {
        if track.counterpart_video_id.is_some() {
            let label = if track.video_type == MusicVideoType::OmvVideo {
                s.video
            } else {
                s.song
            };
            right_row = right_row.push(
                button(text(label).size(11).font(theme::font_medium()).color(TEXT_PRIMARY))
                    .on_press(Message::SwitchSongVideoVariant)
                    .style(theme::pill_button_style(false, pal.accent))
                    .padding([4, 10]),
            );
        }
    }

    if app.settings.show_btn_sleep {
        let sleep_btn: Element<'_, Message> =
            if let Some(lbl) = app.sleep_timer_remaining_label() {
                button(
                    row![
                        icons::moon(14.0, pal.accent),
                        text(lbl).size(11).font(theme::font_medium()).color(pal.accent),
                    ]
                    .spacing(4)
                    .align_y(Alignment::Center),
                )
                .on_press(Message::SetPopover(if app.popover == ActivePopover::SleepTimer {
                    ActivePopover::None
                } else {
                    ActivePopover::SleepTimer
                }))
                .style(theme::ghost_button_style)
                .padding([4, 8])
                .into()
            } else {
                icon_ctrl(
                    icons::moon(15.0, TEXT_SECONDARY),
                    Message::SetPopover(if app.popover == ActivePopover::SleepTimer {
                        ActivePopover::None
                    } else {
                        ActivePopover::SleepTimer
                    }),
                )
            };
        right_row = right_row.push(sleep_btn);
    }

    if app.settings.show_btn_eq {
        let eq_active =
            app.settings.eq.enabled || (app.settings.playback_speed - 1.0).abs() > 0.01;
        right_row = right_row.push(icon_ctrl(
            icons::sliders(15.0, if eq_active { pal.accent } else { TEXT_SECONDARY }),
            Message::SetPopover(if app.popover == ActivePopover::AudioDsp {
                ActivePopover::None
            } else {
                ActivePopover::AudioDsp
            }),
        ));
    }

    if app.settings.show_btn_lyrics {
        let on_full = !app.now_playing_open && app.route == Route::LyricsFull;
        let active = (app.now_playing_open && app.np_tab == NowPlayingTab::Lyrics) || on_full;
        right_row = right_row.push(icon_ctrl(
            icons::mic(15.0, if active { pal.accent } else { TEXT_SECONDARY }),
            if on_full {
                Message::NavBack
            } else {
                Message::OpenNowPlayingTab(NowPlayingTab::Lyrics)
            },
        ));
    }

    if app.settings.show_btn_queue {
        let active = app.now_playing_open && app.np_tab == NowPlayingTab::UpNext;
        right_row = right_row.push(icon_ctrl(
            icons::queue(16.0, if active { pal.accent } else { TEXT_SECONDARY }),
            Message::OpenNowPlayingTab(NowPlayingTab::UpNext),
        ));
    }

    let vol_icon = if app.settings.muted || app.settings.volume <= 0.01 {
        icons::volume_mute(15.0, TEXT_MUTED)
    } else if app.settings.volume < 0.5 {
        icons::volume_low(15.0, TEXT_SECONDARY)
    } else {
        icons::volume_high(15.0, TEXT_SECONDARY)
    };
    right_row = right_row
        .push(icon_ctrl(vol_icon, Message::ToggleMute))
        .push(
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
                .view(),
            )
            .width(Length::Fixed(64.0)),
        );

    if app.settings.show_btn_mini {
        right_row = right_row.push(icon_ctrl(
            icons::mini_player(
                15.0,
                if app.mini_window_id.is_some() {
                    pal.accent
                } else {
                    TEXT_SECONDARY
                },
            ),
            Message::ToggleMiniPlayer,
        ));
    }

    right_row = right_row.push(icon_ctrl(
        if app.now_playing_open {
            icons::arrow_down(16.0, pal.accent)
        } else {
            icons::arrow_up(16.0, TEXT_SECONDARY)
        },
        Message::ToggleNowPlaying,
    ));

    let right = container(right_row)
        .width(Length::FillPortion(1))
        .clip(true)
        .align_y(Alignment::Center);

    let bar_row = container(
        row![left, center, right]
            .spacing(10)
            .align_y(Alignment::Center)
            .padding([8, 16]),
    )
    .width(Length::Fill)
    .height(Length::Fixed(78.0));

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
            app.playback_state == PlaybackState::Playing,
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
        .view();
        if app.settings.full_width_top_progress {
            column![
                SeekBar::new(progress, pal.accent, 6.0, Message::SeekRatio)
                    .with_buffered(
                        app.anim.buffer_display_ratio,
                        app.anim.phase,
                        app.playback_state == PlaybackState::Playing,
                    )
                    .view(),
                container(mini_viz).width(Length::Fill).align_x(Alignment::Center),
                bar_row,
            ]
            .into()
        } else {
            column![
                container(mini_viz).width(Length::Fill).align_x(Alignment::Center),
                bar_row,
            ]
            .into()
        }
    } else if app.settings.full_width_top_progress {
        column![
            SeekBar::new(progress, pal.accent, 6.0, Message::SeekRatio)
                .with_buffered(
                    app.anim.buffer_display_ratio,
                    app.anim.phase,
                    app.playback_state == PlaybackState::Playing,
                )
                .view(),
            bar_row,
        ]
        .into()
    } else {
        bar_row.into()
    };

    container(content)
        .style(theme::player_bar_style(pal))
        .width(Length::Fill)
        .into()
}

fn icon_ctrl<'a>(svg_el: iced::widget::Svg<'a, iced::Theme>, msg: Message) -> Element<'a, Message> {
    button(
        container(svg_el)
            .width(27)
            .height(27)
            .align_x(Alignment::Center)
            .align_y(Alignment::Center),
    )
    .on_press(msg)
    .style(theme::ghost_button_style)
    .padding(0)
    .into()
}
