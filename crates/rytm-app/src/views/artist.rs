use crate::app::App;
use crate::i18n;
use crate::icons;
use crate::message::{ArtistDiscogFilter, ContextMenuTarget, Message};
use crate::theme::{
    self, FS_MICRO, STATUS_ERROR, TEXT_MUTED, TEXT_PRIMARY, TEXT_SECONDARY,
};
use crate::views::home::media_card_view;
use crate::widgets::{EqBars, MeshBackdrop, ShimmerBox, smooth_h, smooth_v};
use iced::border::Radius;
use iced::gradient::Linear;
use iced::widget::{
    button, column, container, image, mouse_area, row, scrollable, space, stack, text,
};
use iced::{Alignment, Background, Border, Color, ContentFit, Element, Gradient, Length, Radians};
use rytm_audio::PlaybackState;
use rytm_core::{AppLanguage, MediaCard, Track};
use std::sync::Arc;

pub fn view(app: &App) -> Element<'_, Message> {
    let pal = app.palette();
    let t = i18n::tr(app.settings.language);
    let is_cs = app.settings.language == AppLanguage::Czech;
    let animated = app.settings.animations_enabled;

    let Some(artist) = &app.active_artist else {
        if app.artist_loading {
            return loading_skeleton(app.anim.phase, animated);
        }
        if let Some(err) = &app.artist_error {
            return container(
                column![
                    icons::warning(30.0, STATUS_ERROR),
                    text(if is_cs {
                        "Stránku interpreta se nepodařilo načíst"
                    } else {
                        "Failed to load artist"
                    })
                    .size(18)
                    .font(theme::font_bold())
                    .color(TEXT_PRIMARY),
                    text(err.as_str()).size(12.5).color(TEXT_SECONDARY),
                    row![
                        button(
                            row![
                                icons::refresh(13.0, theme::on_color(pal.accent)),
                                text(t.retry)
                                    .size(12)
                                    .font(theme::font_semibold())
                                    .color(theme::on_color(pal.accent)),
                            ]
                            .spacing(6)
                            .align_y(Alignment::Center),
                        )
                        .on_press(Message::RetryArtist)
                        .style(theme::pill_button_style(true, pal.accent))
                        .padding([7, 16]),
                        button(
                            text(t.go_back)
                                .size(12)
                                .font(theme::font_medium())
                                .color(TEXT_PRIMARY),
                        )
                        .on_press(Message::NavBack)
                        .style(theme::secondary_button_style)
                        .padding([7, 16]),
                    ]
                    .spacing(10),
                ]
                .spacing(12)
                .align_x(Alignment::Center),
            )
            .width(Length::Fill)
            .padding(48)
            .align_x(Alignment::Center)
            .into();
        }
        return container(
            column![
                text(if is_cs {
                    "Interpret není k dispozici"
                } else {
                    "Artist unavailable"
                })
                .size(15)
                .font(theme::font_semibold())
                .color(TEXT_PRIMARY),
                row![
                    button(
                        text(t.retry)
                            .size(12)
                            .font(theme::font_semibold())
                            .color(theme::on_color(pal.accent)),
                    )
                    .on_press(Message::RetryArtist)
                    .style(theme::pill_button_style(true, pal.accent))
                    .padding([6, 16]),
                    button(
                        text(t.go_back)
                            .size(12)
                            .font(theme::font_medium())
                            .color(TEXT_PRIMARY),
                    )
                    .on_press(Message::NavBack)
                    .style(theme::secondary_button_style)
                    .padding([6, 16]),
                ]
                .spacing(10),
            ]
            .spacing(10),
        )
        .padding(28)
        .into();
    };

    let raw_accent = artist
        .thumbnail_url
        .as_ref()
        .and_then(|u| app.color_for_url(u))
        .unwrap_or(pal.m3.primary);
    let (badge_bg, badge_fg) = theme::contrast_badge_colors(raw_accent);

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
                .width(156)
                .height(156)
                .border_radius(78.0)
                .content_fit(ContentFit::Cover)
                .into()
        })
        .unwrap_or_else(|| {
            if artist.thumbnail_url.is_some() {
                ShimmerBox::new(156.0, 156.0, 78.0, app.anim.phase)
                    .animated(animated)
                    .view()
            } else {
                container(icons::user(48.0, TEXT_MUTED))
                    .width(156)
                    .height(156)
                    .align_x(Alignment::Center)
                    .align_y(Alignment::Center)
                    .style(theme::art_placeholder_style)
                    .into()
            }
        });

    let framed_thumb = container(thumb).style(move |_| container::Style {
        border: Border {
            color: Color::from_rgba(badge_bg.r, badge_bg.g, badge_bg.b, 0.45),
            width: 2.0,
            radius: Radius::from(80.0),
        },
        ..Default::default()
    });

    let mut hero_meta = column![].spacing(6);

    // Only show an artist badge when YouTube Music returned real subscriber metadata
    // instead of blindly labelling every channel "VERIFIED ARTIST".
    if artist
        .subscribers
        .as_ref()
        .is_some_and(|s| !s.trim().is_empty())
    {
        hero_meta = hero_meta.push(
            container(
                text(if is_cs { "INTERPRET" } else { "ARTIST" })
                    .size(FS_MICRO)
                    .font(theme::font_bold())
                    .color(badge_fg),
            )
            .padding([3, 9])
            .style(move |_| container::Style {
                background: Some(Background::Color(badge_bg)),
                border: Border {
                    radius: Radius::from(10.0),
                    ..Default::default()
                },
                ..Default::default()
            }),
        );
    }

    hero_meta = hero_meta.push(
        text(artist.name.as_str())
            .size(34)
            .font(theme::font_bold())
            .color(TEXT_PRIMARY),
    );

    if let Some(subs) = &artist.subscribers {
        if !subs.trim().is_empty() {
            hero_meta = hero_meta.push(
                text(subs.as_str())
                    .size(13)
                    .font(theme::font_medium())
                    .color(Color::from_rgba(1.0, 1.0, 1.0, 0.82)),
            );
        }
    }
    if let Some(desc) = &artist.description {
        if !desc.trim().is_empty() {
            let short = theme::truncate_ellipsis(desc, 130);
            hero_meta = hero_meta.push(
                text(short)
                    .size(12)
                    .color(Color::from_rgba(1.0, 1.0, 1.0, 0.64)),
            );
        }
    }

    let top_songs_arc: Arc<[Track]> = Arc::from(artist.top_songs.as_slice());
    let mut btns = row![].spacing(9).align_y(Alignment::Center);
    if !artist.top_songs.is_empty() {
        let play_fg = theme::on_color(badge_bg);
        btns = btns.push(
            button(
                row![
                    icons::play(14.0, play_fg),
                    text(if is_cs {
                        "Přehrát top skladby"
                    } else {
                        "Play Top Songs"
                    })
                    .size(13)
                    .font(theme::font_semibold())
                    .color(play_fg),
                ]
                .spacing(8)
                .align_y(Alignment::Center),
            )
            .on_press(Message::PlayContextArc {
                tracks: top_songs_arc.clone(),
                start_index: 0,
                label: Some(format!("Artist • {}", artist.name)),
            })
            .style(theme::play_circle_button_style(badge_bg))
            .padding([10, 20]),
        );
        btns = btns.push(
            button(
                row![
                    icons::shuffle(14.0, TEXT_PRIMARY),
                    text(if is_cs { "Náhodně" } else { "Shuffle" })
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
            .style(theme::pill_button_style(false, badge_bg))
            .padding([9, 14]),
        );
        btns = btns.push(
            button(
                row![
                    icons::radio(14.0, TEXT_PRIMARY),
                    text(if is_cs { "Rádio" } else { "Start Radio" })
                        .size(12.5)
                        .font(theme::font_medium())
                        .color(TEXT_PRIMARY),
                ]
                .spacing(7)
                .align_y(Alignment::Center),
            )
            .on_press(Message::StartRadio(artist.top_songs[0].clone()))
            .style(theme::pill_button_style(false, badge_bg))
            .padding([9, 14]),
        );
    }

    let sub_fg = if artist.is_subscribed {
        theme::on_color(badge_bg)
    } else {
        TEXT_PRIMARY
    };
    btns = btns.push(
        button(
            row![
                if artist.is_subscribed {
                    icons::check(13.5, sub_fg)
                } else {
                    icons::bell(13.5, sub_fg)
                },
                text(if artist.is_subscribed {
                    t.subscribed
                } else {
                    t.subscribe
                })
                .size(12.5)
                .font(theme::font_semibold())
                .color(sub_fg),
            ]
            .spacing(6)
            .align_y(Alignment::Center),
        )
        .on_press(Message::ToggleSubscribeArtist)
        .style(theme::pill_button_style(artist.is_subscribed, badge_bg))
        .padding([9, 15]),
    );

    hero_meta = hero_meta.push(
        smooth_h(
            scrollable(btns)
                .style(theme::subtle_scrollable_style)
                .direction(scrollable::Direction::Horizontal(
                    scrollable::Scrollbar::new().width(0).scroller_width(0),
                )),
        ),
    );

    let scrim = Background::Gradient(Gradient::Linear(
        Linear::new(Radians(std::f32::consts::PI))
            .add_stop(0.0, Color::from_rgba(0.0, 0.0, 0.0, 0.25))
            .add_stop(0.62, Color::from_rgba(0.05, 0.05, 0.07, 0.76))
            .add_stop(1.0, Color::from_rgba(0.06, 0.06, 0.08, 0.96)),
    ));

    let hero_foreground = container(
        row![framed_thumb, hero_meta]
            .spacing(22)
            .align_y(Alignment::End),
    )
    .padding([24, 24])
    .width(Length::Fill);

    let hero_h = 248.0
        + if artist.name.chars().count() > 22 { 40.0 } else { 0.0 }
        + if artist
            .description
            .as_ref()
            .is_some_and(|d| !d.trim().is_empty())
        {
            32.0
        } else {
            0.0
        }
        + if artist.subscribers.is_some() { 26.0 } else { 0.0 };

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
        MeshBackdrop::new(raw_accent, 0.0, 0.45, 0.0)
            .animated(animated)
            .view(),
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

    // Numbered Popular Tracks (using Arc<[Track]> — zero O(N²) clones!)
    if !artist.top_songs.is_empty() {
        body = body.push(
            text(if is_cs { "Populární" } else { "Popular" })
                .size(21)
                .font(theme::font_bold())
                .color(TEXT_PRIMARY),
        );
        let label = format!("Artist • {}", artist.name);
        let mut songs = column![].spacing(3);
        for (i, tr) in artist.top_songs.iter().take(10).enumerate() {
            songs = songs.push(popular_track_row(
                app,
                i + 1,
                tr,
                top_songs_arc.clone(),
                i,
                label.clone(),
                badge_bg,
            ));
        }
        body = body.push(songs);
    }

    // Filterable Discography Chips — carousels on All, responsive wrapping grid when filtered!
    let has_discog = !artist.albums.is_empty() || !artist.singles.is_empty();
    if has_discog {
        let filter = app.artist_discog_filter;
        let mut chip_row = row![
            text(if is_cs {
                "Diskografie"
            } else {
                "Discography"
            })
            .size(21)
            .font(theme::font_bold())
            .color(TEXT_PRIMARY),
            space::horizontal(),
        ]
        .spacing(8)
        .align_y(Alignment::Center);

        for (f, lbl) in [
            (ArtistDiscogFilter::All, t.all),
            (ArtistDiscogFilter::Albums, t.albums),
            (
                ArtistDiscogFilter::Singles,
                if is_cs {
                    "Singly a EP"
                } else {
                    "Singles & EPs"
                },
            ),
        ] {
            chip_row = chip_row.push(
                button(text(lbl).size(12).font(theme::font_medium()))
                    .on_press(Message::SetArtistDiscogFilter(f))
                    .style(theme::white_chip_style(filter == f))
                    .padding([5, 14]),
            );
        }
        body = body.push(chip_row);

        match filter {
            ArtistDiscogFilter::All => {
                if !artist.albums.is_empty() {
                    body = body.push(card_carousel(app, t.albums, &artist.albums));
                }
                if !artist.singles.is_empty() {
                    body = body.push(card_carousel(
                        app,
                        if is_cs {
                            "Singly a EP"
                        } else {
                            "Singles & EPs"
                        },
                        &artist.singles,
                    ));
                }
            }
            ArtistDiscogFilter::Albums => {
                if artist.albums.is_empty() {
                    body = body.push(
                        text(if is_cs {
                            "Žádná alba k zobrazení."
                        } else {
                            "No albums available."
                        })
                        .size(13)
                        .color(TEXT_MUTED),
                    );
                } else {
                    body = body.push(card_grid(app, &artist.albums));
                }
            }
            ArtistDiscogFilter::Singles => {
                if artist.singles.is_empty() {
                    body = body.push(
                        text(if is_cs {
                            "Žádné singly ani EP k zobrazení."
                        } else {
                            "No singles or EPs available."
                        })
                        .size(13)
                        .color(TEXT_MUTED),
                    );
                } else {
                    body = body.push(card_grid(app, &artist.singles));
                }
            }
        }
    }

    if !artist.related_artists.is_empty() {
        let mut r = row![].spacing(14);
        for c in &artist.related_artists {
            r = r.push(media_card_view(app, c));
        }
        body = body.push(
            column![
                text(if is_cs {
                    "Podobní interpreti"
                } else {
                    "Fans Might Also Like"
                })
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
                    text(if is_cs {
                        "Žádné podrobnosti o interpretovi"
                    } else {
                        "No artist details available"
                    })
                    .size(15)
                    .font(theme::font_semibold())
                    .color(TEXT_PRIMARY),
                    text(if is_cs {
                        "Tato stránka interpreta nevrátila žádné skladby ani vydání."
                    } else {
                        "This artist page returned no songs or releases. Try going back or opening another artist."
                    })
                    .size(12.5)
                    .color(TEXT_SECONDARY),
                    button(
                        text(t.go_back)
                            .size(12)
                            .font(theme::font_medium())
                            .color(TEXT_PRIMARY),
                    )
                    .on_press(Message::NavBack)
                    .style(theme::pill_button_style(false, badge_bg))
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

fn card_carousel<'a>(
    app: &'a App,
    heading: &'a str,
    cards: &'a [MediaCard],
) -> Element<'a, Message> {
    let mut r = row![].spacing(14);
    for c in cards {
        r = r.push(media_card_view(app, c));
    }
    column![
        text(heading)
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
    .spacing(10)
    .into()
}

fn card_grid<'a>(app: &'a App, cards: &'a [MediaCard]) -> Element<'a, Message> {
    let sidebar_w = if app.settings.sidebar_collapsed {
        80.0
    } else {
        248.0
    };
    let content_w = (app.window_width - sidebar_w - 60.0).max(360.0);
    let cols = ((content_w + 14.0) / 194.0).floor() as usize;
    let cols = cols.clamp(2, 6);

    let mut grid = column![].spacing(14);
    for chunk in cards.chunks(cols) {
        let mut r = row![].spacing(14).width(Length::Fill);
        for c in chunk {
            r = r.push(container(media_card_view(app, c)).width(Length::Fill));
        }
        for _ in chunk.len()..cols {
            r = r.push(space::horizontal().width(Length::Fill));
        }
        grid = grid.push(r);
    }
    grid.into()
}

fn popular_track_row<'a>(
    app: &'a App,
    rank: usize,
    track: &'a Track,
    ctx_tracks: Arc<[Track]>,
    idx: usize,
    label: String,
    accent: Color,
) -> Element<'a, Message> {
    let pal = app.palette();
    let row_h = app.settings.ui_density.row_height();
    let art_sz = (row_h - 14.0).clamp(32.0, 44.0);
    let animated = app.settings.animations_enabled;
    let is_active = app
        .queue
        .current
        .as_ref()
        .map(|t| t.video_id.as_str())
        == Some(track.video_id.as_str());
    let is_playing = is_active && app.playback_state == PlaybackState::Playing;
    let liked = app.is_track_liked(&track.video_id);

    let rank_el: Element<'a, Message> = if is_playing && app.settings.visualizer_bars_enabled {
        container(
            EqBars::new(app.anim.phase, true, accent, 16.0)
                .with_levels(app.spectrum_levels_3())
                .animated(animated)
                .view(),
        )
        .width(26)
        .align_x(Alignment::Center)
        .into()
    } else {
        container(
            text(format!("{rank}"))
                .size(12.5)
                .font(theme::font_mono())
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
                .width(art_sz)
                .height(art_sz)
                .border_radius(6.0)
                .content_fit(ContentFit::Cover)
                .into()
        })
        .unwrap_or_else(|| {
            if track.thumbnail_url.is_some() {
                ShimmerBox::new(art_sz, art_sz, 6.0, app.anim.phase)
                    .animated(animated)
                    .view()
            } else {
                container(icons::music_note(15.0, TEXT_MUTED))
                    .width(art_sz)
                    .height(art_sz)
                    .align_x(Alignment::Center)
                    .align_y(Alignment::Center)
                    .style(theme::art_placeholder_style)
                    .into()
            }
        });

    let mut title_line = row![
        text(track.title.as_str())
            .size(13.5)
            .font(if is_active {
                theme::font_bold()
            } else {
                theme::font_medium()
            })
            .wrapping(text::Wrapping::None)
            .color(if is_active { accent } else { TEXT_PRIMARY }),
    ]
    .spacing(6)
    .align_y(Alignment::Center)
    .clip(true);

    if track.is_explicit && app.settings.show_explicit_badges {
        title_line = title_line.push(
            container(
                text("E")
                    .size(10.0)
                    .font(theme::font_bold())
                    .color(theme::ON_DARK),
            )
            .padding([1, 4])
            .style(|_| container::Style {
                background: Some(Background::Color(Color::from_rgba(1.0, 1.0, 1.0, 0.62))),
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

    let mut fg_row = row![
        rank_el,
        thumb,
        meta,
        button(
            container(if liked {
                icons::heart_filled(14.5, pal.accent)
            } else {
                icons::heart(14.5, TEXT_MUTED)
            })
            .width(28)
            .height(28)
            .align_x(Alignment::Center)
            .align_y(Alignment::Center),
        )
        .on_press(Message::ToggleLike(track.clone()))
        .style(theme::ghost_button_style)
        .padding(0),
    ]
    .spacing(10)
    .padding([0, 10])
    .height(Length::Fixed(row_h))
    .align_y(Alignment::Center)
    .width(Length::Fill);

    if app.settings.show_track_durations {
        fg_row = fg_row.push(
            container(
                text(track.duration_display())
                    .size(12)
                    .font(theme::font_mono())
                    .color(TEXT_MUTED),
            )
            .width(46)
            .align_x(Alignment::End),
        );
    }

    fg_row = fg_row.push(
        button(
            container(icons::more(15.0, TEXT_MUTED))
                .width(28)
                .height(28)
                .align_x(Alignment::Center)
                .align_y(Alignment::Center),
        )
        .on_press(Message::OpenContextMenu(ContextMenuTarget::Track(
            track.clone(),
        )))
        .style(theme::ghost_button_style)
        .padding(0),
    );

    let bg_btn = button(
        space::horizontal()
            .width(Length::Fill)
            .height(Length::Fixed(row_h)),
    )
    .on_press(Message::PlayContextArc {
        tracks: ctx_tracks,
        start_index: idx,
        label: Some(label),
    })
    .style(move |_, status| button::Style {
        background: Some(Background::Color(if is_active {
            Color::from_rgba(accent.r, accent.g, accent.b, 0.14)
        } else if matches!(status, button::Status::Hovered) {
            Color::from_rgba(1.0, 1.0, 1.0, 0.08)
        } else if matches!(status, button::Status::Pressed) {
            Color::from_rgba(1.0, 1.0, 1.0, 0.12)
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
    .padding(0)
    .width(Length::Fill);

    mouse_area(stack![bg_btn, fg_row].width(Length::Fill))
        .on_right_press(Message::OpenContextMenu(ContextMenuTarget::Track(
            track.clone(),
        )))
        .into()
}

fn loading_skeleton<'a>(phase: f32, animated: bool) -> Element<'a, Message> {
    let hero_skel = row![
        ShimmerBox::new(156.0, 156.0, 78.0, phase)
            .animated(animated)
            .view(),
        column![
            ShimmerBox::new(80.0, 16.0, 8.0, phase)
                .animated(animated)
                .view(),
            ShimmerBox::new(260.0, 34.0, 8.0, phase)
                .animated(animated)
                .view(),
            ShimmerBox::new(150.0, 14.0, 6.0, phase)
                .animated(animated)
                .view(),
            row![
                ShimmerBox::new(136.0, 36.0, 18.0, phase)
                    .animated(animated)
                    .view(),
                ShimmerBox::new(104.0, 36.0, 18.0, phase)
                    .animated(animated)
                    .view(),
                ShimmerBox::new(104.0, 36.0, 18.0, phase)
                    .animated(animated)
                    .view(),
            ]
            .spacing(10),
        ]
        .spacing(10),
    ]
    .spacing(22)
    .align_y(Alignment::End);

    let mut rows = column![].spacing(10);
    for _ in 0..6 {
        rows = rows.push(
            row![
                ShimmerBox::new(24.0, 14.0, 4.0, phase)
                    .animated(animated)
                    .view(),
                ShimmerBox::new(42.0, 42.0, 6.0, phase)
                    .animated(animated)
                    .view(),
                column![
                    ShimmerBox::new(220.0, 14.0, 5.0, phase)
                        .animated(animated)
                        .view(),
                    ShimmerBox::new(140.0, 11.0, 4.0, phase)
                        .animated(animated)
                        .view(),
                ]
                .spacing(6)
                .width(Length::Fill),
                ShimmerBox::new(44.0, 13.0, 4.0, phase)
                    .animated(animated)
                    .view(),
            ]
            .spacing(12)
            .align_y(Alignment::Center),
        );
    }

    container(column![hero_skel, rows].spacing(28))
        .padding([26, 26])
        .width(Length::Fill)
        .into()
}
