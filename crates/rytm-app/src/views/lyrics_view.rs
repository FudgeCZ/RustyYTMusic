use crate::app::App;
use crate::i18n;
use crate::icons;
use crate::message::Message;
use crate::theme::{self, TEXT_PRIMARY, TEXT_SECONDARY};
use crate::widgets::ShimmerBox;
use iced::border::Radius;
use iced::widget::{button, column, container, image, row, scrollable, space, stack, text};
use iced::{
    Alignment, Background, Border, Color, ContentFit, Element, Length, Shadow, Vector,
};
use rytm_audio::PlaybackState;
use rytm_core::{LyricsAlign, format_duration_ms};

/// Full-Canvas Dynamic-Color Synced Lyrics view with album-art header, offset-aware
/// click-to-seek lines, shimmering loading skeleton, honest empty state with retry,
/// and floating "Sync to playing" chip when manually scrolled away from the active line.
pub fn view(app: &App) -> Element<'_, Message> {
    let pal = app.palette();
    let s = i18n::tr(app.settings.language);
    let anim_on = app.settings.animations_enabled;
    let is_playing = app.playback_state == PlaybackState::Playing;
    let canvas_bg = pal.now_playing_bg(if app.settings.album_art_breathing && anim_on && is_playing {
        app.anim.breathe() * 0.14
    } else {
        0.08
    });

    let Some(track) = &app.queue.current else {
        return container(
            column![
                icons::mic(44.0, Color::from_rgba(1.0, 1.0, 1.0, 0.34)),
                text(s.play_song_for_lyrics)
                    .size(19)
                    .font(theme::font_medium())
                    .color(Color::from_rgba(1.0, 1.0, 1.0, 0.78)),
            ]
            .spacing(14)
            .align_x(Alignment::Center),
        )
        .align_x(Alignment::Center)
        .align_y(Alignment::Center)
        .width(Length::Fill)
        .height(Length::Fill)
        .style(move |_| container::Style {
            background: Some(canvas_bg),
            border: Border {
                radius: Radius::from(12.0),
                ..Default::default()
            },
            ..Default::default()
        })
        .into();
    };

    let thumb: Element<'_, Message> = track
        .thumbnail_url
        .as_ref()
        .and_then(|u| app.art_cache.get(u))
        .map(|h| {
            image(h.clone())
                .width(46)
                .height(46)
                .border_radius(8.0)
                .content_fit(ContentFit::Cover)
                .into()
        })
        .unwrap_or_else(|| {
            container(icons::music_note(18.0, Color::WHITE))
                .width(46)
                .height(46)
                .align_x(Alignment::Center)
                .align_y(Alignment::Center)
                .style(theme::art_placeholder_style)
                .into()
        });

    let source_label = app
        .current_lyrics
        .as_ref()
        .map(|l| l.source.label())
        .unwrap_or(if app.lyrics_loading {
            s.loading_lyrics
        } else {
            s.no_lyrics_available
        });

    let offset_total = app.lyrics_offset_ms + app.settings.lyrics_global_offset_ms;
    let offset_secs = offset_total as f32 / 1000.0;
    let back_btn = button(
        container(icons::chevron_left(18.0, TEXT_PRIMARY))
            .width(34)
            .height(34)
            .align_x(Alignment::Center)
            .align_y(Alignment::Center),
    )
    .on_press(Message::NavBack)
    .style(theme::ghost_button_style)
    .padding(0);

    let top_bar = row![
        back_btn,
        thumb,
        column![
            text(track.title.clone())
                .size(18)
                .wrapping(text::Wrapping::None)
                .font(theme::font_bold())
                .color(TEXT_PRIMARY),
            row![
                text(track.artist_display())
                    .size(12.5)
                    .wrapping(text::Wrapping::None)
                    .font(theme::font_medium())
                    .color(Color::from_rgba(1.0, 1.0, 1.0, 0.78)),
                container(
                    text(source_label)
                        .size(10.5)
                        .font(theme::font_medium())
                        .color(Color::from_rgba(1.0, 1.0, 1.0, 0.78)),
                )
                .padding([2, 8])
                .style(|_| container::Style {
                    background: Some(Background::Color(Color::from_rgba(1.0, 1.0, 1.0, 0.10))),
                    border: Border {
                        radius: Radius::from(10.0),
                        ..Default::default()
                    },
                    ..Default::default()
                }),
            ]
            .spacing(8)
            .align_y(Alignment::Center),
        ]
        .spacing(2)
        .clip(true)
        .width(Length::Fill),
        button(icons::refresh(14.0, TEXT_SECONDARY))
            .on_press(Message::RefetchLyrics)
            .style(theme::ghost_button_style)
            .padding([6, 8]),
        container(
            row![
                text(format!("{:+.2}s", offset_secs))
                    .size(11)
                    .font(theme::font_mono())
                    .color(Color::from_rgba(1.0, 1.0, 1.0, 0.90)),
                button(text("−0.25").size(11).font(theme::font_mono()).color(TEXT_PRIMARY))
                    .on_press(Message::AdjustLyricsOffset(-250))
                    .style(theme::ghost_button_style)
                    .padding([4, 8]),
                button(text("Reset").size(11).font(theme::font_medium()).color(TEXT_PRIMARY))
                    .on_press(Message::ResetLyricsOffset)
                    .style(theme::ghost_button_style)
                    .padding([4, 8]),
                button(text("+0.25").size(11).font(theme::font_mono()).color(TEXT_PRIMARY))
                    .on_press(Message::AdjustLyricsOffset(250))
                    .style(theme::ghost_button_style)
                    .padding([4, 8]),
            ]
            .spacing(4)
            .align_y(Alignment::Center),
        )
        .padding([4, 10])
        .style(|_| container::Style {
            background: Some(Background::Color(Color::from_rgba(0.0, 0.0, 0.0, 0.34))),
            border: Border {
                color: Color::from_rgba(1.0, 1.0, 1.0, 0.14),
                width: 1.0,
                radius: Radius::from(18.0),
            },
            ..Default::default()
        }),
    ]
    .spacing(12)
    .align_y(Alignment::Center);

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
    let base_sz = app.settings.lyrics_font_size.clamp(18, 36);
    let dim_alpha = app.settings.lyrics_past_dim_opacity.clamp(0.15, 0.75);
    let m3_prim = pal.m3.primary;
    let m3_pc = pal.m3.primary_container;
    let m3_sc = pal.m3.secondary_container;
    let line_ease = if anim_on {
        app.anim.eased_lyric_transition()
    } else {
        1.0
    };
    let prev_active = app.anim.prev_active_lyric_idx;

    // Hide unnecessary full-height scrollbar when loading or empty.
    let body: Element<'_, Message> = if app.lyrics_loading && app.current_lyrics.is_none() {
        let mut skel = column![].spacing(18).max_width(720.0).padding([40, 28]);
        for w in [320.0, 480.0, 380.0, 520.0, 290.0, 440.0, 350.0] {
            skel = skel.push(
                ShimmerBox::new(w, 28.0, 9.0, app.anim.phase)
                    .animated(anim_on)
                    .view(),
            );
        }
        container(skel)
            .width(Length::Fill)
            .height(Length::Fill)
            .align_x(Alignment::Center)
            .into()
    } else if let Some(lyrics) = &app.current_lyrics {
        let half_vp = (app.lyrics_viewport_h * 0.5).max(200.0);
        let adjusted_ms = app.position_ms as i64 + offset_total;
        let active_idx = lyrics.active_line_index(adjusted_ms);

        let mut lines_col = column![]
            .spacing(14)
            .align_x(align_x)
            .max_width(840.0)
            .padding([12, 24])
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
                Color::from_rgba(1.0, 1.0, 1.0, 0.92)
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
            let line_sz = (base_sz + 2) as f32;
            let seek_target = (line.start_ms as i64 - offset_total).max(0) as u64;

            let line_el: Element<'_, Message> = if lyrics.is_synced {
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
                            radius: Radius::from(16.0),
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
                .padding([10, 20])
                .width(if is_instrumental {
                    Length::Shrink
                } else {
                    Length::Fill
                })
                .into()
            } else {
                container(
                    text(label_str)
                        .size(base_sz.saturating_sub(2) as f32)
                        .font(theme::font_medium())
                        .align_x(text_align)
                        .width(Length::Fill)
                        .color(color),
                )
                .padding([4, 18])
                .into()
            };

            lines_col = lines_col.push(line_el);
        }

        lines_col = lines_col.push(space::vertical().height(Length::Fixed(half_vp)));

        let scroll_view = crate::widgets::smooth_v(
            scrollable(
                container(lines_col)
                    .width(Length::Fill)
                    .align_x(Alignment::Center),
            )
            .id(crate::app::full_lyrics_scroll_id())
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
                        icons::arrow_down(12.5, theme::on_color(m3_prim)),
                        text(s.sync_to_playing)
                            .size(12)
                            .font(theme::font_semibold())
                            .color(theme::on_color(m3_prim)),
                    ]
                    .spacing(6)
                    .align_y(Alignment::Center),
                )
                .on_press(Message::JumpToCurrentLyric)
                .style(theme::pill_button_style(true, m3_prim))
                .padding([8, 16]),
            )
            .width(Length::Fill)
            .height(Length::Fill)
            .padding([20, 24])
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
        container(
            column![
                icons::mic(44.0, Color::from_rgba(1.0, 1.0, 1.0, 0.30)),
                text(s.no_lyrics_available)
                    .size(20)
                    .font(theme::font_semibold())
                    .color(TEXT_PRIMARY),
                button(
                    row![
                        icons::refresh(14.0, TEXT_PRIMARY),
                        text(s.retry)
                            .size(13)
                            .font(theme::font_medium())
                            .color(TEXT_PRIMARY),
                    ]
                    .spacing(7)
                    .align_y(Alignment::Center),
                )
                .on_press(Message::RefetchLyrics)
                .style(theme::secondary_button_style)
                .padding([8, 18]),
            ]
            .spacing(14)
            .align_x(Alignment::Center),
        )
        .width(Length::Fill)
        .height(Length::Fill)
        .align_x(Alignment::Center)
        .align_y(Alignment::Center)
        .into()
    };

    let foreground = container(
        column![container(top_bar).padding([18, 28]), body]
            .spacing(4)
            .height(Length::Fill),
    )
    .width(Length::Fill)
    .height(Length::Fill);

    let blurred_handle = track
        .thumbnail_url
        .as_ref()
        .and_then(|u| app.art_blurred.get(u))
        .cloned();

    let scrim_bg = theme::scrim_bg(0.42, 0.80);

    // Always keep `stack![bg_layer, scrim, foreground]` structurally constant so async
    // blurred backdrop loading never resets `full_lyrics_scroll_id`!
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
                background: Some(canvas_bg),
                ..Default::default()
            })
            .into()
    };

    container(
        stack![
            bg_layer,
            container(space::horizontal())
                .width(Length::Fill)
                .height(Length::Fill)
                .style(move |_| container::Style {
                    background: Some(scrim_bg),
                    ..Default::default()
                }),
            foreground,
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
