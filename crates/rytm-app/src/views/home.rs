use crate::app::App;
use crate::icons;
use crate::message::{ContextMenuTarget, Message};
use crate::theme::{self, TEXT_MUTED, TEXT_PRIMARY, TEXT_SECONDARY};
use iced::border::Radius;
use iced::widget::{
    button, column, container, image, mouse_area, row, scrollable, space, stack, text,
};
use iced::{Alignment, Background, Border, Color, ContentFit, Element, Length, Padding, Shadow, Vector};
use rytm_core::{HomeFeed, MediaCard, Track};

pub fn view<'a>(
    app: &'a App,
    feed: &'a HomeFeed,
    title: &'a str,
    loading: bool,
) -> Element<'a, Message> {
    let pal = app.palette();
    let s = crate::i18n::tr(app.settings.language);
    let hero_bg = pal.hero_gradient(1.0);

    let mut header_col = column![
        text(title)
            .size(30)
            .font(theme::font_bold())
            .color(TEXT_PRIMARY),
    ]
    .spacing(14);

    if !feed.mood_chips.is_empty() {
        let mut chips = row![
            button(
                text(s.all)
                    .size(12)
                    .font(theme::font_medium()),
            )
            .on_press(Message::MoodChipSelected(None))
            .style(theme::white_chip_style(app.selected_mood_params.is_none()))
            .padding([6, 15]),
        ]
        .spacing(8);

        for chip in feed.mood_chips.iter().take(14) {
            let active = app.selected_mood_params.as_deref() == chip.params.as_deref()
                && chip.params.is_some();
            chips = chips.push(
                button(
                    text(chip.title.as_str())
                        .size(12)
                        .font(theme::font_medium()),
                )
                .on_press(Message::MoodChipSelected(chip.params.clone()))
                .style(theme::white_chip_style(active))
                .padding([6, 15]),
            );
        }
        header_col = header_col.push(
            scrollable(container(chips).padding(iced::Padding {
                top: 0.0,
                right: 0.0,
                bottom: 8.0,
                left: 0.0,
            }))
            .style(theme::subtle_scrollable_style)
            .direction(scrollable::Direction::Horizontal(
                scrollable::Scrollbar::new().width(3).scroller_width(3),
            )),
        );
    }

    let hero = container(header_col)
        .padding([24, 24])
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

    let mut sections_col = column![].spacing(26).padding([4, 24]);

    if loading && feed.sections.is_empty() {
        sections_col = sections_col.push(
            container(
                row![
                    icons::music_note(18.0, TEXT_MUTED),
                    text(s.loading_feed)
                        .size(14)
                        .color(TEXT_SECONDARY),
                ]
                .spacing(10)
                .align_y(Alignment::Center),
            )
            .padding([20, 4]),
        );
    }

    for section in &feed.sections {
        let mut sec_col = column![].spacing(12);
        let mut title_block = column![].spacing(2);
        if let Some(sub) = &section.subtitle {
            title_block = title_block.push(
                text(sub.to_uppercase())
                    .size(10.5)
                    .font(theme::font_semibold())
                    .color(TEXT_MUTED),
            );
        }
        title_block = title_block.push(
            text(section.title.as_str())
                .size(22)
                .font(theme::font_bold())
                .color(TEXT_PRIMARY),
        );
        sec_col = sec_col.push(title_block);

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
            sec_col = sec_col.push(
                scrollable(container(card_row).padding(iced::Padding {
                    top: 0.0,
                    right: 0.0,
                    bottom: 10.0,
                    left: 0.0,
                }))
                .style(theme::subtle_scrollable_style)
                .direction(scrollable::Direction::Horizontal(
                    scrollable::Scrollbar::new().width(4).scroller_width(4),
                )),
            );
        }

        sections_col = sections_col.push(sec_col);
    }

    sections_col = sections_col.push(space::vertical().height(16));

    scrollable(column![hero, sections_col].spacing(8))
        .style(theme::subtle_scrollable_style)
        .direction(scrollable::Direction::Vertical(
            scrollable::Scrollbar::new()
                .width(6)
                .scroller_width(6)
                .margin(4),
        ))
        .height(Length::Fill)
        .width(Length::Fill)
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
    let thumb_art: Element<'_, Message> = card
        .thumbnail_url
        .as_ref()
        .and_then(|u| app.art_cache.get(u))
        .map(|h| {
            image(h.clone())
                .width(156)
                .height(156)
                .border_radius(pal.art_radius)
                .content_fit(ContentFit::Cover)
                .into()
        })
        .unwrap_or_else(|| {
            container(icons::disc(34.0, TEXT_MUTED))
                .width(156)
                .height(156)
                .align_x(Alignment::Center)
                .align_y(Alignment::Center)
                .style(theme::art_placeholder_style)
                .into()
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

    let thumb: Element<'_, Message> = stack![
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
    ]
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
    .height(Length::Fixed(208.0));

    button(body)
        .on_press(Message::OpenCard(card.clone()))
        .style(theme::media_card_button_style(pal))
        .padding(pad)
        .into()
}
