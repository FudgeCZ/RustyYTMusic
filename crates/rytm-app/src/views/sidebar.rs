use crate::app::App;
use crate::i18n;
use crate::icons;
use crate::message::{ActivePopover, ContextMenuTarget, LibraryTab, Message, Route};
use crate::theme::{self, Palette, SPOTIFY_GREEN, TEXT_MUTED, TEXT_PRIMARY, TEXT_SECONDARY};
use iced::border::Radius;
use iced::widget::{
    button, column, container, image, mouse_area, row, rule, scrollable, space, text, tooltip,
};
use iced::{Alignment, Background, Border, Color, ContentFit, Element, Length};
use rytm_core::{AppLanguage, PlaylistSummary};
use std::collections::HashSet;
use std::time::Duration;

fn tip<'a>(
    content: impl Into<Element<'a, Message>>,
    label: impl Into<String>,
    pos: tooltip::Position,
) -> Element<'a, Message> {
    tooltip(
        content,
        container(
            text(label.into())
                .size(11.5)
                .font(theme::font_medium())
                .color(TEXT_PRIMARY),
        )
        .padding([4, 9])
        .style(theme::popover_style),
        pos,
    )
    .gap(8.0)
    .delay(Duration::from_millis(380))
    .into()
}

fn is_liked_alias(pl: &PlaylistSummary) -> bool {
    pl.id == "VLLM"
        || pl.id == "LM"
        || pl.id == "VLLM_LOCAL"
        || pl.title.eq_ignore_ascii_case("Liked Music")
        || pl.title.eq_ignore_ascii_case("Liked Songs")
}

fn localized_pl_subtitle(lang: AppLanguage, raw: &str) -> String {
    if lang == AppLanguage::Czech {
        if raw.eq_ignore_ascii_case("Auto playlist") {
            return "Automatický playlist".to_string();
        }
        if let Some(num) = raw.strip_suffix(" tracks").or_else(|| raw.strip_suffix(" songs")) {
            if let Ok(n) = num.trim().replace(',', "").parse::<usize>() {
                return i18n::tracks_label(lang, n);
            }
        }
        if let Some(num) = raw.strip_suffix(" track").or_else(|| raw.strip_suffix(" song")) {
            if let Ok(n) = num.trim().replace(',', "").parse::<usize>() {
                return i18n::tracks_label(lang, n);
            }
        }
    }
    raw.to_string()
}

/// Clean 2-card Material 3 / Spotify Desktop left sidebar:
/// - Top card: Toggle + Primary navigation (`Home`, `Explore`, `Library`, `Recap`) with tonal M3 active pill.
/// - Bottom card: Collections (`Liked Songs`, `Offline`, deduped `Pinned`, deduped `Playlists`) + account footer.
pub fn view(app: &App) -> Element<'_, Message> {
    let pal = app.palette();
    let lang = app.settings.language;
    let is_cs = lang == AppLanguage::Czech;
    let s = i18n::tr(lang);
    let collapsed = app.settings.sidebar_collapsed;
    let width = if collapsed { 84.0 } else { 248.0 };

    // Deduplicate pinned IDs & skip remote Liked Music alias so nothing renders twice.
    let pinned_ids: HashSet<&str> = app.pinned_playlists.iter().map(|p| p.id.as_str()).collect();
    let non_pinned_local: Vec<&PlaylistSummary> = app
        .local_playlists
        .iter()
        .filter(|p| !pinned_ids.contains(p.id.as_str()) && !is_liked_alias(p))
        .collect();
    let non_pinned_remote: Vec<&PlaylistSummary> = app
        .remote_playlists
        .iter()
        .filter(|p| !pinned_ids.contains(p.id.as_str()) && !is_liked_alias(p))
        .collect();

    // ---- Card 1: Toggle (consistent top-left position!) + Primary Navigation ----
    let is_home = !app.now_playing_open && app.route == Route::Home;
    let is_explore = !app.now_playing_open && app.route == Route::Explore;
    let is_library = !app.now_playing_open && app.route == Route::Library;
    let is_recap = !app.now_playing_open && app.route == Route::Recap;

    let icon_color = |active: bool| {
        if active {
            pal.m3.primary
        } else {
            TEXT_SECONDARY
        }
    };

    let toggle_btn = tip(
        button(
            container(icons::sidebar_toggle(16.0, TEXT_SECONDARY))
                .width(if collapsed {
                    Length::Fill
                } else {
                    Length::Fixed(34.0)
                })
                .height(Length::Fixed(28.0))
                .align_x(Alignment::Center)
                .align_y(Alignment::Center),
        )
        .on_press(Message::ToggleSidebar)
        .style(theme::ghost_button_style)
        .padding(0)
        .width(if collapsed {
            Length::Fill
        } else {
            Length::Fixed(34.0)
        }),
        if collapsed {
            if is_cs { "Rozbalit postranní panel" } else { "Expand sidebar" }
        } else if is_cs {
            "Sbalit postranní panel"
        } else {
            "Collapse sidebar"
        },
        tooltip::Position::Right,
    );

    let nav_card_body = if collapsed {
        column![
            toggle_btn,
            nav_item(collapsed, pal, icons::home(19.0, icon_color(is_home)), s.home, Route::Home, is_home),
            nav_item(collapsed, pal, icons::compass(19.0, icon_color(is_explore)), s.explore, Route::Explore, is_explore),
            nav_item(collapsed, pal, icons::library(19.0, icon_color(is_library)), s.library, Route::Library, is_library),
            nav_item(collapsed, pal, icons::bar_chart(19.0, icon_color(is_recap)), s.recap, Route::Recap, is_recap),
        ]
        .spacing(4)
    } else {
        column![
            row![
                toggle_btn,
                text(if is_cs { "Navigace" } else { "Navigation" })
                    .size(11.5)
                    .font(theme::font_semibold())
                    .color(TEXT_MUTED),
                space::horizontal(),
            ]
            .spacing(6)
            .align_y(Alignment::Center)
            .padding([0, 4]),
            nav_item(collapsed, pal, icons::home(19.0, icon_color(is_home)), s.home, Route::Home, is_home),
            nav_item(collapsed, pal, icons::compass(19.0, icon_color(is_explore)), s.explore, Route::Explore, is_explore),
            nav_item(collapsed, pal, icons::library(19.0, icon_color(is_library)), s.library, Route::Library, is_library),
            nav_item(collapsed, pal, icons::bar_chart(19.0, icon_color(is_recap)), s.recap, Route::Recap, is_recap),
        ]
        .spacing(4)
    };

    let nav_card = container(nav_card_body)
        .style(theme::shell_panel_style(pal))
        .padding(8)
        .width(Length::Fill);

    let liked_active = !app.now_playing_open && app.route == Route::Playlist("VLLM".into());
    let offline_active = !app.now_playing_open
        && app.route == Route::Library
        && app.library_tab == LibraryTab::Offline;

    let acct_name = if app.account.signed_in {
        app.account
            .display_name
            .clone()
            .unwrap_or_else(|| if is_cs { "Účet Google".into() } else { "Google Account".into() })
    } else {
        s.sign_in.to_string()
    };

    // ---- Card 2: Collections & Playlists ----
    let collections_card: Element<'_, Message> = if collapsed {
        let plus_btn = tip(
            button(
                container(icons::plus(16.0, TEXT_SECONDARY))
                    .width(42)
                    .height(34)
                    .align_x(Alignment::Center)
                    .align_y(Alignment::Center),
            )
            .on_press(Message::SetPopover(ActivePopover::CreateLocalPlaylist))
            .style(theme::ghost_button_style)
            .padding(0),
            if is_cs { "Nový playlist" } else { "New playlist" },
            tooltip::Position::Right,
        );

        let liked_tile = tip(
            button(
                container(icons::heart_filled(16.0, TEXT_PRIMARY))
                    .width(42)
                    .height(42)
                    .align_x(Alignment::Center)
                    .align_y(Alignment::Center)
                    .style(theme::liked_badge_style),
            )
            .on_press(Message::OpenPlaylist("VLLM".into()))
            .style(theme::m3_nav_button_style(liked_active, pal))
            .padding(4),
            if app.liked_songs.is_empty() {
                s.liked_songs.to_string()
            } else {
                format!("{} • {}", s.liked_songs, i18n::tracks_label(lang, app.liked_songs.len()))
            },
            tooltip::Position::Right,
        );

        let offline_tile = tip(
            button(
                container(icons::download(16.0, TEXT_PRIMARY))
                    .width(42)
                    .height(42)
                    .align_x(Alignment::Center)
                    .align_y(Alignment::Center)
                    .style(theme::offline_badge_style),
            )
            .on_press(Message::SelectLibraryTab(LibraryTab::Offline))
            .style(theme::m3_nav_button_style(offline_active, pal))
            .padding(4),
            format!("{} • {}", s.offline, i18n::tracks_label(lang, app.offline_tracks.len())),
            tooltip::Position::Right,
        );

        let mut rail_pls = column![liked_tile, offline_tile]
            .spacing(6)
            .align_x(Alignment::Center);

        for pl in app
            .pinned_playlists
            .iter()
            .filter(|p| !is_liked_alias(p))
            .chain(non_pinned_local.iter().copied())
            .chain(non_pinned_remote.iter().copied())
        {
            let active = !app.now_playing_open && app.route == Route::Playlist(pl.id.clone());
            let rail_item = mouse_area(
                button(playlist_thumb(app, pl, 42.0, pal))
                    .on_press(Message::OpenPlaylist(pl.id.clone()))
                    .style(theme::m3_nav_button_style(active, pal))
                    .padding(4),
            )
            .on_right_press(Message::OpenContextMenu(ContextMenuTarget::Playlist(
                pl.clone(),
            )));
            rail_pls = rail_pls.push(tip(rail_item, pl.title.clone(), tooltip::Position::Right));
        }

        let collapsed_account = tip(
            button(
                container(icons::user(
                    15.0,
                    if app.account.signed_in {
                        pal.m3.on_primary_container
                    } else {
                        TEXT_SECONDARY
                    },
                ))
                .width(38)
                .height(38)
                .align_x(Alignment::Center)
                .align_y(Alignment::Center)
                .style(move |_| container::Style {
                    background: Some(Background::Color(Color::from_rgba(
                        pal.m3.primary_container.r,
                        pal.m3.primary_container.g,
                        pal.m3.primary_container.b,
                        if app.account.signed_in { 0.80 } else { 0.42 },
                    ))),
                    border: Border {
                        radius: Radius::from(19.0),
                        ..Default::default()
                    },
                    ..Default::default()
                }),
            )
            .on_press(Message::SetPopover(ActivePopover::AuthModal))
            .style(theme::ghost_button_style)
            .padding(2),
            acct_name,
            tooltip::Position::Right,
        );

        container(
            column![
                container(plus_btn).width(Length::Fill).align_x(Alignment::Center),
                rule::horizontal(1).style(theme::hairline_rule_style),
                crate::widgets::smooth_v(
                    scrollable(rail_pls)
                        .style(theme::subtle_scrollable_style)
                        .height(Length::Fill)
                        .width(Length::Fill),
                ),
                rule::horizontal(1).style(theme::hairline_rule_style),
                container(collapsed_account)
                    .width(Length::Fill)
                    .align_x(Alignment::Center),
            ]
            .spacing(8)
            .align_x(Alignment::Center),
        )
        .style(theme::shell_panel_style(pal))
        .padding([10, 6])
        .width(Length::Fill)
        .height(Length::Fill)
        .into()
    } else {
        // Header row: "Collections" label + circular tonal "+" button
        let header = row![
            text(if is_cs { "Sbírky" } else { "Collections" })
                .size(13)
                .font(theme::font_semibold())
                .color(TEXT_SECONDARY),
            space::horizontal(),
            tip(
                button(
                    container(icons::plus(14.0, pal.m3.on_primary_container))
                        .width(Length::Fill)
                        .height(Length::Fill)
                        .align_x(Alignment::Center)
                        .align_y(Alignment::Center),
                )
                .on_press(Message::SetPopover(ActivePopover::CreateLocalPlaylist))
                .width(Length::Fixed(28.0))
                .height(Length::Fixed(28.0))
                .style(move |_, status| {
                    let hovered = matches!(status, button::Status::Hovered);
                    button::Style {
                        background: Some(Background::Color(Color::from_rgba(
                            pal.m3.secondary_container.r,
                            pal.m3.secondary_container.g,
                            pal.m3.secondary_container.b,
                            if hovered { 0.95 } else { 0.65 },
                        ))),
                        text_color: pal.m3.on_primary_container,
                        border: Border {
                            radius: Radius::from(14.0),
                            ..Default::default()
                        },
                        ..Default::default()
                    }
                })
                .padding(0),
                if is_cs { "Nový playlist" } else { "New playlist" },
                tooltip::Position::Top,
            ),
        ]
        .spacing(6)
        .align_y(Alignment::Center)
        .padding([4, 6]);

        let liked_sub = if app.liked_songs.is_empty() {
            if is_cs {
                "Automatický playlist".to_string()
            } else {
                "Auto playlist".to_string()
            }
        } else {
            i18n::tracks_label(lang, app.liked_songs.len())
        };
        let liked_btn = button(
            row![
                container(icons::heart_filled(15.0, TEXT_PRIMARY))
                    .width(38)
                    .height(38)
                    .align_x(Alignment::Center)
                    .align_y(Alignment::Center)
                    .style(theme::liked_badge_style),
                column![
                    text(s.liked_songs)
                        .size(13)
                        .font(theme::font_semibold())
                        .wrapping(text::Wrapping::None)
                        .color(if liked_active {
                            pal.m3.on_primary_container
                        } else {
                            TEXT_PRIMARY
                        }),
                    text(liked_sub)
                        .size(11)
                        .wrapping(text::Wrapping::None)
                        .color(TEXT_MUTED),
                ]
                .spacing(2)
                .clip(true),
            ]
            .spacing(10)
            .align_y(Alignment::Center),
        )
        .on_press(Message::OpenPlaylist("VLLM".into()))
        .style(theme::m3_nav_button_style(liked_active, pal))
        .padding([6, 8])
        .width(Length::Fill);

        let offline_label = i18n::tracks_label(lang, app.offline_tracks.len());
        let offline_btn = button(
            row![
                container(icons::download(15.0, TEXT_PRIMARY))
                    .width(38)
                    .height(38)
                    .align_x(Alignment::Center)
                    .align_y(Alignment::Center)
                    .style(theme::offline_badge_style),
                column![
                    text(s.offline)
                        .size(13)
                        .font(theme::font_semibold())
                        .wrapping(text::Wrapping::None)
                        .color(if offline_active {
                            pal.m3.on_primary_container
                        } else {
                            TEXT_PRIMARY
                        }),
                    text(offline_label)
                        .size(11)
                        .wrapping(text::Wrapping::None)
                        .color(if app.offline_tracks.is_empty() {
                            TEXT_MUTED
                        } else {
                            SPOTIFY_GREEN
                        }),
                ]
                .spacing(2)
                .clip(true),
            ]
            .spacing(10)
            .align_y(Alignment::Center),
        )
        .on_press(Message::SelectLibraryTab(LibraryTab::Offline))
        .style(theme::m3_nav_button_style(offline_active, pal))
        .padding([6, 8])
        .width(Length::Fill);

        let mut pl_list = column![liked_btn, offline_btn].spacing(4);

        let pinned_visible: Vec<&PlaylistSummary> = app
            .pinned_playlists
            .iter()
            .filter(|p| !is_liked_alias(p))
            .collect();
        if !pinned_visible.is_empty() {
            pl_list = pl_list.push(
                container(
                    row![
                        icons::pin(10.0, pal.m3.primary),
                        text(s.pinned)
                            .size(10)
                            .font(theme::font_semibold())
                            .color(TEXT_MUTED),
                    ]
                    .spacing(5)
                    .align_y(Alignment::Center),
                )
                .padding(iced::Padding {
                    top: 10.0,
                    right: 8.0,
                    bottom: 2.0,
                    left: 8.0,
                }),
            );
            for pl in pinned_visible {
                pl_list = pl_list.push(playlist_row(app, pl, pal, true, lang));
            }
        }

        let has_playlists = !non_pinned_local.is_empty() || !non_pinned_remote.is_empty();
        if has_playlists {
            pl_list = pl_list.push(
                container(
                    text(s.playlists)
                        .size(10)
                        .font(theme::font_semibold())
                        .color(TEXT_MUTED),
                )
                .padding(iced::Padding {
                    top: 10.0,
                    right: 8.0,
                    bottom: 2.0,
                    left: 8.0,
                }),
            );
            for pl in non_pinned_local.into_iter().chain(non_pinned_remote.into_iter()) {
                pl_list = pl_list.push(playlist_row(app, pl, pal, false, lang));
            }
        } else if app.pinned_playlists.is_empty() {
            let hint_title = if is_cs {
                "Vytvořte první playlist"
            } else {
                "Create your first playlist"
            };
            let hint_sub = if is_cs {
                "Ukládejte si skladby lokálně nebo se přihlaste pro synchronizaci."
            } else {
                "Save songs offline locally or sign in to sync YouTube Music."
            };
            let cta_label = if is_cs { "Nový playlist" } else { "New Playlist" };
            pl_list = pl_list.push(space::vertical().height(Length::Fixed(10.0))).push(
                container(
                    column![
                        text(hint_title)
                            .size(13)
                            .font(theme::font_semibold())
                            .color(TEXT_PRIMARY),
                        text(hint_sub).size(11.5).color(TEXT_SECONDARY),
                        button(
                            row![
                                icons::plus(13.0, pal.m3.on_primary_container),
                                text(cta_label)
                                    .size(11.5)
                                    .font(theme::font_semibold())
                                    .color(pal.m3.on_primary_container),
                            ]
                            .spacing(6)
                            .align_y(Alignment::Center),
                        )
                        .on_press(Message::SetPopover(ActivePopover::CreateLocalPlaylist))
                        .style(move |_, status| {
                            let hovered = matches!(status, button::Status::Hovered);
                            button::Style {
                                background: Some(Background::Color(Color::from_rgba(
                                    pal.m3.primary_container.r,
                                    pal.m3.primary_container.g,
                                    pal.m3.primary_container.b,
                                    if hovered { 0.92 } else { 0.68 },
                                ))),
                                text_color: pal.m3.on_primary_container,
                                border: Border {
                                    color: Color::from_rgba(
                                        pal.m3.primary.r,
                                        pal.m3.primary.g,
                                        pal.m3.primary.b,
                                        0.20,
                                    ),
                                    width: 1.0,
                                    radius: Radius::from(16.0),
                                },
                                ..Default::default()
                            }
                        })
                        .padding([6, 12]),
                    ]
                    .spacing(8),
                )
                .padding(14)
                .width(Length::Fill)
                .style(move |_| container::Style {
                    background: Some(Background::Color(Color::from_rgba(
                        pal.m3.surface_container_high.r,
                        pal.m3.surface_container_high.g,
                        pal.m3.surface_container_high.b,
                        0.60,
                    ))),
                    border: Border {
                        color: pal.m3.outline_variant,
                        width: 1.0,
                        radius: Radius::from(12.0),
                    },
                    ..Default::default()
                }),
            );
        }

        let acct_sub = if app.account.signed_in {
            if is_cs { "Přihlášeno" } else { "Synced" }
        } else if is_cs {
            "Anonymní režim"
        } else {
            "Browse anonymously"
        };

        let account_footer = button(
            row![
                container(icons::user(14.0, pal.m3.on_primary_container))
                    .width(30)
                    .height(30)
                    .align_x(Alignment::Center)
                    .align_y(Alignment::Center)
                    .style(move |_| container::Style {
                        background: Some(Background::Color(Color::from_rgba(
                            pal.m3.primary_container.r,
                            pal.m3.primary_container.g,
                            pal.m3.primary_container.b,
                            0.72,
                        ))),
                        border: Border {
                            radius: Radius::from(15.0),
                            ..Default::default()
                        },
                        ..Default::default()
                    }),
                column![
                    text(theme::truncate_ellipsis(&acct_name, 20))
                        .size(12)
                        .font(theme::font_semibold())
                        .wrapping(text::Wrapping::None)
                        .color(TEXT_PRIMARY),
                    text(acct_sub)
                        .size(10.5)
                        .wrapping(text::Wrapping::None)
                        .color(if app.account.signed_in {
                            pal.m3.primary
                        } else {
                            TEXT_MUTED
                        }),
                ]
                .spacing(1)
                .clip(true)
                .width(Length::Fill),
                icons::chevron_right(13.0, TEXT_MUTED),
            ]
            .spacing(9)
            .align_y(Alignment::Center),
        )
        .on_press(Message::SetPopover(ActivePopover::AuthModal))
        .style(move |_, status| {
            let hovered = matches!(status, button::Status::Hovered);
            button::Style {
                background: Some(Background::Color(Color::from_rgba(
                    pal.m3.surface_container_high.r,
                    pal.m3.surface_container_high.g,
                    pal.m3.surface_container_high.b,
                    if hovered { 0.85 } else { 0.48 },
                ))),
                text_color: TEXT_PRIMARY,
                border: Border {
                    color: pal.m3.outline_variant,
                    width: 1.0,
                    radius: Radius::from(12.0),
                },
                ..Default::default()
            }
        })
        .padding([8, 10])
        .width(Length::Fill);

        container(
            column![
                header,
                rule::horizontal(1).style(theme::hairline_rule_style),
                crate::widgets::smooth_v(
                    scrollable(pl_list)
                        .style(theme::subtle_scrollable_style)
                        .direction(scrollable::Direction::Vertical(
                            scrollable::Scrollbar::new()
                                .width(4)
                                .scroller_width(4)
                                .margin(2),
                        ))
                        .height(Length::Fill),
                ),
                account_footer,
            ]
            .spacing(8),
        )
        .style(theme::shell_panel_style(pal))
        .padding(8)
        .width(Length::Fill)
        .height(Length::Fill)
        .into()
    };

    column![nav_card, collections_card]
        .spacing(8)
        .width(Length::Fixed(width))
        .height(Length::Fill)
        .into()
}

fn playlist_thumb<'a>(
    app: &'a App,
    pl: &PlaylistSummary,
    size: f32,
    pal: Palette,
) -> Element<'a, Message> {
    pl.thumbnail_url
        .as_ref()
        .and_then(|u| app.art_cache.get(u))
        .map(|h| {
            image(h.clone())
                .width(size)
                .height(size)
                .border_radius(pal.art_radius.min(8.0))
                .content_fit(ContentFit::Cover)
                .into()
        })
        .unwrap_or_else(|| {
            container(icons::music_note(size * 0.40, TEXT_SECONDARY))
                .width(size)
                .height(size)
                .align_x(Alignment::Center)
                .align_y(Alignment::Center)
                .style(theme::art_placeholder_style)
                .into()
        })
}

fn playlist_row<'a>(
    app: &'a App,
    pl: &PlaylistSummary,
    pal: Palette,
    is_pinned: bool,
    lang: AppLanguage,
) -> Element<'a, Message> {
    let active = !app.now_playing_open && app.route == Route::Playlist(pl.id.clone());
    let sub = localized_pl_subtitle(lang, &pl.subtitle);
    mouse_area(
        button(
            row![
                playlist_thumb(app, pl, 38.0, pal),
                column![
                    text(theme::truncate_ellipsis(&pl.title, 22))
                        .size(12.5)
                        .font(if active {
                            theme::font_semibold()
                        } else {
                            theme::font_medium()
                        })
                        .wrapping(text::Wrapping::None)
                        .color(if active {
                            pal.m3.on_primary_container
                        } else {
                            TEXT_PRIMARY
                        }),
                    row![
                        if is_pinned {
                            container(icons::pin(9.5, pal.m3.primary)).padding(iced::Padding {
                                top: 0.0,
                                right: 3.0,
                                bottom: 0.0,
                                left: 0.0,
                            })
                        } else {
                            container(space::horizontal().width(0))
                        },
                        text(theme::truncate_ellipsis(&sub, 24))
                            .size(11)
                            .wrapping(text::Wrapping::None)
                            .color(TEXT_MUTED),
                    ]
                    .align_y(Alignment::Center)
                    .clip(true),
                ]
                .spacing(2)
                .clip(true),
            ]
            .spacing(10)
            .align_y(Alignment::Center),
        )
        .on_press(Message::OpenPlaylist(pl.id.clone()))
        .style(theme::m3_nav_button_style(active, pal))
        .padding([6, 8])
        .width(Length::Fill),
    )
    .on_right_press(Message::OpenContextMenu(ContextMenuTarget::Playlist(
        pl.clone(),
    )))
    .into()
}

fn nav_item<'a>(
    collapsed: bool,
    pal: Palette,
    icon_el: iced::widget::Svg<'a, iced::Theme>,
    label: &'static str,
    target: Route,
    active: bool,
) -> Element<'a, Message> {
    let content: Element<'a, Message> = if collapsed {
        column![
            icon_el,
            text(label)
                .size(10.5)
                .wrapping(text::Wrapping::None)
                .font(if active {
                    theme::font_semibold()
                } else {
                    theme::font_medium()
                })
                .color(if active {
                    pal.m3.on_primary_container
                } else {
                    TEXT_MUTED
                }),
        ]
        .spacing(4)
        .align_x(Alignment::Center)
        .width(Length::Fill)
        .into()
    } else {
        row![
            icon_el,
            text(label)
                .size(13.5)
                .font(if active {
                    theme::font_semibold()
                } else {
                    theme::font_medium()
                })
                .color(if active {
                    pal.m3.on_primary_container
                } else {
                    TEXT_SECONDARY
                }),
        ]
        .spacing(12)
        .align_y(Alignment::Center)
        .into()
    };
    let btn = button(content)
        .on_press(Message::Navigate(target))
        .style(theme::m3_nav_button_style(active, pal))
        .padding(if collapsed { [9, 1] } else { [9, 12] })
        .width(Length::Fill);

    if collapsed {
        tip(btn, label, tooltip::Position::Right)
    } else {
        btn.into()
    }
}
