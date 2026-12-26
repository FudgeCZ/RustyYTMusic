use crate::app::App;
use crate::icons;
use crate::message::{Message, SearchTab};
use crate::theme::{self, TEXT_MUTED, TEXT_PRIMARY, TEXT_SECONDARY};
use crate::views::home::{media_card_view, quick_pick_row};
use crate::widgets::{ShimmerBox, smooth_h, smooth_v};
use iced::border::Radius;
use iced::gradient::Linear;
use iced::widget::{button, column, container, image, row, scrollable, space, stack, text};
use iced::{Alignment, Background, Border, Color, ContentFit, Element, Gradient, Length, Radians};
use rytm_core::MediaCardKind;

pub fn view(app: &App) -> Element<'_, Message> {
    let pal = app.palette();
    let s = crate::i18n::tr(app.settings.language);
    let mut content = column![].spacing(20).padding([20, 26]);

    // Filter tabs
    let tabs = [
        (SearchTab::All, s.all),
        (SearchTab::Songs, s.songs),
        (SearchTab::Videos, s.videos),
        (SearchTab::Albums, s.albums),
        (SearchTab::Artists, s.artists),
        (SearchTab::Playlists, s.playlists_label),
    ];
    let mut tab_row = row![].spacing(8);
    for (t, label) in tabs {
        tab_row = tab_row.push(
            button(text(label).size(12).font(theme::font_medium()))
                .on_press(Message::SelectSearchTab(t))
                .style(theme::white_chip_style(app.search_tab == t))
                .padding([6, 15]),
        );
    }
    content = content.push(tab_row);

    // Clickable live search suggestions strip (if any)
    if !app.search_suggestions.is_empty() && !app.search_query.trim().is_empty() {
        let mut sug_row = row![].spacing(8).align_y(Alignment::Center);
        for sug in app.search_suggestions.iter().take(6) {
            sug_row = sug_row.push(
                button(
                    row![
                        icons::search(11.5, TEXT_MUTED),
                        text(sug.as_str()).size(11.5).color(TEXT_SECONDARY),
                    ]
                    .spacing(6)
                    .align_y(Alignment::Center),
                )
                .on_press(Message::SearchSuggestionClicked(sug.clone()))
                .style(move |_, status| button::Style {
                    background: Some(Background::Color(if matches!(status, button::Status::Hovered) {
                        Color::from_rgba(1.0, 1.0, 1.0, 0.14)
                    } else {
                        Color::from_rgba(1.0, 1.0, 1.0, 0.06)
                    })),
                    text_color: TEXT_SECONDARY,
                    border: Border {
                        color: Color::from_rgba(1.0, 1.0, 1.0, 0.08),
                        width: 1.0,
                        radius: Radius::from(14.0),
                    },
                    ..Default::default()
                })
                .padding([5, 11]),
            );
        }
        content = content.push(smooth_h(
            scrollable(sug_row)
                .style(theme::subtle_scrollable_style)
                .direction(scrollable::Direction::Horizontal(
                    scrollable::Scrollbar::new().width(0).scroller_width(0),
                )),
        ));
    }

    if app.search_loading {
        // Sleek Spotify-style shimmer skeleton while searching
        let phase = app.anim.phase;
        let top_skel = container(ShimmerBox::new(320.0, 224.0, 14.0, phase).view())
            .width(Length::FillPortion(4))
            .clip(true);
        let mut rows_skel = column![].spacing(10).width(Length::FillPortion(6)).clip(true);
        for _ in 0..4 {
            rows_skel = rows_skel.push(
                container(ShimmerBox::new(420.0, 50.0, 8.0, phase).view())
                    .width(Length::Fill)
                    .clip(true),
            );
        }
        content = content.push(row![top_skel, rows_skel].spacing(18).width(Length::Fill));
        let mut card_skel = row![].spacing(14);
        for _ in 0..5 {
            card_skel = card_skel.push(ShimmerBox::new(156.0, 204.0, 12.0, phase).view());
        }
        content = content.push(smooth_h(
            scrollable(card_skel)
                .style(theme::subtle_scrollable_style)
                .direction(scrollable::Direction::Horizontal(
                    scrollable::Scrollbar::new().width(0).scroller_width(0),
                )),
        ));
    } else if let Some(res) = &app.search_results {
        if matches!(app.search_tab, SearchTab::All) {
            // Spotify-style split hero: Top Result (left) + Top Songs (right)
            let top_col: Option<Element<'_, Message>> = res.top_result.as_ref().map(|top| {
                let art_r = if top.kind == MediaCardKind::Artist { 48.0 } else { pal.art_radius.max(10.0) };
                let card_accent = top
                    .thumbnail_url
                    .as_ref()
                    .and_then(|u| app.color_for_url(u))
                    .unwrap_or(pal.m3.primary);

                let thumb: Element<'_, Message> = top
                    .thumbnail_url
                    .as_ref()
                    .and_then(|u| app.art_cache.get(u))
                    .map(|h| {
                        image(h.clone())
                            .width(96)
                            .height(96)
                            .border_radius(art_r)
                            .content_fit(ContentFit::Cover)
                            .into()
                    })
                    .unwrap_or_else(|| {
                        container(icons::disc(34.0, TEXT_MUTED))
                            .width(96)
                            .height(96)
                            .align_x(Alignment::Center)
                            .align_y(Alignment::Center)
                            .style(theme::art_placeholder_style)
                            .into()
                    });

                let kind_badge = match top.kind {
                    MediaCardKind::Song => "SONG",
                    MediaCardKind::Video => "VIDEO",
                    MediaCardKind::Album => "ALBUM",
                    MediaCardKind::Playlist => "PLAYLIST",
                    MediaCardKind::Artist => "ARTIST",
                };

                let play_fab = button(
                    container(icons::play(18.0, Color::from_rgb(0.05, 0.05, 0.06)))
                        .width(Length::Fill)
                        .height(Length::Fill)
                        .align_x(Alignment::Center)
                        .align_y(Alignment::Center),
                )
                .on_press(Message::OpenCard(top.clone()))
                .style(theme::play_circle_button_style(card_accent))
                .width(46)
                .height(46)
                .padding(0);

                let grad_top = Color::from_rgba(card_accent.r * 0.34, card_accent.g * 0.34, card_accent.b * 0.34, 0.56);
                let grad_bot = Color::from_rgba(0.09, 0.09, 0.11, 0.88);
                let top_bg = Background::Gradient(Gradient::Linear(
                    Linear::new(Radians(std::f32::consts::FRAC_PI_4 * 1.4))
                        .add_stop(0.0, grad_top)
                        .add_stop(1.0, grad_bot),
                ));

                let inner = stack![
                    column![
                        thumb,
                        space::vertical().height(10),
                        row![
                            container(
                                text(kind_badge)
                                    .size(9.5)
                                    .font(theme::font_bold())
                                    .color(Color::from_rgb(0.05, 0.05, 0.06)),
                            )
                            .padding([2, 8])
                            .style(move |_| container::Style {
                                background: Some(Background::Color(card_accent)),
                                border: Border {
                                    radius: Radius::from(10.0),
                                    ..Default::default()
                                },
                                ..Default::default()
                            }),
                            text(s.top_result)
                                .size(10.0)
                                .font(theme::font_semibold())
                                .color(Color::from_rgba(1.0, 1.0, 1.0, 0.60)),
                        ]
                        .spacing(8)
                        .align_y(Alignment::Center),
                        space::vertical().height(4),
                        container(
                            text(theme::truncate_ellipsis(&top.title, 26))
                                .size(22)
                                .font(theme::font_bold())
                                .wrapping(text::Wrapping::None)
                                .color(TEXT_PRIMARY),
                        )
                        .padding(iced::Padding { top: 0.0, right: 56.0, bottom: 0.0, left: 0.0 })
                        .width(Length::Fill)
                        .clip(true),
                        container(
                            text(theme::truncate_ellipsis(&top.subtitle, 36))
                                .size(12.5)
                                .wrapping(text::Wrapping::None)
                                .color(TEXT_SECONDARY),
                        )
                        .padding(iced::Padding { top: 0.0, right: 56.0, bottom: 0.0, left: 0.0 })
                        .width(Length::Fill)
                        .clip(true),
                    ]
                    .spacing(3)
                    .padding(20)
                    .clip(true)
                    .width(Length::Fill),
                    container(play_fab)
                        .width(Length::Fill)
                        .height(Length::Fill)
                        .padding(16)
                        .align_x(Alignment::End)
                        .align_y(Alignment::End),
                ]
                .width(Length::Fill)
                .height(Length::Fixed(240.0));

                column![
                    text(s.top_result)
                        .size(20)
                        .font(theme::font_bold())
                        .color(TEXT_PRIMARY),
                    button(inner)
                        .on_press(Message::OpenCard(top.clone()))
                        .padding(0)
                        .width(Length::Fill)
                        .style(move |_, status| button::Style {
                            background: Some(top_bg),
                            text_color: TEXT_PRIMARY,
                            border: Border {
                                color: if matches!(status, button::Status::Hovered) {
                                    Color::from_rgba(card_accent.r, card_accent.g, card_accent.b, 0.45)
                                } else {
                                    Color::from_rgba(1.0, 1.0, 1.0, 0.08)
                                },
                                width: 1.0,
                                radius: Radius::from(14.0),
                            },
                            ..Default::default()
                        }),
                ]
                .spacing(12)
                .width(Length::FillPortion(4))
                .into()
            });

            if let Some(top_el) = top_col {
                if !res.songs.is_empty() {
                    let mut song_list = column![].spacing(4);
                    for (idx, t) in res.songs.iter().take(4).enumerate() {
                        song_list = song_list.push(quick_pick_row(
                            app,
                            t,
                            res.songs.clone(),
                            idx,
                            Some(format!("Search • {}", res.query)),
                        ));
                    }
                    let songs_col = column![
                        text(s.songs)
                            .size(20)
                            .font(theme::font_bold())
                            .color(TEXT_PRIMARY),
                        song_list,
                    ]
                    .spacing(10)
                    .width(Length::FillPortion(6));

                    content = content.push(
                        row![top_el, songs_col]
                            .spacing(22)
                            .align_y(Alignment::Start)
                            .width(Length::Fill),
                    );
                } else {
                    content = content.push(top_el);
                }
            }
        }

        // Full song list when specifically on Songs tab
        if app.search_tab == SearchTab::Songs && !res.songs.is_empty() {
            content = content.push(
                text(s.songs)
                    .size(20)
                    .font(theme::font_bold())
                    .color(TEXT_PRIMARY),
            );
            let mut list = column![].spacing(4);
            for (idx, t) in res.songs.iter().take(30).enumerate() {
                list = list.push(quick_pick_row(
                    app,
                    t,
                    res.songs.clone(),
                    idx,
                    Some(format!("Search • {}", res.query)),
                ));
            }
            content = content.push(list);
        }

        if matches!(app.search_tab, SearchTab::All | SearchTab::Videos) && !res.videos.is_empty() {
            content = content.push(
                text(s.videos)
                    .size(20)
                    .font(theme::font_bold())
                    .color(TEXT_PRIMARY),
            );
            let mut list = column![].spacing(4);
            let limit = if app.search_tab == SearchTab::All { 4 } else { 20 };
            for (idx, t) in res.videos.iter().take(limit).enumerate() {
                list = list.push(quick_pick_row(
                    app,
                    t,
                    res.videos.clone(),
                    idx,
                    Some(format!("Search Videos • {}", res.query)),
                ));
            }
            content = content.push(list);
        }

        if matches!(app.search_tab, SearchTab::All | SearchTab::Albums) && !res.albums.is_empty() {
            content = content.push(shelf_section(app, s.albums, &res.albums));
        }
        if matches!(app.search_tab, SearchTab::All | SearchTab::Artists) && !res.artists.is_empty() {
            content = content.push(shelf_section(app, s.artists, &res.artists));
        }
        if matches!(app.search_tab, SearchTab::All | SearchTab::Playlists) && !res.playlists.is_empty() {
            content = content.push(shelf_section(app, s.playlists_label, &res.playlists));
        }

        let no_results = match app.search_tab {
            SearchTab::All => {
                res.top_result.is_none()
                    && res.songs.is_empty()
                    && res.videos.is_empty()
                    && res.albums.is_empty()
                    && res.artists.is_empty()
                    && res.playlists.is_empty()
            }
            SearchTab::Songs => res.songs.is_empty(),
            SearchTab::Videos => res.videos.is_empty(),
            SearchTab::Albums => res.albums.is_empty(),
            SearchTab::Artists => res.artists.is_empty(),
            SearchTab::Playlists => res.playlists.is_empty(),
        };
        if no_results {
            content = content.push(
                container(
                    column![
                        icons::search(26.0, TEXT_MUTED),
                        text(if app.settings.language == rytm_core::AppLanguage::Czech {
                            format!("Pro „{}“ nebyly nalezeny žádné výsledky", res.query)
                        } else {
                            format!("No results found for \"{}\"", res.query)
                        })
                        .size(15)
                        .font(theme::font_semibold())
                        .color(TEXT_PRIMARY),
                        text(if app.settings.language == rytm_core::AppLanguage::Czech {
                            "Zkuste jiný dotaz nebo přepněte záložku filtru."
                        } else {
                            "Try a different query or switch the filter tab."
                        })
                        .size(12.5)
                        .color(TEXT_SECONDARY),
                    ]
                    .spacing(8)
                    .align_x(Alignment::Center),
                )
                .width(Length::Fill)
                .padding([36, 20])
                .align_x(Alignment::Center)
                .style(theme::card_style_default),
            );
        }
    } else {
        // Rich empty search state with recent searches & quick mood pills
        let mut empty = column![
            container(
                row![
                    icons::search(19.0, pal.m3.primary),
                    text(s.search_prompt).size(14).color(TEXT_SECONDARY),
                ]
                .spacing(12)
                .align_y(Alignment::Center),
            )
            .padding([16, 18])
            .width(Length::Fill)
            .style(theme::card_style_default),
        ]
        .spacing(18);

        if !app.recent_searches.is_empty() {
            let mut chip_row = row![].spacing(8);
            for term in app.recent_searches.iter().take(8) {
                chip_row = chip_row.push(
                    button(
                        row![
                            icons::clock(12.0, TEXT_MUTED),
                            text(term.as_str()).size(12).color(TEXT_PRIMARY),
                        ]
                        .spacing(6)
                        .align_y(Alignment::Center),
                    )
                    .on_press(Message::SearchSuggestionClicked(term.clone()))
                    .style(theme::pill_button_style(false, pal.accent))
                    .padding([6, 13]),
                );
            }
            empty = empty.push(
                column![
                    text(if app.settings.language == rytm_core::AppLanguage::Czech {
                        "Poslední hledání"
                    } else {
                        "Recent Searches"
                    })
                    .size(16)
                    .font(theme::font_semibold())
                    .color(TEXT_PRIMARY),
                    smooth_h(
                        scrollable(chip_row)
                            .style(theme::subtle_scrollable_style)
                            .direction(scrollable::Direction::Horizontal(
                                scrollable::Scrollbar::new().width(0).scroller_width(0),
                            )),
                    ),
                ]
                .spacing(10),
            );
        }

        let quick_genres = ["Synthwave", "Lo-Fi Beats", "Pop Hits", "Rock Classics", "Electronic", "Jazz"];
        let mut g_row = row![].spacing(10);
        for g in quick_genres {
            g_row = g_row.push(
                button(text(g).size(12.5).font(theme::font_medium()))
                    .on_press(Message::SearchSuggestionClicked(g.to_string()))
                    .style(theme::pill_button_style(false, pal.m3.primary))
                    .padding([8, 16]),
            );
        }
        empty = empty.push(
            column![
                text(if app.settings.language == rytm_core::AppLanguage::Czech {
                    "Rychlé objevy"
                } else {
                    "Try Exploring"
                })
                .size(16)
                .font(theme::font_semibold())
                .color(TEXT_PRIMARY),
                smooth_h(
                    scrollable(g_row)
                        .style(theme::subtle_scrollable_style)
                        .direction(scrollable::Direction::Horizontal(
                            scrollable::Scrollbar::new().width(0).scroller_width(0),
                        )),
                ),
            ]
            .spacing(10),
        );

        content = content.push(empty);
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

fn shelf_section<'a>(
    app: &'a App,
    title: &'a str,
    cards: &'a [rytm_core::MediaCard],
) -> Element<'a, Message> {
    let mut r = row![].spacing(14);
    for card in cards {
        r = r.push(media_card_view(app, card));
    }
    column![
        text(title)
            .size(20)
            .font(theme::font_bold())
            .color(TEXT_PRIMARY),
        smooth_h(
            scrollable(container(r).padding(iced::Padding {
                top: 0.0,
                right: 0.0,
                bottom: 8.0,
                left: 0.0,
            }))
            .style(theme::subtle_scrollable_style)
            .direction(scrollable::Direction::Horizontal(
                scrollable::Scrollbar::new().width(4).scroller_width(4),
            )),
        ),
    ]
    .spacing(12)
    .into()
}
