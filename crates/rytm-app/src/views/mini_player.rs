use crate::app::App;
use crate::icons;
use crate::message::Message;
use crate::theme::{self, TEXT_MUTED, TEXT_PRIMARY, TEXT_SECONDARY};
use crate::widgets::{MeshBackdrop, SeekBar, SpectrumStrip, smooth_scroll};
use iced::border::Radius;
use iced::gradient::Linear;
use iced::widget::{button, column, container, image, mouse_area, row, space, stack, text, tooltip};
use iced::{
    Alignment, Background, Border, Color, ContentFit, Element, Gradient, Length, Radians, window,
};
use rytm_audio::PlaybackState;
use rytm_core::{AppLanguage, LikeStatus, MiniPlayerMode};
use std::time::Duration;

fn mini_tip<'a>(
    content: impl Into<Element<'a, Message>>,
    label: &'static str,
) -> Element<'a, Message> {
    tooltip(
        content,
        container(
            text(label)
                .size(10.5)
                .font(theme::font_medium())
                .color(TEXT_PRIMARY),
        )
        .padding([3, 7])
        .style(theme::popover_style),
        tooltip::Position::Bottom,
    )
    .gap(5.0)
    .delay(Duration::from_millis(450))
    .into()
}

/// Upgraded floating Mini-Player window with blurred album-art background, live mini FFT strip,
/// always-on-top + restore-window + mute controls, progress in LyricPill, and drag-anywhere chrome.
pub fn view<'a>(app: &'a App, mini_id: window::Id) -> Element<'a, Message> {
    let pal = app.palette();
    let is_cs = app.settings.language == AppLanguage::Czech;
    let mode = app.settings.mini_player_mode;
    let anim = app.settings.animations_enabled;
    let is_playing = app.playback_state == PlaybackState::Playing;
    let progress = (app.position_ms as f32 / app.duration_ms.max(1) as f32).clamp(0.0, 1.0);
    let (cur_lyric, next_lyric) = app.current_two_lyric_lines();

    let (title, artist, liked, art_handle) = if let Some(track) = &app.queue.current {
        let h = track
            .thumbnail_url
            .as_ref()
            .and_then(|u| app.art_cache.get(u))
            .cloned();
        (
            track.title.clone(),
            track.artist_display(),
            track.like_status == LikeStatus::Liked || app.is_track_liked(&track.video_id),
            h,
        )
    } else {
        (
            "Rusty YouTube Music".into(),
            if is_cs {
                "Připraveno k přehrávání".into()
            } else {
                "Ready to play".into()
            },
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

    let on_play_bg = theme::on_color(pal.m3.primary);
    let play_icon = if is_playing {
        icons::pause(13.0, on_play_bg)
    } else {
        icons::play(13.0, on_play_bg)
    };

    let mini_icon_btn = |svg_el: iced::widget::Svg<'a, iced::Theme>, msg: Message, lbl: &'static str| {
        mini_tip(
            button(
                container(svg_el)
                    .width(22)
                    .height(22)
                    .align_x(Alignment::Center)
                    .align_y(Alignment::Center),
            )
            .on_press(msg)
            .style(theme::ghost_button_style)
            .padding(0),
            lbl,
        )
    };

    let vol_icon = if app.settings.muted || app.settings.volume <= 0.01 {
        icons::volume_mute(12.0, TEXT_MUTED)
    } else if app.settings.volume < 0.5 {
        icons::volume_low(12.0, TEXT_SECONDARY)
    } else {
        icons::volume_high(12.0, TEXT_SECONDARY)
    };
    let mute_btn = mouse_area(mini_icon_btn(
        vol_icon,
        Message::ToggleMute,
        if app.settings.muted {
            if is_cs { "Zapnout zvuk" } else { "Unmute" }
        } else if is_cs {
            "Ztlumit"
        } else {
            "Mute"
        },
    ))
    .on_scroll(|delta| Message::AdjustVolumeWheel(smooth_scroll::wheel_volume_delta(delta)));

    let pin_btn = mini_icon_btn(
        icons::pin(
            11.5,
            if app.settings.mini_always_on_top {
                pal.accent
            } else {
                TEXT_SECONDARY
            },
        ),
        Message::MiniWindowAlwaysOnTop(!app.settings.mini_always_on_top),
        if is_cs { "Vždy nahoře" } else { "Always on top" },
    );

    let restore_btn = mini_icon_btn(
        icons::restore_window(11.5, TEXT_SECONDARY),
        Message::ToggleRestoreMainWindow,
        if is_cs { "Hlavní okno" } else { "Restore main window" },
    );

    let mode_btn = mini_icon_btn(
        icons::mode_switch(12.0, TEXT_SECONDARY),
        Message::CycleMiniPlayerMode,
        if is_cs { "Změnit režim" } else { "Switch mode" },
    );

    let close_btn = mini_icon_btn(
        icons::close(11.0, TEXT_SECONDARY),
        Message::CloseMiniPlayer,
        if is_cs { "Zavřít" } else { "Close" },
    );

    let transport = |circle_sz: f32| {
        row![
            button(
                container(icons::skip_back(12.5, TEXT_PRIMARY))
                    .width(22)
                    .height(22)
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
                    .width(22)
                    .height(22)
                    .align_x(Alignment::Center)
                    .align_y(Alignment::Center),
            )
            .on_press(Message::NextTrack)
            .style(theme::ghost_button_style)
            .padding(0),
        ]
        .spacing(3)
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
            .animated(anim)
            .view()
        } else {
            space::horizontal().width(w).into()
        }
    };

    let like_btn_opt = |sz: f32| -> Option<Element<'a, Message>> {
        app.queue.current.as_ref().map(|track| {
            button(
                container(if liked {
                    icons::heart_filled(sz, pal.accent)
                } else {
                    icons::heart(sz, TEXT_SECONDARY)
                })
                .width(22)
                .height(22)
                .align_x(Alignment::Center)
                .align_y(Alignment::Center),
            )
            .on_press(Message::ToggleLike(track.clone()))
            .style(theme::ghost_button_style)
            .padding(0)
            .into()
        })
    };

    let foreground: Element<'a, Message> = match mode {
        MiniPlayerMode::LyricPill => {
            let lyric_text = if cur_lyric.trim().is_empty() {
                format!("{title} — {artist}")
            } else {
                cur_lyric
            };
            let mut row_items = row![
                mouse_area(make_thumb(42.0, 21.0)).on_press(Message::DragWindow(mini_id)),
                transport(28.0),
            ]
            .spacing(8)
            .align_y(Alignment::Center);

            if let Some(lb) = like_btn_opt(12.5) {
                row_items = row_items.push(lb);
            }

            row_items = row_items
                .push(
                    mouse_area(
                        column![
                            text(theme::truncate_ellipsis(&lyric_text, 48))
                                .size(12.5)
                                .font(theme::font_semibold())
                                .color(TEXT_PRIMARY)
                                .wrapping(text::Wrapping::None),
                            text(theme::truncate_ellipsis(&format!("{title} • {artist}"), 52))
                                .size(10.0)
                                .color(Color::from_rgba(1.0, 1.0, 1.0, 0.58))
                                .wrapping(text::Wrapping::None),
                        ]
                        .spacing(1)
                        .clip(true)
                        .width(Length::Fill),
                    )
                    .on_press(Message::DragWindow(mini_id)),
                )
                .push(mini_viz(44.0, 20.0))
                .push(row![mute_btn, pin_btn, restore_btn, mode_btn, close_btn].spacing(1));

            container(
                column![
                    container(row_items)
                        .padding([8, 12])
                        .height(Length::Fill)
                        .align_y(Alignment::Center),
                    container(
                        SeekBar::new(progress, pal.m3.primary, 5.0, Message::SeekRatio)
                            .with_buffered(app.anim.buffer_display_ratio, app.anim.phase, is_playing)
                            .animated(anim)
                            .view(),
                    )
                    .padding([0, 22]),
                ]
                .spacing(0),
            )
            .padding([0, 0])
            .width(Length::Fill)
            .height(Length::Fill)
            .into()
        }
        MiniPlayerMode::Compact => {
            let mut ctrl = transport(28.0);
            if let Some(lb) = like_btn_opt(13.0) {
                ctrl = ctrl.push(lb);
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
                        row![mute_btn, pin_btn, restore_btn, mode_btn, close_btn].spacing(0),
                    ]
                    .align_y(Alignment::Start),
                    row![ctrl, space::horizontal(), mini_viz(68.0, 22.0)]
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
                        .with_duration(if app.settings.show_seekbar_tooltip {
                            app.duration_ms
                        } else {
                            0
                        })
                        .with_buffered(app.anim.buffer_display_ratio, app.anim.phase, is_playing)
                        .animated(anim)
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
            if let Some(lb) = like_btn_opt(14.0) {
                ctrl = ctrl.push(lb);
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
                        row![mute_btn, pin_btn, restore_btn, mode_btn, close_btn].spacing(1),
                    ]
                    .align_y(Alignment::Start),
                    row![ctrl, space::horizontal(), mini_viz(78.0, 24.0)]
                        .align_y(Alignment::Center),
                ]
                .spacing(8)
                .width(Length::Fill),
            ]
            .spacing(12)
            .align_y(Alignment::Center);

            let lyrics_box = mouse_area(
                container(
                    column![
                        text(theme::truncate_ellipsis(
                            if cur_lyric.trim().is_empty() {
                                "♪"
                            } else {
                                &cur_lyric
                            },
                            56,
                        ))
                        .size(12.5)
                        .font(theme::font_semibold())
                        .wrapping(text::Wrapping::None)
                        .color(TEXT_PRIMARY),
                        text(theme::truncate_ellipsis(&next_lyric, 60))
                            .size(11)
                            .wrapping(text::Wrapping::None)
                            .color(Color::from_rgba(1.0, 1.0, 1.0, 0.52)),
                    ]
                    .spacing(2)
                    .clip(true),
                )
                .width(Length::Fill)
                .padding([7, 10])
                .style(move |_| container::Style {
                    background: Some(Background::Color(Color::from_rgba(0.0, 0.0, 0.0, 0.30))),
                    border: Border {
                        color: Color::from_rgba(1.0, 1.0, 1.0, 0.08),
                        width: 1.0,
                        radius: Radius::from(8.0),
                    },
                    ..Default::default()
                }),
            )
            .on_press(Message::DragWindow(mini_id));

            container(
                column![
                    top,
                    SeekBar::new(progress, pal.m3.primary, 10.0, Message::SeekRatio)
                        .with_duration(if app.settings.show_seekbar_tooltip {
                            app.duration_ms
                        } else {
                            0
                        })
                        .with_buffered(app.anim.buffer_display_ratio, app.anim.phase, is_playing)
                        .animated(anim)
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
    .animated(anim)
    .view();

    let scrim_drag = mouse_area(
        container(space::horizontal())
            .width(Length::Fill)
            .height(Length::Fill)
            .style(|_| container::Style {
                background: Some(theme::scrim_bg(0.54, 0.72)),
                ..Default::default()
            }),
    )
    .on_press(Message::DragWindow(mini_id));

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

    // Constant 4-slot stack so blurred art arrival never remounts foreground & blank areas drag.
    let body: Element<'a, Message> = stack![bg_layer, mesh, scrim_drag, foreground]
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
