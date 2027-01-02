use crate::app::App;
use crate::i18n;
use crate::icons;
use crate::message::{ContextMenuTarget, Message, PlaylistSort};
use crate::theme::{
    self, FS_MICRO, SPOTIFY_GREEN, STATUS_ERROR, TEXT_MUTED, TEXT_PRIMARY, TEXT_SECONDARY,
};
use crate::widgets::{EqBars, ShimmerBox, smooth_v};
use iced::border::Radius;
use iced::widget::{
    button, column, container, image, mouse_area, row, rule, scrollable, space, stack, text,
    text_input,
};
use iced::{Alignment, Background, Border, Color, ContentFit, Element, Length};
use rytm_audio::PlaybackState;
use rytm_core::{AppLanguage, PlaylistSummary};

const MAX_RENDERED_ROWS: usize = 200;

pub fn view(app: &App) -> Element<'_, Message> {
    let pal = app.palette();
    let t = i18n::tr(app.settings.language);
    let is_cs = app.settings.language == AppLanguage::Czech;
    let animated = app.settings.animations_enabled;

    let Some(pl) = &app.active_playlist else {
        if app.playlist_loading {
            return loading_skeleton(app.anim.phase, animated);
        }
        if let Some(err) = &app.playlist_error {
            return container(
                column![
                    icons::warning(30.0, STATUS_ERROR),
                    text(if is_cs {
                        "Playlist se nepodařilo načíst"
                    } else {
                        "Failed to load playlist"
                    })
                    .size(18)
                    .font(theme::font_bold())
                    .color(TEXT_PRIMARY),
                    text(err.as_str()).size(12.5).color(TEXT_SECONDARY),
                    row![
                        button(
                            row![
                                icons::refresh(13.0, theme::on_color(pal.accent)),
                                text(t.retry)
                                    .size(12)
                                    .font(theme::font_semibold())
                                    .color(theme::on_color(pal.accent)),
                            ]
                            .spacing(6)
                            .align_y(Alignment::Center),
                        )
                        .on_press(Message::RetryPlaylist)
                        .style(theme::pill_button_style(true, pal.accent))
                        .padding([7, 16]),
                        button(
                            text(t.go_back)
                                .size(12)
                                .font(theme::font_medium())
                                .color(TEXT_PRIMARY),
                        )
                        .on_press(Message::NavBack)
                        .style(theme::secondary_button_style)
                        .padding([7, 16]),
                    ]
                    .spacing(10),
                ]
                .spacing(12)
                .align_x(Alignment::Center),
            )
            .width(Length::Fill)
            .padding(48)
            .align_x(Alignment::Center)
            .into();
        }
        return container(
            column![
                text(if is_cs {
                    "Playlist není k dispozici"
                } else {
                    "Playlist unavailable"
                })
                .size(15)
                .font(theme::font_semibold())
                .color(TEXT_PRIMARY),
                text(if is_cs {
                    "Zkuste jej načíst znovu nebo se vraťte zpět."
                } else {
                    "Try loading it again or return to the previous page."
                })
                .size(12.5)
                .color(TEXT_MUTED),
                row![
                    button(
                        text(t.retry)
                            .size(12)
                            .font(theme::font_semibold())
                            .color(theme::on_color(pal.accent)),
                    )
                    .on_press(Message::RetryPlaylist)
                    .style(theme::pill_button_style(true, pal.accent))
                    .padding([6, 16]),
                    button(
                        text(t.go_back)
                            .size(12)
                            .font(theme::font_medium())
                            .color(TEXT_PRIMARY),
                    )
                    .on_press(Message::NavBack)
                    .style(theme::secondary_button_style)
                    .padding([6, 16]),
                ]
                .spacing(10),
            ]
            .spacing(10),
        )
        .padding(28)
        .into();
    };

    let thumb: Element<'_, Message> = pl
        .thumbnail_url
        .as_ref()
        .and_then(|u| app.art_cache.get(u))
        .map(|h| {
            image(h.clone())
                .width(176)
                .height(176)
                .border_radius(10.0)
                .content_fit(ContentFit::Cover)
                .into()
        })
        .unwrap_or_else(|| {
            let mut unique_handles = Vec::new();
            let mut seen = std::collections::HashSet::new();
            for tr in &pl.tracks {
                if let Some(u) = &tr.thumbnail_url {
                    if seen.insert(u.as_str()) {
                        if let Some(h) = app.art_cache.get(u) {
                            unique_handles.push(h.clone());
                            if unique_handles.len() == 4 {
                                break;
                            }
                        }
                    }
                }
            }
            if unique_handles.len() == 4 {
                build_collage_cover(unique_handles, 176.0, 10.0)
            } else if let Some(first) = unique_handles.into_iter().next() {
                image(first)
                    .width(176)
                    .height(176)
                    .border_radius(10.0)
                    .content_fit(ContentFit::Cover)
                    .into()
            } else {
                container(icons::disc(46.0, TEXT_MUTED))
                    .width(176)
                    .height(176)
                    .align_x(Alignment::Center)
                    .align_y(Alignment::Center)
                    .style(theme::art_placeholder_style)
                    .into()
            }
        });

    let is_pinned = app.pinned_playlists.iter().any(|p| p.id == pl.id);
    let summary = PlaylistSummary {
        id: pl.id.clone(),
        title: pl.title.clone(),
        subtitle: pl
            .author
            .clone()
            .unwrap_or_else(|| i18n::tracks_label(app.settings.language, pl.tracks.len())),
        thumbnail_url: pl.thumbnail_url.clone(),
        is_local: pl.is_local,
        is_pinned,
        track_count: Some(pl.tracks.len()),
    };

    let filtered_indices = &app.active_playlist_filtered;
    let hero_bg = pal.hero_gradient(0.45);
    let kind_label = if pl.is_album {
        if is_cs { "ALBUM" } else { "ALBUM" }
    } else if pl.is_local {
        if is_cs {
            "LOKÁLNÍ PLAYLIST"
        } else {
            "LOCAL PLAYLIST"
        }
    } else {
        "PLAYLIST"
    };

    let mut hero_meta = column![
        text(kind_label)
            .size(FS_MICRO)
            .font(theme::font_semibold())
            .color(TEXT_SECONDARY),
        text(pl.title.as_str())
            .size(32)
            .font(theme::font_bold())
            .color(TEXT_PRIMARY),
    ]
    .spacing(8);

    if let Some(desc) = &pl.description {
        if !desc.trim().is_empty() {
            hero_meta = hero_meta.push(
                text(theme::truncate_ellipsis(desc, 180))
                    .size(12)
                    .color(TEXT_SECONDARY),
            );
        }
    }

    let author_fallback = if pl.is_local {
        t.local_playlist
    } else {
        "YouTube Music"
    };
    let meta_line = format!(
        "{} • {}",
        pl.author.as_deref().unwrap_or(author_fallback),
        i18n::tracks_label(app.settings.language, pl.tracks.len())
    );
    hero_meta = hero_meta.push(text(meta_line).size(12).color(TEXT_MUTED));

    let play_fg = theme::on_color(Color::WHITE);
    let mut actions = row![
        button(
            row![
                icons::play(14.0, play_fg),
                text(if is_cs { "Přehrát" } else { "Play" })
                    .size(13)
                    .font(theme::font_semibold())
                    .color(play_fg),
            ]
            .spacing(8)
            .align_y(Alignment::Center),
        )
        .on_press_maybe((!filtered_indices.is_empty()).then_some(Message::PlayActivePlaylist { index: 0 }))
        .style(theme::pill_button_style(true, Color::WHITE))
        .padding([9, 22]),
        button(
            row![
                icons::download(13.0, TEXT_PRIMARY),
                text(t.download_all)
                    .size(12)
                    .font(theme::font_medium())
                    .color(TEXT_PRIMARY),
            ]
            .spacing(7)
            .align_y(Alignment::Center),
        )
        .on_press(Message::DownloadPlaylistOffline)
        .style(theme::pill_button_style(false, pal.accent))
        .padding([9, 14]),
        button(
            row![
                icons::pin(13.0, if is_pinned { pal.accent } else { TEXT_PRIMARY }),
                text(if is_pinned {
                    if is_cs { "Připnuto" } else { "Pinned" }
                } else if is_cs {
                    "Připnout"
                } else {
                    "Pin"
                })
                .size(12)
                .font(theme::font_medium())
                .color(TEXT_PRIMARY),
            ]
            .spacing(7)
            .align_y(Alignment::Center),
        )
        .on_press(Message::TogglePinPlaylist(summary))
        .style(theme::pill_button_style(false, pal.accent))
        .padding([9, 14]),
    ]
    .spacing(8)
    .align_y(Alignment::Center);

    if pl.is_local {
        actions = actions
            .push(
                button(
                    row![
                        icons::edit(12.5, TEXT_PRIMARY),
                        text(if is_cs { "Upravit" } else { "Edit" })
                            .size(12)
                            .font(theme::font_medium())
                            .color(TEXT_PRIMARY),
                    ]
                    .spacing(6)
                    .align_y(Alignment::Center),
                )
                .on_press(Message::OpenEditLocalPlaylist(pl.id.clone()))
                .style(theme::secondary_button_style)
                .padding([8, 12]),
            )
            .push(
                button(
                    row![
                        icons::copy(12.5, TEXT_PRIMARY),
                        text(t.duplicate)
                            .size(12)
                            .font(theme::font_medium())
                            .color(TEXT_PRIMARY),
                    ]
                    .spacing(6)
                    .align_y(Alignment::Center),
                )
                .on_press(Message::DuplicateLocalPlaylist(pl.id.clone()))
                .style(theme::secondary_button_style)
                .padding([8, 12]),
            )
            .push(
                button(
                    row![
                        icons::trash(12.5, STATUS_ERROR),
                        text(t.delete)
                            .size(12)
                            .font(theme::font_medium())
                            .color(STATUS_ERROR),
                    ]
                    .spacing(6)
                    .align_y(Alignment::Center),
                )
                .on_press(Message::DeleteLocalPlaylist(pl.id.clone()))
                .style(theme::secondary_button_style)
                .padding([8, 12]),
            );
    } else {
        actions = actions.push(
            button(
                row![
                    icons::plus_circle(12.5, TEXT_PRIMARY),
                    text(if is_cs {
                        "Uložit kopii lokálně"
                    } else {
                        "Save Copy Locally"
                    })
                    .size(12)
                    .font(theme::font_medium())
                    .color(TEXT_PRIMARY),
                ]
                .spacing(6)
                .align_y(Alignment::Center),
            )
            .on_press(Message::SaveRemotePlaylistLocally)
            .style(theme::secondary_button_style)
            .padding([8, 12]),
        );
    }

    actions = actions.push(
        button(
            row![
                icons::download(12.5, TEXT_SECONDARY),
                text(if is_cs { "Export .m3u8" } else { "Export .m3u8" })
                    .size(12)
                    .font(theme::font_medium())
                    .color(TEXT_SECONDARY),
            ]
            .spacing(6)
            .align_y(Alignment::Center),
        )
        .on_press(Message::ExportPlaylistM3u)
        .style(theme::secondary_button_style)
        .padding([8, 12]),
    );

    hero_meta = hero_meta.push(
        crate::widgets::smooth_h(
            scrollable(actions)
                .style(theme::subtle_scrollable_style)
                .direction(scrollable::Direction::Horizontal(
                    scrollable::Scrollbar::new().width(0).scroller_width(0),
                )),
        ),
    );

    let hero = container(row![thumb, hero_meta].spacing(24).align_y(Alignment::End))
        .padding([24, 24])
        .width(Length::Fill)
        .style(move |_| container::Style {
            background: Some(hero_bg),
            border: Border {
                radius: Radius {
                    top_left: 12.0,
                    top_right: 12.0,
                    bottom_left: 0.0,
                    bottom_right: 0.0,
                },
                ..Default::default()
            },
            ..Default::default()
        });

    let sort_btn = |s: PlaylistSort, lbl: &'static str| {
        let active = app.playlist_sort == s;
        let display = if active && s != PlaylistSort::Default {
            format!("{lbl} ↑")
        } else {
            lbl.to_string()
        };
        button(text(display).size(11.5).font(theme::font_medium()))
            .on_press(Message::PlaylistSortChanged(s))
            .style(theme::pill_button_style(active, pal.accent))
            .padding([5, 12])
    };

    let toolbar = row![
        text_input(
            if is_cs {
                "Hledat v playlistu..."
            } else {
                "Find in playlist..."
            },
            &app.playlist_filter,
        )
        .on_input(Message::PlaylistFilterChanged)
        .style(theme::search_input_style)
        .padding([7, 14])
        .size(12)
        .width(Length::Fixed(220.0)),
        space::horizontal(),
        text(if is_cs { "Řadit:" } else { "Sort:" })
            .size(FS_MICRO)
            .color(TEXT_MUTED),
        sort_btn(PlaylistSort::Default, if is_cs { "Pořadí" } else { "Order" }),
        sort_btn(PlaylistSort::Title, if is_cs { "Název" } else { "Title" }),
        sort_btn(PlaylistSort::Artist, if is_cs { "Interpret" } else { "Artist" }),
        sort_btn(PlaylistSort::Duration, if is_cs { "Délka" } else { "Duration" }),
    ]
    .spacing(7)
    .align_y(Alignment::Center);

    let can_reorder = pl.is_local
        && app.playlist_sort == PlaylistSort::Default
        && app.playlist_filter.trim().is_empty();
    let trailing_w = if pl.is_local {
        if can_reorder { 148.0 } else { 96.0 }
    } else {
        64.0
    };

    let mut col_header = row![
        text("#")
            .size(FS_MICRO)
            .font(theme::font_semibold())
            .color(TEXT_MUTED)
            .align_x(Alignment::Center)
            .width(Length::Fixed(32.0)),
        space::horizontal().width(Length::Fixed(42.0)),
        text(if is_cs { "NÁZEV" } else { "TITLE" })
            .size(FS_MICRO)
            .font(theme::font_semibold())
            .color(TEXT_MUTED)
            .width(Length::FillPortion(5)),
        text(if is_cs { "ALBUM" } else { "ALBUM" })
            .size(FS_MICRO)
            .font(theme::font_semibold())
            .color(TEXT_MUTED)
            .width(Length::FillPortion(3)),
    ]
    .spacing(10)
    .padding([2, 10])
    .align_y(Alignment::Center);

    if app.settings.show_track_durations {
        col_header = col_header.push(
            container(icons::clock(13.0, TEXT_MUTED))
                .width(Length::Fixed(48.0))
                .align_x(Alignment::End),
        );
    }
    col_header = col_header.push(space::horizontal().width(Length::Fixed(trailing_w)));

    let mut rows_col = column![
        col_header,
        rule::horizontal(1).style(theme::hairline_rule_style),
    ]
    .spacing(3);

    if filtered_indices.is_empty() {
        let empty_msg = if pl.tracks.is_empty() {
            if pl.is_local {
                if is_cs {
                    "Tento playlist je prázdný. Klikněte pravým tlačítkem na skladbu a přidejte ji."
                } else {
                    "This playlist is empty. Right-click any song and choose Add to add tracks."
                }
            } else if is_cs {
                "V tomto playlistu nejsou žádné skladby."
            } else {
                "No tracks found in this playlist."
            }
        } else {
            t.no_tracks_match
        };
        rows_col = rows_col.push(
            container(text(empty_msg).size(13).color(TEXT_MUTED)).padding([16, 12]),
        );
    }

    let row_h = app.settings.ui_density.row_height();
    let art_sz = (row_h - 14.0).clamp(32.0, 44.0);
    let total_filtered = filtered_indices.len();
    let total_pl = pl.tracks.len();

    for (pos, &orig_idx) in filtered_indices.iter().take(MAX_RENDERED_ROWS).enumerate() {
        let Some(track) = pl.tracks.get(orig_idx) else {
            continue;
        };
        let is_current = app
            .queue
            .current
            .as_ref()
            .map(|c| c.video_id == track.video_id)
            .unwrap_or(false);
        let is_playing = is_current && app.playback_state == PlaybackState::Playing;
        let is_offline = app.is_track_offline(&track.video_id);
        let liked = app.is_track_liked(&track.video_id);

        let rank_el: Element<'_, Message> = if is_playing && app.settings.visualizer_bars_enabled {
            container(
                EqBars::new(app.anim.phase, true, pal.accent, 15.0)
                    .with_levels(app.spectrum_levels_3())
                    .animated(animated)
                    .view(),
            )
            .width(Length::Fixed(32.0))
            .align_x(Alignment::Center)
            .into()
        } else {
            text(format!("{}", pos + 1))
                .size(12)
                .font(theme::font_mono())
                .align_x(Alignment::Center)
                .color(if is_current { pal.accent } else { TEXT_MUTED })
                .width(Length::Fixed(32.0))
                .into()
        };

        let t_thumb: Element<'_, Message> = track
            .thumbnail_url
            .as_ref()
            .and_then(|u| app.art_cache.get(u))
            .map(|h| {
                image(h.clone())
                    .width(art_sz)
                    .height(art_sz)
                    .border_radius(6.0)
                    .content_fit(ContentFit::Cover)
                    .into()
            })
            .unwrap_or_else(|| {
                if track.thumbnail_url.is_some() {
                    ShimmerBox::new(art_sz, art_sz, 6.0, app.anim.phase)
                        .animated(animated)
                        .view()
                } else {
                    container(icons::music_note(14.0, TEXT_MUTED))
                        .width(art_sz)
                        .height(art_sz)
                        .align_x(Alignment::Center)
                        .align_y(Alignment::Center)
                        .style(theme::art_placeholder_style)
                        .into()
                }
            });

        let mut title_line = row![
            text(track.title.as_str())
                .size(13)
                .wrapping(text::Wrapping::None)
                .font(if is_current {
                    theme::font_bold()
                } else {
                    theme::font_semibold()
                })
                .color(if is_current {
                    pal.accent
                } else {
                    TEXT_PRIMARY
                }),
        ]
        .spacing(6)
        .align_y(Alignment::Center)
        .clip(true);

        if track.is_explicit && app.settings.show_explicit_badges {
            title_line = title_line.push(
                container(
                    text("E")
                        .size(10.0)
                        .font(theme::font_bold())
                        .color(theme::ON_DARK),
                )
                .padding([1, 4])
                .style(|_| container::Style {
                    background: Some(Background::Color(Color::from_rgba(1.0, 1.0, 1.0, 0.62))),
                    border: Border {
                        radius: Radius::from(3.0),
                        ..Default::default()
                    },
                    ..Default::default()
                }),
            );
        }
        if is_offline {
            title_line = title_line.push(icons::check(12.0, SPOTIFY_GREEN));
        }

        let mut fg_row = row![
            rank_el,
            t_thumb,
            column![
                title_line,
                text(track.artist_display())
                    .size(11.5)
                    .wrapping(text::Wrapping::None)
                    .color(TEXT_SECONDARY),
            ]
            .spacing(2)
            .clip(true)
            .width(Length::FillPortion(5)),
            text(
                track
                    .album
                    .as_ref()
                    .map(|a| a.name.as_str())
                    .unwrap_or(""),
            )
            .size(12)
            .wrapping(text::Wrapping::None)
            .color(TEXT_MUTED)
            .width(Length::FillPortion(3)),
        ]
        .spacing(10)
        .padding([0, 10])
        .height(Length::Fixed(row_h))
        .align_y(Alignment::Center)
        .width(Length::Fill);

        if app.settings.show_track_durations {
            fg_row = fg_row.push(
                text(track.duration_display())
                    .size(12)
                    .font(theme::font_mono())
                    .align_x(Alignment::End)
                    .color(TEXT_SECONDARY)
                    .width(Length::Fixed(48.0)),
            );
        }

        let mut trailing = row![
            button(
                container(if liked {
                    icons::heart_filled(14.5, pal.accent)
                } else {
                    icons::heart(14.5, TEXT_MUTED)
                })
                .width(28)
                .height(28)
                .align_x(Alignment::Center)
                .align_y(Alignment::Center),
            )
            .on_press(Message::ToggleLike(track.clone()))
            .style(theme::ghost_button_style)
            .padding(0),
        ]
        .spacing(2)
        .align_y(Alignment::Center);

        if pl.is_local {
            if can_reorder {
                trailing = trailing
                    .push(
                        button(
                            container(icons::arrow_up(
                                13.0,
                                if orig_idx > 0 {
                                    TEXT_SECONDARY
                                } else {
                                    Color::from_rgba(1.0, 1.0, 1.0, 0.18)
                                },
                            ))
                            .width(24)
                            .height(26)
                            .align_x(Alignment::Center)
                            .align_y(Alignment::Center),
                        )
                        .on_press_maybe((orig_idx > 0).then(|| Message::MoveLocalPlaylistTrack {
                            playlist_id: pl.id.clone(),
                            from: orig_idx,
                            to: orig_idx - 1,
                        }))
                        .style(theme::ghost_button_style)
                        .padding(0),
                    )
                    .push(
                        button(
                            container(icons::arrow_down(
                                13.0,
                                if orig_idx + 1 < total_pl {
                                    TEXT_SECONDARY
                                } else {
                                    Color::from_rgba(1.0, 1.0, 1.0, 0.18)
                                },
                            ))
                            .width(24)
                            .height(26)
                            .align_x(Alignment::Center)
                            .align_y(Alignment::Center),
                        )
                        .on_press_maybe((orig_idx + 1 < total_pl).then(|| {
                            Message::MoveLocalPlaylistTrack {
                                playlist_id: pl.id.clone(),
                                from: orig_idx,
                                to: orig_idx + 1,
                            }
                        }))
                        .style(theme::ghost_button_style)
                        .padding(0),
                    );
            }
            trailing = trailing.push(
                button(
                    container(icons::trash(13.5, TEXT_MUTED))
                        .width(28)
                        .height(28)
                        .align_x(Alignment::Center)
                        .align_y(Alignment::Center),
                )
                .on_press(Message::RemoveTrackFromLocalPlaylist {
                    playlist_id: pl.id.clone(),
                    position: orig_idx,
                })
                .style(theme::ghost_button_style)
                .padding(0),
            );
        }

        trailing = trailing.push(
            button(
                container(icons::more(14.5, TEXT_SECONDARY))
                    .width(28)
                    .height(28)
                    .align_x(Alignment::Center)
                    .align_y(Alignment::Center),
            )
            .on_press(Message::OpenContextMenu(ContextMenuTarget::Track(
                track.clone(),
            )))
            .style(theme::ghost_button_style)
            .padding(0),
        );

        fg_row = fg_row.push(trailing);

        // Full-width background button underneath trailing controls eliminates the split hover seam!
        let bg_btn = button(
            space::horizontal()
                .width(Length::Fill)
                .height(Length::Fixed(row_h)),
        )
        .on_press(Message::PlayActivePlaylist { index: pos })
        .style(theme::row_button_style(is_current))
        .padding(0)
        .width(Length::Fill);

        rows_col = rows_col.push(
            mouse_area(stack![bg_btn, fg_row].width(Length::Fill))
                .on_right_press(Message::OpenContextMenu(ContextMenuTarget::Track(
                    track.clone(),
                ))),
        );
    }

    if total_filtered > MAX_RENDERED_ROWS {
        let hint = if is_cs {
            format!(
                "Zobrazeno prvních {MAX_RENDERED_ROWS} z {} — použijte filtr nebo stiskněte Přehrát pro celý playlist.",
                i18n::tracks_label(app.settings.language, total_filtered)
            )
        } else {
            format!(
                "Showing first {MAX_RENDERED_ROWS} of {} — use the filter above or press Play to queue all tracks.",
                i18n::tracks_label(app.settings.language, total_filtered)
            )
        };
        rows_col = rows_col.push(container(text(hint).size(12).color(TEXT_MUTED)).padding([12, 10]));
    }

    let body = column![toolbar, rows_col]
        .spacing(14)
        .padding([12, 24]);

    smooth_v(
        scrollable(column![hero, body, space::vertical().height(16)].spacing(6))
            .style(theme::subtle_scrollable_style)
            .direction(scrollable::Direction::Vertical(
                scrollable::Scrollbar::new()
                    .width(6)
                    .scroller_width(6)
                    .margin(4),
            ))
            .height(Length::Fill)
            .width(Length::Fill),
    )
}

fn loading_skeleton<'a>(phase: f32, animated: bool) -> Element<'a, Message> {
    let hero_skel = row![
        ShimmerBox::new(176.0, 176.0, 10.0, phase)
            .animated(animated)
            .view(),
        column![
            ShimmerBox::new(90.0, 14.0, 6.0, phase)
                .animated(animated)
                .view(),
            ShimmerBox::new(280.0, 32.0, 8.0, phase)
                .animated(animated)
                .view(),
            ShimmerBox::new(180.0, 14.0, 6.0, phase)
                .animated(animated)
                .view(),
            row![
                ShimmerBox::new(104.0, 34.0, 17.0, phase)
                    .animated(animated)
                    .view(),
                ShimmerBox::new(124.0, 34.0, 17.0, phase)
                    .animated(animated)
                    .view(),
            ]
            .spacing(10),
        ]
        .spacing(12)
        .align_x(Alignment::Start),
    ]
    .spacing(24)
    .align_y(Alignment::End);

    let mut rows = column![].spacing(10);
    for _ in 0..7 {
        rows = rows.push(
            row![
                ShimmerBox::new(28.0, 14.0, 4.0, phase)
                    .animated(animated)
                    .view(),
                ShimmerBox::new(42.0, 42.0, 6.0, phase)
                    .animated(animated)
                    .view(),
                column![
                    ShimmerBox::new(240.0, 14.0, 5.0, phase)
                        .animated(animated)
                        .view(),
                    ShimmerBox::new(160.0, 11.0, 4.0, phase)
                        .animated(animated)
                        .view(),
                ]
                .spacing(6)
                .width(Length::Fill),
                ShimmerBox::new(44.0, 13.0, 4.0, phase)
                    .animated(animated)
                    .view(),
            ]
            .spacing(12)
            .align_y(Alignment::Center),
        );
    }

    container(column![hero_skel, rows].spacing(28))
        .padding([26, 26])
        .width(Length::Fill)
        .into()
}

/// Renders a crisp 2x2 mosaic cover collage from 4 album artwork handles.
pub fn build_collage_cover<'a>(
    handles: Vec<iced::widget::image::Handle>,
    size: f32,
    radius: f32,
) -> Element<'a, Message> {
    let half = size * 0.5;
    container(
        column![
            row![
                image(handles[0].clone())
                    .width(half)
                    .height(half)
                    .content_fit(ContentFit::Cover),
                image(handles[1].clone())
                    .width(half)
                    .height(half)
                    .content_fit(ContentFit::Cover),
            ]
            .spacing(0),
            row![
                image(handles[2].clone())
                    .width(half)
                    .height(half)
                    .content_fit(ContentFit::Cover),
                image(handles[3].clone())
                    .width(half)
                    .height(half)
                    .content_fit(ContentFit::Cover),
            ]
            .spacing(0),
        ]
        .spacing(0),
    )
    .width(Length::Fixed(size))
    .height(Length::Fixed(size))
    .clip(true)
    .style(move |_| container::Style {
        border: Border {
            radius: Radius::from(radius),
            width: 1.0,
            color: Color::from_rgba(1.0, 1.0, 1.0, 0.08),
        },
        ..Default::default()
    })
    .into()
}
