use crate::app::App;
use crate::icons;
use crate::message::{ContextMenuTarget, Message, Route};
use crate::theme::{self, TEXT_MUTED, TEXT_PRIMARY, TEXT_SECONDARY};
use iced::border::Radius;
use iced::gradient::Linear;
use iced::widget::{
    button, column, container, image, mouse_area, row, scrollable, space, stack, text,
};
use iced::{
    Alignment, Background, Border, Color, ContentFit, Element, Length, Padding, Radians,
    Shadow, Vector,
};
use rytm_core::{AppLanguage, HomeFeed, MediaCard, MediaCardKind, Track};
use std::collections::HashSet;

pub fn view<'a>(
    app: &'a App,
    feed: &'a HomeFeed,
    title: &'a str,
    loading: bool,
) -> Element<'a, Message> {
    let pal = app.palette();
    let s = crate::i18n::tr(app.settings.language);
    let is_cs = app.settings.language == AppLanguage::Czech;
    let hero_bg = pal.hero_gradient(1.0);

    let greeting = if app.account.signed_in {
        let name = app.account.display_name.as_deref().unwrap_or("");
        if !name.is_empty() {
            if is_cs {
                format!("Vítej zpět, {name}")
            } else {
                format!("Welcome back, {name}")
            }
        } else {
            title.to_string()
        }
    } else {
        title.to_string()
    };

    let subtitle_hint = if app.account.signed_in {
        if is_cs {
            "Připraveno přesně podle tvého poslechu"
        } else {
            "Picked for you from your listening history"
        }
    } else if is_cs {
        "Objevuj hudbu, žebříčky a nové singly"
    } else {
        "Discover trending mixes, hits, and new releases"
    };

    let mut header_col = column![].spacing(16);
    if app.settings.show_home_greeting {
        header_col = header_col.push(
            column![
                text(greeting)
                    .size(32)
                    .font(theme::font_bold())
                    .color(TEXT_PRIMARY),
                text(subtitle_hint)
                    .size(12.5)
                    .font(theme::font_regular())
                    .color(Color::from_rgba(1.0, 1.0, 1.0, 0.62)),
            ]
            .spacing(4),
        );
    }

    if !feed.mood_chips.is_empty() {
        let mut chips = row![
            button(text(s.all).size(12).font(theme::font_medium()))
                .on_press(Message::MoodChipSelected(None))
                .style(theme::white_chip_style(app.selected_mood_params.is_none()))
                .padding([6, 15]),
        ]
        .spacing(8);

        for chip in feed.mood_chips.iter().take(14) {
            let active = app.selected_mood_params.as_deref() == chip.params.as_deref()
                && chip.params.is_some();
            chips = chips.push(
                button(text(chip.title.as_str()).size(12).font(theme::font_medium()))
                    .on_press(Message::MoodChipSelected(chip.params.clone()))
                    .style(theme::white_chip_style(active))
                    .padding([6, 15]),
            );
        }
        header_col = header_col.push(crate::widgets::smooth_h(
            scrollable(container(chips).padding(Padding {
                top: 0.0,
                right: 0.0,
                bottom: 8.0,
                left: 0.0,
            }))
            .style(theme::subtle_scrollable_style)
            .direction(scrollable::Direction::Horizontal(
                scrollable::Scrollbar::new().width(3).scroller_width(3),
            )),
        ));
    }

    // ---- Compact Spotify-style 2x3 Quick Jump Grid inside the hero ----
    if app.settings.show_home_quick_grid {
        let quick_tiles = build_quick_jump_tiles(app, feed, is_cs);
        if !quick_tiles.is_empty() {
            let has_row2 = quick_tiles.len() >= 4;
            let mut row1 = row![].spacing(10).width(Length::Fill);
            let mut row2 = row![].spacing(10).width(Length::Fill);
            for (i, tile) in quick_tiles.into_iter().take(6).enumerate() {
                if i < 3 {
                    row1 = row1.push(tile);
                } else {
                    row2 = row2.push(tile);
                }
            }
            let mut grid = column![row1].spacing(10).width(Length::Fill);
            if has_row2 {
                grid = grid.push(row2);
            }
            header_col = header_col.push(grid);
        }
    }

    let hero = container(header_col)
        .padding(Padding {
            top: 24.0,
            right: 24.0,
            bottom: 18.0,
            left: 24.0,
        })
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

    let mut sections_col = column![].spacing(28).padding(Padding {
        top: 6.0,
        right: 24.0,
        bottom: 18.0,
        left: 24.0,
    });

    if loading && feed.sections.is_empty() {
        sections_col = sections_col.push(
            container(
                row![
                    icons::music_note(18.0, TEXT_MUTED),
                    text(s.loading_feed).size(14).color(TEXT_SECONDARY),
                ]
                .spacing(10)
                .align_y(Alignment::Center),
            )
            .padding([20, 4]),
        );
    } else if !loading && feed.sections.is_empty() {
        sections_col = sections_col.push(
            container(
                column![
                    icons::radio(26.0, TEXT_MUTED),
                    text(if is_cs {
                        "Nepodařilo se načíst obsah"
                    } else {
                        "Couldn't load your feed"
                    })
                    .size(15.5)
                    .font(theme::font_semibold())
                    .color(TEXT_PRIMARY),
                    text(if is_cs {
                        "Zkontrolujte připojení k internetu a zkuste to znovu."
                    } else {
                        "Check your internet connection and try again."
                    })
                    .size(12.5)
                    .color(TEXT_SECONDARY),
                    button(
                        text(if is_cs { "Zkusit znovu" } else { "Retry" })
                            .size(12.5)
                            .font(theme::font_semibold()),
                    )
                    .on_press(Message::MoodChipSelected(app.selected_mood_params.clone()))
                    .style(theme::pill_button_style(true, pal.m3.primary))
                    .padding([7, 18]),
                ]
                .spacing(10)
                .align_x(Alignment::Center),
            )
            .width(Length::Fill)
            .padding([36, 20])
            .align_x(Alignment::Center)
            .style(theme::card_style_default),
        );
    }

    for section in &feed.sections {
        let mut sec_col = column![].spacing(12);
        let item_count = if !section.tracks.is_empty() {
            section.tracks.len()
        } else {
            section.cards.len()
        };

        let mut header_row = row![]
            .spacing(10)
            .align_y(Alignment::End)
            .width(Length::Fill);

        let mut title_block = column![].spacing(2);
        if let Some(sub) = &section.subtitle {
            title_block = title_block.push(
                text(sub.to_uppercase())
                    .size(10.5)
                    .font(theme::font_semibold())
                    .color(pal.m3.primary),
            );
        }
        title_block = title_block.push(
            row![
                text(section.title.as_str())
                    .size(22)
                    .font(theme::font_bold())
                    .color(TEXT_PRIMARY),
                container(
                    text(format!("{item_count}"))
                        .size(10.5)
                        .font(theme::font_semibold())
                        .color(TEXT_MUTED),
                )
                .padding([2, 7])
                .style(|_| container::Style {
                    background: Some(Background::Color(Color::from_rgba(1.0, 1.0, 1.0, 0.06))),
                    border: Border {
                        radius: Radius::from(999.0),
                        ..Default::default()
                    },
                    ..Default::default()
                }),
            ]
            .spacing(8)
            .align_y(Alignment::Center),
        );
        header_row = header_row.push(title_block).push(space::horizontal());

        if !section.tracks.is_empty() {
            let play_tracks = section.tracks.clone();
            let play_label = section.title.clone();
            header_row = header_row.push(
                button(
                    row![
                        icons::play(11.0, pal.m3.on_primary_container),
                        text(if is_cs { "Přehrát vše" } else { "Play All" })
                            .size(11.5)
                            .font(theme::font_semibold())
                            .color(pal.m3.on_primary_container),
                    ]
                    .spacing(6)
                    .align_y(Alignment::Center),
                )
                .on_press(Message::PlayContext {
                    tracks: play_tracks,
                    start_index: 0,
                    label: Some(play_label),
                })
                .style(move |_, status| {
                    let hovered = matches!(status, button::Status::Hovered);
                    button::Style {
                        background: Some(Background::Color(Color::from_rgba(
                            pal.m3.primary_container.r,
                            pal.m3.primary_container.g,
                            pal.m3.primary_container.b,
                            if hovered { 0.95 } else { 0.68 },
                        ))),
                        text_color: pal.m3.on_primary_container,
                        border: Border {
                            radius: Radius::from(999.0),
                            ..Default::default()
                        },
                        ..Default::default()
                    }
                })
                .padding([5, 13]),
            );
        }

        sec_col = sec_col.push(header_row);

        if !section.tracks.is_empty() {
            let mut left_col = column![].spacing(6).width(Length::Fill);
            let mut right_col = column![].spacing(6).width(Length::Fill);
            let all_tracks = section.tracks.clone();

            for (idx, track) in section.tracks.iter().take(12).enumerate() {
                let row_el = quick_pick_row(
                    app,
                    track,
                    all_tracks.clone(),
                    idx,
                    Some(section.title.clone()),
                );
                if idx % 2 == 0 {
                    left_col = left_col.push(row_el);
                } else {
                    right_col = right_col.push(row_el);
                }
            }
            sec_col = sec_col.push(row![left_col, right_col].spacing(14));
        }

        if !section.cards.is_empty() {
            let mut card_row = row![].spacing(14);
            for card in section.cards.iter().take(15) {
                card_row = card_row.push(media_card_view(app, card));
            }
            sec_col = sec_col.push(crate::widgets::smooth_h(
                scrollable(container(card_row).padding(Padding {
                    top: 0.0,
                    right: 4.0,
                    bottom: 14.0,
                    left: 0.0,
                }))
                .style(theme::subtle_scrollable_style)
                .direction(scrollable::Direction::Horizontal(
                    scrollable::Scrollbar::new().width(4).scroller_width(4),
                )),
            ));
        }

        sections_col = sections_col.push(sec_col);
    }

    sections_col = sections_col.push(space::vertical().height(16));

    crate::widgets::smooth_v(
        scrollable(column![hero, sections_col].spacing(8))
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

fn build_quick_jump_tiles<'a>(
    app: &'a App,
    feed: &'a HomeFeed,
    is_cs: bool,
) -> Vec<Element<'a, Message>> {
    let pal = app.palette();
    let mut tiles: Vec<Element<'a, Message>> = Vec::with_capacity(6);
    let mut seen_titles: HashSet<String> = HashSet::new();

    // Tile 1: Liked Songs gradient tile
    let liked_title = if is_cs {
        "Oblíbené skladby"
    } else {
        "Liked Songs"
    };
    let liked_sub = if app.liked_songs.is_empty() {
        "Playlist".to_string()
    } else {
        format!(
            "{} {}",
            app.liked_songs.len(),
            if is_cs { "skladeb" } else { "songs" }
        )
    };
    let liked_art = container(icons::heart_filled(20.0, Color::WHITE))
        .width(56)
        .height(56)
        .align_x(Alignment::Center)
        .align_y(Alignment::Center)
        .style(|_| container::Style {
            background: Some(Background::Gradient(iced::Gradient::Linear(
                Linear::new(Radians(2.4))
                    .add_stop(0.0, Color::from_rgb(0.32, 0.22, 0.90))
                    .add_stop(1.0, Color::from_rgb(0.92, 0.24, 0.56)),
            ))),
            border: Border {
                radius: Radius {
                    top_left: 10.0,
                    bottom_left: 10.0,
                    top_right: 0.0,
                    bottom_right: 0.0,
                },
                ..Default::default()
            },
            ..Default::default()
        });
    tiles.push(quick_tile_shell(
        liked_art.into(),
        liked_title.to_string(),
        liked_sub,
        pal.accent,
        Message::Navigate(Route::Playlist("VLLM".into())),
    ));
    seen_titles.insert(liked_title.to_lowercase());

    // Fill from recent play history first (real personal listening!)
    for tr in &app.play_history {
        if tiles.len() >= 6 {
            break;
        }
        if !seen_titles.insert(tr.title.to_lowercase()) {
            continue;
        }
        let thumb: Element<'a, Message> = tr
            .thumbnail_url
            .as_ref()
            .and_then(|u| app.art_cache.get(u))
            .map(|h| {
                image(h.clone())
                    .width(56)
                    .height(56)
                    .content_fit(ContentFit::Cover)
                    .into()
            })
            .unwrap_or_else(|| {
                crate::widgets::ShimmerBox::new(56.0, 56.0, 0.0, app.anim.phase).view()
            });
        let accent = app.card_accent_color(tr.thumbnail_url.as_deref());
        tiles.push(quick_tile_shell(
            thumb,
            tr.title.clone(),
            tr.artist_display(),
            accent,
            Message::PlayTrack {
                track: tr.clone(),
                context_label: Some(if is_cs {
                    "Naposledy přehrané".into()
                } else {
                    "Recently Played".into()
                }),
            },
        ));
    }

    // Top up from the first Home section cards if history has fewer than 5 items
    if tiles.len() < 6 {
        for sec in &feed.sections {
            for card in &sec.cards {
                if tiles.len() >= 6 {
                    break;
                }
                if !seen_titles.insert(card.title.to_lowercase()) {
                    continue;
                }
                let thumb: Element<'a, Message> = card
                    .thumbnail_url
                    .as_ref()
                    .and_then(|u| app.art_cache.get(u))
                    .map(|h| {
                        image(h.clone())
                            .width(56)
                            .height(56)
                            .content_fit(ContentFit::Cover)
                            .into()
                    })
                    .unwrap_or_else(|| {
                        crate::widgets::ShimmerBox::new(56.0, 56.0, 0.0, app.anim.phase).view()
                    });
                let accent = app.card_accent_color(card.thumbnail_url.as_deref());
                tiles.push(quick_tile_shell(
                    thumb,
                    card.title.clone(),
                    card.subtitle.clone(),
                    accent,
                    Message::OpenCard(card.clone()),
                ));
            }
        }
    }

    tiles
}

fn quick_tile_shell<'a>(
    art: Element<'a, Message>,
    title: String,
    subtitle: String,
    accent: Color,
    msg: Message,
) -> Element<'a, Message> {
    let lum = 0.299 * accent.r + 0.587 * accent.g + 0.114 * accent.b;
    let icon_fg = if lum > 0.56 {
        Color::from_rgb(0.06, 0.07, 0.09)
    } else {
        Color::WHITE
    };

    button(
        row![
            container(art)
                .width(56)
                .height(56)
                .clip(true),
            column![
                text(theme::truncate_ellipsis(&title, 22))
                    .size(12.5)
                    .font(theme::font_semibold())
                    .wrapping(text::Wrapping::None)
                    .color(TEXT_PRIMARY),
                text(theme::truncate_ellipsis(&subtitle, 24))
                    .size(10.5)
                    .font(theme::font_regular())
                    .wrapping(text::Wrapping::None)
                    .color(TEXT_SECONDARY),
            ]
            .spacing(2)
            .clip(true)
            .width(Length::Fill),
            container(icons::play(11.0, icon_fg))
                .width(28)
                .height(28)
                .align_x(Alignment::Center)
                .align_y(Alignment::Center)
                .style(move |_| container::Style {
                    background: Some(Background::Color(Color::from_rgba(
                        accent.r, accent.g, accent.b, 0.88,
                    ))),
                    border: Border {
                        radius: Radius::from(14.0),
                        ..Default::default()
                    },
                    ..Default::default()
                }),
            space::horizontal().width(8),
        ]
        .spacing(10)
        .align_y(Alignment::Center)
        .width(Length::Fill),
    )
    .on_press(msg)
    .width(Length::FillPortion(1))
    .height(Length::Fixed(56.0))
    .padding(0)
    .clip(true)
    .style(move |_, status| {
        let hovered = matches!(status, button::Status::Hovered);
        let pressed = matches!(status, button::Status::Pressed);
        button::Style {
            background: Some(Background::Color(if pressed {
                Color::from_rgba(1.0, 1.0, 1.0, 0.14)
            } else if hovered {
                Color::from_rgba(1.0, 1.0, 1.0, 0.105)
            } else {
                Color::from_rgba(1.0, 1.0, 1.0, 0.055)
            })),
            text_color: TEXT_PRIMARY,
            border: Border {
                color: if hovered {
                    Color::from_rgba(1.0, 1.0, 1.0, 0.14)
                } else {
                    Color::from_rgba(1.0, 1.0, 1.0, 0.06)
                },
                width: 1.0,
                radius: Radius::from(10.0),
            },
            ..Default::default()
        }
    })
    .into()
}

pub fn quick_pick_row<'a>(
    app: &'a App,
    track: &Track,
    context: Vec<Track>,
    idx: usize,
    label: Option<String>,
) -> Element<'a, Message> {
    let pal = app.palette();
    let is_current = app
        .queue
        .current
        .as_ref()
        .map(|c| c.video_id == track.video_id)
        .unwrap_or(false);

    let thumb: Element<'a, Message> = track
        .thumbnail_url
        .as_ref()
        .and_then(|u| app.art_cache.get(u))
        .map(|h| {
            image(h.clone())
                .width(46)
                .height(46)
                .border_radius(pal.art_radius.min(10.0))
                .content_fit(ContentFit::Cover)
                .into()
        })
        .unwrap_or_else(|| {
            container(icons::music_note(16.0, TEXT_MUTED))
                .width(46)
                .height(46)
                .align_x(Alignment::Center)
                .align_y(Alignment::Center)
                .style(theme::art_placeholder_style)
                .into()
        });

    let main_btn = button(
        row![
            thumb,
            column![
                text(theme::truncate_ellipsis(&track.title, 44))
                    .size(13)
                    .font(theme::font_semibold())
                    .wrapping(text::Wrapping::None)
                    .color(if is_current {
                        pal.accent
                    } else {
                        TEXT_PRIMARY
                    }),
                text(theme::truncate_ellipsis(&track.artist_display(), 44))
                    .size(11.5)
                    .font(theme::font_regular())
                    .wrapping(text::Wrapping::None)
                    .color(TEXT_SECONDARY),
            ]
            .spacing(2)
            .clip(true)
            .width(Length::Fill),
            if app.settings.show_track_durations && track.duration_ms > 0 {
                text(track.duration_display()).size(11).color(TEXT_MUTED)
            } else {
                text("").size(11)
            },
        ]
        .spacing(12)
        .align_y(Alignment::Center),
    )
    .on_press(Message::PlayContext {
        tracks: context,
        start_index: idx,
        label,
    })
    .style(theme::row_button_style(is_current))
    .padding([6, 8])
    .height(Length::Fixed(app.settings.ui_density.row_height()))
    .width(Length::Fill);

    let menu_btn = button(
        container(icons::more(15.0, TEXT_SECONDARY))
            .width(28)
            .height(28)
            .align_x(Alignment::Center)
            .align_y(Alignment::Center),
    )
    .on_press(Message::OpenContextMenu(ContextMenuTarget::Track(
        track.clone(),
    )))
    .style(theme::ghost_button_style)
    .padding(0);

    let r = row![main_btn, menu_btn]
        .spacing(2)
        .align_y(Alignment::Center);

    mouse_area(container(r).style(theme::card_style(pal)).padding([2, 4]))
        .on_right_press(Message::OpenContextMenu(ContextMenuTarget::Track(
            track.clone(),
        )))
        .into()
}

pub fn media_card_view<'a>(app: &'a App, card: &'a MediaCard) -> Element<'a, Message> {
    let pal = app.palette();
    let pad = app.settings.ui_density.card_pad();
    let is_artist = card.kind == MediaCardKind::Artist;
    let radius = if is_artist && app.settings.show_artist_circular_art {
        78.0
    } else {
        pal.art_radius
    };

    let thumb_art: Element<'_, Message> = card
        .thumbnail_url
        .as_ref()
        .and_then(|u| app.art_cache.get(u))
        .map(|h| {
            image(h.clone())
                .width(156)
                .height(156)
                .border_radius(radius)
                .content_fit(ContentFit::Cover)
                .into()
        })
        .unwrap_or_else(|| {
            crate::widgets::ShimmerBox::new(156.0, 156.0, radius, app.anim.phase).view()
        });

    let btn_bg = app.card_accent_color(card.thumbnail_url.as_deref());
    let luminance = 0.299 * btn_bg.r + 0.587 * btn_bg.g + 0.114 * btn_bg.b;
    let icon_fg = if luminance > 0.56 {
        Color::from_rgb(0.06, 0.07, 0.09)
    } else {
        Color::WHITE
    };

    let play_badge = button(
        container(icons::play(14.0, icon_fg))
            .width(Length::Fill)
            .height(Length::Fill)
            .align_x(Alignment::Center)
            .align_y(Alignment::Center),
    )
    .on_press(Message::OpenCard(card.clone()))
    .width(Length::Fixed(34.0))
    .height(Length::Fixed(34.0))
    .padding(0)
    .style(move |_, status| {
        let hovered = matches!(status, button::Status::Hovered);
        let pressed = matches!(status, button::Status::Pressed);
        let mult = if pressed {
            0.88
        } else if hovered {
            1.12
        } else {
            1.0
        };
        let bg = Color::from_rgba(
            (btn_bg.r * mult).clamp(0.0, 1.0),
            (btn_bg.g * mult).clamp(0.0, 1.0),
            (btn_bg.b * mult).clamp(0.0, 1.0),
            if hovered { 1.0 } else { 0.94 },
        );
        button::Style {
            background: Some(Background::Color(bg)),
            text_color: icon_fg,
            border: Border {
                radius: Radius::from(17.0),
                width: 1.0,
                color: Color::from_rgba(0.0, 0.0, 0.0, 0.18),
            },
            shadow: Shadow {
                color: Color::from_rgba(0.0, 0.0, 0.0, 0.42),
                offset: Vector::new(0.0, 3.0),
                blur_radius: 10.0,
            },
            snap: true,
        }
    });

    let sub_lower = card.subtitle.to_lowercase();
    let kind_label = match card.kind {
        MediaCardKind::Video => Some("VIDEO"),
        MediaCardKind::Album => {
            if sub_lower.starts_with("single") {
                Some("SINGLE")
            } else if sub_lower.starts_with("ep") {
                Some("EP")
            } else {
                Some("ALBUM")
            }
        }
        MediaCardKind::Playlist => Some("PLAYLIST"),
        MediaCardKind::Artist => Some("ARTIST"),
        MediaCardKind::Song => None,
    };

    let mut art_stack = stack![
        thumb_art,
        container(play_badge)
            .width(Length::Fixed(156.0))
            .height(Length::Fixed(156.0))
            .align_x(Alignment::End)
            .align_y(Alignment::End)
            .padding(Padding {
                top: 0.0,
                right: 8.0,
                bottom: 8.0,
                left: 0.0,
            }),
    ];

    if app.settings.show_card_type_badges {
        if let Some(badge) = kind_label {
            art_stack = art_stack.push(
                container(
                    container(
                        text(badge)
                            .size(9.0)
                            .font(theme::font_bold())
                            .color(Color::WHITE),
                    )
                    .padding([2, 6])
                    .style(|_| container::Style {
                        background: Some(Background::Color(Color::from_rgba(0.0, 0.0, 0.0, 0.68))),
                        border: Border {
                            radius: Radius::from(5.0),
                            width: 1.0,
                            color: Color::from_rgba(1.0, 1.0, 1.0, 0.14),
                        },
                        ..Default::default()
                    }),
                )
                .width(Length::Fixed(156.0))
                .height(Length::Fixed(156.0))
                .align_x(Alignment::Start)
                .align_y(Alignment::End)
                .padding(Padding {
                    top: 0.0,
                    right: 0.0,
                    bottom: 9.0,
                    left: 8.0,
                }),
            );
        }
    }

    let thumb: Element<'_, Message> = art_stack
        .width(Length::Fixed(156.0))
        .height(Length::Fixed(156.0))
        .into();

    let body = column![
        thumb,
        text(theme::truncate_ellipsis(&card.title, 20))
            .size(13)
            .font(theme::font_semibold())
            .wrapping(text::Wrapping::None)
            .color(TEXT_PRIMARY),
        text(theme::truncate_ellipsis(&card.subtitle, 24))
            .size(11.5)
            .font(theme::font_regular())
            .wrapping(text::Wrapping::None)
            .color(TEXT_SECONDARY),
        space::vertical(),
    ]
    .spacing(7)
    .clip(true)
    .width(Length::Fixed(156.0))
    .height(Length::Fixed(210.0));

    button(body)
        .on_press(Message::OpenCard(card.clone()))
        .style(theme::media_card_button_style(pal))
        .padding(pad)
        .into()
}
