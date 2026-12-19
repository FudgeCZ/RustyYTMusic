use crate::app::App;
use crate::icons;
use crate::message::{Message, SearchTab};
use crate::theme::{self, TEXT_MUTED, TEXT_PRIMARY, TEXT_SECONDARY};
use crate::views::home::{media_card_view, quick_pick_row};
use iced::widget::{button, column, container, image, row, scrollable, text};
use iced::{Alignment, ContentFit, Element, Length};

pub fn view(app: &App) -> Element<'_, Message> {
    let pal = app.palette();
    let s = crate::i18n::tr(app.settings.language);
    let mut content = column![].spacing(18).padding([20, 24]);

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

    if app.search_loading {
        content = content.push(
            row![
                icons::search(16.0, TEXT_MUTED),
                text(s.searching)
                    .size(14)
                    .color(TEXT_SECONDARY),
            ]
            .spacing(10)
            .align_y(Alignment::Center),
        );
    } else if let Some(res) = &app.search_results {
        if matches!(app.search_tab, SearchTab::All) {
            if let Some(top) = &res.top_result {
                let thumb: Element<'_, Message> = top
                    .thumbnail_url
                    .as_ref()
                    .and_then(|u| app.art_cache.get(u))
                    .map(|h| {
                        image(h.clone())
                            .width(96)
                            .height(96)
                            .border_radius(10.0)
                            .content_fit(ContentFit::Cover)
                            .into()
                    })
                    .unwrap_or_else(|| {
                        container(icons::disc(30.0, TEXT_MUTED))
                            .width(96)
                            .height(96)
                            .align_x(Alignment::Center)
                            .align_y(Alignment::Center)
                            .style(theme::art_placeholder_style)
                            .into()
                    });

                let top_card = button(
                    row![
                        thumb,
                        column![
                            text(s.top_result)
                                .size(10.5)
                                .font(theme::font_semibold())
                                .color(pal.accent),
                            text(top.title.as_str())
                                .size(24)
                                .font(theme::font_bold())
                                .color(TEXT_PRIMARY),
                            text(top.subtitle.as_str())
                                .size(13)
                                .font(theme::font_medium())
                                .color(TEXT_SECONDARY),
                        ]
                        .spacing(5),
                    ]
                    .spacing(18)
                    .align_y(Alignment::Center),
                )
                .on_press(Message::OpenCard(top.clone()))
                .style(theme::media_card_button_style(pal))
                .padding(16)
                .width(Length::Fill);

                content = content.push(top_card);
            }
        }

        if matches!(app.search_tab, SearchTab::All | SearchTab::Songs) && !res.songs.is_empty() {
            content = content.push(
                text(s.songs)
                    .size(20)
                    .font(theme::font_bold())
                    .color(TEXT_PRIMARY),
            );
            let mut list = column![].spacing(6);
            let limit = if app.search_tab == SearchTab::All { 6 } else { 30 };
            for (idx, t) in res.songs.iter().take(limit).enumerate() {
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
            let mut list = column![].spacing(6);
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
            content = content.push(
                text(s.albums)
                    .size(20)
                    .font(theme::font_bold())
                    .color(TEXT_PRIMARY),
            );
            let mut r = row![].spacing(14);
            for card in &res.albums {
                r = r.push(media_card_view(app, card));
            }
            content = content.push(crate::widgets::smooth_h(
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
            ));
        }

        if matches!(app.search_tab, SearchTab::All | SearchTab::Artists) && !res.artists.is_empty()
        {
            content = content.push(
                text(s.artists)
                    .size(20)
                    .font(theme::font_bold())
                    .color(TEXT_PRIMARY),
            );
            let mut r = row![].spacing(14);
            for card in &res.artists {
                r = r.push(media_card_view(app, card));
            }
            content = content.push(crate::widgets::smooth_h(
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
            ));
        }

        if matches!(app.search_tab, SearchTab::All | SearchTab::Playlists)
            && !res.playlists.is_empty()
        {
            content = content.push(
                text(s.playlists_label)
                    .size(20)
                    .font(theme::font_bold())
                    .color(TEXT_PRIMARY),
            );
            let mut r = row![].spacing(14);
            for card in &res.playlists {
                r = r.push(media_card_view(app, card));
            }
            content = content.push(crate::widgets::smooth_h(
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
            ));
        }
    } else {
        content = content.push(
            container(
                row![
                    icons::search(18.0, TEXT_MUTED),
                    text(s.search_prompt)
                        .size(14)
                        .color(TEXT_SECONDARY),
                ]
                .spacing(10)
                .align_y(Alignment::Center),
            )
            .padding([16, 4]),
        );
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
