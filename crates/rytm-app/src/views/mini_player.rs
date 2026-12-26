use crate::app::App;
use crate::icons;
use crate::message::Message;
use crate::theme::{self, TEXT_MUTED, TEXT_PRIMARY, TEXT_SECONDARY};
use crate::widgets::{MeshBackdrop, SeekBar, SpectrumStrip};
use iced::border::Radius;
use iced::gradient::Linear;
use iced::widget::{button, column, container, image, mouse_area, row, space, stack, text};
use iced::{Alignment, Background, Border, Color, ContentFit, Element, Gradient, Length, Radians, window};
use rytm_audio::PlaybackState;
use rytm_core::{LikeStatus, MiniPlayerMode};

/// Upgraded floating Mini-Player window with blurred album-art background, live mini FFT strip,
/// and 3 instant modes: `Compact`, `Expanded` (with synced lyrics), and `LyricPill`.
pub fn view<'a>(app: &'a App, mini_id: window::Id) -> Element<'a, Message> {
    let pal = app.palette();
    let mode = app.settings.mini_player_mode;
    let is_playing = app.playback_state == PlaybackState::Playing;
    let progress = (app.position_ms as f32 / app.duration_ms.max(1) as f32).clamp(0.0, 1.0);
    let (cur_lyric, next_lyric) = app.current_two_lyric_lines();

    let (title, artist, liked, art_handle) = if let Some(track) = &app.queue.current {
        let h = track.thumbnail_url.as_ref().and_then(|u| app.art_cache.get(u)).cloned();
        (
            track.title.clone(),
            track.artist_display(),
            track.like_status == LikeStatus::Liked,
            h,
        )
    } else {
        (
            "Rusty YouTube Music".into(),
            "Ready to play".into(),
            false,
            None,
        )
    };

    let blurred_handle = app
        .queue
        .current
        .as_ref()
        .and_then(|t| t.thumbnail_url.as_ref())
        .and_then(|u| app.art_blurred.get(u))
        .cloned();

    let make_thumb = |sz: f32, r: f32| -> Element<'a, Message> {
        if let Some(h) = art_handle.clone() {
            image(h)
                .width(sz)
                .height(sz)
                .border_radius(r)
                .content_fit(ContentFit::Cover)
                .into()
        } else {
            container(icons::music_note(sz * 0.34, TEXT_MUTED))
                .width(sz)
                .height(sz)
                .align_x(Alignment::Center)
                .align_y(Alignment::Center)
                .style(theme::art_placeholder_style)
                .into()
        }
    };

    let play_icon = if is_playing {
        icons::pause(13.0, Color::from_rgb(0.05, 0.05, 0.06))
    } else {
        icons::play(13.0, Color::from_rgb(0.05, 0.05, 0.06))
    };

    let mode_btn = button(
        container(icons::mode_switch(12.5, TEXT_SECONDARY))
            .width(24)
            .height(24)
            .align_x(Alignment::Center)
            .align_y(Alignment::Center),
    )
    .on_press(Message::CycleMiniPlayerMode)
    .style(theme::ghost_button_style)
    .padding(0);

    let close_btn = button(
        container(icons::close(11.0, TEXT_SECONDARY))
            .width(24)
            .height(24)
            .align_x(Alignment::Center)
            .align_y(Alignment::Center),
    )
    .on_press(Message::CloseMiniPlayer)
    .style(theme::ghost_button_style)
    .padding(0);

    let transport = |circle_sz: f32| {
        row![
            button(
                container(icons::skip_back(12.5, TEXT_PRIMARY))
                    .width(24)
                    .height(24)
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
            .style(theme::play_circle_button_style(pal.m3.primary))
            .width(circle_sz)
            .height(circle_sz)
            .padding(0),
            button(
                container(icons::skip_forward(12.5, TEXT_PRIMARY))
                    .width(24)
                    .height(24)
                    .align_x(Alignment::Center)
                    .align_y(Alignment::Center),
            )
            .on_press(Message::NextTrack)
            .style(theme::ghost_button_style)
            .padding(0),
        ]
        .spacing(4)
        .align_y(Alignment::Center)
    };

    let mini_viz = |w: f32, h: f32| -> Element<'a, Message> {
        if app.settings.visualizer_bars_enabled {
            SpectrumStrip::new(
                app.spectrum_bands,
                app.spectrum_peaks,
                pal.m3.primary,
                is_playing,
                w,
                h,
            )
            .with_config(
                app.settings.visualizer_style,
                app.settings.visualizer_color_mode,
                16,
                app.settings.visualizer_sensitivity,
                false,
            )
            .view()
        } else {
            space::horizontal().width(w).into()
        }
    };

    let foreground: Element<'a, Message> = match mode {
        MiniPlayerMode::LyricPill => {
            let lyric_text = if cur_lyric.trim().is_empty() {
                format!("{title} — {artist}")
            } else {
                cur_lyric
            };
            container(
                row![
                    mouse_area(make_thumb(44.0, 22.0)).on_press(Message::DragWindow(mini_id)),
                    transport(28.0),
                    mouse_area(
                        column![
                            text(theme::truncate_ellipsis(&lyric_text, 44))
                                .size(12.5)
                                .font(theme::font_semibold())
                                .color(TEXT_PRIMARY)
                                .wrapping(text::Wrapping::None),
                            text(theme::truncate_ellipsis(&format!("{title} • {artist}"), 48))
                                .size(10.0)
                                .color(Color::from_rgba(1.0, 1.0, 1.0, 0.56))
                                .wrapping(text::Wrapping::None),
                        ]
                        .spacing(1)
                        .clip(true)
                        .width(Length::Fill),
                    )
                    .on_press(Message::DragWindow(mini_id)),
                    mini_viz(68.0, 22.0),
                    mode_btn,
                    close_btn,
                ]
                .spacing(10)
                .align_y(Alignment::Center),
            )
            .padding([8, 12])
            .width(Length::Fill)
            .height(Length::Fill)
            .into()
        }
        MiniPlayerMode::Compact => {
            let mut ctrl = transport(28.0);
            if let Some(track) = &app.queue.current {
                ctrl = ctrl.push(
                    button(
                        container(if liked {
                            icons::heart_filled(13.0, pal.accent)
                        } else {
                            icons::heart(13.0, TEXT_SECONDARY)
                        })
                        .width(24)
                        .height(24)
                        .align_x(Alignment::Center)
                        .align_y(Alignment::Center),
                    )
                    .on_press(Message::ToggleLike(track.clone()))
                    .style(theme::ghost_button_style)
                    .padding(0),
                );
            }

            let top = row![
                mouse_area(make_thumb(64.0, 9.0)).on_press(Message::DragWindow(mini_id)),
                column![
                    row![
                        mouse_area(
                            column![
                                text(theme::truncate_ellipsis(&title, 28))
                                    .size(13)
                                    .font(theme::font_semibold())
                                    .wrapping(text::Wrapping::None)
                                    .color(TEXT_PRIMARY),
                                text(theme::truncate_ellipsis(&artist, 32))
                                    .size(11)
                                    .wrapping(text::Wrapping::None)
                                    .color(TEXT_SECONDARY),
                            ]
                            .spacing(1)
                            .clip(true)
                            .width(Length::Fill),
                        )
                        .on_press(Message::DragWindow(mini_id)),
                        mode_btn,
                        close_btn,
                    ]
                    .align_y(Alignment::Start),
                    row![ctrl, space::horizontal(), mini_viz(78.0, 22.0)]
                        .align_y(Alignment::Center),
                ]
                .spacing(6)
                .width(Length::Fill),
            ]
            .spacing(11)
            .align_y(Alignment::Center);

            container(
                column![
                    top,
                    SeekBar::new(progress, pal.m3.primary, 9.0, Message::SeekRatio)
                        .with_buffered(app.anim.buffer_display_ratio, app.anim.phase, is_playing)
                        .view(),
                ]
                .spacing(8),
            )
            .padding([11, 12])
            .width(Length::Fill)
            .height(Length::Fill)
            .into()
        }
        MiniPlayerMode::Expanded => {
            let mut ctrl = transport(30.0);
            if let Some(track) = &app.queue.current {
                ctrl = ctrl.push(
                    button(
                        container(if liked {
                            icons::heart_filled(14.0, pal.accent)
                        } else {
                            icons::heart(14.0, TEXT_SECONDARY)
                        })
                        .width(24)
                        .height(24)
                        .align_x(Alignment::Center)
                        .align_y(Alignment::Center),
                    )
                    .on_press(Message::ToggleLike(track.clone()))
                    .style(theme::ghost_button_style)
                    .padding(0),
                );
            }

            let top = row![
                mouse_area(make_thumb(72.0, 10.0)).on_press(Message::DragWindow(mini_id)),
                column![
                    row![
                        mouse_area(
                            column![
                                text(theme::truncate_ellipsis(&title, 26))
                                    .size(13.5)
                                    .font(theme::font_bold())
                                    .wrapping(text::Wrapping::None)
                                    .color(TEXT_PRIMARY),
                                text(theme::truncate_ellipsis(&artist, 30))
                                    .size(11.5)
                                    .wrapping(text::Wrapping::None)
                                    .color(Color::from_rgba(1.0, 1.0, 1.0, 0.72)),
                            ]
                            .spacing(1)
                            .clip(true)
                            .width(Length::Fill),
                        )
                        .on_press(Message::DragWindow(mini_id)),
                        mode_btn,
                        close_btn,
                    ]
                    .align_y(Alignment::Start),
                    row![ctrl, space::horizontal(), mini_viz(84.0, 24.0)]
                        .align_y(Alignment::Center),
                ]
                .spacing(8)
                .width(Length::Fill),
            ]
            .spacing(12)
            .align_y(Alignment::Center);

            let lyrics_box = container(
                column![
                    text(theme::truncate_ellipsis(
                        if cur_lyric.trim().is_empty() { "♪" } else { &cur_lyric },
                        44,
                    ))
                    .size(12.5)
                    .font(theme::font_semibold())
                    .wrapping(text::Wrapping::None)
                    .color(TEXT_PRIMARY),
                    text(theme::truncate_ellipsis(&next_lyric, 48))
                        .size(11)
                        .wrapping(text::Wrapping::None)
                        .color(Color::from_rgba(1.0, 1.0, 1.0, 0.50)),
                ]
                .spacing(2)
                .clip(true),
            )
            .width(Length::Fill)
            .padding([7, 10])
            .style(move |_| container::Style {
                background: Some(Background::Color(Color::from_rgba(0.0, 0.0, 0.0, 0.28))),
                border: Border {
                    color: Color::from_rgba(1.0, 1.0, 1.0, 0.07),
                    width: 1.0,
                    radius: Radius::from(8.0),
                },
                ..Default::default()
            });

            container(
                column![
                    top,
                    SeekBar::new(progress, pal.m3.primary, 10.0, Message::SeekRatio)
                        .with_buffered(app.anim.buffer_display_ratio, app.anim.phase, is_playing)
                        .view(),
                    lyrics_box,
                ]
                .spacing(8),
            )
            .padding(12)
            .width(Length::Fill)
            .height(Length::Fill)
            .into()
        }
    };

    let border_r = if mode == MiniPlayerMode::LyricPill {
        36.0
    } else {
        14.0
    };

    let c1 = Color::from_rgb(
        (pal.ambient.r * 0.45).clamp(0.06, 0.24),
        (pal.ambient.g * 0.45).clamp(0.06, 0.22),
        (pal.ambient.b * 0.45).clamp(0.08, 0.26),
    );
    let c2 = Color::from_rgb(0.05, 0.05, 0.07);

    let mesh = MeshBackdrop::new(
        pal.ambient,
        app.anim.mesh_phase,
        0.55,
        app.anim.bass_energy * 0.7,
    )
    .view();

    let scrim = container(space::horizontal())
        .width(Length::Fill)
        .height(Length::Fill)
        .style(|_| container::Style {
            background: Some(Background::Color(Color::from_rgba(0.03, 0.03, 0.05, 0.62))),
            ..Default::default()
        });

    let bg_layer: Element<'a, Message> = if let Some(h) = blurred_handle {
        image(h)
            .width(Length::Fill)
            .height(Length::Fill)
            .content_fit(ContentFit::Cover)
            .into()
    } else {
        container(space::horizontal())
            .width(Length::Fill)
            .height(Length::Fill)
            .into()
    };

    // Constant 4-slot stack so blurred art arrival never remounts foreground & always keeps scrim.
    let body: Element<'a, Message> = stack![bg_layer, mesh, scrim, foreground]
        .width(Length::Fill)
        .height(Length::Fill)
        .into();

    container(body)
        .width(Length::Fill)
        .height(Length::Fill)
        .clip(true)
        .style(move |_| container::Style {
            background: Some(Background::Gradient(Gradient::Linear(
                Linear::new(Radians(std::f32::consts::FRAC_PI_4 * 1.4))
                    .add_stop(0.0, c1)
                    .add_stop(1.0, c2),
            ))),
            border: Border {
                color: Color::from_rgba(1.0, 1.0, 1.0, 0.16),
                width: 1.0,
                radius: Radius::from(border_r),
            },
            ..Default::default()
        })
        .into()
}
