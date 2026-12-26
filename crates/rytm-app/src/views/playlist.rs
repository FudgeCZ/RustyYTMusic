use crate::app::App;
use crate::icons;
use crate::message::{ContextMenuTarget, Message, PlaylistSort};
use crate::theme::{self, SPOTIFY_GREEN, TEXT_MUTED, TEXT_PRIMARY, TEXT_SECONDARY};
use iced::border::Radius;
use iced::widget::{
    button, column, container, image, mouse_area, row, rule, scrollable, space, text, text_input,
};
use iced::{Alignment, Border, ContentFit, Element, Length};
use rytm_core::{LikeStatus, PlaylistSummary};

pub fn view(app: &App) -> Element<'_, Message> {
    let pal = app.palette();
    let Some(pl) = &app.active_playlist else {
        return container(
            column![
                text("Loading playlist...").size(14).color(TEXT_SECONDARY),
                text("If this takes too long, the playlist may be unavailable or offline.")
                    .size(12)
                    .color(TEXT_MUTED),
                button(
                    text("Go Back")
                        .size(12)
                        .font(theme::font_medium())
                        .color(TEXT_PRIMARY),
                )
                .on_press(Message::NavBack)
                .style(theme::pill_button_style(false, pal.accent))
                .padding([6, 16]),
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
            for t in &pl.tracks {
                if let Some(u) = &t.thumbnail_url {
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
            .unwrap_or_else(|| format!("{} tracks", pl.tracks.len())),
        thumbnail_url: pl.thumbnail_url.clone(),
        is_local: pl.is_local,
        is_pinned,
        track_count: Some(pl.tracks.len()),
    };

    let q = app.playlist_filter.to_lowercase();
    let mut filtered: Vec<_> = pl
        .tracks
        .iter()
        .filter(|t| {
            q.is_empty()
                || t.title.to_lowercase().contains(&q)
                || t.artist_display().to_lowercase().contains(&q)
                || t.album
                    .as_ref()
                    .map(|a| a.name.to_lowercase().contains(&q))
                    .unwrap_or(false)
        })
        .cloned()
        .collect();

    match app.playlist_sort {
        PlaylistSort::Default => {}
        PlaylistSort::Title => {
            filtered.sort_by(|a, b| a.title.to_lowercase().cmp(&b.title.to_lowercase()))
        }
        PlaylistSort::Artist => filtered.sort_by(|a, b| {
            a.artist_display()
                .to_lowercase()
                .cmp(&b.artist_display().to_lowercase())
        }),
        PlaylistSort::Duration => filtered.sort_by_key(|t| t.duration_ms),
    }

    let hero_bg = pal.hero_gradient(0.45);
    let kind_label = if pl.is_album {
        "ALBUM"
    } else if pl.is_local {
        "LOCAL PLAYLIST"
    } else {
        "PLAYLIST"
    };

    let mut hero_meta = column![
        text(kind_label)
            .size(11)
            .font(theme::font_semibold())
            .color(TEXT_SECONDARY),
        text(pl.title.as_str())
            .size(34)
            .font(theme::font_bold())
            .color(TEXT_PRIMARY),
    ]
    .spacing(8);

    if let Some(desc) = &pl.description {
        let short: String = desc.chars().take(180).collect();
        hero_meta = hero_meta.push(text(short).size(12).color(TEXT_SECONDARY));
    }

    let author_fallback = if pl.is_local {
        crate::i18n::tr(app.settings.language).local_playlist
    } else {
        "YouTube Music"
    };
    let meta_line = format!(
        "{} • {} tracks",
        pl.author.as_deref().unwrap_or(author_fallback),
        pl.tracks.len()
    );
    hero_meta = hero_meta.push(text(meta_line).size(12).color(TEXT_MUTED));

    let play_tracks = filtered.clone();
    let actions = row![
        button(
            row![
                icons::play(14.0, iced::Color::from_rgb(0.05, 0.05, 0.06)),
                text("Play")
                    .size(13)
                    .font(theme::font_semibold())
                    .color(iced::Color::from_rgb(0.05, 0.05, 0.06)),
            ]
            .spacing(8)
            .align_y(Alignment::Center),
        )
        .on_press_maybe((!play_tracks.is_empty()).then_some(Message::PlayContext {
            tracks: play_tracks.clone(),
            start_index: 0,
            label: Some(pl.title.clone()),
        }))
        .style(theme::pill_button_style(true, iced::Color::WHITE))
        .padding([9, 22]),
        button(
            row![
                icons::download(13.0, TEXT_PRIMARY),
                text("Download All")
                    .size(12)
                    .font(theme::font_medium())
                    .color(TEXT_PRIMARY),
            ]
            .spacing(7)
            .align_y(Alignment::Center),
        )
        .on_press(Message::DownloadPlaylistOffline)
        .style(theme::pill_button_style(false, pal.accent))
        .padding([9, 15]),
        button(
            row![
                icons::pin(13.0, if is_pinned { pal.accent } else { TEXT_PRIMARY }),
                text(if is_pinned { "Pinned" } else { "Pin" })
                    .size(12)
                    .font(theme::font_medium())
                    .color(TEXT_PRIMARY),
            ]
            .spacing(7)
            .align_y(Alignment::Center),
        )
        .on_press(Message::TogglePinPlaylist(summary))
        .style(theme::pill_button_style(false, pal.accent))
        .padding([9, 15]),
    ]
    .spacing(10);

    hero_meta = hero_meta.push(actions);

    let hero = container(row![thumb, hero_meta].spacing(24).align_y(Alignment::End))
        .padding([26, 26])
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
        button(text(lbl).size(11.5).font(theme::font_medium()))
            .on_press(Message::PlaylistSortChanged(s))
            .style(theme::pill_button_style(app.playlist_sort == s, pal.accent))
            .padding([5, 12])
    };

    let toolbar = row![
        text_input("Find in playlist...", &app.playlist_filter)
            .on_input(Message::PlaylistFilterChanged)
            .style(theme::search_input_style)
            .padding([7, 14])
            .size(12)
            .width(Length::Fixed(240.0)),
        space::horizontal(),
        text("Sort:").size(11).color(TEXT_MUTED),
        sort_btn(PlaylistSort::Default, "Order"),
        sort_btn(PlaylistSort::Title, "Title"),
        sort_btn(PlaylistSort::Artist, "Artist"),
        sort_btn(PlaylistSort::Duration, "Duration"),
    ]
    .spacing(7)
    .align_y(Alignment::Center);

    let col_header_inner = row![
        text("#")
            .size(11)
            .font(theme::font_semibold())
            .color(TEXT_MUTED)
            .align_x(Alignment::Center)
            .width(Length::Fixed(32.0)),
        space::horizontal().width(Length::Fixed(42.0)),
        text("TITLE")
            .size(11)
            .font(theme::font_semibold())
            .color(TEXT_MUTED)
            .width(Length::FillPortion(5)),
        text("ALBUM")
            .size(11)
            .font(theme::font_semibold())
            .color(TEXT_MUTED)
            .width(Length::FillPortion(3)),
        container(icons::clock(13.0, TEXT_MUTED))
            .width(Length::Fixed(48.0))
            .align_x(Alignment::End),
    ]
    .spacing(10)
    .align_y(Alignment::Center);

    let col_header = row![
        container(col_header_inner)
            .padding([2, 10])
            .width(Length::Fill),
        space::horizontal().width(Length::Fixed(60.0)),
    ]
    .align_y(Alignment::Center);

    let mut rows_col = column![
        col_header,
        rule::horizontal(1).style(theme::hairline_rule_style),
    ]
    .spacing(4);

    if filtered.is_empty() {
        let empty_msg = if pl.tracks.is_empty() {
            if pl.is_local {
                "This playlist is empty. Right-click any song and choose Add to add tracks."
            } else {
                "No tracks found in this playlist."
            }
        } else {
            crate::i18n::tr(app.settings.language).no_tracks_match
        };
        rows_col = rows_col.push(
            container(text(empty_msg).size(13).color(TEXT_MUTED))
                .padding([16, 12]),
        );
    }
    for (idx, track) in filtered.iter().enumerate() {
        let is_current = app
            .queue
            .current
            .as_ref()
            .map(|c| c.video_id == track.video_id)
            .unwrap_or(false);
        let is_offline = app.is_track_offline(&track.video_id);
        let liked = track.like_status == LikeStatus::Liked;

        let t_thumb: Element<'_, Message> = track
            .thumbnail_url
            .as_ref()
            .and_then(|u| app.art_cache.get(u))
            .map(|h| {
                image(h.clone())
                    .width(42)
                    .height(42)
                    .border_radius(6.0)
                    .content_fit(ContentFit::Cover)
                    .into()
            })
            .unwrap_or_else(|| {
                container(icons::music_note(14.0, TEXT_MUTED))
                    .width(42)
                    .height(42)
                    .align_x(Alignment::Center)
                    .align_y(Alignment::Center)
                    .style(theme::art_placeholder_style)
                    .into()
            });

        let main_row = button(
            row![
                text(format!("{}", idx + 1))
                    .size(12)
                    .font(theme::font_medium())
                    .align_x(Alignment::Center)
                    .color(if is_current { pal.accent } else { TEXT_MUTED })
                    .width(Length::Fixed(32.0)),
                t_thumb,
                column![
                    row![
                        text(theme::truncate_ellipsis(&track.title, 46))
                            .size(13)
                            .wrapping(text::Wrapping::None)
                            .font(theme::font_semibold())
                            .color(if is_current {
                                pal.accent
                            } else {
                                TEXT_PRIMARY
                            }),
                        if is_offline {
                            container(icons::check(12.0, SPOTIFY_GREEN)).padding([0, 6])
                        } else {
                            container(space::horizontal().width(0))
                        },
                    ]
                    .align_y(Alignment::Center)
                    .clip(true),
                    text(theme::truncate_ellipsis(&track.artist_display(), 48))
                        .size(11.5)
                        .wrapping(text::Wrapping::None)
                        .color(TEXT_SECONDARY),
                ]
                .spacing(2)
                .clip(true)
                .width(Length::FillPortion(5)),
                text(theme::truncate_ellipsis(
                    &track
                        .album
                        .as_ref()
                        .map(|a| a.name.clone())
                        .unwrap_or_default(),
                    32,
                ))
                .size(12)
                .wrapping(text::Wrapping::None)
                .color(TEXT_MUTED)
                .width(Length::FillPortion(3)),
                text(track.duration_display())
                    .size(12)
                    .align_x(Alignment::End)
                    .color(TEXT_SECONDARY)
                    .width(Length::Fixed(48.0)),
            ]
            .spacing(10)
            .align_y(Alignment::Center),
        )
        .on_press(Message::PlayContext {
            tracks: filtered.clone(),
            start_index: idx,
            label: Some(pl.title.clone()),
        })
        .style(theme::row_button_style(is_current))
        .padding([7, 10])
        .width(Length::Fill);

        let like_btn = button(
            container(if liked {
                icons::heart_filled(15.0, pal.accent)
            } else {
                icons::heart(15.0, TEXT_MUTED)
            })
            .width(30)
            .height(30)
            .align_x(Alignment::Center)
            .align_y(Alignment::Center),
        )
        .on_press(Message::ToggleLike(track.clone()))
        .style(theme::ghost_button_style)
        .padding(0);

        let menu_btn = button(
            container(icons::more(15.0, TEXT_SECONDARY))
                .width(30)
                .height(30)
                .align_x(Alignment::Center)
                .align_y(Alignment::Center),
        )
        .on_press(Message::OpenContextMenu(ContextMenuTarget::Track(
            track.clone(),
        )))
        .style(theme::ghost_button_style)
        .padding(0);

        rows_col = rows_col.push(
            mouse_area(row![main_row, like_btn, menu_btn].align_y(Alignment::Center))
                .on_right_press(Message::OpenContextMenu(ContextMenuTarget::Track(
                    track.clone(),
                ))),
        );
    }

    let body = column![toolbar, rows_col]
        .spacing(16)
        .padding([12, 24]);

    crate::widgets::smooth_v(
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
            color: iced::Color::from_rgba(1.0, 1.0, 1.0, 0.08),
        },
        ..Default::default()
    })
    .into()
}
