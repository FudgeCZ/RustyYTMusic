use crate::app::App;
use crate::icons;
use crate::message::{ActivePopover, LibraryTab, Message};
use crate::theme::{self, TEXT_MUTED, TEXT_PRIMARY, TEXT_SECONDARY};
use crate::views::home::quick_pick_row;
use iced::widget::{button, column, container, image, row, scrollable, space, text, text_input};
use iced::{Alignment, ContentFit, Element, Length};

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
        .align_y(Alignment::Center),
    ]
    .spacing(18)
    .padding([22, 24]);

    let tabs = [
        (LibraryTab::Playlists, "Playlists"),
        (LibraryTab::LikedSongs, "Liked Songs"),
        (LibraryTab::History, "History"),
        (LibraryTab::Offline, "Offline"),
        (LibraryTab::LocalPlaylists, "Local"),
    ];
    let mut tab_row = row![].spacing(8).align_y(Alignment::Center);
    for (t, label) in tabs {
        tab_row = tab_row.push(
            button(text(label).size(12).font(theme::font_medium()))
                .on_press(Message::SelectLibraryTab(t))
                .style(theme::white_chip_style(app.library_tab == t))
                .padding([6, 15]),
        );
    }
    tab_row = tab_row.push(space::horizontal()).push(
        text_input("Filter library...", &app.library_filter)
            .on_input(Message::LibraryFilterChanged)
            .style(theme::search_input_style)
            .padding([7, 14])
            .size(12)
            .width(Length::Fixed(220.0)),
    );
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
            let mut list = column![].spacing(8);
            let matching: Vec<_> = app
                .remote_playlists
                .iter()
                .chain(app.local_playlists.iter())
                .filter(|p| q.is_empty() || p.title.to_lowercase().contains(&q))
                .collect();
            if matching.is_empty() {
                list = list.push(
                    text(crate::i18n::tr(app.settings.language).no_playlists)
                        .size(13)
                        .color(TEXT_MUTED),
                );
            }
            for pl in matching {
                let pinned = app.pinned_playlists.iter().any(|p| p.id == pl.id);
                let pl_thumb: Element<'_, Message> = pl
                    .thumbnail_url
                    .as_ref()
                    .and_then(|u| app.art_cache.get(u))
                    .map(|h| {
                        image(h.clone())
                            .width(42)
                            .height(42)
                            .border_radius(pal.art_radius.min(10.0))
                            .content_fit(ContentFit::Cover)
                            .into()
                    })
                    .unwrap_or_else(|| {
                        if pl.id == "VLLM" {
                            let handles: Vec<_> = app
                                .liked_songs
                                .iter()
                                .filter_map(|t| {
                                    t.thumbnail_url.as_ref().and_then(|u| app.art_cache.get(u).cloned())
                                })
                                .take(4)
                                .collect();
                            if handles.len() == 4 {
                                return crate::views::playlist::build_collage_cover(
                                    handles,
                                    42.0,
                                    pal.art_radius.min(10.0),
                                );
                            }
                        }
                        container(icons::music_note(16.0, TEXT_SECONDARY))
                            .width(42)
                            .height(42)
                            .align_x(Alignment::Center)
                            .align_y(Alignment::Center)
                            .style(theme::art_placeholder_style)
                            .into()
                    });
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
                            .on_press(Message::TogglePinPlaylist(pl.clone()))
                            .style(theme::ghost_button_style)
                            .padding([6, 10]),
                        ]
                        .align_y(Alignment::Center),
                    )
                    .style(theme::card_style_default)
                    .padding([4, 8]),
                );
            }
            content = content.push(list);
        }
        LibraryTab::LikedSongs => {
            let mut list = column![].spacing(6);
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
            let mut list = column![].spacing(6);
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
            let mut list = column![].spacing(6);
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
            let mut list = column![].spacing(8);
            if app.local_playlists.is_empty() {
                list = list.push(
                    text("Create a local playlist to organize tracks offline without a Google account.")
                        .size(13)
                        .color(TEXT_MUTED),
                );
            }
            for pl in app
                .local_playlists
                .iter()
                .filter(|p| q.is_empty() || p.title.to_lowercase().contains(&q))
            {
                let pl_thumb: Element<'_, Message> = pl
                    .thumbnail_url
                    .as_ref()
                    .and_then(|u| app.art_cache.get(u))
                    .map(|h| {
                        image(h.clone())
                            .width(42)
                            .height(42)
                            .border_radius(pal.art_radius.min(10.0))
                            .content_fit(ContentFit::Cover)
                            .into()
                    })
                    .unwrap_or_else(|| {
                        if pl.id == "VLLM" {
                            let handles: Vec<_> = app
                                .liked_songs
                                .iter()
                                .filter_map(|t| {
                                    t.thumbnail_url.as_ref().and_then(|u| app.art_cache.get(u).cloned())
                                })
                                .take(4)
                                .collect();
                            if handles.len() == 4 {
                                return crate::views::playlist::build_collage_cover(
                                    handles,
                                    42.0,
                                    pal.art_radius.min(10.0),
                                );
                            }
                        }
                        container(icons::music_note(16.0, TEXT_SECONDARY))
                            .width(42)
                            .height(42)
                            .align_x(Alignment::Center)
                            .align_y(Alignment::Center)
                            .style(theme::art_placeholder_style)
                            .into()
                    });
                list = list.push(
                    container(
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
                    )
                    .style(theme::card_style_default)
                    .padding([4, 8]),
                );
            }
            content = content.push(list);
        }
    }

    crate::widgets::smooth_v(
        scrollable(content)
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
