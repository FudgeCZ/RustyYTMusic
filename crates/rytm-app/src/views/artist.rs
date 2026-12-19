use crate::app::App;
use crate::icons;
use crate::message::Message;
use crate::theme::{self, TEXT_MUTED, TEXT_PRIMARY, TEXT_SECONDARY};
use crate::views::home::{media_card_view, quick_pick_row};
use iced::border::Radius;
use iced::widget::{button, column, container, image, row, scrollable, space, text};
use iced::{Alignment, Border, ContentFit, Element, Length};

pub fn view(app: &App) -> Element<'_, Message> {
    let pal = app.palette();
    let Some(artist) = &app.active_artist else {
        return container(text("Loading artist...").size(14).color(TEXT_SECONDARY))
            .padding(28)
            .into();
    };

    let thumb: Element<'_, Message> = artist
        .thumbnail_url
        .as_ref()
        .and_then(|u| app.art_cache.get(u))
        .map(|h| {
            image(h.clone())
                .width(156)
                .height(156)
                .border_radius(78.0)
                .content_fit(ContentFit::Cover)
                .into()
        })
        .unwrap_or_else(|| {
            container(icons::user(44.0, TEXT_MUTED))
                .width(156)
                .height(156)
                .align_x(Alignment::Center)
                .align_y(Alignment::Center)
                .style(theme::art_placeholder_style)
                .into()
        });

    let hero_bg = pal.hero_gradient(0.45);

    let mut hero_meta = column![
        text("ARTIST")
            .size(11)
            .font(theme::font_semibold())
            .color(TEXT_SECONDARY),
        text(artist.name.as_str())
            .size(36)
            .font(theme::font_bold())
            .color(TEXT_PRIMARY),
    ]
    .spacing(7);

    if let Some(subs) = &artist.subscribers {
        hero_meta = hero_meta.push(text(subs.as_str()).size(12).color(TEXT_SECONDARY));
    }
    if let Some(desc) = &artist.description {
        let short: String = desc.chars().take(180).collect();
        hero_meta = hero_meta.push(text(short).size(12).color(TEXT_MUTED));
    }

    let mut btns = row![].spacing(10);
    if !artist.top_songs.is_empty() {
        btns = btns.push(
            button(
                row![
                    icons::play(14.0, iced::Color::from_rgb(0.05, 0.05, 0.06)),
                    text("Play Top Songs")
                        .size(13)
                        .font(theme::font_semibold())
                        .color(iced::Color::from_rgb(0.05, 0.05, 0.06)),
                ]
                .spacing(8)
                .align_y(Alignment::Center),
            )
            .on_press(Message::PlayContext {
                tracks: artist.top_songs.clone(),
                start_index: 0,
                label: Some(format!("Artist • {}", artist.name)),
            })
            .style(theme::pill_button_style(true, iced::Color::WHITE))
            .padding([9, 20]),
        );
        btns = btns.push(
            button(
                row![
                    icons::radio(14.0, TEXT_PRIMARY),
                    text("Start Radio")
                        .size(12)
                        .font(theme::font_medium())
                        .color(TEXT_PRIMARY),
                ]
                .spacing(7)
                .align_y(Alignment::Center),
            )
            .on_press(Message::StartRadio(artist.top_songs[0].clone()))
            .style(theme::pill_button_style(false, pal.accent))
            .padding([9, 16]),
        );
    }
    hero_meta = hero_meta.push(btns);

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

    let mut body = column![].spacing(22).padding([10, 24]);

    if !artist.top_songs.is_empty() {
        body = body.push(
            text("Top Songs")
                .size(21)
                .font(theme::font_bold())
                .color(TEXT_PRIMARY),
        );
        let mut songs = column![].spacing(6);
        for (i, t) in artist.top_songs.iter().enumerate() {
            songs = songs.push(quick_pick_row(
                app,
                t,
                artist.top_songs.clone(),
                i,
                Some(artist.name.clone()),
            ));
        }
        body = body.push(songs);
    }

    if !artist.albums.is_empty() {
        body = body.push(
            text("Albums")
                .size(21)
                .font(theme::font_bold())
                .color(TEXT_PRIMARY),
        );
        let mut r = row![].spacing(14);
        for c in &artist.albums {
            r = r.push(media_card_view(app, c));
        }
        body = body.push(crate::widgets::smooth_h(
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

    if !artist.singles.is_empty() {
        body = body.push(
            text("Singles & EPs")
                .size(21)
                .font(theme::font_bold())
                .color(TEXT_PRIMARY),
        );
        let mut r = row![].spacing(14);
        for c in &artist.singles {
            r = r.push(media_card_view(app, c));
        }
        body = body.push(crate::widgets::smooth_h(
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

    if !artist.related_artists.is_empty() {
        body = body.push(
            text("Fans Might Also Like")
                .size(21)
                .font(theme::font_bold())
                .color(TEXT_PRIMARY),
        );
        let mut r = row![].spacing(14);
        for c in &artist.related_artists {
            r = r.push(media_card_view(app, c));
        }
        body = body.push(crate::widgets::smooth_h(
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
