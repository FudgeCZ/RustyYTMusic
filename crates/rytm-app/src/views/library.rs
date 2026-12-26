use crate::app::App;
use crate::icons;
use crate::message::{ActivePopover, LibraryTab, Message};
use crate::theme::{self, TEXT_MUTED, TEXT_PRIMARY, TEXT_SECONDARY};
use crate::views::home::quick_pick_row;
use crate::widgets::smooth_v;
use iced::border::Radius;
use iced::widget::{button, column, container, image, row, scrollable, space, stack, text, text_input};
use iced::{Alignment, Background, Border, Color, ContentFit, Element, Length};
use rytm_core::PlaylistSummary;

pub fn view(app: &App) -> Element<'_, Message> {
    let pal = app.palette();
    let mut content = column![
        row![
            text("Your Library")
                .size(30)
                .font(theme::font_bold())
                .color(TEXT_PRIMARY),
            space::horizontal(),
            button(
                row![
                    icons::bar_chart(14.0, pal.m3.primary),
                    text("Recap")
                        .size(12)
                        .font(theme::font_medium())
                        .color(TEXT_PRIMARY),
                ]
                .spacing(6)
                .align_y(Alignment::Center),
            )
            .on_press(Message::Navigate(crate::message::Route::Recap))
            .style(theme::pill_button_style(false, pal.m3.primary))
            .padding([7, 14]),
            button(
                row![
                    icons::plus(14.0, TEXT_PRIMARY),
                    text("New Local Playlist")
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
    .padding([22, 26]);

    // Sleek M3 summary stats strip
    let total_playlists = app.remote_playlists.len() + app.local_playlists.len();
    let cache_mb = app.audio_cache_bytes as f32 / (1024.0 * 1024.0);
    let stats_strip = row![
        stat_chip(pal.m3.primary, "Playlists", format!("{total_playlists}")),
        stat_chip(pal.accent, "Liked", format!("{}", app.liked_songs.len())),
        stat_chip(
            Color::from_rgb(0.24, 0.80, 0.48),
            "Offline",
            format!("{} • {:.0} MB", app.offline_tracks.len(), cache_mb),
        ),
        stat_chip(
            Color::from_rgb(0.62, 0.56, 0.98),
            "Local",
            format!("{}", app.local_playlists.len()),
        ),
    ]
    .spacing(10)
    .width(Length::Fill);
    content = content.push(stats_strip);

    let tabs = [
        (LibraryTab::Playlists, "Playlists"),
        (LibraryTab::LikedSongs, "Liked Songs"),
        (LibraryTab::History, "History"),
        (LibraryTab::Offline, "Offline"),
        (LibraryTab::LocalPlaylists, "Local"),
    ];
    let mut tabs_inner = row![].spacing(6).align_y(Alignment::Center);
    for (t, label) in tabs {
        tabs_inner = tabs_inner.push(
            button(text(label).size(12).font(theme::font_medium()).wrapping(text::Wrapping::None))
                .on_press(Message::SelectLibraryTab(t))
                .style(theme::white_chip_style(app.library_tab == t))
                .padding([6, 13]),
        );
    }

    let show_layout_toggle = matches!(app.library_tab, LibraryTab::Playlists | LibraryTab::LocalPlaylists);
    let mut tab_row = row![
        container(
            crate::widgets::smooth_h(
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
    // Keep `text_input` BEFORE the conditional layout toggle so tab switches never shift
    // its child index and drop focus!
    tab_row = tab_row.push(
        text_input("Filter library...", &app.library_filter)
            .on_input(Message::LibraryFilterChanged)
            .style(theme::search_input_style)
            .padding([7, 12])
            .size(12)
            .width(Length::Fixed(150.0)),
    );
    if show_layout_toggle {
        tab_row = tab_row.push(
            container(
                row![
                    button(
                        container(icons::grid_icon(14.0, if app.library_grid_mode { pal.m3.primary } else { TEXT_MUTED }))
                            .width(26)
                            .height(26)
                            .align_x(Alignment::Center)
                            .align_y(Alignment::Center),
                    )
                    .on_press(Message::SetLibraryGridMode(true))
                    .style(theme::ghost_button_style)
                    .padding(0),
                    button(
                        container(icons::list_icon(14.0, if !app.library_grid_mode { pal.m3.primary } else { TEXT_MUTED }))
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

    let q = app.library_filter.to_lowercase();

    match app.library_tab {
        LibraryTab::Playlists => {
            if !app.account.signed_in && app.remote_playlists.is_empty() {
                content = content.push(
                    container(
                        row![
                            icons::user(18.0, pal.accent),
                            text("Sign in with Google or import cookies to sync your YouTube Music library.")
                                .size(13)
                                .color(TEXT_SECONDARY),
                            space::horizontal(),
                            button(
                                text("Sign In")
                                    .size(12)
                                    .font(theme::font_medium())
                                    .color(TEXT_PRIMARY),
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
                .filter(|p| q.is_empty() || p.title.to_lowercase().contains(&q))
                .collect();
            if matching.is_empty() {
                content = content.push(
                    text(crate::i18n::tr(app.settings.language).no_playlists)
                        .size(13)
                        .color(TEXT_MUTED),
                );
            } else if app.library_grid_mode {
                content = content.push(playlist_grid(app, &matching));
            } else {
                content = content.push(playlist_list(app, &matching));
            }
        }
        LibraryTab::LikedSongs => {
            let mut list = column![].spacing(4);
            let tracks: Vec<_> = app
                .liked_songs
                .iter()
                .filter(|t| {
                    q.is_empty()
                        || t.title.to_lowercase().contains(&q)
                        || t.artist_display().to_lowercase().contains(&q)
                })
                .cloned()
                .collect();
            if tracks.is_empty() {
                list = list.push(
                    text("No liked songs loaded yet. Sign in or click Liked Songs in the sidebar.")
                        .size(13)
                        .color(TEXT_MUTED),
                );
            }
            for (idx, t) in tracks.iter().enumerate() {
                list = list.push(quick_pick_row(
                    app,
                    t,
                    tracks.clone(),
                    idx,
                    Some("Liked Songs".into()),
                ));
            }
            content = content.push(list);
        }
        LibraryTab::History => {
            let tracks: Vec<_> = app
                .play_history
                .iter()
                .filter(|t| {
                    q.is_empty()
                        || t.title.to_lowercase().contains(&q)
                        || t.artist_display().to_lowercase().contains(&q)
                })
                .cloned()
                .collect();
            let mut list = column![].spacing(4);
            if tracks.is_empty() {
                list = list.push(text("No recently played tracks yet.").size(13).color(TEXT_MUTED));
            }
            for (idx, t) in tracks.iter().enumerate() {
                list = list.push(quick_pick_row(
                    app,
                    t,
                    tracks.clone(),
                    idx,
                    Some("Recently Played".into()),
                ));
            }
            content = content.push(list);
        }
        LibraryTab::Offline => {
            let tracks: Vec<_> = app
                .offline_tracks
                .iter()
                .filter(|t| {
                    q.is_empty()
                        || t.title.to_lowercase().contains(&q)
                        || t.artist_display().to_lowercase().contains(&q)
                })
                .cloned()
                .collect();
            let mut list = column![].spacing(4);
            if tracks.is_empty() {
                list = list.push(
                    text("No offline tracks downloaded yet. Right-click any track (or click ⋯) and choose Download for Offline.")
                        .size(13)
                        .color(TEXT_MUTED),
                );
            }
            for (idx, t) in tracks.iter().enumerate() {
                let vid = t.video_id.clone();
                list = list.push(
                    row![
                        quick_pick_row(
                            app,
                            t,
                            tracks.clone(),
                            idx,
                            Some("Offline Downloads".into()),
                        ),
                        button(
                            container(icons::trash(15.0, TEXT_SECONDARY))
                                .width(32)
                                .height(32)
                                .align_x(Alignment::Center)
                                .align_y(Alignment::Center),
                        )
                        .on_press(Message::RemoveOffline(vid))
                        .style(theme::ghost_button_style)
                        .padding(0),
                    ]
                    .spacing(6)
                    .align_y(Alignment::Center),
                );
            }
            content = content.push(list);
        }
        LibraryTab::LocalPlaylists => {
            let matching: Vec<_> = app
                .local_playlists
                .iter()
                .filter(|p| q.is_empty() || p.title.to_lowercase().contains(&q))
                .collect();
            if matching.is_empty() {
                content = content.push(
                    text("Create a local playlist to organize tracks offline without a Google account.")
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

fn stat_chip<'a>(accent: Color, label: &'a str, value: String) -> Element<'a, Message> {
    container(
        column![
            text(label.to_uppercase())
                .size(9.5)
                .font(theme::font_semibold())
                .color(TEXT_MUTED),
            text(value)
                .size(17)
                .font(theme::font_bold())
                .color(TEXT_PRIMARY),
        ]
        .spacing(2),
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
            color: Color::from_rgba(accent.r, accent.g, accent.b, 0.20),
            width: 1.0,
            radius: Radius::from(12.0),
        },
        ..Default::default()
    })
    .into()
}

fn playlist_cover<'a>(app: &'a App, pl: &'a PlaylistSummary, size: f32, r: f32) -> Element<'a, Message> {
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
                    .filter_map(|t| t.thumbnail_url.as_ref().and_then(|u| app.art_cache.get(u).cloned()))
                    .take(4)
                    .collect();
                if handles.len() == 4 {
                    return crate::views::playlist::build_collage_cover(handles, size, r);
                }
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
    let cols = 3usize;
    let art_sz = 132.0_f32;
    let mut grid = column![].spacing(14);
    for chunk in matching.chunks(cols) {
        let mut r = row![].spacing(14).width(Length::Fill);
        for pl in chunk {
            let accent = pl
                .thumbnail_url
                .as_ref()
                .and_then(|u| app.color_for_url(u))
                .unwrap_or(pal.m3.primary);
            // Boost dark extracted album colors so the Play badge always pops cleanly
            let max_c = accent.r.max(accent.g).max(accent.b);
            let btn_bg = if max_c < 0.55 {
                let s = (0.72 / max_c.max(0.08)).min(3.5);
                Color::from_rgb((accent.r * s).min(1.0), (accent.g * s).min(1.0), (accent.b * s).min(1.0))
            } else {
                accent
            };
            let lum = 0.2126 * btn_bg.r + 0.7152 * btn_bg.g + 0.0722 * btn_bg.b;
            let icon_fg = if lum > 0.42 {
                Color::from_rgb(0.05, 0.05, 0.06)
            } else {
                Color::WHITE
            };
            let pinned = app.pinned_playlists.iter().any(|p| p.id == pl.id);
            let art = stack![
                playlist_cover(app, pl, art_sz, pal.art_radius.max(8.0)),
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

            let card = button(
                column![
                    art,
                    row![
                        column![
                            text(theme::truncate_ellipsis(&pl.title, 20))
                                .size(13)
                                .font(theme::font_semibold())
                                .wrapping(text::Wrapping::None)
                                .color(TEXT_PRIMARY),
                            text(theme::truncate_ellipsis(&pl.subtitle, 24))
                                .size(11)
                                .wrapping(text::Wrapping::None)
                                .color(TEXT_SECONDARY),
                        ]
                        .spacing(2)
                        .clip(true)
                        .width(Length::Fill),
                        if pinned {
                            container(icons::pin(11.5, accent)).into()
                        } else {
                            Element::from(space::horizontal().width(0))
                        },
                    ]
                    .align_y(Alignment::Center)
                    .width(Length::Fixed(art_sz)),
                ]
                .spacing(9)
                .align_x(Alignment::Center),
            )
            .on_press(Message::OpenPlaylist(pl.id.clone()))
            .style(theme::media_card_button_style(pal))
            .padding(11)
            .width(Length::Fill);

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
    let mut list = column![].spacing(6);
    for pl in matching {
        let pinned = app.pinned_playlists.iter().any(|p| p.id == pl.id);
        let pl_thumb = playlist_cover(app, pl, 44.0, pal.art_radius.min(10.0));
        list = list.push(
            container(
                row![
                    button(
                        row![
                            pl_thumb,
                            column![
                                text(theme::truncate_ellipsis(&pl.title, 48))
                                    .size(14)
                                    .wrapping(text::Wrapping::None)
                                    .font(theme::font_semibold())
                                    .color(TEXT_PRIMARY),
                                text(theme::truncate_ellipsis(&pl.subtitle, 52))
                                    .size(11.5)
                                    .wrapping(text::Wrapping::None)
                                    .color(TEXT_SECONDARY),
                            ]
                            .spacing(2)
                            .clip(true),
                        ]
                        .spacing(12)
                        .align_y(Alignment::Center),
                    )
                    .on_press(Message::OpenPlaylist(pl.id.clone()))
                    .style(theme::ghost_button_style)
                    .padding([6, 8])
                    .width(Length::Fill),
                    button(
                        row![
                            icons::pin(
                                13.0,
                                if pinned { pal.accent } else { TEXT_SECONDARY },
                            ),
                            text(if pinned { "Pinned" } else { "Pin" })
                                .size(11)
                                .color(if pinned { pal.accent } else { TEXT_SECONDARY }),
                        ]
                        .spacing(5)
                        .align_y(Alignment::Center),
                    )
                    .on_press(Message::TogglePinPlaylist((*pl).clone()))
                    .style(theme::ghost_button_style)
                    .padding([6, 10]),
                ]
                .align_y(Alignment::Center),
            )
            .style(theme::card_style_default)
            .padding([4, 8]),
        );
    }
    list.into()
}
