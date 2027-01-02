use crate::app::App;
use crate::i18n;
use crate::icons;
use crate::message::{ActivePopover, ContextMenuTarget, LibraryTab, Message, Route};
use crate::theme::{
    self, FS_MICRO, RAD_MD, SPOTIFY_GREEN, STATUS_ERROR, STATUS_SUCCESS, TEXT_MUTED, TEXT_PRIMARY,
    TEXT_SECONDARY,
};
use crate::widgets::{EqBars, ShimmerBox, smooth_h, smooth_v};
use iced::border::Radius;
use iced::widget::{
    button, column, container, image, mouse_area, row, scrollable, space, stack, text, text_input,
};
use iced::{Alignment, Background, Border, Color, ContentFit, Element, Length};
use rytm_audio::PlaybackState;
use rytm_core::{AppLanguage, PlaylistSummary, Track};
use std::sync::Arc;

const MAX_RENDERED_ROWS: usize = 200;

fn format_bytes_mb(bytes: u64) -> String {
    let mb = bytes as f64 / (1024.0 * 1024.0);
    if mb >= 1024.0 {
        format!("{:.1} GB", mb / 1024.0)
    } else if mb >= 10.0 {
        format!("{:.0} MB", mb)
    } else {
        format!("{:.1} MB", mb)
    }
}

pub fn view(app: &App) -> Element<'_, Message> {
    let pal = app.palette();
    let t = i18n::tr(app.settings.language);
    let is_cs = app.settings.language == AppLanguage::Czech;

    let heading = if is_cs { "Vaše knihovna" } else { "Your Library" };
    let new_local_lbl = if is_cs {
        "Nový playlist"
    } else {
        "New Local Playlist"
    };

    let mut content = column![
        row![
            text(heading)
                .size(28)
                .font(theme::font_bold())
                .color(TEXT_PRIMARY),
            space::horizontal(),
            button(
                row![
                    icons::bar_chart(14.0, pal.m3.primary),
                    text(t.recap)
                        .size(12)
                        .font(theme::font_medium())
                        .color(TEXT_PRIMARY),
                ]
                .spacing(6)
                .align_y(Alignment::Center),
            )
            .on_press(Message::Navigate(Route::Recap))
            .style(theme::pill_button_style(false, pal.m3.primary))
            .padding([7, 14]),
            button(
                row![
                    icons::plus(14.0, TEXT_PRIMARY),
                    text(new_local_lbl)
                        .size(12)
                        .font(theme::font_medium())
                        .color(TEXT_PRIMARY),
                ]
                .spacing(6)
                .align_y(Alignment::Center),
            )
            .on_press(Message::SetPopover(ActivePopover::CreateLocalPlaylist))
            .style(theme::pill_button_style(false, pal.accent))
            .padding([7, 14]),
        ]
        .spacing(8)
        .align_y(Alignment::Center),
    ]
    .spacing(16)
    .padding([22, 24]);

    // Summary KPI strip — Offline Library size and Streaming Cache shown separately!
    let total_playlists = app.remote_playlists.len() + app.local_playlists.len();
    let offline_str = format!(
        "{} • {}",
        app.offline_tracks.len(),
        format_bytes_mb(app.offline_size_bytes)
    );
    let cache_str = format_bytes_mb(app.audio_cache_bytes);
    let stats_strip = row![
        stat_chip(
            pal.m3.primary,
            if is_cs { "Playlisty" } else { "Playlists" },
            format!("{total_playlists}"),
        ),
        stat_chip(
            pal.accent,
            if is_cs { "Oblíbené" } else { "Liked" },
            format!("{}", app.liked_songs.len()),
        ),
        stat_chip(STATUS_SUCCESS, t.offline_storage, offline_str),
        stat_chip(
            Color::from_rgb(0.42, 0.72, 0.98),
            t.streaming_cache,
            cache_str,
        ),
    ]
    .spacing(10)
    .width(Length::Fill);
    content = content.push(stats_strip);

    let tabs = [
        (
            LibraryTab::Playlists,
            if is_cs { "Playlisty" } else { "Playlists" },
        ),
        (LibraryTab::LikedSongs, t.liked_songs),
        (
            LibraryTab::History,
            if is_cs { "Historie" } else { "History" },
        ),
        (LibraryTab::Offline, t.offline),
        (
            LibraryTab::LocalPlaylists,
            if is_cs { "Lokální" } else { "Local" },
        ),
    ];
    let mut tabs_inner = row![].spacing(6).align_y(Alignment::Center);
    for (tab, label) in tabs {
        tabs_inner = tabs_inner.push(
            button(
                text(label)
                    .size(12)
                    .font(theme::font_medium())
                    .wrapping(text::Wrapping::None),
            )
            .on_press(Message::SelectLibraryTab(tab))
            .style(theme::white_chip_style(app.library_tab == tab))
            .padding([6, 13]),
        );
    }

    let show_layout_toggle = matches!(
        app.library_tab,
        LibraryTab::Playlists | LibraryTab::LocalPlaylists
    );
    let mut tab_row = row![
        container(
            smooth_h(
                scrollable(tabs_inner)
                    .style(theme::subtle_scrollable_style)
                    .direction(scrollable::Direction::Horizontal(
                        scrollable::Scrollbar::new().width(0).scroller_width(0),
                    )),
            ),
        )
        .width(Length::Fill),
    ]
    .spacing(8)
    .align_y(Alignment::Center)
    .width(Length::Fill);

    // Keep `text_input` BEFORE conditional controls so tab switches never shift
    // its child index and drop focus.
    tab_row = tab_row.push(
        text_input(
            if is_cs {
                "Filtrovat knihovnu..."
            } else {
                "Filter library..."
            },
            &app.library_filter,
        )
        .on_input(Message::LibraryFilterChanged)
        .style(theme::search_input_style)
        .padding([7, 12])
        .size(12)
        .width(Length::Fixed(164.0)),
    );
    if show_layout_toggle {
        tab_row = tab_row.push(
            container(
                row![
                    button(
                        container(icons::grid_icon(
                            14.0,
                            if app.library_grid_mode {
                                pal.m3.primary
                            } else {
                                TEXT_MUTED
                            },
                        ))
                        .width(26)
                        .height(26)
                        .align_x(Alignment::Center)
                        .align_y(Alignment::Center),
                    )
                    .on_press(Message::SetLibraryGridMode(true))
                    .style(theme::ghost_button_style)
                    .padding(0),
                    button(
                        container(icons::list_icon(
                            14.0,
                            if !app.library_grid_mode {
                                pal.m3.primary
                            } else {
                                TEXT_MUTED
                            },
                        ))
                        .width(26)
                        .height(26)
                        .align_x(Alignment::Center)
                        .align_y(Alignment::Center),
                    )
                    .on_press(Message::SetLibraryGridMode(false))
                    .style(theme::ghost_button_style)
                    .padding(0),
                ]
                .spacing(2),
            )
            .padding(2)
            .style(|_| container::Style {
                background: Some(Background::Color(Color::from_rgba(1.0, 1.0, 1.0, 0.06))),
                border: Border {
                    color: Color::from_rgba(1.0, 1.0, 1.0, 0.08),
                    width: 1.0,
                    radius: Radius::from(10.0),
                },
                ..Default::default()
            }),
        );
    }
    content = content.push(tab_row);

    let q = app.library_filter.trim().to_lowercase();

    match app.library_tab {
        LibraryTab::Playlists => {
            if !app.account.signed_in && app.remote_playlists.is_empty() {
                content = content.push(
                    container(
                        row![
                            icons::user(18.0, pal.accent),
                            text(if is_cs {
                                "Přihlaste se přes Google nebo importujte cookies pro synchronizaci knihovny."
                            } else {
                                "Sign in with Google or import cookies to sync your YouTube Music library."
                            })
                            .size(13)
                            .color(TEXT_SECONDARY)
                            .width(Length::Fill),
                            button(
                                text(t.sign_in)
                                    .size(12)
                                    .font(theme::font_semibold())
                                    .color(theme::on_color(pal.accent)),
                            )
                            .on_press(Message::SetPopover(ActivePopover::AuthModal))
                            .style(theme::pill_button_style(true, pal.accent))
                            .padding([7, 16]),
                        ]
                        .spacing(12)
                        .align_y(Alignment::Center),
                    )
                    .style(theme::card_style_default)
                    .padding(16),
                );
            }
            let matching: Vec<_> = app
                .remote_playlists
                .iter()
                .chain(app.local_playlists.iter())
                .filter(|p| {
                    q.is_empty()
                        || p.title.to_lowercase().contains(&q)
                        || p.subtitle.to_lowercase().contains(&q)
                })
                .collect();
            if matching.is_empty() {
                content = content.push(text(t.no_playlists).size(13).color(TEXT_MUTED));
            } else if app.library_grid_mode {
                content = content.push(playlist_grid(app, &matching));
            } else {
                content = content.push(playlist_list(app, &matching));
            }
        }
        LibraryTab::LikedSongs => {
            let tracks: Vec<&Track> = app
                .liked_songs
                .iter()
                .filter(|tr| {
                    q.is_empty()
                        || tr.title.to_lowercase().contains(&q)
                        || tr.artist_display().to_lowercase().contains(&q)
                })
                .collect();
            let total = tracks.len();
            let tracks_arc: Arc<[Track]> =
                Arc::from(tracks.iter().copied().cloned().collect::<Vec<_>>());
            let mut list = column![].spacing(3);
            if total == 0 {
                list = list.push(
                    text(if q.is_empty() {
                        if is_cs {
                            "Zatím zde nejsou žádné oblíbené skladby. Přihlaste se nebo klikněte na Oblíbené v panelu."
                        } else {
                            "No liked songs loaded yet. Sign in or click Liked Songs in the sidebar."
                        }
                    } else {
                        t.no_tracks_match
                    })
                    .size(13)
                    .color(TEXT_MUTED),
                );
            } else {
                list = list.push(
                    row![
                        text(i18n::tracks_label(app.settings.language, total))
                            .size(12)
                            .font(theme::font_mono())
                            .color(TEXT_MUTED),
                        space::horizontal(),
                    ]
                    .align_y(Alignment::Center),
                );
                let label = Some(t.liked_songs.to_string());
                for (idx, track) in tracks.iter().take(MAX_RENDERED_ROWS).enumerate() {
                    list = list.push(library_track_row(
                        app,
                        track,
                        tracks_arc.clone(),
                        idx,
                        label.clone(),
                        None,
                    ));
                }
                if total > MAX_RENDERED_ROWS {
                    list = list.push(truncated_hint(app, total, is_cs));
                }
            }
            content = content.push(list);
        }
        LibraryTab::History => {
            let tracks: Vec<&Track> = app
                .play_history
                .iter()
                .filter(|tr| {
                    q.is_empty()
                        || tr.title.to_lowercase().contains(&q)
                        || tr.artist_display().to_lowercase().contains(&q)
                })
                .collect();
            let total = tracks.len();
            let tracks_arc: Arc<[Track]> =
                Arc::from(tracks.iter().copied().cloned().collect::<Vec<_>>());
            let mut list = column![].spacing(3);
            if !app.play_history.is_empty() {
                list = list.push(
                    row![
                        text(i18n::tracks_label(app.settings.language, total))
                            .size(12)
                            .font(theme::font_mono())
                            .color(TEXT_MUTED),
                        space::horizontal(),
                        button(
                            row![
                                icons::download(12.0, TEXT_SECONDARY),
                                text(if is_cs { "Export CSV" } else { "Export CSV" })
                                    .size(11.5)
                                    .font(theme::font_medium())
                                    .color(TEXT_SECONDARY),
                            ]
                            .spacing(5)
                            .align_y(Alignment::Center),
                        )
                        .on_press(Message::ExportHistoryCsv)
                        .style(theme::secondary_button_style)
                        .padding([5, 11]),
                        button(
                            row![
                                icons::trash(12.0, STATUS_ERROR),
                                text(if is_cs {
                                    "Vymazat historii"
                                } else {
                                    "Clear History"
                                })
                                .size(11.5)
                                .font(theme::font_medium())
                                .color(STATUS_ERROR),
                            ]
                            .spacing(5)
                            .align_y(Alignment::Center),
                        )
                        .on_press(Message::ClearHistory)
                        .style(theme::secondary_button_style)
                        .padding([5, 11]),
                    ]
                    .spacing(8)
                    .align_y(Alignment::Center),
                );
            }
            if total == 0 {
                list = list.push(
                    text(if q.is_empty() {
                        if is_cs {
                            "Zatím jste nepřehráli žádné skladby."
                        } else {
                            "No recently played tracks yet."
                        }
                    } else {
                        t.no_tracks_match
                    })
                    .size(13)
                    .color(TEXT_MUTED),
                );
            } else {
                let label = Some(if is_cs {
                    "Nedávno přehrané".to_string()
                } else {
                    "Recently Played".to_string()
                });
                for (idx, track) in tracks.iter().take(MAX_RENDERED_ROWS).enumerate() {
                    let vid = track.video_id.clone();
                    let extra_del = Some((
                        icons::trash(14.0, TEXT_MUTED).into(),
                        Message::DeleteHistoryItem(vid),
                    ));
                    list = list.push(library_track_row(
                        app,
                        track,
                        tracks_arc.clone(),
                        idx,
                        label.clone(),
                        extra_del,
                    ));
                }
                if total > MAX_RENDERED_ROWS {
                    list = list.push(truncated_hint(app, total, is_cs));
                }
            }
            content = content.push(list);
        }
        LibraryTab::Offline => {
            let tracks: Vec<&Track> = app
                .offline_tracks
                .iter()
                .filter(|tr| {
                    q.is_empty()
                        || tr.title.to_lowercase().contains(&q)
                        || tr.artist_display().to_lowercase().contains(&q)
                })
                .collect();
            let total = tracks.len();
            let inflight_count = app.offline_inflight.len();
            let tracks_arc: Arc<[Track]> =
                Arc::from(tracks.iter().copied().cloned().collect::<Vec<_>>());
            let mut list = column![].spacing(4);

            // Header bar with active download count & Remove All Offline
            if !app.offline_tracks.is_empty() || inflight_count > 0 {
                let mut hdr = row![
                    text(format!(
                        "{} • {}",
                        i18n::tracks_label(app.settings.language, total),
                        format_bytes_mb(app.offline_size_bytes),
                    ))
                    .size(12)
                    .font(theme::font_mono())
                    .color(TEXT_MUTED),
                ]
                .spacing(10)
                .align_y(Alignment::Center);
                if inflight_count > 0 {
                    hdr = hdr.push(
                        container(
                            row![
                                icons::download(11.5, pal.m3.primary),
                                text(if is_cs {
                                    format!("Stahování: {inflight_count}")
                                } else {
                                    format!("Downloading: {inflight_count}")
                                })
                                .size(FS_MICRO)
                                .font(theme::font_medium())
                                .color(TEXT_PRIMARY),
                            ]
                            .spacing(5)
                            .align_y(Alignment::Center),
                        )
                        .padding([3, 9])
                        .style(move |_| container::Style {
                            background: Some(Background::Color(Color::from_rgba(
                                pal.m3.primary.r,
                                pal.m3.primary.g,
                                pal.m3.primary.b,
                                0.16,
                            ))),
                            border: Border {
                                color: Color::from_rgba(
                                    pal.m3.primary.r,
                                    pal.m3.primary.g,
                                    pal.m3.primary.b,
                                    0.35,
                                ),
                                width: 1.0,
                                radius: Radius::from(999.0),
                            },
                            ..Default::default()
                        }),
                    );
                }
                hdr = hdr.push(space::horizontal());
                if !app.offline_tracks.is_empty() {
                    hdr = hdr.push(
                        button(
                            row![
                                icons::trash(12.0, STATUS_ERROR),
                                text(t.remove_all_offline)
                                    .size(11.5)
                                    .font(theme::font_medium())
                                    .color(STATUS_ERROR),
                            ]
                            .spacing(5)
                            .align_y(Alignment::Center),
                        )
                        .on_press(Message::ConfirmRemoveAllOffline)
                        .style(theme::secondary_button_style)
                        .padding([5, 11]),
                    );
                }
                list = list.push(hdr);
            }

            // Show active in-flight downloads with cancel button
            if inflight_count > 0 {
                let mut inflight_ids: Vec<&String> = app.offline_inflight.iter().collect();
                inflight_ids.sort();
                for vid in inflight_ids {
                    let cancel_vid = vid.clone();
                    let label_title = app
                        .offline_tracks
                        .iter()
                        .chain(app.liked_songs.iter())
                        .chain(app.play_history.iter())
                        .find(|tr| tr.video_id == *vid)
                        .map(|tr| format!("{} — {}", tr.title, tr.artist_display()))
                        .unwrap_or_else(|| vid.clone());
                    list = list.push(
                        container(
                            row![
                                icons::download(14.0, pal.m3.primary),
                                text(label_title)
                                    .size(12.5)
                                    .wrapping(text::Wrapping::None)
                                    .color(TEXT_PRIMARY)
                                    .width(Length::Fill),
                                button(
                                    row![
                                        icons::close(11.5, TEXT_PRIMARY),
                                        text(t.cancel_download).size(FS_MICRO).color(TEXT_PRIMARY),
                                    ]
                                    .spacing(4)
                                    .align_y(Alignment::Center),
                                )
                                .on_press(Message::CancelOfflineDownload(cancel_vid))
                                .style(theme::secondary_button_style)
                                .padding([4, 10]),
                            ]
                            .spacing(10)
                            .align_y(Alignment::Center),
                        )
                        .padding([8, 12])
                        .style(theme::card_style_default),
                    );
                }
            }

            if total == 0 && inflight_count == 0 {
                list = list.push(
                    text(if q.is_empty() {
                        if is_cs {
                            "Zatím nemáte žádné offline skladby. Klikněte pravým tlačítkem na libovolnou skladbu a zvolte Stáhnout pro offline."
                        } else {
                            "No offline tracks downloaded yet. Right-click any track (or click ⋯) and choose Download for Offline."
                        }
                    } else {
                        t.no_tracks_match
                    })
                    .size(13)
                    .color(TEXT_MUTED),
                );
            } else {
                let label = Some(if is_cs {
                    "Offline stažené".to_string()
                } else {
                    "Offline Downloads".to_string()
                });
                for (idx, track) in tracks.iter().take(MAX_RENDERED_ROWS).enumerate() {
                    let vid = track.video_id.clone();
                    let extra = if app.offline_inflight.contains(&vid) {
                        Some((
                            icons::close(13.5, pal.accent).into(),
                            Message::CancelOfflineDownload(vid),
                        ))
                    } else {
                        Some((
                            icons::trash(14.0, TEXT_MUTED).into(),
                            Message::RemoveOffline(vid),
                        ))
                    };
                    list = list.push(library_track_row(
                        app,
                        track,
                        tracks_arc.clone(),
                        idx,
                        label.clone(),
                        extra,
                    ));
                }
                if total > MAX_RENDERED_ROWS {
                    list = list.push(truncated_hint(app, total, is_cs));
                }
            }
            content = content.push(list);
        }
        LibraryTab::LocalPlaylists => {
            let matching: Vec<_> = app
                .local_playlists
                .iter()
                .filter(|p| {
                    q.is_empty()
                        || p.title.to_lowercase().contains(&q)
                        || p.subtitle.to_lowercase().contains(&q)
                })
                .collect();
            if matching.is_empty() {
                content = content.push(
                    text(if is_cs {
                        "Vytvořte lokální playlist pro organizaci skladeb offline bez Google účtu."
                    } else {
                        "Create a local playlist to organize tracks offline without a Google account."
                    })
                    .size(13)
                    .color(TEXT_MUTED),
                );
            } else if app.library_grid_mode {
                content = content.push(playlist_grid(app, &matching));
            } else {
                content = content.push(playlist_list(app, &matching));
            }
        }
    }

    smooth_v(
        scrollable(column![content, space::vertical().height(16)])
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

fn truncated_hint<'a>(app: &'a App, total: usize, is_cs: bool) -> Element<'a, Message> {
    let msg = if is_cs {
        format!(
            "Zobrazeno prvních {MAX_RENDERED_ROWS} z {} — použijte filtr pro zúžení.",
            i18n::tracks_label(app.settings.language, total)
        )
    } else {
        format!(
            "Showing first {MAX_RENDERED_ROWS} of {} — use the filter above to narrow results.",
            i18n::tracks_label(app.settings.language, total)
        )
    };
    container(text(msg).size(12).color(TEXT_MUTED))
        .padding([10, 6])
        .into()
}

fn stat_chip<'a>(accent: Color, label: &'a str, value: String) -> Element<'a, Message> {
    container(
        column![
            text(label.to_uppercase())
                .size(FS_MICRO)
                .font(theme::font_semibold())
                .wrapping(text::Wrapping::None)
                .color(TEXT_SECONDARY),
            text(value)
                .size(16)
                .font(theme::font_mono())
                .wrapping(text::Wrapping::None)
                .color(TEXT_PRIMARY),
        ]
        .spacing(2)
        .clip(true),
    )
    .padding([10, 14])
    .width(Length::Fill)
    .style(move |_| container::Style {
        background: Some(Background::Color(Color::from_rgba(
            accent.r * 0.22,
            accent.g * 0.22,
            accent.b * 0.22,
            0.34,
        ))),
        border: Border {
            color: Color::from_rgba(accent.r, accent.g, accent.b, 0.24),
            width: 1.0,
            radius: Radius::from(RAD_MD),
        },
        ..Default::default()
    })
    .into()
}

fn library_track_row<'a>(
    app: &'a App,
    track: &'a Track,
    tracks_arc: Arc<[Track]>,
    idx: usize,
    label: Option<String>,
    extra_action: Option<(Element<'a, Message>, Message)>,
) -> Element<'a, Message> {
    let pal = app.palette();
    let row_h = app.settings.ui_density.row_height();
    let art_sz = (row_h - 14.0).clamp(32.0, 46.0);
    let is_current = app
        .queue
        .current
        .as_ref()
        .map(|c| c.video_id == track.video_id)
        .unwrap_or(false);
    let is_playing = is_current && app.playback_state == PlaybackState::Playing;
    let liked = app.is_track_liked(&track.video_id);
    let is_offline = app.is_track_offline(&track.video_id);
    let is_downloading = app.offline_inflight.contains(&track.video_id);

    let thumb: Element<'a, Message> = track
        .thumbnail_url
        .as_ref()
        .and_then(|u| app.art_cache.get(u))
        .map(|h| {
            image(h.clone())
                .width(art_sz)
                .height(art_sz)
                .border_radius(pal.art_radius.min(8.0))
                .content_fit(ContentFit::Cover)
                .into()
        })
        .unwrap_or_else(|| {
            if track.thumbnail_url.is_some() {
                ShimmerBox::new(art_sz, art_sz, pal.art_radius.min(8.0), app.anim.phase)
                    .animated(app.settings.animations_enabled)
                    .view()
            } else {
                container(icons::music_note(15.0, TEXT_MUTED))
                    .width(art_sz)
                    .height(art_sz)
                    .align_x(Alignment::Center)
                    .align_y(Alignment::Center)
                    .style(theme::art_placeholder_style)
                    .into()
            }
        });

    let lead_el: Element<'a, Message> = if is_playing && app.settings.visualizer_bars_enabled {
        container(
            EqBars::new(app.anim.phase, true, pal.accent, 15.0)
                .with_levels(app.spectrum_levels_3())
                .animated(app.settings.animations_enabled)
                .view(),
        )
        .width(24)
        .align_x(Alignment::Center)
        .into()
    } else {
        container(
            text(format!("{}", idx + 1))
                .size(11.5)
                .font(theme::font_mono())
                .color(if is_current { pal.accent } else { TEXT_MUTED }),
        )
        .width(24)
        .align_x(Alignment::Center)
        .into()
    };

    let mut title_line = row![
        text(track.title.as_str())
            .size(13)
            .font(if is_current {
                theme::font_bold()
            } else {
                theme::font_semibold()
            })
            .wrapping(text::Wrapping::None)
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
    if is_downloading {
        title_line = title_line.push(icons::download(12.0, pal.m3.primary));
    } else if is_offline {
        title_line = title_line.push(icons::check(12.0, SPOTIFY_GREEN));
    }

    let mut fg_row = row![
        lead_el,
        thumb,
        column![
            title_line,
            text(track.artist_display())
                .size(11.5)
                .wrapping(text::Wrapping::None)
                .color(TEXT_SECONDARY),
        ]
        .spacing(2)
        .clip(true)
        .width(Length::Fill),
    ]
    .spacing(10)
    .align_y(Alignment::Center)
    .padding([0, 10])
    .height(Length::Fixed(row_h))
    .width(Length::Fill);

    if app.settings.show_track_durations && track.duration_ms > 0 {
        fg_row = fg_row.push(
            container(
                text(track.duration_display())
                    .size(11.5)
                    .font(theme::font_mono())
                    .color(TEXT_MUTED),
            )
            .width(Length::Fixed(46.0))
            .align_x(Alignment::End),
        );
    }

    fg_row = fg_row.push(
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
    );

    if let Some((icon_el, msg)) = extra_action {
        fg_row = fg_row.push(
            button(
                container(icon_el)
                    .width(28)
                    .height(28)
                    .align_x(Alignment::Center)
                    .align_y(Alignment::Center),
            )
            .on_press(msg)
            .style(theme::ghost_button_style)
            .padding(0),
        );
    }

    fg_row = fg_row.push(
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

    // Unified single-container hover highlight spanning 100% row width (no split seam!)
    let bg_btn = button(
        space::horizontal()
            .width(Length::Fill)
            .height(Length::Fixed(row_h)),
    )
    .on_press(Message::PlayContextArc {
        tracks: tracks_arc,
        start_index: idx,
        label,
    })
    .style(theme::row_button_style(is_current))
    .padding(0)
    .width(Length::Fill);

    mouse_area(stack![bg_btn, fg_row].width(Length::Fill))
        .on_right_press(Message::OpenContextMenu(ContextMenuTarget::Track(
            track.clone(),
        )))
        .into()
}

fn playlist_cover<'a>(
    app: &'a App,
    pl: &'a PlaylistSummary,
    size: f32,
    r: f32,
) -> Element<'a, Message> {
    pl.thumbnail_url
        .as_ref()
        .and_then(|u| app.art_cache.get(u))
        .map(|h| {
            image(h.clone())
                .width(size)
                .height(size)
                .border_radius(r)
                .content_fit(ContentFit::Cover)
                .into()
        })
        .unwrap_or_else(|| {
            if pl.id == "VLLM" {
                let handles: Vec<_> = app
                    .liked_songs
                    .iter()
                    .filter_map(|t| {
                        t.thumbnail_url
                            .as_ref()
                            .and_then(|u| app.art_cache.get(u).cloned())
                    })
                    .take(4)
                    .collect();
                if handles.len() == 4 {
                    return crate::views::playlist::build_collage_cover(handles, size, r);
                }
            }
            if pl.thumbnail_url.is_some() {
                return ShimmerBox::new(size, size, r, app.anim.phase)
                    .animated(app.settings.animations_enabled)
                    .view();
            }
            container(icons::music_note((size * 0.34).min(38.0), TEXT_SECONDARY))
                .width(size)
                .height(size)
                .align_x(Alignment::Center)
                .align_y(Alignment::Center)
                .style(theme::art_placeholder_style)
                .into()
        })
}

fn playlist_grid<'a>(app: &'a App, matching: &[&'a PlaylistSummary]) -> Element<'a, Message> {
    let pal = app.palette();
    let sidebar_w = if app.settings.sidebar_collapsed {
        80.0
    } else {
        248.0
    };
    let content_w = (app.window_width - sidebar_w - 56.0).max(360.0);
    let cols = if content_w >= 1320.0 {
        5
    } else if content_w >= 1020.0 {
        4
    } else if content_w >= 720.0 {
        3
    } else {
        2
    };
    let gap = 14.0_f32;
    let cell_w = (content_w - gap * (cols as f32 - 1.0)) / cols as f32;
    let art_sz = (cell_w - 22.0).clamp(112.0, 220.0);

    let mut grid = column![].spacing(gap);
    for chunk in matching.chunks(cols) {
        let mut r = row![].spacing(gap).width(Length::Fill);
        for pl in chunk {
            let raw_accent = pl
                .thumbnail_url
                .as_ref()
                .and_then(|u| app.color_for_url(u))
                .unwrap_or(pal.m3.primary);
            let (btn_bg, icon_fg) = theme::contrast_badge_colors(raw_accent);
            let pinned = app.pinned_playlists.iter().any(|p| p.id == pl.id);
            let art_r = pal.art_radius.max(8.0);

            let art = stack![
                playlist_cover(app, pl, art_sz, art_r),
                container(
                    container(icons::play(13.0, icon_fg))
                        .width(34)
                        .height(34)
                        .align_x(Alignment::Center)
                        .align_y(Alignment::Center)
                        .style(move |_| container::Style {
                            background: Some(Background::Color(btn_bg)),
                            border: Border {
                                color: Color::from_rgba(1.0, 1.0, 1.0, 0.16),
                                width: 1.0,
                                radius: Radius::from(17.0),
                            },
                            ..Default::default()
                        }),
                )
                .width(art_sz)
                .height(art_sz)
                .padding(8)
                .align_x(Alignment::End)
                .align_y(Alignment::End),
            ]
            .width(art_sz)
            .height(art_sz);

            let card = mouse_area(
                button(
                    column![
                        art,
                        row![
                            column![
                                text(pl.title.as_str())
                                    .size(13)
                                    .font(theme::font_semibold())
                                    .wrapping(text::Wrapping::None)
                                    .color(TEXT_PRIMARY),
                                text(pl.subtitle.as_str())
                                    .size(FS_MICRO)
                                    .wrapping(text::Wrapping::None)
                                    .color(TEXT_SECONDARY),
                            ]
                            .spacing(2)
                            .clip(true)
                            .width(Length::Fill),
                            if pinned {
                                container(icons::pin(12.0, btn_bg)).into()
                            } else {
                                Element::from(space::horizontal().width(0))
                            },
                        ]
                        .spacing(6)
                        .align_y(Alignment::Center)
                        .width(Length::Fixed(art_sz)),
                    ]
                    .spacing(10)
                    .align_x(Alignment::Center),
                )
                .on_press(Message::OpenPlaylist(pl.id.clone()))
                .style(theme::media_card_button_style(pal))
                .padding(11)
                .width(Length::Fill),
            )
            .on_right_press(Message::OpenContextMenu(ContextMenuTarget::Playlist(
                (*pl).clone(),
            )));

            r = r.push(card);
        }
        for _ in chunk.len()..cols {
            r = r.push(space::horizontal().width(Length::Fill));
        }
        grid = grid.push(r);
    }
    grid.into()
}

fn playlist_list<'a>(app: &'a App, matching: &[&'a PlaylistSummary]) -> Element<'a, Message> {
    let pal = app.palette();
    let is_cs = app.settings.language == AppLanguage::Czech;
    let mut list = column![].spacing(6);
    for pl in matching {
        let pinned = app.pinned_playlists.iter().any(|p| p.id == pl.id);
        let pl_thumb = playlist_cover(app, pl, 46.0, pal.art_radius.min(10.0));
        let row_h = app.settings.ui_density.row_height().max(54.0);

        let bg_btn = button(
            space::horizontal()
                .width(Length::Fill)
                .height(Length::Fixed(row_h)),
        )
        .on_press(Message::OpenPlaylist(pl.id.clone()))
        .style(theme::row_button_style(false))
        .padding(0)
        .width(Length::Fill);

        let fg_row = row![
            pl_thumb,
            column![
                text(pl.title.as_str())
                    .size(14)
                    .wrapping(text::Wrapping::None)
                    .font(theme::font_semibold())
                    .color(TEXT_PRIMARY),
                text(pl.subtitle.as_str())
                    .size(11.5)
                    .wrapping(text::Wrapping::None)
                    .color(TEXT_SECONDARY),
            ]
            .spacing(2)
            .clip(true)
            .width(Length::Fill),
            button(
                row![
                    icons::pin(
                        13.0,
                        if pinned { pal.accent } else { TEXT_SECONDARY },
                    ),
                    text(if pinned {
                        if is_cs { "Připnuto" } else { "Pinned" }
                    } else if is_cs {
                        "Připnout"
                    } else {
                        "Pin"
                    })
                    .size(11.5)
                    .color(if pinned { pal.accent } else { TEXT_SECONDARY }),
                ]
                .spacing(5)
                .align_y(Alignment::Center),
            )
            .on_press(Message::TogglePinPlaylist((*pl).clone()))
            .style(theme::ghost_button_style)
            .padding([6, 10]),
            button(
                container(icons::more(14.5, TEXT_SECONDARY))
                    .width(28)
                    .height(28)
                    .align_x(Alignment::Center)
                    .align_y(Alignment::Center),
            )
            .on_press(Message::OpenContextMenu(ContextMenuTarget::Playlist(
                (*pl).clone(),
            )))
            .style(theme::ghost_button_style)
            .padding(0),
        ]
        .spacing(12)
        .padding([0, 10])
        .height(Length::Fixed(row_h))
        .align_y(Alignment::Center)
        .width(Length::Fill);

        list = list.push(
            mouse_area(
                container(stack![bg_btn, fg_row].width(Length::Fill))
                    .style(theme::card_style_default),
            )
            .on_right_press(Message::OpenContextMenu(ContextMenuTarget::Playlist(
                (*pl).clone(),
            ))),
        );
    }
    list.into()
}
