use crate::app::App;
use crate::icons;
use crate::message::{ContextMenuTarget, Message};
use crate::theme::{self, TEXT_MUTED, TEXT_PRIMARY, TEXT_SECONDARY};
use crate::views::home::media_card_view;
use iced::border::Radius;
use iced::gradient::Linear;
use iced::widget::{
    button, column, container, image, mouse_area, row, scrollable, space, text,
};
use iced::{
    Alignment, Background, Border, Color, ContentFit, Element, Gradient, Length, Padding, Radians,
    Shadow, Vector,
};
use rytm_core::{AppLanguage, HomeFeed, LikeStatus, MoodButton, Track};

pub fn view<'a>(app: &'a App, feed: &'a HomeFeed, loading: bool) -> Element<'a, Message> {
    let pal = app.palette();
    let is_cs = app.settings.language == AppLanguage::Czech;
    let s = crate::i18n::tr(app.settings.language);
    let active_cat_title = app.explore_category_title.as_deref();

    let hero_bg = pal.hero_gradient(1.0);

    let mut header_col = column![].spacing(16);

    // ---- Top Title Row (with Back pill when inside a category / mood) ----
    if let Some(cat_title) = active_cat_title {
        header_col = header_col.push(
            row![
                button(
                    row![
                        icons::chevron_left(14.0, TEXT_PRIMARY),
                        text(if is_cs { "Prozkoumat" } else { "Explore" })
                            .size(12.5)
                            .font(theme::font_semibold())
                            .color(TEXT_PRIMARY),
                    ]
                    .spacing(4)
                    .align_y(Alignment::Center),
                )
                .on_press(Message::ExploreReset)
                .style(theme::secondary_button_style)
                .padding([6, 12]),
                text(cat_title)
                    .size(30)
                    .font(theme::font_bold())
                    .color(TEXT_PRIMARY),
            ]
            .spacing(14)
            .align_y(Alignment::Center),
        );
    } else {
        header_col = header_col.push(
            column![
                text(s.explore)
                    .size(32)
                    .font(theme::font_bold())
                    .color(TEXT_PRIMARY),
                text(if is_cs {
                    "Novinky, žebříčky, trendy a nálady z YouTube Music"
                } else {
                    "New releases, top charts, trending hits, and moods"
                })
                .size(12.5)
                .color(Color::from_rgba(1.0, 1.0, 1.0, 0.62)),
            ]
            .spacing(4),
        );

        // ---- 3 Vibrant Category Shortcut Cards ----
        let cat_row = row![
            category_card(
                if is_cs { "Nová vydání" } else { "New Releases" },
                if is_cs {
                    "Čerstvá alba a singly"
                } else {
                    "Fresh albums & singles"
                },
                Color::from_rgb(0.88, 0.28, 0.42),
                icons::disc(20.0, Color::WHITE).into(),
                "FEmusic_new_releases",
            ),
            category_card(
                if is_cs { "Žebříčky" } else { "Charts" },
                if is_cs {
                    "Nejhranější hity teď"
                } else {
                    "Top songs & viral hits"
                },
                Color::from_rgb(0.32, 0.42, 0.92),
                icons::radio(20.0, Color::WHITE).into(),
                "FEmusic_charts",
            ),
            category_card(
                if is_cs { "Nálady a žánry" } else { "Moods & Genres" },
                if is_cs {
                    "Hudba pro každý moment"
                } else {
                    "Curated vibes & styles"
                },
                Color::from_rgb(0.14, 0.64, 0.56),
                icons::music_note(20.0, Color::WHITE).into(),
                "FEmusic_moods_and_genres",
            ),
        ]
        .spacing(12)
        .width(Length::Fill);

        header_col = header_col.push(cat_row);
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

    let mut body = column![].spacing(28).padding(Padding {
        top: 6.0,
        right: 24.0,
        bottom: 18.0,
        left: 24.0,
    });

    if loading && feed.sections.is_empty() && feed.mood_buttons.is_empty() {
        body = body.push(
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
    } else if !loading && feed.sections.is_empty() && feed.mood_buttons.is_empty() {
        body = body.push(
            container(
                column![
                    icons::disc(26.0, TEXT_MUTED),
                    text(if is_cs {
                        "Nepodařilo se načíst sekci Prozkoumat"
                    } else {
                        "Couldn't load Explore"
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
                    .on_press(Message::ExploreReset)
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

    // ---- Featured Spotlight Banner (#1 New Release / Top Card) ----
    if app.settings.show_explore_spotlight {
    if let Some(spotlight_card) = feed
        .sections
        .iter()
        .find(|sec| !sec.cards.is_empty())
        .and_then(|sec| sec.cards.first())
    {
        let spot_accent = app.card_accent_color(spotlight_card.thumbnail_url.as_deref());
        let lum = 0.299 * spot_accent.r + 0.587 * spot_accent.g + 0.114 * spot_accent.b;
        let btn_fg = if lum > 0.56 {
            Color::from_rgb(0.06, 0.07, 0.09)
        } else {
            Color::WHITE
        };

        let spot_art: Element<'_, Message> = spotlight_card
            .thumbnail_url
            .as_ref()
            .and_then(|u| app.art_cache.get(u))
            .map(|h| {
                image(h.clone())
                    .width(136)
                    .height(136)
                    .border_radius(12.0)
                    .content_fit(ContentFit::Cover)
                    .into()
            })
            .unwrap_or_else(|| {
                crate::widgets::ShimmerBox::new(136.0, 136.0, 12.0, app.anim.phase).view()
            });

        let spotlight = container(
            row![
                spot_art,
                column![
                    container(
                        text(if is_cs { "VYBRANÁ NOVINKA" } else { "FEATURED RELEASE" })
                            .size(10.0)
                            .font(theme::font_bold())
                            .color(Color::WHITE),
                    )
                    .padding([3, 9])
                    .style(move |_| container::Style {
                        background: Some(Background::Color(Color::from_rgba(
                            spot_accent.r,
                            spot_accent.g,
                            spot_accent.b,
                            0.42,
                        ))),
                        border: Border {
                            radius: Radius::from(999.0),
                            width: 1.0,
                            color: Color::from_rgba(1.0, 1.0, 1.0, 0.18),
                        },
                        ..Default::default()
                    }),
                    text(theme::truncate_ellipsis(&spotlight_card.title, 42))
                        .size(26)
                        .font(theme::font_bold())
                        .color(TEXT_PRIMARY),
                    text(theme::truncate_ellipsis(&spotlight_card.subtitle, 56))
                        .size(13.5)
                        .font(theme::font_medium())
                        .color(Color::from_rgba(1.0, 1.0, 1.0, 0.78)),
                    space::vertical().height(4),
                    button(
                        row![
                            icons::play(13.0, btn_fg),
                            text(if is_cs { "Přehrát / Otevřít" } else { "Play / Open" })
                                .size(12.5)
                                .font(theme::font_bold())
                                .color(btn_fg),
                        ]
                        .spacing(7)
                        .align_y(Alignment::Center),
                    )
                    .on_press(Message::OpenCard(spotlight_card.clone()))
                    .style(move |_, status| {
                        let mult = if matches!(status, button::Status::Hovered) {
                            1.10
                        } else {
                            1.0
                        };
                        button::Style {
                            background: Some(Background::Color(Color::from_rgb(
                                (spot_accent.r * mult).clamp(0.0, 1.0),
                                (spot_accent.g * mult).clamp(0.0, 1.0),
                                (spot_accent.b * mult).clamp(0.0, 1.0),
                            ))),
                            text_color: btn_fg,
                            border: Border {
                                radius: Radius::from(999.0),
                                ..Default::default()
                            },
                            shadow: Shadow {
                                color: Color::from_rgba(0.0, 0.0, 0.0, 0.35),
                                offset: Vector::new(0.0, 3.0),
                                blur_radius: 10.0,
                            },
                            snap: true,
                        }
                    })
                    .padding([8, 18]),
                ]
                .spacing(6)
                .align_x(Alignment::Start)
                .width(Length::Fill),
            ]
            .spacing(22)
            .align_y(Alignment::Center),
        )
        .padding(20)
        .width(Length::Fill)
        .style(move |_| container::Style {
            background: Some(Background::Gradient(Gradient::Linear(
                Linear::new(Radians(1.1))
                    .add_stop(
                        0.0,
                        Color::from_rgba(spot_accent.r * 0.42, spot_accent.g * 0.42, spot_accent.b * 0.42, 0.92),
                    )
                    .add_stop(1.0, Color::from_rgba(0.08, 0.08, 0.11, 0.96)),
            ))),
            border: Border {
                color: Color::from_rgba(spot_accent.r, spot_accent.g, spot_accent.b, 0.28),
                width: 1.0,
                radius: Radius::from(16.0),
            },
            ..Default::default()
        });

        body = body.push(spotlight);
    }
    }

    // ---- Sections: Horizontal Carousels & Ranked Chart Tracks ----
    for section in &feed.sections {
        let mut sec_col = column![].spacing(12);
        let item_count = if !section.tracks.is_empty() {
            section.tracks.len()
        } else {
            section.cards.len()
        };

        let mut header_row = row![
            column![
                text(section.title.as_str())
                    .size(22)
                    .font(theme::font_bold())
                    .color(TEXT_PRIMARY),
            ]
            .spacing(2),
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
            space::horizontal(),
        ]
        .spacing(8)
        .align_y(Alignment::Center)
        .width(Length::Fill);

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
                .style(move |_, status| button::Style {
                    background: Some(Background::Color(Color::from_rgba(
                        pal.m3.primary_container.r,
                        pal.m3.primary_container.g,
                        pal.m3.primary_container.b,
                        if matches!(status, button::Status::Hovered) {
                            0.95
                        } else {
                            0.68
                        },
                    ))),
                    text_color: pal.m3.on_primary_container,
                    border: Border {
                        radius: Radius::from(999.0),
                        ..Default::default()
                    },
                    ..Default::default()
                })
                .padding([5, 13]),
            );
        }

        sec_col = sec_col.push(header_row);

        if !section.tracks.is_empty() {
            let mut left_col = column![].spacing(6).width(Length::Fill);
            let mut right_col = column![].spacing(6).width(Length::Fill);
            let all_tracks = section.tracks.clone();
            for (idx, tr) in section.tracks.iter().take(16).enumerate() {
                let r_el = ranked_track_row(app, tr, all_tracks.clone(), idx, &section.title);
                if idx % 2 == 0 {
                    left_col = left_col.push(r_el);
                } else {
                    right_col = right_col.push(r_el);
                }
            }
            sec_col = sec_col.push(row![left_col, right_col].spacing(14));
        }

        if !section.cards.is_empty() {
            let mut card_row = row![].spacing(14);
            for card in section.cards.iter().take(18) {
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

        body = body.push(sec_col);
    }

    // ---- Colored Moods & Genres Tile Grid ----
    if !feed.mood_buttons.is_empty() {
        let mut mood_col = column![
            text(if is_cs { "Nálady a žánry" } else { "Moods & Genres" })
                .size(22)
                .font(theme::font_bold())
                .color(TEXT_PRIMARY),
        ]
        .spacing(12);

        let cols = 4usize;
        let max_tiles = if active_cat_title.is_some() { 48 } else { 16 };
        let slice = &feed.mood_buttons[..feed.mood_buttons.len().min(max_tiles)];
        for chunk in slice.chunks(cols) {
            let mut r = row![].spacing(10).width(Length::Fill);
            for mb in chunk {
                r = r.push(mood_stripe_tile(mb));
            }
            // Keep trailing row aligned cleanly
            for _ in chunk.len()..cols {
                r = r.push(space::horizontal().width(Length::FillPortion(1)));
            }
            mood_col = mood_col.push(r);
        }

        body = body.push(mood_col);
    }

    body = body.push(space::vertical().height(16));

    crate::widgets::smooth_v(
        scrollable(column![hero, body].spacing(8))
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

fn category_card<'a>(
    title: &'a str,
    subtitle: &'a str,
    tint: Color,
    icon_el: Element<'a, Message>,
    browse_id: &'static str,
) -> Element<'a, Message> {
    button(
        row![
            container(icon_el)
                .width(34)
                .height(34)
                .align_x(Alignment::Center)
                .align_y(Alignment::Center)
                .style(move |_| container::Style {
                    background: Some(Background::Color(Color::from_rgba(1.0, 1.0, 1.0, 0.16))),
                    border: Border {
                        radius: Radius::from(10.0),
                        ..Default::default()
                    },
                    ..Default::default()
                }),
            column![
                text(title)
                    .size(13.5)
                    .font(theme::font_bold())
                    .wrapping(text::Wrapping::None)
                    .color(Color::WHITE),
                text(subtitle)
                    .size(10.5)
                    .wrapping(text::Wrapping::None)
                    .color(Color::from_rgba(1.0, 1.0, 1.0, 0.78)),
            ]
            .spacing(1)
            .clip(true)
            .width(Length::Fill),
            icons::chevron_right(13.0, Color::from_rgba(1.0, 1.0, 1.0, 0.72)),
        ]
        .spacing(8)
        .align_y(Alignment::Center)
        .width(Length::Fill),
    )
    .on_press(Message::ExploreCategorySelected {
        browse_id: browse_id.to_string(),
        params: None,
        title: title.to_string(),
    })
    .width(Length::FillPortion(1))
    .padding([10, 10])
    .clip(true)
    .style(move |_, status| {
        let hovered = matches!(status, button::Status::Hovered);
        let boost = if hovered { 0.86 } else { 0.70 };
        button::Style {
            background: Some(Background::Gradient(Gradient::Linear(
                Linear::new(Radians(0.9))
                    .add_stop(0.0, Color::from_rgba(tint.r * boost, tint.g * boost, tint.b * boost, 0.96))
                    .add_stop(1.0, Color::from_rgba(tint.r * 0.28, tint.g * 0.28, tint.b * 0.28, 0.94)),
            ))),
            text_color: Color::WHITE,
            border: Border {
                color: Color::from_rgba(1.0, 1.0, 1.0, if hovered { 0.22 } else { 0.10 }),
                width: 1.0,
                radius: Radius::from(14.0),
            },
            ..Default::default()
        }
    })
    .into()
}

fn mood_stripe_tile<'a>(mb: &'a MoodButton) -> Element<'a, Message> {
    let r = ((mb.stripe_color >> 16) & 0xFF) as f32 / 255.0;
    let g = ((mb.stripe_color >> 8) & 0xFF) as f32 / 255.0;
    let b = (mb.stripe_color & 0xFF) as f32 / 255.0;
    let stripe = Color::from_rgb(r, g, b);

    button(
        row![
            container(space::horizontal())
                .width(Length::Fixed(6.0))
                .height(Length::Fill)
                .style(move |_| container::Style {
                    background: Some(Background::Color(stripe)),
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
                }),
            container(
                text(theme::truncate_ellipsis(&mb.title, 16))
                    .size(12.5)
                    .font(theme::font_semibold())
                    .wrapping(text::Wrapping::None)
                    .color(TEXT_PRIMARY),
            )
            .padding([0, 9])
            .clip(true)
            .align_y(Alignment::Center)
            .height(Length::Fill)
            .width(Length::Fill),
        ]
        .spacing(0)
        .align_y(Alignment::Center)
        .height(Length::Fill),
    )
    .on_press(Message::ExploreCategorySelected {
        browse_id: mb.browse_id.clone(),
        params: mb.params.clone(),
        title: mb.title.clone(),
    })
    .width(Length::FillPortion(1))
    .height(Length::Fixed(48.0))
    .padding(0)
    .clip(true)
    .style(move |_, status| {
        let hovered = matches!(status, button::Status::Hovered);
        button::Style {
            background: Some(Background::Color(if hovered {
                Color::from_rgba(stripe.r * 0.25 + 0.12, stripe.g * 0.25 + 0.12, stripe.b * 0.25 + 0.14, 0.96)
            } else {
                Color::from_rgba(1.0, 1.0, 1.0, 0.06)
            })),
            text_color: TEXT_PRIMARY,
            border: Border {
                color: Color::from_rgba(1.0, 1.0, 1.0, if hovered { 0.16 } else { 0.06 }),
                width: 1.0,
                radius: Radius::from(10.0),
            },
            ..Default::default()
        }
    })
    .into()
}

fn ranked_track_row<'a>(
    app: &'a App,
    track: &Track,
    context: Vec<Track>,
    idx: usize,
    label: &str,
) -> Element<'a, Message> {
    let pal = app.palette();
    let is_current = app
        .queue
        .current
        .as_ref()
        .map(|c| c.video_id == track.video_id)
        .unwrap_or(false);
    let liked = track.like_status == LikeStatus::Liked;
    let rank_color = if idx < 3 { pal.accent } else { TEXT_MUTED };

    let thumb: Element<'a, Message> = track
        .thumbnail_url
        .as_ref()
        .and_then(|u| app.art_cache.get(u))
        .map(|h| {
            image(h.clone())
                .width(46)
                .height(46)
                .border_radius(pal.art_radius.min(8.0))
                .content_fit(ContentFit::Cover)
                .into()
        })
        .unwrap_or_else(|| {
            crate::widgets::ShimmerBox::new(46.0, 46.0, pal.art_radius.min(8.0), app.anim.phase)
                .view()
        });

    let main_btn = button(
        row![
            container(
                text(format!("{}", idx + 1))
                    .size(15)
                    .font(theme::font_bold())
                    .color(rank_color),
            )
            .width(Length::Fixed(24.0))
            .align_x(Alignment::Center),
            thumb,
            column![
                text(theme::truncate_ellipsis(&track.title, 34))
                    .size(13)
                    .font(theme::font_semibold())
                    .wrapping(text::Wrapping::None)
                    .color(if is_current { pal.accent } else { TEXT_PRIMARY }),
                text(theme::truncate_ellipsis(&track.artist_display(), 36))
                    .size(11.5)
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
        .spacing(10)
        .align_y(Alignment::Center),
    )
    .on_press(Message::PlayContext {
        tracks: context,
        start_index: idx,
        label: Some(label.to_string()),
    })
    .style(theme::row_button_style(is_current))
    .padding([6, 6])
    .height(Length::Fixed(58.0))
    .width(Length::Fill);

    let like_btn = button(
        container(if liked {
            icons::heart_filled(14.0, pal.accent)
        } else {
            icons::heart(14.0, TEXT_MUTED)
        })
        .width(26)
        .height(26)
        .align_x(Alignment::Center)
        .align_y(Alignment::Center),
    )
    .on_press(Message::ToggleLike(track.clone()))
    .style(theme::ghost_button_style)
    .padding(0);

    let menu_btn = button(
        container(icons::more(14.0, TEXT_SECONDARY))
            .width(26)
            .height(26)
            .align_x(Alignment::Center)
            .align_y(Alignment::Center),
    )
    .on_press(Message::OpenContextMenu(ContextMenuTarget::Track(
        track.clone(),
    )))
    .style(theme::ghost_button_style)
    .padding(0);

    mouse_area(
        container(row![main_btn, like_btn, menu_btn].spacing(2).align_y(Alignment::Center))
            .style(theme::card_style(pal))
            .padding([2, 4]),
    )
    .on_right_press(Message::OpenContextMenu(ContextMenuTarget::Track(
        track.clone(),
    )))
    .into()
}
