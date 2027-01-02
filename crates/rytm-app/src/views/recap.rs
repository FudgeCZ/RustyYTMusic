use crate::app::App;
use crate::i18n;
use crate::icons;
use crate::message::{ContextMenuTarget, Message, Route};
use crate::theme::{self, TEXT_MUTED, TEXT_PRIMARY, TEXT_SECONDARY};
use crate::widgets::smooth_v;
use iced::border::Radius;
use iced::gradient::Linear;
use iced::mouse;
use iced::widget::canvas::{self, Canvas, Geometry, Path};
use iced::widget::{button, column, container, image, mouse_area, row, scrollable, space, text};
use iced::{
    Alignment, Background, Border, Color, ContentFit, Element, Gradient, Length, Point, Radians,
    Rectangle, Renderer, Size, Theme,
};
use rytm_core::{AppLanguage, RecapRange, Track};
use std::sync::Arc;

fn cs_days(n: usize) -> String {
    format!("{n} {}", i18n::cs_plural(n, "den", "dny", "dní"))
}

fn cs_plays(n: usize) -> String {
    format!("{n} přehrání")
}

pub fn view(app: &App) -> Element<'_, Message> {
    let pal = app.palette();
    let lang = app.settings.language;
    let is_cs = lang == AppLanguage::Czech;
    let accent = pal.m3.primary;
    let stats = &app.recap_stats;
    let narrow = app.window_width < 1080.0;

    let hero_bg = Background::Gradient(Gradient::Linear(
        Linear::new(Radians(std::f32::consts::FRAC_PI_4 * 1.4))
            .add_stop(
                0.0,
                Color::from_rgba(accent.r * 0.42, accent.g * 0.42, accent.b * 0.42, 0.56),
            )
            .add_stop(1.0, Color::from_rgba(0.07, 0.07, 0.09, 0.90)),
    ));

    let mut range_row = row![].spacing(8).align_y(Alignment::Center);
    for r in RecapRange::all() {
        let lbl = match (r, is_cs) {
            (RecapRange::Days7, true) => "7 dní",
            (RecapRange::Days30, true) => "30 dní",
            (RecapRange::AllTime, true) => "Celou dobu",
            (x, false) => x.label(),
        };
        range_row = range_row.push(
            button(text(lbl).size(12).font(theme::font_medium()))
                .on_press(Message::SetRecapRange(*r))
                .style(theme::white_chip_style(app.recap_range == *r))
                .padding([6, 14]),
        );
    }

    let export_btn = button(
        row![
            icons::download(12.5, TEXT_PRIMARY),
            text(if is_cs { "Exportovat CSV" } else { "Export CSV" })
                .size(11.5)
                .font(theme::font_semibold())
                .color(TEXT_PRIMARY),
        ]
        .spacing(6)
        .align_y(Alignment::Center),
    )
    .on_press(Message::ExportHistoryCsv)
    .style(theme::secondary_button_style)
    .padding([6, 12]);

    let hero_title_block = column![
        text(if is_cs {
            "VÁŠ POSLECH"
        } else {
            "YOUR LISTENING"
        })
        .size(10)
        .font(theme::font_semibold())
        .color(accent),
        text(if is_cs {
            "Přehled & Statistiky"
        } else {
            "Recap & Stats"
        })
        .size(28)
        .font(theme::font_bold())
        .color(TEXT_PRIMARY),
        text(if is_cs {
            "Vypočítáno lokálně z Vaší historie — 100% soukromé."
        } else {
            "Computed locally from your play history — 100% private."
        })
        .size(12)
        .color(TEXT_SECONDARY),
    ]
    .spacing(4)
    .width(Length::Fill);

    let hero_actions = row![range_row, export_btn]
        .spacing(10)
        .align_y(Alignment::Center);

    let hero_inner: Element<'_, Message> = if narrow {
        column![hero_title_block, hero_actions]
            .spacing(12)
            .width(Length::Fill)
            .into()
    } else {
        row![hero_title_block, hero_actions]
            .spacing(12)
            .align_y(Alignment::Center)
            .into()
    };

    let hero = container(hero_inner)
        .padding([20, 22])
        .width(Length::Fill)
        .style(move |_| container::Style {
            background: Some(hero_bg),
            border: Border {
                color: Color::from_rgba(accent.r, accent.g, accent.b, 0.22),
                width: 1.0,
                radius: Radius::from(16.0),
            },
            ..Default::default()
        });

    let mut content = column![hero].spacing(18).padding([22, 26]);

    if stats.total_plays == 0 {
        // Hide the 4 "0"/"—" KPI cards when there is no listening history yet.
        let (btn_bg, btn_fg) = theme::contrast_badge_colors(accent);
        content = content.push(
            container(
                column![
                    icons::bar_chart(36.0, accent),
                    text(if is_cs {
                        "Zatím žádná data k přehledu"
                    } else {
                        "No listening history yet"
                    })
                    .size(18)
                    .font(theme::font_bold())
                    .color(TEXT_PRIMARY),
                    text(if is_cs {
                        "Pusťte si pár skladeb a Váš osobní přehled s grafy se zde automaticky objeví."
                    } else {
                        "Play a few songs and your personal Recap charts will appear right here."
                    })
                    .size(13)
                    .color(TEXT_SECONDARY),
                    button(
                        text(if is_cs {
                            "Přejít na Domů"
                        } else {
                            "Explore Home"
                        })
                        .size(12.5)
                        .font(theme::font_semibold())
                        .color(btn_fg),
                    )
                    .on_press(Message::Navigate(Route::Home))
                    .style(theme::pill_button_style(true, btn_bg))
                    .padding([8, 18]),
                ]
                .spacing(12)
                .align_x(Alignment::Center),
            )
            .width(Length::Fill)
            .padding([42, 24])
            .align_x(Alignment::Center)
            .style(theme::card_style_default),
        );
    } else {
        let total_hours = stats.total_duration_ms as f32 / 3_600_000.0;
        let time_val = if total_hours >= 1.0 {
            format!("{total_hours:.1} h")
        } else {
            format!("{} min", stats.total_duration_ms / 60_000)
        };
        let streak_val = if is_cs {
            cs_days(stats.current_streak_days)
        } else {
            format!(
                "{} {}",
                stats.current_streak_days,
                if stats.current_streak_days == 1 {
                    "day"
                } else {
                    "days"
                }
            )
        };
        let streak_sub = if is_cs {
            format!("Nejdelší: {}", cs_days(stats.longest_streak_days))
        } else {
            format!(
                "Longest: {} {}",
                stats.longest_streak_days,
                if stats.longest_streak_days == 1 {
                    "day"
                } else {
                    "days"
                }
            )
        };

        let c_plays = kpi_card(
            accent,
            if is_cs { "PŘEHRÁNÍ" } else { "TOTAL PLAYS" },
            format!("{}", stats.total_plays),
            i18n::tracks_label(lang, stats.unique_tracks),
        );
        let c_time = kpi_card(
            Color::from_rgb(0.36, 0.78, 0.98),
            if is_cs {
                "ČAS POSLECHU"
            } else {
                "TIME LISTENED"
            },
            time_val,
            if let Some(h) = stats.peak_hour {
                if is_cs {
                    format!("Špička: {h:02}:00")
                } else {
                    format!("Peak hour: {h:02}:00")
                }
            } else {
                "—".into()
            },
        );
        let c_artists = kpi_card(
            Color::from_rgb(0.68, 0.56, 0.98),
            if is_cs {
                "INTERPRETI"
            } else {
                "UNIQUE ARTISTS"
            },
            format!("{}", stats.unique_artists),
            if is_cs {
                "Poslouchaných"
            } else {
                "Discovered"
            }
            .into(),
        );
        let c_streak = kpi_card(
            Color::from_rgb(0.28, 0.84, 0.54),
            if is_cs { "SÉRIE" } else { "DAY STREAK" },
            streak_val,
            streak_sub,
        );

        let kpi_section: Element<'_, Message> = if narrow {
            column![
                row![c_plays, c_time].spacing(12).width(Length::Fill),
                row![c_artists, c_streak].spacing(12).width(Length::Fill),
            ]
            .spacing(12)
            .width(Length::Fill)
            .into()
        } else {
            row![c_plays, c_time, c_artists, c_streak]
                .spacing(12)
                .width(Length::Fill)
                .into()
        };

        content = content.push(kpi_section);

        // Charts row: Dynamic range Activity + 24-Hour Rhythm
        let daily_title = match (app.recap_range, is_cs) {
            (RecapRange::Days7, true) => "Aktivita za 7 dní",
            (RecapRange::Days7, false) => "Last 7 Days",
            (RecapRange::Days30, true) => "Aktivita za 30 dní",
            (RecapRange::Days30, false) => "Last 30 Days",
            (RecapRange::AllTime, true) => "Aktivita za celou dobu",
            (RecapRange::AllTime, false) => "All Time Activity",
        };
        let daily_total: usize = stats.daily_plays.iter().map(|(_, c)| *c).sum();

        let daily_card = container(
            column![
                row![
                    text(daily_title)
                        .size(16)
                        .font(theme::font_bold())
                        .color(TEXT_PRIMARY),
                    space::horizontal(),
                    text(if is_cs {
                        cs_plays(daily_total)
                    } else {
                        format!(
                            "{daily_total} {}",
                            if daily_total == 1 { "play" } else { "plays" }
                        )
                    })
                    .size(11.5)
                    .font(theme::font_mono())
                    .color(TEXT_MUTED),
                ]
                .align_y(Alignment::Center),
                DailyChart {
                    data: stats.daily_plays.clone(),
                    accent,
                }
                .view(),
            ]
            .spacing(12),
        )
        .padding(18)
        .width(if narrow {
            Length::Fill
        } else {
            Length::FillPortion(1)
        })
        .style(theme::card_style_default);

        let hourly_card = container(
            column![
                row![
                    text(if is_cs {
                        "Rytmus dne (24h)"
                    } else {
                        "Listening Rhythm (24h)"
                    })
                    .size(16)
                    .font(theme::font_bold())
                    .color(TEXT_PRIMARY),
                    space::horizontal(),
                    text(
                        stats
                            .peak_hour
                            .map(|h| format!("{h:02}:00–{:02}:00", (h + 1) % 24))
                            .unwrap_or_default()
                    )
                    .size(11.5)
                    .font(theme::font_mono())
                    .color(accent),
                ]
                .align_y(Alignment::Center),
                HourlyChart {
                    bins: stats.hourly_plays,
                    peak_hour: stats.peak_hour,
                    accent: Color::from_rgb(0.46, 0.72, 0.98),
                }
                .view(),
            ]
            .spacing(12),
        )
        .padding(18)
        .width(if narrow {
            Length::Fill
        } else {
            Length::FillPortion(1)
        })
        .style(theme::card_style_default);

        if narrow {
            content = content.push(daily_card).push(hourly_card);
        } else {
            content = content.push(row![daily_card, hourly_card].spacing(14).width(Length::Fill));
        }

        // Top Artists & Top Tracks (unified accent, balanced heights & widths)
        let max_artist_plays = stats
            .top_artists
            .first()
            .map(|a| a.play_count)
            .unwrap_or(1)
            .max(1);
        let mut artist_rows = column![].spacing(6);
        for (idx, a) in stats.top_artists.iter().take(6).enumerate() {
            let ratio = a.play_count as f32 / max_artist_plays as f32;
            let thumb: Element<'_, Message> = a
                .thumbnail_url
                .as_ref()
                .and_then(|u| app.art_cache.get(u))
                .map(|h| {
                    image(h.clone())
                        .width(40)
                        .height(40)
                        .border_radius(20.0)
                        .content_fit(ContentFit::Cover)
                        .into()
                })
                .unwrap_or_else(|| {
                    container(icons::user(16.0, TEXT_MUTED))
                        .width(40)
                        .height(40)
                        .align_x(Alignment::Center)
                        .align_y(Alignment::Center)
                        .style(theme::art_placeholder_style)
                        .into()
                });
            let bar = BarFill {
                ratio,
                color: accent,
            }
            .view();
            let row_content = row![
                container(
                    text(format!("{}", idx + 1))
                        .size(12.5)
                        .font(theme::font_mono())
                        .color(if idx < 3 { accent } else { TEXT_MUTED }),
                )
                .width(20)
                .align_x(Alignment::Center),
                thumb,
                column![
                    row![
                        container(
                            text(theme::truncate_ellipsis(&a.name, 26))
                                .size(13)
                                .font(theme::font_semibold())
                                .wrapping(text::Wrapping::None)
                                .color(TEXT_PRIMARY),
                        )
                        .width(Length::Fill)
                        .clip(true),
                        text(format!("{}×", a.play_count))
                            .size(11.5)
                            .font(theme::font_mono())
                            .color(TEXT_SECONDARY),
                    ]
                    .spacing(6)
                    .align_y(Alignment::Center),
                    text(if is_cs {
                        cs_plays(a.play_count)
                    } else {
                        format!(
                            "{} {}",
                            a.play_count,
                            if a.play_count == 1 { "play" } else { "plays" }
                        )
                    })
                    .size(11)
                    .wrapping(text::Wrapping::None)
                    .color(TEXT_MUTED),
                    bar,
                ]
                .spacing(3)
                .clip(true)
                .width(Length::Fill),
            ]
            .spacing(10)
            .align_y(Alignment::Center);

            if let Some(bid) = &a.browse_id {
                artist_rows = artist_rows.push(
                    button(row_content)
                        .on_press(Message::OpenArtist(bid.clone()))
                        .style(theme::ghost_button_style)
                        .padding([6, 8])
                        .width(Length::Fill),
                );
            } else {
                artist_rows = artist_rows.push(
                    container(row_content)
                        .padding([6, 8])
                        .width(Length::Fill),
                );
            }
        }

        let artists_card = container(
            column![
                text(if is_cs {
                    "Top interpreti"
                } else {
                    "Top Artists"
                })
                .size(17)
                .font(theme::font_bold())
                .color(TEXT_PRIMARY),
                artist_rows,
            ]
            .spacing(12),
        )
        .padding(18)
        .width(if narrow {
            Length::Fill
        } else {
            Length::FillPortion(1)
        })
        .style(theme::card_style_default);

        let max_track_plays = stats
            .top_tracks
            .first()
            .map(|t| t.play_count)
            .unwrap_or(1)
            .max(1);
        let top_tracks_arc: Arc<[Track]> =
            Arc::from(stats.top_tracks.iter().map(|t| t.track.clone()).collect::<Vec<_>>());
        let mut track_rows = column![].spacing(6);
        for (idx, ts) in stats.top_tracks.iter().take(6).enumerate() {
            let ratio = ts.play_count as f32 / max_track_plays as f32;
            let t = &ts.track;
            let thumb: Element<'_, Message> = t
                .thumbnail_url
                .as_ref()
                .and_then(|u| app.art_cache.get(u))
                .map(|h| {
                    image(h.clone())
                        .width(40)
                        .height(40)
                        .border_radius(6.0)
                        .content_fit(ContentFit::Cover)
                        .into()
                })
                .unwrap_or_else(|| {
                    container(icons::music_note(15.0, TEXT_MUTED))
                        .width(40)
                        .height(40)
                        .align_x(Alignment::Center)
                        .align_y(Alignment::Center)
                        .style(theme::art_placeholder_style)
                        .into()
                });
            let bar = BarFill {
                ratio,
                color: accent,
            }
            .view();
            track_rows = track_rows.push(
                mouse_area(
                    button(
                        row![
                            container(
                                text(format!("{}", idx + 1))
                                    .size(12.5)
                                    .font(theme::font_mono())
                                    .color(if idx < 3 { accent } else { TEXT_MUTED }),
                            )
                            .width(20)
                            .align_x(Alignment::Center),
                            thumb,
                            column![
                                row![
                                    container(
                                        text(theme::truncate_ellipsis(&t.title, 28))
                                            .size(13)
                                            .font(theme::font_semibold())
                                            .wrapping(text::Wrapping::None)
                                            .color(TEXT_PRIMARY),
                                    )
                                    .width(Length::Fill)
                                    .clip(true),
                                    text(format!("{}×", ts.play_count))
                                        .size(11.5)
                                        .font(theme::font_mono())
                                        .color(TEXT_SECONDARY),
                                ]
                                .spacing(6)
                                .align_y(Alignment::Center),
                                text(theme::truncate_ellipsis(&t.artist_display(), 28))
                                    .size(11)
                                    .wrapping(text::Wrapping::None)
                                    .color(TEXT_MUTED),
                                bar,
                            ]
                            .spacing(3)
                            .clip(true)
                            .width(Length::Fill),
                        ]
                        .spacing(10)
                        .align_y(Alignment::Center),
                    )
                    .on_press(Message::PlayContextArc {
                        tracks: Arc::clone(&top_tracks_arc),
                        start_index: idx,
                        label: Some(if is_cs {
                            "Váš Recap Mix".into()
                        } else {
                            "Your Recap Mix".into()
                        }),
                    })
                    .style(theme::ghost_button_style)
                    .padding([6, 8])
                    .width(Length::Fill),
                )
                .on_right_press(Message::OpenContextMenu(ContextMenuTarget::Track(
                    t.clone(),
                ))),
            );
        }

        let play_all_fg = theme::on_color(accent);
        let tracks_card = container(
            column![
                row![
                    text(if is_cs {
                        "Nejhranější skladby"
                    } else {
                        "Top Tracks"
                    })
                    .size(17)
                    .font(theme::font_bold())
                    .color(TEXT_PRIMARY),
                    space::horizontal(),
                    button(
                        row![
                            icons::play(11.0, play_all_fg),
                            text(if is_cs { "Přehrát vše" } else { "Play All" })
                                .size(11)
                                .font(theme::font_semibold())
                                .color(play_all_fg),
                        ]
                        .spacing(5)
                        .align_y(Alignment::Center),
                    )
                    .on_press(Message::PlayContextArc {
                        tracks: top_tracks_arc,
                        start_index: 0,
                        label: Some(if is_cs {
                            "Váš Recap Mix".into()
                        } else {
                            "Your Recap Mix".into()
                        }),
                    })
                    .style(theme::pill_button_style(true, accent))
                    .padding([5, 12]),
                ]
                .align_y(Alignment::Center),
                track_rows,
            ]
            .spacing(12),
        )
        .padding(18)
        .width(if narrow {
            Length::Fill
        } else {
            Length::FillPortion(1)
        })
        .style(theme::card_style_default);

        if narrow {
            content = content.push(artists_card).push(tracks_card);
        } else {
            content = content.push(
                row![artists_card, tracks_card]
                    .spacing(14)
                    .width(Length::Fill),
            );
        }

        // Top Albums card using app.recap_stats.top_albums
        if !stats.top_albums.is_empty() {
            let max_album_plays = stats
                .top_albums
                .first()
                .map(|a| a.play_count)
                .unwrap_or(1)
                .max(1);
            let mut album_rows = column![].spacing(6);
            for (idx, alb) in stats.top_albums.iter().take(6).enumerate() {
                let ratio = alb.play_count as f32 / max_album_plays as f32;
                let thumb: Element<'_, Message> = alb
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
                        container(icons::disc(16.0, TEXT_MUTED))
                            .width(42)
                            .height(42)
                            .align_x(Alignment::Center)
                            .align_y(Alignment::Center)
                            .style(theme::art_placeholder_style)
                            .into()
                    });
                let bar = BarFill {
                    ratio,
                    color: accent,
                }
                .view();
                let mins = alb.total_ms / 60_000;
                let sub_txt = match &alb.artist_name {
                    Some(an) if mins > 0 => format!("{an} • {mins} min"),
                    Some(an) => an.clone(),
                    None if mins > 0 => format!("{mins} min"),
                    None => "Album".to_string(),
                };
                let row_content = row![
                    container(
                        text(format!("{}", idx + 1))
                            .size(12.5)
                            .font(theme::font_mono())
                            .color(if idx < 3 { accent } else { TEXT_MUTED }),
                    )
                    .width(20)
                    .align_x(Alignment::Center),
                    thumb,
                    column![
                        row![
                            container(
                                text(theme::truncate_ellipsis(&alb.name, 46))
                                    .size(13)
                                    .font(theme::font_semibold())
                                    .wrapping(text::Wrapping::None)
                                    .color(TEXT_PRIMARY),
                            )
                            .width(Length::Fill)
                            .clip(true),
                            text(format!("{}×", alb.play_count))
                                .size(11.5)
                                .font(theme::font_mono())
                                .color(TEXT_SECONDARY),
                        ]
                        .spacing(6)
                        .align_y(Alignment::Center),
                        text(theme::truncate_ellipsis(&sub_txt, 48))
                            .size(11)
                            .wrapping(text::Wrapping::None)
                            .color(TEXT_MUTED),
                        bar,
                    ]
                    .spacing(3)
                    .clip(true)
                    .width(Length::Fill),
                ]
                .spacing(10)
                .align_y(Alignment::Center);

                if let Some(bid) = &alb.browse_id {
                    album_rows = album_rows.push(
                        button(row_content)
                            .on_press(Message::OpenPlaylist(bid.clone()))
                            .style(theme::ghost_button_style)
                            .padding([6, 8])
                            .width(Length::Fill),
                    );
                } else {
                    album_rows = album_rows.push(
                        container(row_content)
                            .padding([6, 8])
                            .width(Length::Fill),
                    );
                }
            }

            let albums_card = container(
                column![
                    text(if is_cs { "Top alba" } else { "Top Albums" })
                        .size(17)
                        .font(theme::font_bold())
                        .color(TEXT_PRIMARY),
                    album_rows,
                ]
                .spacing(12),
            )
            .padding(18)
            .width(Length::Fill)
            .style(theme::card_style_default);

            content = content.push(albums_card);
        }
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

fn kpi_card<'a>(accent: Color, label: &'a str, value: String, sub: String) -> Element<'a, Message> {
    container(
        column![
            text(label)
                .size(10)
                .font(theme::font_semibold())
                .color(Color::from_rgba(accent.r, accent.g, accent.b, 0.92)),
            text(value)
                .size(26)
                .font(theme::font_mono())
                .color(TEXT_PRIMARY),
            text(sub).size(11.5).color(TEXT_MUTED),
        ]
        .spacing(4),
    )
    .padding([16, 18])
    .width(Length::FillPortion(1))
    .style(move |_| container::Style {
        background: Some(Background::Color(Color::from_rgba(
            accent.r * 0.16,
            accent.g * 0.16,
            accent.b * 0.16,
            0.36,
        ))),
        border: Border {
            color: Color::from_rgba(accent.r, accent.g, accent.b, 0.22),
            width: 1.0,
            radius: Radius::from(14.0),
        },
        ..Default::default()
    })
    .into()
}

struct BarFill {
    ratio: f32,
    color: Color,
}

impl BarFill {
    fn view(self) -> Element<'static, Message> {
        Canvas::new(self)
            .width(Length::Fill)
            .height(Length::Fixed(4.0))
            .into()
    }
}

impl canvas::Program<Message> for BarFill {
    type State = ();

    fn draw(
        &self,
        _state: &Self::State,
        renderer: &Renderer,
        _theme: &Theme,
        bounds: Rectangle,
        _cursor: mouse::Cursor,
    ) -> Vec<Geometry> {
        let mut frame = canvas::Frame::new(renderer, bounds.size());
        let bg = Path::rounded_rectangle(Point::ORIGIN, bounds.size(), 2.0.into());
        frame.fill(&bg, Color::from_rgba(1.0, 1.0, 1.0, 0.08));
        let fw = (bounds.width * self.ratio.clamp(0.04, 1.0)).max(4.0);
        let fg = Path::rounded_rectangle(Point::ORIGIN, Size::new(fw, bounds.height), 2.0.into());
        frame.fill(&fg, Color { a: 0.85, ..self.color });
        vec![frame.into_geometry()]
    }
}

struct DailyChart {
    data: Vec<(String, usize)>,
    accent: Color,
}

impl DailyChart {
    fn view(self) -> Element<'static, Message> {
        Canvas::new(self)
            .width(Length::Fill)
            .height(Length::Fixed(132.0))
            .into()
    }
}

impl canvas::Program<Message> for DailyChart {
    type State = ();

    fn draw(
        &self,
        _state: &Self::State,
        renderer: &Renderer,
        _theme: &Theme,
        bounds: Rectangle,
        _cursor: mouse::Cursor,
    ) -> Vec<Geometry> {
        let mut frame = canvas::Frame::new(renderer, bounds.size());
        let n = self.data.len().max(1);
        let max_v = self.data.iter().map(|(_, c)| *c).max().unwrap_or(1).max(1) as f32;
        let label_h = 22.0_f32;
        let top_pad = 22.0_f32;
        let chart_h = (bounds.height - label_h - top_pad).max(20.0);
        let slot_w = bounds.width / n as f32;
        let bar_w = (slot_w * 0.56).clamp(12.0, 42.0);

        // Baseline rule
        let base_y = top_pad + chart_h;
        let base_line = Path::line(Point::new(0.0, base_y), Point::new(bounds.width, base_y));
        frame.stroke(
            &base_line,
            canvas::Stroke::default()
                .with_color(Color::from_rgba(1.0, 1.0, 1.0, 0.10))
                .with_width(1.0),
        );

        for (i, (label, count)) in self.data.iter().enumerate() {
            let cx = slot_w * i as f32 + slot_w * 0.5;
            let frac = *count as f32 / max_v;
            let bh = (frac * chart_h).max(if *count > 0 { 8.0 } else { 3.0 });
            let by = base_y - bh;
            let is_today = i + 1 == n;
            let col = if *count == 0 {
                Color::from_rgba(1.0, 1.0, 1.0, 0.08)
            } else if is_today {
                self.accent
            } else {
                Color {
                    a: 0.45 + frac * 0.45,
                    ..self.accent
                }
            };
            let rect = Path::rounded_rectangle(
                Point::new(cx - bar_w * 0.5, by),
                Size::new(bar_w, bh),
                5.0.into(),
            );
            frame.fill(&rect, col);

            frame.fill_text(canvas::Text {
                content: label.clone(),
                position: Point::new(cx, bounds.height - 4.0),
                color: if is_today { TEXT_PRIMARY } else { TEXT_MUTED },
                size: 10.5.into(),
                font: theme::font_mono(),
                align_x: iced::alignment::Horizontal::Center.into(),
                align_y: iced::alignment::Vertical::Bottom.into(),
                ..canvas::Text::default()
            });
            if *count > 0 {
                frame.fill_text(canvas::Text {
                    content: format!("{count}"),
                    position: Point::new(cx, (by - 4.0).max(10.0)),
                    color: TEXT_SECONDARY,
                    size: 10.0.into(),
                    font: theme::font_mono(),
                    align_x: iced::alignment::Horizontal::Center.into(),
                    align_y: iced::alignment::Vertical::Bottom.into(),
                    ..canvas::Text::default()
                });
            }
        }

        vec![frame.into_geometry()]
    }
}

struct HourlyChart {
    bins: [usize; 24],
    peak_hour: Option<usize>,
    accent: Color,
}

impl HourlyChart {
    fn view(self) -> Element<'static, Message> {
        Canvas::new(self)
            .width(Length::Fill)
            .height(Length::Fixed(132.0))
            .into()
    }
}

impl canvas::Program<Message> for HourlyChart {
    type State = ();

    fn draw(
        &self,
        _state: &Self::State,
        renderer: &Renderer,
        _theme: &Theme,
        bounds: Rectangle,
        _cursor: mouse::Cursor,
    ) -> Vec<Geometry> {
        let mut frame = canvas::Frame::new(renderer, bounds.size());
        let max_v = self.bins.iter().copied().max().unwrap_or(1).max(1) as f32;
        let label_h = 22.0_f32;
        let chart_h = (bounds.height - label_h - 6.0).max(20.0);
        let base_y = chart_h + 2.0;
        let gap = 3.0_f32;
        let bar_w = ((bounds.width - gap * 23.0) / 24.0).max(3.0);

        // Baseline rule
        let base_line = Path::line(Point::new(0.0, base_y), Point::new(bounds.width, base_y));
        frame.stroke(
            &base_line,
            canvas::Stroke::default()
                .with_color(Color::from_rgba(1.0, 1.0, 1.0, 0.10))
                .with_width(1.0),
        );

        for (h, &count) in self.bins.iter().enumerate() {
            let x = h as f32 * (bar_w + gap);
            let frac = count as f32 / max_v;
            let bh = (frac * chart_h).max(if count > 0 { 6.0 } else { 2.5 });
            let y = base_y - bh;
            let is_peak = self.peak_hour == Some(h);
            let col = if count == 0 {
                Color::from_rgba(1.0, 1.0, 1.0, 0.06)
            } else if is_peak {
                self.accent
            } else {
                Color {
                    a: 0.28 + frac * 0.52,
                    ..self.accent
                }
            };
            let rect = Path::rounded_rectangle(Point::new(x, y), Size::new(bar_w, bh), 3.0.into());
            frame.fill(&rect, col);

            if h % 6 == 0 || h == 23 {
                let align_x = if h == 0 {
                    iced::alignment::Horizontal::Left
                } else if h == 23 {
                    iced::alignment::Horizontal::Right
                } else {
                    iced::alignment::Horizontal::Center
                };
                let label_x = if h == 0 {
                    x
                } else if h == 23 {
                    x + bar_w
                } else {
                    x + bar_w * 0.5
                };
                frame.fill_text(canvas::Text {
                    content: format!("{h:02}h"),
                    position: Point::new(label_x, bounds.height - 4.0),
                    color: TEXT_MUTED,
                    size: 10.0.into(),
                    font: theme::font_mono(),
                    align_x: align_x.into(),
                    align_y: iced::alignment::Vertical::Bottom.into(),
                    ..canvas::Text::default()
                });
            }
        }

        vec![frame.into_geometry()]
    }
}
