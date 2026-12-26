use crate::app::App;
use crate::icons;
use crate::message::{ArtistDiscogFilter, ContextMenuTarget, Message};
use crate::theme::{self, TEXT_MUTED, TEXT_PRIMARY, TEXT_SECONDARY};
use crate::views::home::media_card_view;
use crate::widgets::{EqBars, MeshBackdrop, smooth_h, smooth_v};
use iced::border::Radius;
use iced::gradient::Linear;
use iced::widget::{button, column, container, image, row, scrollable, space, stack, text};
use iced::{Alignment, Background, Border, Color, ContentFit, Element, Gradient, Length, Radians};
use rytm_audio::PlaybackState;
use rytm_core::{LikeStatus, Track};

pub fn view(app: &App) -> Element<'_, Message> {
    let pal = app.palette();
    let Some(artist) = &app.active_artist else {
        return container(text("Loading artist...").size(14).color(TEXT_SECONDARY))
            .padding(28)
            .into();
    };

    let artist_accent = artist
        .thumbnail_url
        .as_ref()
        .and_then(|u| app.color_for_url(u))
        .unwrap_or(pal.m3.primary);

    let blurred_banner = artist
        .thumbnail_url
        .as_ref()
        .and_then(|u| app.art_blurred.get(u))
        .cloned();

    let thumb: Element<'_, Message> = artist
        .thumbnail_url
        .as_ref()
        .and_then(|u| app.art_cache.get(u))
        .map(|h| {
            image(h.clone())
                .width(164)
                .height(164)
                .border_radius(82.0)
                .content_fit(ContentFit::Cover)
                .into()
        })
        .unwrap_or_else(|| {
            container(icons::user(48.0, TEXT_MUTED))
                .width(164)
                .height(164)
                .align_x(Alignment::Center)
                .align_y(Alignment::Center)
                .style(theme::art_placeholder_style)
                .into()
        });

    let framed_thumb = container(thumb).style(move |_| container::Style {
        border: Border {
            color: Color::from_rgba(artist_accent.r, artist_accent.g, artist_accent.b, 0.40),
            width: 2.0,
            radius: Radius::from(84.0),
        },
        ..Default::default()
    });

    let mut hero_meta = column![
        container(
            text("VERIFIED ARTIST")
                .size(10)
                .font(theme::font_bold())
                .color(Color::from_rgb(0.05, 0.05, 0.06)),
        )
        .padding([3, 9])
        .style(move |_| container::Style {
            background: Some(Background::Color(artist_accent)),
            border: Border {
                radius: Radius::from(10.0),
                ..Default::default()
            },
            ..Default::default()
        }),
        text(artist.name.as_str())
            .size(36)
            .font(theme::font_bold())
            .color(TEXT_PRIMARY),
    ]
    .spacing(6);

    if let Some(subs) = &artist.subscribers {
        hero_meta = hero_meta.push(
            text(subs.as_str())
                .size(13)
                .font(theme::font_medium())
                .color(Color::from_rgba(1.0, 1.0, 1.0, 0.78)),
        );
    }
    if let Some(desc) = &artist.description {
        let short = theme::truncate_ellipsis(desc, 120);
        hero_meta = hero_meta.push(text(short).size(12).color(Color::from_rgba(1.0, 1.0, 1.0, 0.56)));
    }

    let mut btns = row![].spacing(10).align_y(Alignment::Center);
    if !artist.top_songs.is_empty() {
        btns = btns.push(
            button(
                row![
                    icons::play(14.0, Color::from_rgb(0.05, 0.05, 0.06)),
                    text("Play Top Songs")
                        .size(13)
                        .font(theme::font_semibold())
                        .color(Color::from_rgb(0.05, 0.05, 0.06)),
                ]
                .spacing(8)
                .align_y(Alignment::Center),
            )
            .on_press(Message::PlayContext {
                tracks: artist.top_songs.clone(),
                start_index: 0,
                label: Some(format!("Artist • {}", artist.name)),
            })
            .style(theme::play_circle_button_style(artist_accent))
            .padding([10, 22]),
        );
        btns = btns.push(
            button(
                row![
                    icons::shuffle(14.0, TEXT_PRIMARY),
                    text("Shuffle")
                        .size(12.5)
                        .font(theme::font_medium())
                        .color(TEXT_PRIMARY),
                ]
                .spacing(7)
                .align_y(Alignment::Center),
            )
            .on_press(Message::ShufflePlayContext {
                tracks: artist.top_songs.clone(),
                label: Some(format!("Artist • {}", artist.name)),
            })
            .style(theme::pill_button_style(false, artist_accent))
            .padding([9, 16]),
        );
        btns = btns.push(
            button(
                row![
                    icons::radio(14.0, TEXT_PRIMARY),
                    text("Start Radio")
                        .size(12.5)
                        .font(theme::font_medium())
                        .color(TEXT_PRIMARY),
                ]
                .spacing(7)
                .align_y(Alignment::Center),
            )
            .on_press(Message::StartRadio(artist.top_songs[0].clone()))
            .style(theme::pill_button_style(false, artist_accent))
            .padding([9, 16]),
        );
    }
    hero_meta = hero_meta.push(btns);

    let scrim = Background::Gradient(Gradient::Linear(
        Linear::new(Radians(std::f32::consts::PI))
            .add_stop(0.0, Color::from_rgba(0.0, 0.0, 0.0, 0.25))
            .add_stop(0.65, Color::from_rgba(0.05, 0.05, 0.07, 0.72))
            .add_stop(1.0, Color::from_rgba(0.06, 0.06, 0.08, 0.96)),
    ));

    let hero_foreground = container(
        row![framed_thumb, hero_meta]
            .spacing(22)
            .align_y(Alignment::End),
    )
    .padding([24, 24])
    .width(Length::Fill);

    // Estimate a generous constant hero height so blurred_banner arrival never swaps the
    // widget tree shape, jumps layout, or clips the badge / name on narrow viewports.
    let hero_h = 248.0
        + if artist.name.chars().count() > 22 { 40.0 } else { 0.0 }
        + if artist.description.as_ref().is_some_and(|d| !d.trim().is_empty()) { 30.0 } else { 0.0 }
        + if artist.subscribers.is_some() { 18.0 } else { 0.0 };

    let hero_grad = pal.hero_gradient(0.55);
    let bg_layer: Element<'_, Message> = if let Some(h) = blurred_banner {
        image(h)
            .width(Length::Fill)
            .height(Length::Fixed(hero_h))
            .content_fit(ContentFit::Cover)
            .into()
    } else {
        container(space::horizontal())
            .width(Length::Fill)
            .height(Length::Fixed(hero_h))
            .style(move |_| container::Style {
                background: Some(hero_grad),
                ..Default::default()
            })
            .into()
    };

    let hero_bg_el: Element<'_, Message> = stack![
        bg_layer,
        MeshBackdrop::new(artist_accent, 0.0, 0.45, 0.0).view(),
        container(space::horizontal())
            .width(Length::Fill)
            .height(Length::Fixed(hero_h))
            .style(move |_| container::Style {
                background: Some(scrim),
                ..Default::default()
            }),
        container(hero_foreground)
            .width(Length::Fill)
            .height(Length::Fixed(hero_h))
            .align_y(Alignment::End),
    ]
    .width(Length::Fill)
    .height(Length::Fixed(hero_h))
    .into();

    let hero = container(hero_bg_el)
        .width(Length::Fill)
        .clip(true)
        .style(|_| container::Style {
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

    let mut body = column![].spacing(24).padding([12, 26]);

    // Numbered Popular Tracks
    if !artist.top_songs.is_empty() {
        body = body.push(
            text("Popular")
                .size(21)
                .font(theme::font_bold())
                .color(TEXT_PRIMARY),
        );
        let mut songs = column![].spacing(4);
        for (i, t) in artist.top_songs.iter().take(10).enumerate() {
            songs = songs.push(popular_track_row(
                app,
                i + 1,
                t,
                artist.top_songs.clone(),
                i,
                artist.name.clone(),
                artist_accent,
            ));
        }
        body = body.push(songs);
    }

    // Filterable Discography Chips
    let has_discog = !artist.albums.is_empty() || !artist.singles.is_empty();
    if has_discog {
        let filter = app.artist_discog_filter;
        let mut chip_row = row![
            text("Discography")
                .size(21)
                .font(theme::font_bold())
                .color(TEXT_PRIMARY),
            space::horizontal(),
        ]
        .spacing(8)
        .align_y(Alignment::Center);

        for (f, lbl) in [
            (ArtistDiscogFilter::All, "All"),
            (ArtistDiscogFilter::Albums, "Albums"),
            (ArtistDiscogFilter::Singles, "Singles & EPs"),
        ] {
            chip_row = chip_row.push(
                button(text(lbl).size(12).font(theme::font_medium()))
                    .on_press(Message::SetArtistDiscogFilter(f))
                    .style(theme::white_chip_style(filter == f))
                    .padding([5, 14]),
            );
        }
        body = body.push(chip_row);

        if matches!(filter, ArtistDiscogFilter::All | ArtistDiscogFilter::Albums) && !artist.albums.is_empty() {
            let mut r = row![].spacing(14);
            for c in &artist.albums {
                r = r.push(media_card_view(app, c));
            }
            body = body.push(
                column![
                    text("Albums")
                        .size(15)
                        .font(theme::font_semibold())
                        .color(TEXT_SECONDARY),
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
                .spacing(10),
            );
        }

        if matches!(filter, ArtistDiscogFilter::All | ArtistDiscogFilter::Singles) && !artist.singles.is_empty() {
            let mut r = row![].spacing(14);
            for c in &artist.singles {
                r = r.push(media_card_view(app, c));
            }
            body = body.push(
                column![
                    text("Singles & EPs")
                        .size(15)
                        .font(theme::font_semibold())
                        .color(TEXT_SECONDARY),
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
                .spacing(10),
            );
        }
    }

    if !artist.related_artists.is_empty() {
        let mut r = row![].spacing(14);
        for c in &artist.related_artists {
            r = r.push(media_card_view(app, c));
        }
        body = body.push(
            column![
                text("Fans Might Also Like")
                    .size(21)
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
            .spacing(12),
        );
    }

    if artist.top_songs.is_empty()
        && artist.albums.is_empty()
        && artist.singles.is_empty()
        && artist.related_artists.is_empty()
    {
        body = body.push(
            container(
                column![
                    text("No artist details available")
                        .size(15)
                        .font(theme::font_semibold())
                        .color(TEXT_PRIMARY),
                    text("This artist page returned no songs or releases. Try going back or opening another artist.")
                        .size(12.5)
                        .color(TEXT_SECONDARY),
                    button(
                        text("Go Back")
                            .size(12)
                            .font(theme::font_medium())
                            .color(TEXT_PRIMARY),
                    )
                    .on_press(Message::NavBack)
                    .style(theme::pill_button_style(false, artist_accent))
                    .padding([6, 16]),
                ]
                .spacing(8)
                .align_x(Alignment::Center),
            )
            .width(Length::Fill)
            .padding(28)
            .align_x(Alignment::Center)
            .style(theme::card_style_default),
        );
    }

    smooth_v(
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

fn popular_track_row<'a>(
    app: &'a App,
    rank: usize,
    track: &'a Track,
    ctx_tracks: Vec<Track>,
    idx: usize,
    label: String,
    accent: Color,
) -> Element<'a, Message> {
    let pal = app.palette();
    let is_active = app.queue.current.as_ref().map(|t| t.video_id.as_str()) == Some(track.video_id.as_str());
    let is_playing = is_active && app.playback_state == PlaybackState::Playing;
    let liked = track.like_status == LikeStatus::Liked;

    let rank_el: Element<'a, Message> = if is_playing && app.settings.visualizer_bars_enabled {
        container(
            EqBars::new(app.anim.phase, true, accent, 16.0)
                .with_levels(app.spectrum_levels_3())
                .view(),
        )
            .width(26)
            .align_x(Alignment::Center)
            .into()
    } else {
        container(
            text(format!("{rank}"))
                .size(13)
                .font(if is_active { theme::font_bold() } else { theme::font_medium() })
                .color(if is_active { accent } else { TEXT_MUTED }),
        )
        .width(26)
        .align_x(Alignment::Center)
        .into()
    };

    let thumb: Element<'a, Message> = track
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
            container(icons::music_note(15.0, TEXT_MUTED))
                .width(42)
                .height(42)
                .align_x(Alignment::Center)
                .align_y(Alignment::Center)
                .style(theme::art_placeholder_style)
                .into()
        });

    let mut title_line = row![
        text(theme::truncate_ellipsis(&track.title, 48))
            .size(13.5)
            .font(if is_active { theme::font_bold() } else { theme::font_medium() })
            .wrapping(text::Wrapping::None)
            .color(if is_active { accent } else { TEXT_PRIMARY }),
    ]
    .spacing(6)
    .align_y(Alignment::Center);

    if track.is_explicit && app.settings.show_explicit_badges {
        title_line = title_line.push(
            container(text("E").size(9.0).font(theme::font_bold()).color(Color::from_rgb(0.06, 0.06, 0.08)))
                .padding([1, 4])
                .style(|_| container::Style {
                    background: Some(Background::Color(Color::from_rgba(1.0, 1.0, 1.0, 0.52))),
                    border: Border {
                        radius: Radius::from(3.0),
                        ..Default::default()
                    },
                    ..Default::default()
                }),
        );
    }

    let meta = column![
        title_line,
        text(
            track
                .album
                .as_ref()
                .map(|a| a.name.clone())
                .unwrap_or_else(|| track.artist_display()),
        )
        .size(11.5)
        .wrapping(text::Wrapping::None)
        .color(TEXT_SECONDARY),
    ]
    .spacing(2)
    .clip(true)
    .width(Length::Fill);

    let main_btn = button(
        row![rank_el, thumb, meta]
            .spacing(12)
            .align_y(Alignment::Center),
    )
    .on_press(Message::PlayContext {
        tracks: ctx_tracks,
        start_index: idx,
        label: Some(label),
    })
    .style(move |_, status| button::Style {
        background: Some(Background::Color(if is_active {
            Color::from_rgba(accent.r, accent.g, accent.b, 0.12)
        } else if matches!(status, button::Status::Hovered) {
            Color::from_rgba(1.0, 1.0, 1.0, 0.06)
        } else {
            Color::TRANSPARENT
        })),
        text_color: TEXT_PRIMARY,
        border: Border {
            radius: Radius::from(8.0),
            ..Default::default()
        },
        ..Default::default()
    })
    .padding([6, 10])
    .width(Length::Fill);

    let mut row_el = row![
        main_btn,
        button(if liked {
            icons::heart_filled(14.5, pal.accent)
        } else {
            icons::heart(14.5, TEXT_MUTED)
        })
        .on_press(Message::ToggleLike(track.clone()))
        .style(theme::ghost_button_style)
        .padding([6, 6]),
    ]
    .spacing(6)
    .align_y(Alignment::Center);

    if app.settings.show_track_durations {
        row_el = row_el.push(
            container(text(track.duration_display()).size(12).color(TEXT_MUTED))
                .width(46)
                .align_x(Alignment::End),
        );
    }

    row_el
        .push(
            button(icons::more(15.0, TEXT_MUTED))
                .on_press(Message::OpenContextMenu(ContextMenuTarget::Track(track.clone())))
                .style(theme::ghost_button_style)
                .padding([6, 6]),
        )
        .into()
}
