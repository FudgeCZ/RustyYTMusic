use crate::app::App;
use crate::i18n;
use crate::icons;
use crate::message::{ContextMenuTarget, Message, SearchTab};
use crate::theme::{self, TEXT_MUTED, TEXT_PRIMARY, TEXT_SECONDARY};
use crate::views::home::{card_context_target, explicit_badge, media_card_view, quick_pick_row_arc};
use crate::widgets::{EqBars, ShimmerBox, smooth_h, smooth_v};
use iced::border::Radius;
use iced::gradient::Linear;
use iced::widget::{
    button, column, container, image, mouse_area, row, scrollable, space, stack, text,
};
use iced::{
    Alignment, Background, Border, Color, ContentFit, Element, Gradient, Length, Padding, Radians,
};
use rytm_audio::PlaybackState;
use rytm_core::{AppLanguage, MediaCardKind, Track};
use std::sync::Arc;

fn center_content_width(app: &App) -> f32 {
    let sidebar_w = if app.settings.sidebar_collapsed {
        80.0
    } else {
        248.0
    };
    (app.window_width - sidebar_w - 76.0).max(400.0)
}

fn chars_for_px(px: f32, font_px: f32) -> usize {
    ((px / (font_px * 0.54)).floor() as usize).clamp(12, 120)
}

pub fn view(app: &App) -> Element<'_, Message> {
    let pal = app.palette();
    let s = i18n::tr(app.settings.language);
    let is_cs = app.settings.language == AppLanguage::Czech;
    let animated = app.settings.animations_enabled;
    let content_w = center_content_width(app);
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
    content = content.push(smooth_h(
        scrollable(tab_row)
            .style(theme::subtle_scrollable_style)
            .direction(scrollable::Direction::Horizontal(
                scrollable::Scrollbar::new().width(0).scroller_width(0),
            )),
    ));

    // Inline search suggestions only while typing a new query (titlebar hides its strip on Route::Search).
    let query_matches_results = app
        .search_results
        .as_ref()
        .map(|r| r.query.trim().eq_ignore_ascii_case(app.search_query.trim()))
        .unwrap_or(false);
    if !app.search_suggestions.is_empty()
        && !app.search_query.trim().is_empty()
        && !query_matches_results
    {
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
                    background: Some(Background::Color(
                        if matches!(status, button::Status::Hovered) {
                            Color::from_rgba(1.0, 1.0, 1.0, 0.14)
                        } else {
                            Color::from_rgba(1.0, 1.0, 1.0, 0.06)
                        },
                    )),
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
        sug_row = sug_row.push(
            button(icons::close(12.0, TEXT_MUTED))
                .on_press(Message::DismissSearchSuggestions)
                .style(theme::ghost_button_style)
                .padding([4, 6]),
        );
        content = content.push(smooth_h(
            scrollable(sug_row)
                .style(theme::subtle_scrollable_style)
                .direction(scrollable::Direction::Horizontal(
                    scrollable::Scrollbar::new().width(0).scroller_width(0),
                )),
        ));
    }

    if app.search_loading {
        let phase = app.anim.phase;
        let row_h = app.settings.ui_density.row_height();
        let stack_h = 4.0 * row_h + 3.0 * 6.0;
        let top_skel = container(
            ShimmerBox::new(320.0, stack_h, 14.0, phase)
                .animated(animated)
                .view(),
        )
        .width(Length::FillPortion(4))
        .clip(true);
        let mut rows_skel = column![].spacing(6).width(Length::FillPortion(6)).clip(true);
        for _ in 0..4 {
            rows_skel = rows_skel.push(
                container(
                    ShimmerBox::new(420.0, row_h, 8.0, phase)
                        .animated(animated)
                        .view(),
                )
                .width(Length::Fill)
                .clip(true),
            );
        }
        content = content.push(row![top_skel, rows_skel].spacing(18).width(Length::Fill));
        let mut card_skel = row![].spacing(14);
        for _ in 0..5 {
            card_skel = card_skel.push(
                ShimmerBox::new(156.0, 204.0, 12.0, phase)
                    .animated(animated)
                    .view(),
            );
        }
        content = content.push(smooth_h(
            scrollable(card_skel)
                .style(theme::subtle_scrollable_style)
                .direction(scrollable::Direction::Horizontal(
                    scrollable::Scrollbar::new().width(0).scroller_width(0),
                )),
        ));
    } else if let Some(res) = &app.search_results {
        let songs_arc: Arc<[Track]> = Arc::from(res.songs.as_slice());
        let videos_arc: Arc<[Track]> = Arc::from(res.videos.as_slice());
        let songs_label = Some(format!("Search • {}", res.query));
        let videos_label = Some(format!("Search Videos • {}", res.query));

        if matches!(app.search_tab, SearchTab::All) {
            let narrow = app.window_width < 980.0;
            let row_h = app.settings.ui_density.row_height();
            let top_card_h = if !res.songs.is_empty() && !narrow {
                let n = res.songs.len().min(4) as f32;
                (n * row_h + (n - 1.0).max(0.0) * 6.0).max(220.0)
            } else {
                232.0
            };
            let top_col_w = if res.songs.is_empty() || narrow {
                content_w
            } else {
                (content_w - 22.0) * 0.4
            };
            let songs_col_w = if res.top_result.is_none() || narrow {
                content_w
            } else {
                (content_w - 22.0) * 0.6
            };

            let top_col: Option<Element<'_, Message>> = res.top_result.as_ref().map(|top| {
                let is_video = top.kind == MediaCardKind::Video;
                let is_artist = top.kind == MediaCardKind::Artist;
                let (art_w, art_h, art_r) = if is_video {
                    (148.0_f32, 83.0_f32, pal.art_radius.max(8.0))
                } else if is_artist {
                    (92.0_f32, 92.0_f32, 46.0_f32)
                } else {
                    (92.0_f32, 92.0_f32, pal.art_radius.max(10.0))
                };

                let raw_accent = top
                    .thumbnail_url
                    .as_ref()
                    .and_then(|u| app.color_for_url(u))
                    .unwrap_or(pal.m3.primary);
                let (badge_bg, badge_fg) = theme::contrast_badge_colors(raw_accent);

                let thumb: Element<'_, Message> = top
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
                        container(icons::disc(32.0, TEXT_MUTED))
                            .width(art_w)
                            .height(art_h)
                            .align_x(Alignment::Center)
                            .align_y(Alignment::Center)
                            .style(theme::art_placeholder_style)
                            .into()
                    });

                let kind_badge = match top.kind {
                    MediaCardKind::Song => if is_cs { "SKLADBA" } else { "SONG" },
                    MediaCardKind::Video => "VIDEO",
                    MediaCardKind::Album => "ALBUM",
                    MediaCardKind::Playlist => "PLAYLIST",
                    MediaCardKind::Artist => if is_cs { "INTERPRET" } else { "ARTIST" },
                };

                let play_fab = button(
                    container(icons::play(18.0, badge_fg))
                        .width(Length::Fill)
                        .height(Length::Fill)
                        .align_x(Alignment::Center)
                        .align_y(Alignment::Center),
                )
                .on_press(Message::OpenCard(top.clone()))
                .style(theme::play_circle_button_style(badge_bg))
                .width(46)
                .height(46)
                .padding(0);

                let grad_top = Color::from_rgba(
                    raw_accent.r * 0.36,
                    raw_accent.g * 0.36,
                    raw_accent.b * 0.36,
                    0.58,
                );
                let grad_bot = Color::from_rgba(0.09, 0.09, 0.11, 0.88);
                let top_bg = Background::Gradient(Gradient::Linear(
                    Linear::new(Radians(std::f32::consts::FRAC_PI_4 * 1.4))
                        .add_stop(0.0, grad_top)
                        .add_stop(1.0, grad_bot),
                ));

                let text_px = (top_col_w - 96.0).max(110.0);
                let title_cap = chars_for_px(text_px, 22.0);
                let sub_cap = chars_for_px(text_px, 12.5);

                let inner = stack![
                    column![
                        thumb,
                        space::vertical().height(8),
                        row![
                            container(
                                text(kind_badge)
                                    .size(9.5)
                                    .font(theme::font_bold())
                                    .color(badge_fg),
                            )
                            .padding([2, 8])
                            .style(move |_| container::Style {
                                background: Some(Background::Color(badge_bg)),
                                border: Border {
                                    radius: Radius::from(10.0),
                                    ..Default::default()
                                },
                                ..Default::default()
                            }),
                            text(s.top_result)
                                .size(10.0)
                                .font(theme::font_semibold())
                                .color(TEXT_SECONDARY),
                        ]
                        .spacing(8)
                        .align_y(Alignment::Center),
                        space::vertical().height(2),
                        container(
                            text(theme::truncate_ellipsis(&top.title, title_cap))
                                .size(22)
                                .font(theme::font_bold())
                                .wrapping(text::Wrapping::None)
                                .color(TEXT_PRIMARY),
                        )
                        .padding(Padding {
                            top: 0.0,
                            right: 58.0,
                            bottom: 0.0,
                            left: 0.0,
                        })
                        .width(Length::Fill)
                        .clip(true),
                        container(
                            text(theme::truncate_ellipsis(&top.subtitle, sub_cap))
                                .size(12.5)
                                .wrapping(text::Wrapping::None)
                                .color(TEXT_SECONDARY),
                        )
                        .padding(Padding {
                            top: 0.0,
                            right: 58.0,
                            bottom: 0.0,
                            left: 0.0,
                        })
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
                .height(Length::Fixed(top_card_h));

                let ctx = card_context_target(top);
                column![
                    text(s.top_result)
                        .size(20)
                        .font(theme::font_bold())
                        .color(TEXT_PRIMARY),
                    mouse_area(
                        button(inner)
                            .on_press(Message::OpenCard(top.clone()))
                            .padding(0)
                            .width(Length::Fill)
                            .style(move |_, status| button::Style {
                                background: Some(top_bg),
                                text_color: TEXT_PRIMARY,
                                border: Border {
                                    color: if matches!(status, button::Status::Hovered) {
                                        Color::from_rgba(
                                            raw_accent.r,
                                            raw_accent.g,
                                            raw_accent.b,
                                            0.45,
                                        )
                                    } else {
                                        Color::from_rgba(1.0, 1.0, 1.0, 0.08)
                                    },
                                    width: 1.0,
                                    radius: Radius::from(14.0),
                                },
                                ..Default::default()
                            }),
                    )
                    .on_right_press(Message::OpenContextMenu(ctx)),
                ]
                .spacing(12)
                .width(if narrow {
                    Length::Fill
                } else {
                    Length::FillPortion(4)
                })
                .into()
            });

            // P0 Fix: Render songs_col unconditionally whenever !res.songs.is_empty(),
            // even when res.top_result is None!
            let songs_col: Option<Element<'_, Message>> = if !res.songs.is_empty() {
                let mut song_list = column![].spacing(6);
                for (idx, t) in res.songs.iter().take(4).enumerate() {
                    song_list = song_list.push(quick_pick_row_arc(
                        app,
                        t,
                        Arc::clone(&songs_arc),
                        idx,
                        songs_label.clone(),
                        songs_col_w,
                    ));
                }
                Some(
                    column![
                        text(s.songs)
                            .size(20)
                            .font(theme::font_bold())
                            .color(TEXT_PRIMARY),
                        song_list,
                    ]
                    .spacing(12)
                    .width(if narrow {
                        Length::Fill
                    } else {
                        Length::FillPortion(6)
                    })
                    .into(),
                )
            } else {
                None
            };

            match (top_col, songs_col) {
                (Some(top_el), Some(s_el)) if !narrow => {
                    content = content.push(
                        row![top_el, s_el]
                            .spacing(22)
                            .align_y(Alignment::Start)
                            .width(Length::Fill),
                    );
                }
                (Some(top_el), Some(s_el)) => {
                    content = content.push(top_el).push(s_el);
                }
                (Some(top_el), None) => {
                    content = content.push(top_el);
                }
                (None, Some(s_el)) => {
                    content = content.push(s_el);
                }
                (None, None) => {}
            }
        }

        // Full song list on Songs tab
        if app.search_tab == SearchTab::Songs && !res.songs.is_empty() {
            content = content.push(
                text(s.songs)
                    .size(20)
                    .font(theme::font_bold())
                    .color(TEXT_PRIMARY),
            );
            let mut list = column![].spacing(5);
            for (idx, t) in res.songs.iter().take(30).enumerate() {
                list = list.push(quick_pick_row_arc(
                    app,
                    t,
                    Arc::clone(&songs_arc),
                    idx,
                    songs_label.clone(),
                    content_w,
                ));
            }
            content = content.push(list);
        }

        // 16:9 video rows on All and Videos tabs
        if matches!(app.search_tab, SearchTab::All | SearchTab::Videos) && !res.videos.is_empty() {
            content = content.push(
                text(s.videos)
                    .size(20)
                    .font(theme::font_bold())
                    .color(TEXT_PRIMARY),
            );
            let mut list = column![].spacing(6);
            let limit = if app.search_tab == SearchTab::All {
                4
            } else {
                20
            };
            for (idx, t) in res.videos.iter().take(limit).enumerate() {
                list = list.push(video_result_row(
                    app,
                    t,
                    Arc::clone(&videos_arc),
                    idx,
                    videos_label.clone(),
                    content_w,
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
        if matches!(app.search_tab, SearchTab::All | SearchTab::Playlists)
            && !res.playlists.is_empty()
        {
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
                        text(if is_cs {
                            format!("{} — „{}“", s.no_results_found, res.query)
                        } else {
                            format!("{} for \"{}\"", s.no_results_found, res.query)
                        })
                        .size(15)
                        .font(theme::font_semibold())
                        .color(TEXT_PRIMARY),
                        text(if is_cs {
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
        // Rich empty search state with removable recent searches & quick mood pills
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
            let mut chip_row = row![].spacing(8).align_y(Alignment::Center);
            for (idx, term) in app.recent_searches.iter().take(8).enumerate() {
                chip_row = chip_row.push(
                    container(
                        row![
                            button(
                                row![
                                    icons::clock(12.0, TEXT_MUTED),
                                    text(term.as_str()).size(12).color(TEXT_PRIMARY),
                                ]
                                .spacing(6)
                                .align_y(Alignment::Center),
                            )
                            .on_press(Message::SearchSuggestionClicked(term.clone()))
                            .style(|_, _| button::Style {
                                background: None,
                                text_color: TEXT_PRIMARY,
                                ..Default::default()
                            })
                            .padding([6, 4]),
                            button(icons::close(11.0, TEXT_MUTED))
                                .on_press(Message::RemoveRecentSearch(idx))
                                .style(theme::ghost_button_style)
                                .padding([5, 6]),
                        ]
                        .spacing(0)
                        .align_y(Alignment::Center),
                    )
                    .padding(Padding {
                        top: 0.0,
                        right: 4.0,
                        bottom: 0.0,
                        left: 10.0,
                    })
                    .style(|_| container::Style {
                        background: Some(Background::Color(Color::from_rgba(1.0, 1.0, 1.0, 0.07))),
                        border: Border {
                            color: Color::from_rgba(1.0, 1.0, 1.0, 0.10),
                            width: 1.0,
                            radius: Radius::from(theme::RAD_PILL),
                        },
                        ..Default::default()
                    }),
                );
            }
            empty = empty.push(
                column![
                    row![
                        text(if is_cs {
                            "Poslední hledání"
                        } else {
                            "Recent Searches"
                        })
                        .size(16)
                        .font(theme::font_semibold())
                        .color(TEXT_PRIMARY),
                        space::horizontal(),
                        button(
                            text(s.clear_queue)
                                .size(11.5)
                                .font(theme::font_medium())
                                .color(TEXT_SECONDARY),
                        )
                        .on_press(Message::ClearRecentSearches)
                        .style(theme::ghost_button_style)
                        .padding([4, 8]),
                    ]
                    .align_y(Alignment::Center),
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

        let quick_genres: &[(&str, &str)] = if is_cs {
            &[
                ("Synthwave", "Synthwave"),
                ("Lo-Fi Beats", "Lo-Fi Beats"),
                ("Pop hity", "Pop Hits"),
                ("Rocková klasika", "Rock Classics"),
                ("Elektronika", "Electronic"),
                ("Jazz", "Jazz"),
            ]
        } else {
            &[
                ("Synthwave", "Synthwave"),
                ("Lo-Fi Beats", "Lo-Fi Beats"),
                ("Pop Hits", "Pop Hits"),
                ("Rock Classics", "Rock Classics"),
                ("Electronic", "Electronic"),
                ("Jazz", "Jazz"),
            ]
        };
        let mut g_row = row![].spacing(10);
        for (label, query) in quick_genres {
            g_row = g_row.push(
                button(text(*label).size(12.5).font(theme::font_medium()))
                    .on_press(Message::SearchSuggestionClicked((*query).to_string()))
                    .style(theme::pill_button_style(false, pal.m3.primary))
                    .padding([8, 16]),
            );
        }
        empty = empty.push(
            column![
                text(if is_cs {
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

/// 16:9 video result row so music video thumbnails aren't square-cropped.
fn video_result_row<'a>(
    app: &'a App,
    track: &Track,
    context: Arc<[Track]>,
    idx: usize,
    label: Option<String>,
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
    let thumb_w = 96.0_f32;
    let thumb_h = 54.0_f32;
    let row_h = app.settings.ui_density.row_height().max(thumb_h + 10.0);
    let text_px = (available_w - thumb_w - 156.0).max(110.0);
    let title_cap = chars_for_px(text_px, 13.0);
    let artist_cap = chars_for_px(text_px, 11.5);

    let thumb_img: Element<'a, Message> = track
        .thumbnail_url
        .as_ref()
        .and_then(|u| app.art_cache.get(u))
        .map(|h| {
            image(h.clone())
                .width(thumb_w)
                .height(thumb_h)
                .border_radius(8.0)
                .content_fit(ContentFit::Cover)
                .into()
        })
        .unwrap_or_else(|| {
            ShimmerBox::new(thumb_w, thumb_h, 8.0, app.anim.phase)
                .animated(app.settings.animations_enabled)
                .view()
        });

    let thumb: Element<'a, Message> = if is_playing && app.settings.visualizer_bars_enabled {
        stack![
            thumb_img,
            container(
                EqBars::new(app.anim.phase, true, pal.m3.primary, 16.0)
                    .with_levels(app.spectrum_levels_3())
                    .animated(app.settings.animations_enabled)
                    .view(),
            )
            .width(Length::Fixed(thumb_w))
            .height(Length::Fixed(thumb_h))
            .align_x(Alignment::Center)
            .align_y(Alignment::Center)
            .style(|_| container::Style {
                background: Some(Background::Color(Color::from_rgba(0.0, 0.0, 0.0, 0.56))),
                border: Border {
                    radius: Radius::from(8.0),
                    ..Default::default()
                },
                ..Default::default()
            }),
        ]
        .width(Length::Fixed(thumb_w))
        .height(Length::Fixed(thumb_h))
        .into()
    } else {
        thumb_img
    };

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
            thumb,
            column![
                title_line,
                text(theme::truncate_ellipsis(&track.artist_display(), artist_cap))
                    .size(11.5)
                    .wrapping(text::Wrapping::None)
                    .color(TEXT_SECONDARY),
            ]
            .spacing(3)
            .clip(true)
            .width(Length::Fill),
            if app.settings.show_track_durations && track.duration_ms > 0 {
                text(track.duration_display())
                    .size(11.5)
                    .font(theme::font_mono())
                    .color(TEXT_MUTED)
            } else {
                text("").size(11.5)
            },
        ]
        .spacing(12)
        .align_y(Alignment::Center),
    )
    .on_press(Message::PlayContextArc {
        tracks: context,
        start_index: idx,
        label,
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
        container(icons::more(15.0, TEXT_SECONDARY))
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
            scrollable(container(r).padding(Padding {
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
