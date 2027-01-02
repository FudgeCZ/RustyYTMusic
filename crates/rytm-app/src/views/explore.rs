use crate::app::App;
use crate::i18n;
use crate::icons;
use crate::message::{ContextMenuTarget, LibraryTab, Message};
use crate::theme::{self, TEXT_MUTED, TEXT_PRIMARY, TEXT_SECONDARY};
use crate::views::home::{card_context_target, explicit_badge, media_card_view};
use crate::widgets::{EqBars, ShimmerBox, smooth_h, smooth_v};
use iced::border::Radius;
use iced::gradient::Linear;
use iced::widget::{
    button, column, container, image, mouse_area, row, scrollable, space, text,
};
use iced::{
    Alignment, Background, Border, Color, ContentFit, Element, Gradient, Length, Padding, Radians,
    Shadow, Vector,
};
use rytm_audio::PlaybackState;
use rytm_core::{AppLanguage, HomeFeed, MediaCardKind, MoodButton, Track};
use std::sync::Arc;

fn center_content_width(app: &App) -> f32 {
    let sidebar_w = if app.settings.sidebar_collapsed {
        80.0
    } else {
        248.0
    };
    (app.window_width - sidebar_w - 72.0).max(400.0)
}

fn chars_for_px(px: f32, font_px: f32) -> usize {
    ((px / (font_px * 0.54)).floor() as usize).clamp(12, 120)
}

pub fn view<'a>(app: &'a App, feed: &'a HomeFeed, loading: bool) -> Element<'a, Message> {
    let pal = app.palette();
    let is_cs = app.settings.language == AppLanguage::Czech;
    let s = i18n::tr(app.settings.language);
    let active_cat_title = app.explore_category_title.as_deref();
    let content_w = center_content_width(app);
    let animated = app.settings.animations_enabled;

    let hero_bg = pal.hero_gradient(1.0);

    let mut header_col = column![].spacing(16);

    // ---- Top Title Row (with Back pill when inside a category / mood) ----
    if let Some(cat_title) = active_cat_title {
        header_col = header_col.push(
            row![
                button(
                    row![
                        icons::chevron_left(14.0, TEXT_PRIMARY),
                        text(s.explore)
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
                .color(TEXT_SECONDARY),
            ]
            .spacing(4),
        );

        let show_cat_sub = app.window_width >= 1040.0;
        let cat_row = row![
            category_card(
                if is_cs { "Nová vydání" } else { "New Releases" },
                if is_cs {
                    "Čerstvá alba a singly"
                } else {
                    "Fresh albums & singles"
                },
                show_cat_sub,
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
                show_cat_sub,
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
                show_cat_sub,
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
        let phase = app.anim.phase;
        let spot_skel = container(
            ShimmerBox::new(content_w, 176.0, 16.0, phase)
                .animated(animated)
                .view(),
        )
        .width(Length::Fill)
        .clip(true);
        let mut cards_skel = row![].spacing(14);
        for _ in 0..6 {
            cards_skel = cards_skel.push(
                ShimmerBox::new(156.0, 206.0, 12.0, phase)
                    .animated(animated)
                    .view(),
            );
        }
        let rank_cols = if app.window_width < 1080.0 { 1usize } else { 2usize };
        let mut ranks_skel = column![].spacing(8);
        for _ in 0..3 {
            let mut r = row![].spacing(14).width(Length::Fill);
            for _ in 0..rank_cols {
                r = r.push(
                    container(
                        ShimmerBox::new(content_w / rank_cols as f32, 54.0, 8.0, phase)
                            .animated(animated)
                            .view(),
                    )
                    .width(Length::FillPortion(1))
                    .clip(true),
                );
            }
            ranks_skel = ranks_skel.push(r);
        }
        body = body
            .push(spot_skel)
            .push(
                column![
                    ShimmerBox::new(190.0, 22.0, 6.0, phase)
                        .animated(animated)
                        .view(),
                    smooth_h(
                        scrollable(cards_skel)
                            .style(theme::subtle_scrollable_style)
                            .direction(scrollable::Direction::Horizontal(
                                scrollable::Scrollbar::new().width(0).scroller_width(0),
                            )),
                    ),
                ]
                .spacing(12),
            )
            .push(ranks_skel);
    } else if !loading && feed.sections.is_empty() && feed.mood_buttons.is_empty() {
        let err_detail = app
            .explore_error
            .as_deref()
            .filter(|e| !e.trim().is_empty())
            .map(|e| theme::truncate_ellipsis(e, 110));
        let (btn_bg, btn_fg) = theme::contrast_badge_colors(pal.m3.primary);
        let mut empty_col = column![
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
        ]
        .spacing(10)
        .align_x(Alignment::Center);

        if let Some(detail) = err_detail {
            empty_col = empty_col.push(
                text(detail)
                    .size(11.0)
                    .font(theme::font_mono())
                    .color(TEXT_MUTED),
            );
        }

        empty_col = empty_col.push(
            row![
                button(
                    row![
                        icons::refresh(13.0, btn_fg),
                        text(s.retry)
                            .size(12.5)
                            .font(theme::font_semibold())
                            .color(btn_fg),
                    ]
                    .spacing(6)
                    .align_y(Alignment::Center),
                )
                .on_press(Message::RetryExplore)
                .style(theme::pill_button_style(true, btn_bg))
                .padding([7, 18]),
                button(
                    row![
                        icons::download(13.0, TEXT_PRIMARY),
                        text(if is_cs {
                            "Otevřít offline knihovnu"
                        } else {
                            "Open Offline Library"
                        })
                        .size(12.5)
                        .font(theme::font_semibold())
                        .color(TEXT_PRIMARY),
                    ]
                    .spacing(6)
                    .align_y(Alignment::Center),
                )
                .on_press(Message::SelectLibraryTab(LibraryTab::Offline))
                .style(theme::secondary_button_style)
                .padding([7, 16]),
            ]
            .spacing(10)
            .align_y(Alignment::Center),
        );

        body = body.push(
            container(empty_col)
                .width(Length::Fill)
                .padding([36, 20])
                .align_x(Alignment::Center)
                .style(theme::card_style_default),
        );
    }

    // ---- Featured Spotlight Banner (#1 Release — skipped from carousel below!) ----
    let spotlight_source: Option<(usize, &rytm_core::MediaCard)> = if app.settings.show_explore_spotlight {
        feed.sections
            .iter()
            .enumerate()
            .find(|(_, sec)| !sec.cards.is_empty())
            .and_then(|(sidx, sec)| sec.cards.first().map(|c| (sidx, c)))
    } else {
        None
    };

    let spotlight_sec_idx = spotlight_source.map(|(sidx, _)| sidx);

    if let Some((_, spotlight_card)) = spotlight_source {
        let raw_spot_accent = app.card_accent_color(spotlight_card.thumbnail_url.as_deref());
        let (btn_bg, btn_fg) = theme::contrast_badge_colors(raw_spot_accent);

        let is_video = spotlight_card.kind == MediaCardKind::Video;
        let is_artist = spotlight_card.kind == MediaCardKind::Artist;
        let (art_w, art_h, art_r) = if is_video {
            (224.0_f32, 126.0_f32, 12.0_f32)
        } else if is_artist {
            (136.0_f32, 136.0_f32, 68.0_f32)
        } else {
            (136.0_f32, 136.0_f32, 12.0_f32)
        };

        let spot_art: Element<'_, Message> = spotlight_card
            .thumbnail_url
            .as_ref()
            .and_then(|u| app.art_cache.get(u))
            .map(|h| {
                image(h.clone())
                    .width(art_w)
                    .height(art_h)
                    .border_radius(art_r)
                    .content_fit(ContentFit::Cover)
                    .into()
            })
            .unwrap_or_else(|| {
                ShimmerBox::new(art_w, art_h, art_r, app.anim.phase)
                    .animated(animated)
                    .view()
            });

        let cta_label = match spotlight_card.kind {
            MediaCardKind::Artist => {
                if is_cs {
                    "Zobrazit interpreta"
                } else {
                    "View Artist"
                }
            }
            MediaCardKind::Album | MediaCardKind::Playlist => {
                if is_cs {
                    "Otevřít"
                } else {
                    "Open Release"
                }
            }
            _ => {
                if is_cs {
                    "Přehrát"
                } else {
                    "Play Now"
                }
            }
        };

        let spot_badge_label = match spotlight_card.kind {
            MediaCardKind::Video => {
                if is_cs {
                    "VYBRANÉ VIDEO"
                } else {
                    "FEATURED VIDEO"
                }
            }
            MediaCardKind::Artist => {
                if is_cs {
                    "VYBRANÝ INTERPRET"
                } else {
                    "FEATURED ARTIST"
                }
            }
            _ => {
                if is_cs {
                    "VYBRANÁ NOVINKA"
                } else {
                    "FEATURED RELEASE"
                }
            }
        };

        let spot_text_px = (content_w - art_w - 90.0).max(160.0);
        let spot_title_cap = chars_for_px(spot_text_px, 24.0);
        let spot_sub_cap = chars_for_px(spot_text_px, 13.5);
        let ctx = card_context_target(spotlight_card);

        let spotlight = mouse_area(
            container(
                row![
                    spot_art,
                    column![
                        container(
                            text(spot_badge_label)
                                .size(10.0)
                                .font(theme::font_bold())
                                .color(Color::WHITE),
                        )
                        .padding([3, 9])
                        .style(move |_| container::Style {
                            background: Some(Background::Color(Color::from_rgba(
                                btn_bg.r, btn_bg.g, btn_bg.b, 0.44,
                            ))),
                            border: Border {
                                radius: Radius::from(999.0),
                                width: 1.0,
                                color: Color::from_rgba(1.0, 1.0, 1.0, 0.18),
                            },
                            ..Default::default()
                        }),
                        text(theme::truncate_ellipsis(&spotlight_card.title, spot_title_cap))
                            .size(26)
                            .font(theme::font_bold())
                            .wrapping(text::Wrapping::None)
                            .color(TEXT_PRIMARY),
                        text(theme::truncate_ellipsis(&spotlight_card.subtitle, spot_sub_cap))
                            .size(13.5)
                            .font(theme::font_medium())
                            .wrapping(text::Wrapping::None)
                            .color(Color::from_rgba(1.0, 1.0, 1.0, 0.78)),
                        space::vertical().height(4),
                        button(
                            row![
                                icons::play(13.0, btn_fg),
                                text(cta_label)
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
                                    (btn_bg.r * mult).clamp(0.0, 1.0),
                                    (btn_bg.g * mult).clamp(0.0, 1.0),
                                    (btn_bg.b * mult).clamp(0.0, 1.0),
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
                    .clip(true)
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
                            Color::from_rgba(
                                raw_spot_accent.r * 0.42,
                                raw_spot_accent.g * 0.42,
                                raw_spot_accent.b * 0.42,
                                0.92,
                            ),
                        )
                        .add_stop(1.0, Color::from_rgba(0.08, 0.08, 0.11, 0.96)),
                ))),
                border: Border {
                    color: Color::from_rgba(
                        raw_spot_accent.r,
                        raw_spot_accent.g,
                        raw_spot_accent.b,
                        0.28,
                    ),
                    width: 1.0,
                    radius: Radius::from(16.0),
                },
                ..Default::default()
            }),
        )
        .on_right_press(Message::OpenContextMenu(ctx));

        body = body.push(spotlight);
    }

    // ---- Sections: Horizontal Carousels & Column-Major Ranked Chart Tracks ----
    let rank_cols = if app.window_width < 1080.0 { 1usize } else { 2usize };
    let rank_col_w = (content_w - if rank_cols == 2 { 14.0 } else { 0.0 }) / rank_cols as f32;

    for (sec_idx, section) in feed.sections.iter().enumerate() {
        let skip_first_card = spotlight_sec_idx == Some(sec_idx) && section.cards.len() > 1;
        let visible_cards: &[rytm_core::MediaCard] = if skip_first_card {
            &section.cards[1..]
        } else if spotlight_sec_idx == Some(sec_idx) && section.cards.len() == 1 {
            &[]
        } else {
            &section.cards
        };

        if section.tracks.is_empty() && visible_cards.is_empty() {
            continue;
        }

        let mut sec_col = column![].spacing(12);
        let item_count = if !section.tracks.is_empty() {
            section.tracks.len()
        } else {
            visible_cards.len()
        };

        let tracks_arc: Option<Arc<[Track]>> = if !section.tracks.is_empty() {
            Some(Arc::from(section.tracks.as_slice()))
        } else {
            None
        };

        let mut header_row = row![
            text(section.title.as_str())
                .size(22)
                .font(theme::font_bold())
                .color(TEXT_PRIMARY),
            container(
                text(format!("{item_count}"))
                    .size(10.5)
                    .font(theme::font_mono())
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

        if let Some(ref arc) = tracks_arc {
            let play_label = section.title.clone();
            let play_fg = theme::on_color(pal.m3.primary_container);
            header_row = header_row.push(
                button(
                    row![
                        icons::play(11.0, play_fg),
                        text(if is_cs { "Přehrát vše" } else { "Play All" })
                            .size(11.5)
                            .font(theme::font_semibold())
                            .color(play_fg),
                    ]
                    .spacing(6)
                    .align_y(Alignment::Center),
                )
                .on_press(Message::PlayContextArc {
                    tracks: Arc::clone(arc),
                    start_index: 0,
                    label: Some(play_label),
                })
                .style(move |_, status| button::Style {
                    background: Some(Background::Color(Color::from_rgba(
                        pal.m3.primary_container.r,
                        pal.m3.primary_container.g,
                        pal.m3.primary_container.b,
                        if matches!(status, button::Status::Hovered) {
                            0.96
                        } else {
                            0.74
                        },
                    ))),
                    text_color: play_fg,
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

        if let Some(arc) = tracks_arc {
            let shown_len = section.tracks.len().min(16);
            if rank_cols == 1 {
                let mut col = column![].spacing(6).width(Length::Fill);
                for (idx, tr) in section.tracks.iter().take(shown_len).enumerate() {
                    col = col.push(ranked_track_row(
                        app,
                        tr,
                        Arc::clone(&arc),
                        idx,
                        &section.title,
                        rank_col_w,
                    ));
                }
                sec_col = sec_col.push(col);
            } else {
                // Column-major order: 1–8 left, 9–16 right!
                let split = (shown_len + 1) / 2;
                let mut left_col = column![].spacing(6).width(Length::Fill);
                let mut right_col = column![].spacing(6).width(Length::Fill);
                for (idx, tr) in section.tracks.iter().take(shown_len).enumerate() {
                    let r_el = ranked_track_row(
                        app,
                        tr,
                        Arc::clone(&arc),
                        idx,
                        &section.title,
                        rank_col_w,
                    );
                    if idx < split {
                        left_col = left_col.push(r_el);
                    } else {
                        right_col = right_col.push(r_el);
                    }
                }
                sec_col = sec_col.push(row![left_col, right_col].spacing(14));
            }
        }

        if !visible_cards.is_empty() {
            let mut card_row = row![].spacing(14);
            for card in visible_cards.iter().take(18) {
                card_row = card_row.push(media_card_view(app, card));
            }
            sec_col = sec_col.push(smooth_h(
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

    // ---- Responsive Colored Moods & Genres Tile Grid ----
    if !feed.mood_buttons.is_empty() {
        let mut mood_col = column![
            text(if is_cs { "Nálady a žánry" } else { "Moods & Genres" })
                .size(22)
                .font(theme::font_bold())
                .color(TEXT_PRIMARY),
        ]
        .spacing(12);

        let cols = if app.window_width < 980.0 {
            2usize
        } else if app.window_width < 1300.0 {
            3usize
        } else {
            4usize
        };
        let tile_w = (content_w - (cols.saturating_sub(1) as f32) * 10.0) / cols as f32;
        let max_tiles = if active_cat_title.is_some() { 48 } else { 16 };
        let slice = &feed.mood_buttons[..feed.mood_buttons.len().min(max_tiles)];
        for chunk in slice.chunks(cols) {
            let mut r = row![].spacing(10).width(Length::Fill);
            for mb in chunk {
                r = r.push(mood_stripe_tile(mb, tile_w));
            }
            for _ in chunk.len()..cols {
                r = r.push(space::horizontal().width(Length::FillPortion(1)));
            }
            mood_col = mood_col.push(r);
        }

        body = body.push(mood_col);
    }

    body = body.push(space::vertical().height(16));

    smooth_v(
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
    show_subtitle: bool,
    tint: Color,
    icon_el: Element<'a, Message>,
    browse_id: &'static str,
) -> Element<'a, Message> {
    let mut text_col = column![
        text(title)
            .size(13.5)
            .font(theme::font_bold())
            .wrapping(text::Wrapping::None)
            .color(Color::WHITE),
    ]
    .spacing(1)
    .clip(true)
    .width(Length::Fill);

    if show_subtitle {
        text_col = text_col.push(
            text(subtitle)
                .size(10.5)
                .wrapping(text::Wrapping::None)
                .color(Color::from_rgba(1.0, 1.0, 1.0, 0.80)),
        );
    }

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
            text_col,
            icons::chevron_right(13.0, Color::from_rgba(1.0, 1.0, 1.0, 0.72)),
        ]
        .spacing(10)
        .align_y(Alignment::Center)
        .width(Length::Fill),
    )
    .on_press(Message::ExploreCategorySelected {
        browse_id: browse_id.to_string(),
        params: None,
        title: title.to_string(),
    })
    .width(Length::FillPortion(1))
    .padding([10, 12])
    .clip(true)
    .style(move |_, status| {
        let hovered = matches!(status, button::Status::Hovered);
        let boost = if hovered { 0.86 } else { 0.70 };
        button::Style {
            background: Some(Background::Gradient(Gradient::Linear(
                Linear::new(Radians(0.9))
                    .add_stop(
                        0.0,
                        Color::from_rgba(tint.r * boost, tint.g * boost, tint.b * boost, 0.96),
                    )
                    .add_stop(
                        1.0,
                        Color::from_rgba(tint.r * 0.28, tint.g * 0.28, tint.b * 0.28, 0.94),
                    ),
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

fn mood_stripe_tile<'a>(mb: &'a MoodButton, tile_w: f32) -> Element<'a, Message> {
    let r = ((mb.stripe_color >> 16) & 0xFF) as f32 / 255.0;
    let g = ((mb.stripe_color >> 8) & 0xFF) as f32 / 255.0;
    let b = (mb.stripe_color & 0xFF) as f32 / 255.0;
    let stripe = Color::from_rgb(r, g, b);
    let label_cap = chars_for_px((tile_w - 28.0).max(80.0), 12.5);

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
                text(theme::truncate_ellipsis(&mb.title, label_cap))
                    .size(12.5)
                    .font(theme::font_semibold())
                    .wrapping(text::Wrapping::None)
                    .color(TEXT_PRIMARY),
            )
            .padding([0, 11])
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
                Color::from_rgba(
                    stripe.r * 0.25 + 0.12,
                    stripe.g * 0.25 + 0.12,
                    stripe.b * 0.25 + 0.14,
                    0.96,
                )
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
    context: Arc<[Track]>,
    idx: usize,
    label: &str,
    available_w: f32,
) -> Element<'a, Message> {
    let pal = app.palette();
    let is_current = app
        .queue
        .current
        .as_ref()
        .map(|c| c.video_id == track.video_id)
        .unwrap_or(false);
    let is_playing = is_current && app.playback_state == PlaybackState::Playing;
    let liked = app.is_track_liked(&track.video_id);
    let rank_color = if idx < 3 { pal.m3.primary } else { TEXT_MUTED };
    let row_h = app.settings.ui_density.row_height();
    let art_sz = (row_h - 10.0).clamp(38.0, 48.0);
    let text_px = (available_w - art_sz - 178.0).max(84.0);
    let title_cap = chars_for_px(text_px, 13.0);
    let artist_cap = chars_for_px(text_px, 11.5);

    let thumb_img: Element<'a, Message> = track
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
            ShimmerBox::new(art_sz, art_sz, pal.art_radius.min(8.0), app.anim.phase)
                .animated(app.settings.animations_enabled)
                .view()
        });

    let rank_el: Element<'a, Message> = if is_playing && app.settings.visualizer_bars_enabled {
        container(
            EqBars::new(app.anim.phase, true, pal.m3.primary, 15.0)
                .with_levels(app.spectrum_levels_3())
                .animated(app.settings.animations_enabled)
                .view(),
        )
        .width(Length::Fixed(24.0))
        .align_x(Alignment::Center)
        .into()
    } else {
        container(
            text(format!("{}", idx + 1))
                .size(14)
                .font(theme::font_mono())
                .color(rank_color),
        )
        .width(Length::Fixed(24.0))
        .align_x(Alignment::Center)
        .into()
    };

    let thumb = thumb_img;

    let mut title_line = row![
        text(theme::truncate_ellipsis(&track.title, title_cap))
            .size(13)
            .font(theme::font_semibold())
            .wrapping(text::Wrapping::None)
            .color(if is_current {
                pal.m3.primary
            } else {
                TEXT_PRIMARY
            }),
    ]
    .spacing(6)
    .align_y(Alignment::Center);

    if track.is_explicit && app.settings.show_explicit_badges {
        title_line = title_line.push(explicit_badge());
    }

    let main_btn = button(
        row![
            rank_el,
            thumb,
            column![
                title_line,
                text(theme::truncate_ellipsis(&track.artist_display(), artist_cap))
                    .size(11.5)
                    .wrapping(text::Wrapping::None)
                    .color(TEXT_SECONDARY),
            ]
            .spacing(2)
            .clip(true)
            .width(Length::Fill),
            if app.settings.show_track_durations && track.duration_ms > 0 {
                text(track.duration_display())
                    .size(11)
                    .font(theme::font_mono())
                    .color(TEXT_MUTED)
            } else {
                text("").size(11)
            },
        ]
        .spacing(10)
        .align_y(Alignment::Center),
    )
    .on_press(Message::PlayContextArc {
        tracks: context,
        start_index: idx,
        label: Some(label.to_string()),
    })
    .style(|_, _| button::Style {
        background: None,
        text_color: TEXT_PRIMARY,
        ..Default::default()
    })
    .padding([4, 6])
    .height(Length::Fixed(row_h))
    .width(Length::Fill);

    let like_btn = button(
        container(if liked {
            icons::heart_filled(14.0, pal.m3.primary)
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
        container(
            row![main_btn, like_btn, menu_btn]
                .spacing(2)
                .align_y(Alignment::Center),
        )
        .padding([0, 4])
        .style(move |_| container::Style {
            background: Some(Background::Color(if is_current {
                Color::from_rgba(
                    pal.m3.primary.r,
                    pal.m3.primary.g,
                    pal.m3.primary.b,
                    0.12,
                )
            } else {
                Color::from_rgba(1.0, 1.0, 1.0, 0.03)
            })),
            border: Border {
                color: if is_current {
                    Color::from_rgba(
                        pal.m3.primary.r,
                        pal.m3.primary.g,
                        pal.m3.primary.b,
                        0.24,
                    )
                } else {
                    theme::BORDER_HAIRLINE
                },
                width: 1.0,
                radius: Radius::from(theme::RAD_SM),
            },
            ..Default::default()
        }),
    )
    .on_right_press(Message::OpenContextMenu(ContextMenuTarget::Track(
        track.clone(),
    )))
    .into()
}
