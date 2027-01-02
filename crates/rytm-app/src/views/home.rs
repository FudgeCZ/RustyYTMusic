use crate::app::App;
use crate::i18n;
use crate::icons;
use crate::message::{ContextMenuTarget, LibraryTab, Message};
use crate::theme::{self, TEXT_MUTED, TEXT_PRIMARY, TEXT_SECONDARY};
use crate::widgets::{EqBars, ShimmerBox, smooth_h, smooth_v};
use iced::border::Radius;
use iced::gradient::Linear;
use iced::widget::{
    button, column, container, image, mouse_area, row, scrollable, space, stack, text,
};
use iced::{
    Alignment, Background, Border, Color, ContentFit, Element, Length, Padding, Radians, Shadow,
    Vector,
};
use rytm_audio::PlaybackState;
use rytm_core::{AppLanguage, HomeFeed, MediaCard, MediaCardKind, Track};
use std::collections::HashSet;
use std::sync::Arc;

/// Estimate the usable center-pane width (excluding sidebar and outer padding).
fn center_content_width(app: &App) -> f32 {
    let sidebar_w = if app.settings.sidebar_collapsed {
        80.0
    } else {
        248.0
    };
    (app.window_width - sidebar_w - 72.0).max(400.0)
}

/// Convert an approximate pixel text budget to a character cap.
fn chars_for_px(px: f32, font_px: f32) -> usize {
    ((px / (font_px * 0.54)).floor() as usize).clamp(12, 120)
}

fn is_shelf_hidden(app: &App, title: &str) -> bool {
    let lower = title.trim().to_lowercase();
    app.settings
        .hidden_home_shelves
        .iter()
        .any(|h| h.trim().to_lowercase() == lower)
}

pub fn view<'a>(
    app: &'a App,
    feed: &'a HomeFeed,
    title: &'a str,
    loading: bool,
) -> Element<'a, Message> {
    let pal = app.palette();
    let s = i18n::tr(app.settings.language);
    let is_cs = app.settings.language == AppLanguage::Czech;
    let hero_bg = pal.hero_gradient(1.0);
    let content_w = center_content_width(app);
    let animated = app.settings.animations_enabled;

    let greeting = if app.account.signed_in {
        let name = app.account.display_name.as_deref().unwrap_or("");
        if !name.is_empty() {
            if is_cs {
                format!("Vítejte zpět, {name}")
            } else {
                format!("Welcome back, {name}")
            }
        } else {
            title.to_string()
        }
    } else {
        title.to_string()
    };

    let subtitle_hint = if app.account.signed_in {
        if is_cs {
            "Připraveno přesně podle Vašeho poslechu"
        } else {
            "Picked for you from your listening history"
        }
    } else if is_cs {
        "Objevujte hudbu, žebříčky a nové singly"
    } else {
        "Discover trending mixes, hits, and new releases"
    };

    let mut header_col = column![].spacing(16);
    if app.settings.show_home_greeting {
        header_col = header_col.push(
            column![
                text(greeting)
                    .size(32)
                    .font(theme::font_bold())
                    .color(TEXT_PRIMARY),
                text(subtitle_hint)
                    .size(12.5)
                    .font(theme::font_regular())
                    .color(TEXT_SECONDARY),
            ]
            .spacing(4),
        );
    }

    if !feed.mood_chips.is_empty() || app.selected_mood_params.is_some() {
        let mut chips = row![
            button(text(s.all).size(12).font(theme::font_medium()))
                .on_press(Message::MoodChipSelected(None))
                .style(theme::white_chip_style(app.selected_mood_params.is_none()))
                .padding([6, 15]),
        ]
        .spacing(8);

        for chip in feed.mood_chips.iter().take(14) {
            let active = app.selected_mood_params.as_deref() == chip.params.as_deref()
                && chip.params.is_some();
            // Clicking the currently active chip toggles back to All.
            let next_params = if active { None } else { chip.params.clone() };
            chips = chips.push(
                button(text(chip.title.as_str()).size(12).font(theme::font_medium()))
                    .on_press(Message::MoodChipSelected(next_params))
                    .style(theme::white_chip_style(active))
                    .padding([6, 15]),
            );
        }
        header_col = header_col.push(smooth_h(
            scrollable(container(chips).padding(Padding {
                top: 0.0,
                right: 0.0,
                bottom: 8.0,
                left: 0.0,
            }))
            .style(theme::subtle_scrollable_style)
            .direction(scrollable::Direction::Horizontal(
                scrollable::Scrollbar::new().width(3).scroller_width(3),
            )),
        ));
    }

    // ---- Responsive Quick Jump Grid inside the hero ----
    if app.settings.show_home_quick_grid {
        let q_cols = if app.window_width < 1080.0 { 2usize } else { 3usize };
        let tile_w = (content_w - (q_cols.saturating_sub(1) as f32) * 10.0) / q_cols as f32;
        let quick_tiles = build_quick_jump_tiles(app, feed, is_cs, tile_w);
        if !quick_tiles.is_empty() {
            let mut grid = column![].spacing(10).width(Length::Fill);
            let mut iter = quick_tiles.into_iter().take(6);
            loop {
                let mut r = row![].spacing(10).width(Length::Fill);
                let mut count = 0usize;
                for _ in 0..q_cols {
                    if let Some(tile) = iter.next() {
                        r = r.push(tile);
                        count += 1;
                    }
                }
                if count == 0 {
                    break;
                }
                for _ in count..q_cols {
                    r = r.push(space::horizontal().width(Length::FillPortion(1)));
                }
                grid = grid.push(r);
            }
            header_col = header_col.push(grid);
        }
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

    let mut sections_col = column![].spacing(28).padding(Padding {
        top: 6.0,
        right: 24.0,
        bottom: 18.0,
        left: 24.0,
    });

    let visible_sections: Vec<_> = feed
        .sections
        .iter()
        .filter(|sec| !is_shelf_hidden(app, &sec.title))
        .collect();

    if loading && feed.sections.is_empty() {
        let phase = app.anim.phase;
        let pick_cols = if app.window_width < 1080.0 { 1usize } else { 2usize };
        let mut pick_skel = column![].spacing(10);
        pick_skel = pick_skel.push(
            ShimmerBox::new(180.0, 22.0, 6.0, phase)
                .animated(animated)
                .view(),
        );
        for _ in 0..3 {
            let mut r = row![].spacing(14).width(Length::Fill);
            for _ in 0..pick_cols {
                r = r.push(
                    container(
                        ShimmerBox::new(content_w / pick_cols as f32, 54.0, 8.0, phase)
                            .animated(animated)
                            .view(),
                    )
                    .width(Length::FillPortion(1))
                    .clip(true),
                );
            }
            pick_skel = pick_skel.push(r);
        }
        let mut card_skel = row![].spacing(14);
        for i in 0..6 {
            let (cw, ch) = if i == 5 { (240.0, 185.0) } else { (156.0, 206.0) };
            card_skel = card_skel.push(
                ShimmerBox::new(cw, ch, 12.0, phase)
                    .animated(animated)
                    .view(),
            );
        }
        sections_col = sections_col.push(pick_skel).push(
            column![
                ShimmerBox::new(210.0, 22.0, 6.0, phase)
                    .animated(animated)
                    .view(),
                smooth_h(
                    scrollable(card_skel)
                        .style(theme::subtle_scrollable_style)
                        .direction(scrollable::Direction::Horizontal(
                            scrollable::Scrollbar::new().width(0).scroller_width(0),
                        )),
                ),
            ]
            .spacing(12),
        );
    } else if !loading && feed.sections.is_empty() {
        let err_detail = app
            .home_error
            .as_deref()
            .filter(|e| !e.trim().is_empty())
            .map(|e| theme::truncate_ellipsis(e, 110));
        let (btn_bg, btn_fg) = theme::contrast_badge_colors(pal.m3.primary);
        let mut empty_col = column![
            icons::radio(26.0, TEXT_MUTED),
            text(if is_cs {
                "Nepodařilo se načíst obsah"
            } else {
                "Couldn't load your feed"
            })
            .size(15.5)
            .font(theme::font_semibold())
            .color(TEXT_PRIMARY),
            text(if is_cs {
                "Zkontrolujte připojení k internetu a zkuste to znovu, nebo otevřete offline knihovnu."
            } else {
                "Check your internet connection and try again, or open your offline library."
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
                .on_press(Message::RetryHome)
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

        sections_col = sections_col.push(
            container(empty_col)
                .width(Length::Fill)
                .padding([36, 20])
                .align_x(Alignment::Center)
                .style(theme::card_style_default),
        );
    }

    let pick_cols = if app.window_width < 1080.0 { 1usize } else { 2usize };
    let pick_col_w = (content_w - if pick_cols == 2 { 14.0 } else { 0.0 }) / pick_cols as f32;

    for section in visible_sections {
        let mut sec_col = column![].spacing(12);
        let item_count = if !section.tracks.is_empty() {
            section.tracks.len()
        } else {
            section.cards.len()
        };

        let mut header_row = row![]
            .spacing(10)
            .align_y(Alignment::End)
            .width(Length::Fill);

        let mut title_block = column![].spacing(2);
        if let Some(sub) = &section.subtitle {
            title_block = title_block.push(
                text(sub.to_uppercase())
                    .size(10.5)
                    .font(theme::font_semibold())
                    .color(pal.m3.primary),
            );
        }
        title_block = title_block.push(
            row![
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
            ]
            .spacing(8)
            .align_y(Alignment::Center),
        );
        header_row = header_row.push(title_block).push(space::horizontal());

        let tracks_arc: Option<Arc<[Track]>> = if !section.tracks.is_empty() {
            Some(Arc::from(section.tracks.as_slice()))
        } else {
            None
        };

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
                .style(move |_, status| {
                    let hovered = matches!(status, button::Status::Hovered);
                    button::Style {
                        background: Some(Background::Color(Color::from_rgba(
                            pal.m3.primary_container.r,
                            pal.m3.primary_container.g,
                            pal.m3.primary_container.b,
                            if hovered { 0.96 } else { 0.74 },
                        ))),
                        text_color: play_fg,
                        border: Border {
                            radius: Radius::from(999.0),
                            ..Default::default()
                        },
                        ..Default::default()
                    }
                })
                .padding([5, 13]),
            );
        }

        sec_col = sec_col.push(header_row);

        if let Some(arc) = tracks_arc {
            let label = Some(section.title.clone());
            if pick_cols == 1 {
                let mut col = column![].spacing(6).width(Length::Fill);
                for (idx, track) in section.tracks.iter().take(8).enumerate() {
                    col = col.push(quick_pick_row_arc(
                        app,
                        track,
                        Arc::clone(&arc),
                        idx,
                        label.clone(),
                        pick_col_w,
                    ));
                }
                sec_col = sec_col.push(col);
            } else {
                let mut left_col = column![].spacing(6).width(Length::Fill);
                let mut right_col = column![].spacing(6).width(Length::Fill);
                for (idx, track) in section.tracks.iter().take(12).enumerate() {
                    let row_el = quick_pick_row_arc(
                        app,
                        track,
                        Arc::clone(&arc),
                        idx,
                        label.clone(),
                        pick_col_w,
                    );
                    if idx % 2 == 0 {
                        left_col = left_col.push(row_el);
                    } else {
                        right_col = right_col.push(row_el);
                    }
                }
                sec_col = sec_col.push(row![left_col, right_col].spacing(14));
            }
        }

        if !section.cards.is_empty() {
            let mut card_row = row![].spacing(14);
            for card in section.cards.iter().take(15) {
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

        sections_col = sections_col.push(sec_col);
    }

    sections_col = sections_col.push(space::vertical().height(16));

    smooth_v(
        scrollable(column![hero, sections_col].spacing(8))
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

fn build_quick_jump_tiles<'a>(
    app: &'a App,
    feed: &'a HomeFeed,
    is_cs: bool,
    tile_w: f32,
) -> Vec<Element<'a, Message>> {
    let pal = app.palette();
    let animated = app.settings.animations_enabled;
    let mut tiles: Vec<Element<'a, Message>> = Vec::with_capacity(6);
    let mut seen_titles: HashSet<String> = HashSet::new();

    // Tile 1: Liked Songs gradient tile (P0 fix: use OpenPlaylist, never Navigate!)
    let liked_title = if is_cs {
        "Oblíbené skladby"
    } else {
        "Liked Songs"
    };
    let liked_sub = if app.liked_songs.is_empty() {
        "Playlist".to_string()
    } else {
        i18n::tracks_label(app.settings.language, app.liked_songs.len())
    };
    let liked_art = container(icons::heart_filled(20.0, Color::WHITE))
        .width(56)
        .height(56)
        .align_x(Alignment::Center)
        .align_y(Alignment::Center)
        .style(|_| container::Style {
            background: Some(Background::Gradient(iced::Gradient::Linear(
                Linear::new(Radians(2.4))
                    .add_stop(0.0, Color::from_rgb(0.32, 0.22, 0.90))
                    .add_stop(1.0, Color::from_rgb(0.92, 0.24, 0.56)),
            ))),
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
        });
    tiles.push(quick_tile_shell(
        liked_art.into(),
        liked_title.to_string(),
        liked_sub,
        pal.accent,
        tile_w,
        Message::OpenPlaylist("VLLM".into()),
        None,
    ));
    seen_titles.insert(liked_title.to_lowercase());

    // User-pinned Quick Jump tracks (if any)
    for tr in &app.settings.pinned_quick_jumps {
        if tiles.len() >= 6 {
            break;
        }
        if !seen_titles.insert(tr.title.to_lowercase()) {
            continue;
        }
        let thumb: Element<'a, Message> = tr
            .thumbnail_url
            .as_ref()
            .and_then(|u| app.art_cache.get(u))
            .map(|h| {
                image(h.clone())
                    .width(56)
                    .height(56)
                    .content_fit(ContentFit::Cover)
                    .into()
            })
            .unwrap_or_else(|| {
                ShimmerBox::new(56.0, 56.0, 0.0, app.anim.phase)
                    .animated(animated)
                    .view()
            });
        let accent = app.card_accent_color(tr.thumbnail_url.as_deref());
        tiles.push(quick_tile_shell(
            thumb,
            tr.title.clone(),
            tr.artist_display(),
            accent,
            tile_w,
            Message::PlayTrack {
                track: tr.clone(),
                context_label: Some(if is_cs {
                    "Připnuté".into()
                } else {
                    "Pinned".into()
                }),
            },
            Some(ContextMenuTarget::Track(tr.clone())),
        ));
    }

    // Fill from recent play history
    for tr in &app.play_history {
        if tiles.len() >= 6 {
            break;
        }
        if !seen_titles.insert(tr.title.to_lowercase()) {
            continue;
        }
        let thumb: Element<'a, Message> = tr
            .thumbnail_url
            .as_ref()
            .and_then(|u| app.art_cache.get(u))
            .map(|h| {
                image(h.clone())
                    .width(56)
                    .height(56)
                    .content_fit(ContentFit::Cover)
                    .into()
            })
            .unwrap_or_else(|| {
                ShimmerBox::new(56.0, 56.0, 0.0, app.anim.phase)
                    .animated(animated)
                    .view()
            });
        let accent = app.card_accent_color(tr.thumbnail_url.as_deref());
        tiles.push(quick_tile_shell(
            thumb,
            tr.title.clone(),
            tr.artist_display(),
            accent,
            tile_w,
            Message::PlayTrack {
                track: tr.clone(),
                context_label: Some(if is_cs {
                    "Naposledy přehrané".into()
                } else {
                    "Recently Played".into()
                }),
            },
            Some(ContextMenuTarget::Track(tr.clone())),
        ));
    }

    // Top up from the first visible Home section cards
    if tiles.len() < 6 {
        for sec in &feed.sections {
            if is_shelf_hidden(app, &sec.title) {
                continue;
            }
            for card in &sec.cards {
                if tiles.len() >= 6 {
                    break;
                }
                if !seen_titles.insert(card.title.to_lowercase()) {
                    continue;
                }
                let thumb: Element<'a, Message> = card
                    .thumbnail_url
                    .as_ref()
                    .and_then(|u| app.art_cache.get(u))
                    .map(|h| {
                        image(h.clone())
                            .width(56)
                            .height(56)
                            .content_fit(ContentFit::Cover)
                            .into()
                    })
                    .unwrap_or_else(|| {
                        ShimmerBox::new(56.0, 56.0, 0.0, app.anim.phase)
                            .animated(animated)
                            .view()
                    });
                let accent = app.card_accent_color(card.thumbnail_url.as_deref());
                let ctx = card_context_target(card);
                tiles.push(quick_tile_shell(
                    thumb,
                    card.title.clone(),
                    card.subtitle.clone(),
                    accent,
                    tile_w,
                    Message::OpenCard(card.clone()),
                    Some(ctx),
                ));
            }
        }
    }

    tiles
}

fn quick_tile_shell<'a>(
    art: Element<'a, Message>,
    title: String,
    subtitle: String,
    accent: Color,
    tile_w: f32,
    msg: Message,
    context_target: Option<ContextMenuTarget>,
) -> Element<'a, Message> {
    let (badge_bg, icon_fg) = theme::contrast_badge_colors(accent);
    // Reserve space for 56px art + 10px gap + 28px play circle + 10px gap + 8px right pad.
    let text_px = (tile_w - 116.0).max(80.0);
    let title_cap = chars_for_px(text_px, 12.5);
    let sub_cap = chars_for_px(text_px, 10.5);

    let btn = button(
        row![
            container(art).width(56).height(56).clip(true),
            column![
                text(theme::truncate_ellipsis(&title, title_cap))
                    .size(12.5)
                    .font(theme::font_semibold())
                    .wrapping(text::Wrapping::None)
                    .color(TEXT_PRIMARY),
                text(theme::truncate_ellipsis(&subtitle, sub_cap))
                    .size(10.5)
                    .font(theme::font_regular())
                    .wrapping(text::Wrapping::None)
                    .color(TEXT_SECONDARY),
            ]
            .spacing(2)
            .clip(true)
            .width(Length::Fill),
            container(icons::play(11.0, icon_fg))
                .width(28)
                .height(28)
                .align_x(Alignment::Center)
                .align_y(Alignment::Center)
                .style(move |_| container::Style {
                    background: Some(Background::Color(Color::from_rgba(
                        badge_bg.r, badge_bg.g, badge_bg.b, 0.90,
                    ))),
                    border: Border {
                        radius: Radius::from(14.0),
                        ..Default::default()
                    },
                    ..Default::default()
                }),
            space::horizontal().width(8),
        ]
        .spacing(10)
        .align_y(Alignment::Center)
        .width(Length::Fill),
    )
    .on_press(msg)
    .width(Length::FillPortion(1))
    .height(Length::Fixed(56.0))
    .padding(0)
    .clip(true)
    .style(move |_, status| {
        let hovered = matches!(status, button::Status::Hovered);
        let pressed = matches!(status, button::Status::Pressed);
        button::Style {
            background: Some(Background::Color(if pressed {
                Color::from_rgba(1.0, 1.0, 1.0, 0.14)
            } else if hovered {
                Color::from_rgba(1.0, 1.0, 1.0, 0.105)
            } else {
                Color::from_rgba(1.0, 1.0, 1.0, 0.055)
            })),
            text_color: TEXT_PRIMARY,
            border: Border {
                color: if hovered {
                    Color::from_rgba(1.0, 1.0, 1.0, 0.14)
                } else {
                    Color::from_rgba(1.0, 1.0, 1.0, 0.06)
                },
                width: 1.0,
                radius: Radius::from(10.0),
            },
            ..Default::default()
        }
    });

    if let Some(ctx) = context_target {
        mouse_area(btn)
            .on_right_press(Message::OpenContextMenu(ctx))
            .into()
    } else {
        btn.into()
    }
}

/// Backward-compatible wrapper for callers holding `Vec<Track>`.
pub fn quick_pick_row<'a>(
    app: &'a App,
    track: &Track,
    context: Vec<Track>,
    idx: usize,
    label: Option<String>,
) -> Element<'a, Message> {
    let est_w = (center_content_width(app) - 14.0) * 0.5;
    quick_pick_row_inner(
        app,
        track,
        Message::PlayContext {
            tracks: context,
            start_index: idx,
            label,
        },
        est_w,
    )
}

/// Zero-copy track row variant emitting `Message::PlayContextArc`.
pub fn quick_pick_row_arc<'a>(
    app: &'a App,
    track: &Track,
    context: Arc<[Track]>,
    idx: usize,
    label: Option<String>,
    available_w: f32,
) -> Element<'a, Message> {
    quick_pick_row_inner(
        app,
        track,
        Message::PlayContextArc {
            tracks: context,
            start_index: idx,
            label,
        },
        available_w,
    )
}

fn quick_pick_row_inner<'a>(
    app: &'a App,
    track: &Track,
    play_msg: Message,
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
    let row_h = app.settings.ui_density.row_height();
    let art_sz = (row_h - 10.0).clamp(38.0, 48.0);
    let text_px = (available_w - art_sz - 146.0).max(90.0);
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
                .border_radius(pal.art_radius.min(9.0))
                .content_fit(ContentFit::Cover)
                .into()
        })
        .unwrap_or_else(|| {
            container(icons::music_note(16.0, TEXT_MUTED))
                .width(art_sz)
                .height(art_sz)
                .align_x(Alignment::Center)
                .align_y(Alignment::Center)
                .style(theme::art_placeholder_style)
                .into()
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
            .width(Length::Fixed(art_sz))
            .height(Length::Fixed(art_sz))
            .align_x(Alignment::Center)
            .align_y(Alignment::Center)
            .style(move |_| container::Style {
                background: Some(Background::Color(Color::from_rgba(0.0, 0.0, 0.0, 0.56))),
                border: Border {
                    radius: Radius::from(pal.art_radius.min(9.0)),
                    ..Default::default()
                },
                ..Default::default()
            }),
        ]
        .width(Length::Fixed(art_sz))
        .height(Length::Fixed(art_sz))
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
                    .font(theme::font_regular())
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
        .spacing(12)
        .align_y(Alignment::Center),
    )
    .on_press(play_msg)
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

    let row_el = row![main_btn, like_btn, menu_btn]
        .spacing(2)
        .align_y(Alignment::Center);

    mouse_area(
        container(row_el)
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

pub(crate) fn explicit_badge<'a>() -> Element<'a, Message> {
    container(
        text("E")
            .size(9.0)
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
    })
    .into()
}

pub(crate) fn card_context_target(card: &MediaCard) -> ContextMenuTarget {
    match card.kind {
        MediaCardKind::Album => ContextMenuTarget::Album(card.clone()),
        MediaCardKind::Artist => ContextMenuTarget::Artist(card.clone()),
        _ => ContextMenuTarget::Card(card.clone()),
    }
}

pub fn media_card_view<'a>(app: &'a App, card: &'a MediaCard) -> Element<'a, Message> {
    let pal = app.palette();
    let pad = app.settings.ui_density.card_pad();
    let is_artist = card.kind == MediaCardKind::Artist;
    let is_video = card.kind == MediaCardKind::Video;
    let (card_w, art_h) = if is_video {
        (240.0_f32, 135.0_f32)
    } else {
        (156.0_f32, 156.0_f32)
    };
    let radius = if is_artist && app.settings.show_artist_circular_art {
        art_h * 0.5
    } else {
        pal.art_radius
    };

    let thumb_art: Element<'_, Message> = card
        .thumbnail_url
        .as_ref()
        .and_then(|u| app.art_cache.get(u))
        .map(|h| {
            image(h.clone())
                .width(card_w)
                .height(art_h)
                .border_radius(radius)
                .content_fit(ContentFit::Cover)
                .into()
        })
        .unwrap_or_else(|| {
            ShimmerBox::new(card_w, art_h, radius, app.anim.phase)
                .animated(app.settings.animations_enabled)
                .view()
        });

    let raw_accent = app.card_accent_color(card.thumbnail_url.as_deref());
    let (btn_bg, icon_fg) = theme::contrast_badge_colors(raw_accent);

    let play_badge = button(
        container(icons::play(13.0, icon_fg))
            .width(Length::Fill)
            .height(Length::Fill)
            .align_x(Alignment::Center)
            .align_y(Alignment::Center),
    )
    .on_press(Message::OpenCard(card.clone()))
    .width(Length::Fixed(32.0))
    .height(Length::Fixed(32.0))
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
            if hovered { 1.0 } else { 0.92 },
        );
        button::Style {
            background: Some(Background::Color(bg)),
            text_color: icon_fg,
            border: Border {
                radius: Radius::from(16.0),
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

    let sub_lower = card.subtitle.to_lowercase();
    let is_cs = app.settings.language == AppLanguage::Czech;
    let kind_label = match card.kind {
        MediaCardKind::Video => Some("VIDEO"),
        MediaCardKind::Album => {
            if sub_lower.starts_with("single") {
                Some("SINGLE")
            } else if sub_lower.starts_with("ep") {
                Some("EP")
            } else {
                Some("ALBUM")
            }
        }
        MediaCardKind::Playlist => Some("PLAYLIST"),
        MediaCardKind::Artist => None, // Circular avatar already communicates Artist clearly.
        MediaCardKind::Song => Some(if is_cs { "SKLADBA" } else { "SONG" }),
    };

    let mut art_stack = stack![
        thumb_art,
        container(play_badge)
            .width(Length::Fixed(card_w))
            .height(Length::Fixed(art_h))
            .align_x(Alignment::End)
            .align_y(Alignment::End)
            .padding(Padding {
                top: 0.0,
                right: 8.0,
                bottom: 8.0,
                left: 0.0,
            }),
    ];

    if app.settings.show_card_type_badges {
        if let Some(badge) = kind_label {
            art_stack = art_stack.push(
                container(
                    container(
                        text(badge)
                            .size(9.0)
                            .font(theme::font_bold())
                            .color(Color::WHITE),
                    )
                    .padding([2, 6])
                    .style(|_| container::Style {
                        background: Some(Background::Color(Color::from_rgba(0.0, 0.0, 0.0, 0.72))),
                        border: Border {
                            radius: Radius::from(5.0),
                            width: 1.0,
                            color: Color::from_rgba(1.0, 1.0, 1.0, 0.14),
                        },
                        ..Default::default()
                    }),
                )
                .width(Length::Fixed(card_w))
                .height(Length::Fixed(art_h))
                .align_x(Alignment::Start)
                .align_y(Alignment::End)
                .padding(Padding {
                    top: 0.0,
                    right: 0.0,
                    bottom: 9.0,
                    left: 8.0,
                }),
            );
        }
    }

    let thumb: Element<'_, Message> = art_stack
        .width(Length::Fixed(card_w))
        .height(Length::Fixed(art_h))
        .into();

    let title_cap = chars_for_px(card_w - 4.0, 13.0);
    let sub_cap = chars_for_px(card_w - 4.0, 11.5);
    let card_h = art_h + 54.0;

    let body = column![
        thumb,
        text(theme::truncate_ellipsis(&card.title, title_cap))
            .size(13)
            .font(theme::font_semibold())
            .wrapping(text::Wrapping::None)
            .color(TEXT_PRIMARY),
        text(theme::truncate_ellipsis(&card.subtitle, sub_cap))
            .size(11.5)
            .font(theme::font_regular())
            .wrapping(text::Wrapping::None)
            .color(TEXT_SECONDARY),
        space::vertical(),
    ]
    .spacing(7)
    .clip(true)
    .width(Length::Fixed(card_w))
    .height(Length::Fixed(card_h));

    let ctx = card_context_target(card);
    mouse_area(
        button(body)
            .on_press(Message::OpenCard(card.clone()))
            .style(theme::media_card_button_style(pal))
            .padding(pad),
    )
    .on_right_press(Message::OpenContextMenu(ctx))
    .into()
}
