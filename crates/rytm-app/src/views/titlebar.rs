use crate::app::App;
use crate::i18n;
use crate::icons;
use crate::message::{ActivePopover, Message, Route};
use crate::theme::{self, TEXT_MUTED, TEXT_PRIMARY, TEXT_SECONDARY};
use iced::border::Radius;
use iced::widget::{
    button, column, container, mouse_area, row, space, stack, text, text_input, tooltip,
};
use iced::{Alignment, Background, Border, Color, Element, Length, Padding, window};
use rytm_core::AppLanguage;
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
    .gap(6.0)
    .delay(Duration::from_millis(420))
    .into()
}

pub fn view<'a>(app: &'a App, main_id: window::Id) -> Element<'a, Message> {
    let pal = app.palette();
    let s = i18n::tr(app.settings.language);
    let is_cs = app.settings.language == AppLanguage::Czech;
    let base_bg = pal.surfaces.base;

    let brand = button(
        row![
            icons::yt_music_logo(22.0),
            row![
                text("Rusty")
                    .size(14.5)
                    .font(theme::font_semibold())
                    .color(TEXT_PRIMARY),
                text("Music")
                    .size(14.5)
                    .font(theme::font_regular())
                    .color(TEXT_SECONDARY),
            ]
            .spacing(3),
        ]
        .spacing(8)
        .align_y(Alignment::Center),
    )
    .on_press(Message::Navigate(Route::Home))
    .style(theme::ghost_button_style)
    .padding([4, 8]);

    let nav_btn = |icon_el: Element<'a, Message>, msg: Option<Message>| {
        button(
            container(icon_el)
                .width(28)
                .height(28)
                .align_x(Alignment::Center)
                .align_y(Alignment::Center),
        )
        .on_press_maybe(msg)
        .style(|_, status| {
            let bg = match status {
                button::Status::Hovered => Color::from_rgba(1.0, 1.0, 1.0, 0.13),
                button::Status::Pressed => Color::from_rgba(1.0, 1.0, 1.0, 0.20),
                button::Status::Disabled => Color::from_rgba(1.0, 1.0, 1.0, 0.03),
                _ => Color::from_rgba(1.0, 1.0, 1.0, 0.07),
            };
            button::Style {
                background: Some(Background::Color(bg)),
                border: Border {
                    radius: Radius::from(14.0),
                    ..Default::default()
                },
                text_color: TEXT_PRIMARY,
                ..Default::default()
            }
        })
        .padding(0)
    };

    let nav_back = tip(
        nav_btn(
            icons::chevron_left(
                15.0,
                if app.can_go_back() {
                    TEXT_PRIMARY
                } else {
                    TEXT_MUTED
                },
            )
            .into(),
            app.can_go_back().then_some(Message::NavBack),
        ),
        if is_cs { "Zpět" } else { "Back" },
        tooltip::Position::Bottom,
    );
    let nav_fwd = tip(
        nav_btn(
            icons::chevron_right(
                15.0,
                if app.can_go_forward() {
                    TEXT_PRIMARY
                } else {
                    TEXT_MUTED
                },
            )
            .into(),
            app.can_go_forward().then_some(Message::NavForward),
        ),
        if is_cs { "Vpřed" } else { "Forward" },
        tooltip::Position::Bottom,
    );

    let has_query = !app.search_query.is_empty();
    let search_input = text_input(s.search_placeholder, &app.search_query)
        .id(crate::app::search_input_id())
        .on_input(Message::SearchInputChanged)
        .on_submit(Message::SearchSubmit)
        .style(theme::search_input_style)
        .padding(Padding {
            top: 6.0,
            right: if has_query { 34.0 } else { 58.0 },
            bottom: 6.0,
            left: 36.0,
        })
        .size(13)
        .width(Length::Fill);

    let search_right: Element<'a, Message> = if has_query {
        button(
            container(icons::close(12.0, TEXT_SECONDARY))
                .width(22)
                .height(22)
                .align_x(Alignment::Center)
                .align_y(Alignment::Center),
        )
        .on_press(Message::ClearSearchQuery)
        .style(theme::ghost_button_style)
        .padding(0)
        .into()
    } else {
        container(
            text("Ctrl+K")
                .size(10.0)
                .font(theme::font_mono())
                .color(TEXT_MUTED),
        )
        .padding([2, 6])
        .style(|_| container::Style {
            background: Some(Background::Color(Color::from_rgba(1.0, 1.0, 1.0, 0.06))),
            border: Border {
                color: Color::from_rgba(1.0, 1.0, 1.0, 0.10),
                width: 1.0,
                radius: Radius::from(5.0),
            },
            ..Default::default()
        })
        .into()
    };

    let search_overlay = container(
        row![
            icons::search(14.5, TEXT_SECONDARY),
            space::horizontal(),
            search_right,
        ]
        .align_y(Alignment::Center)
        .padding(Padding {
            top: 0.0,
            right: 8.0,
            bottom: 0.0,
            left: 12.0,
        }),
    )
    .width(Length::Fill)
    .height(Length::Fixed(32.0))
    .align_y(Alignment::Center);

    let search_box = container(
        stack![search_input, search_overlay]
            .width(Length::Fill)
            .height(Length::Fixed(32.0)),
    )
    .width(Length::Fill)
    .max_width(420.0)
    .height(Length::Fixed(32.0))
    .align_y(Alignment::Center);

    let account_fallback = if is_cs { "Účet" } else { "Account" };
    let account_label = if app.account.signed_in {
        app.account
            .display_name
            .as_deref()
            .unwrap_or(account_fallback)
            .to_string()
    } else {
        s.sign_in.to_string()
    };

    let account_btn = tip(
        button(
            row![
                icons::user(
                    13.0,
                    if app.account.signed_in {
                        TEXT_PRIMARY
                    } else {
                        pal.accent
                    },
                ),
                text(theme::truncate_ellipsis(&account_label, 14))
                    .size(12)
                    .wrapping(text::Wrapping::None)
                    .font(theme::font_medium())
                    .color(TEXT_PRIMARY),
            ]
            .spacing(6)
            .align_y(Alignment::Center),
        )
        .on_press(Message::SetPopover(ActivePopover::AuthModal))
        .style(theme::pill_button_style(false, pal.accent))
        .padding([5, 13]),
        if app.account.signed_in {
            if is_cs { "Účet YouTube Music" } else { "YouTube Music Account" }
        } else {
            s.sign_in
        },
        tooltip::Position::Bottom,
    );

    let settings_btn = tip(
        button(
            container(icons::settings(
                15.0,
                if app.route == Route::Settings && !app.now_playing_open {
                    pal.accent
                } else {
                    TEXT_SECONDARY
                },
            ))
            .width(Length::Fill)
            .height(Length::Fill)
            .align_x(Alignment::Center)
            .align_y(Alignment::Center),
        )
        .on_press(Message::Navigate(Route::Settings))
        .style(theme::ghost_button_style)
        .width(Length::Fixed(30.0))
        .height(Length::Fixed(30.0))
        .padding(0),
        s.settings,
        tooltip::Position::Bottom,
    );

    // Native Windows 11 caption buttons — equal 46×44 widths, thinner Fluent-feeling icons.
    let cap_btn_style = |is_close: bool| {
        move |_theme: &iced::Theme, status: button::Status| {
            let bg = match status {
                button::Status::Hovered => Some(Background::Color(if is_close {
                    Color::from_rgb(0.89, 0.14, 0.18)
                } else {
                    Color::from_rgba(1.0, 1.0, 1.0, 0.10)
                })),
                button::Status::Pressed => Some(Background::Color(if is_close {
                    Color::from_rgb(0.75, 0.11, 0.15)
                } else {
                    Color::from_rgba(1.0, 1.0, 1.0, 0.16)
                })),
                _ => None,
            };
            button::Style {
                background: bg,
                text_color: TEXT_PRIMARY,
                border: Border {
                    radius: Radius::from(0.0),
                    ..Default::default()
                },
                ..Default::default()
            }
        }
    };

    let win_min = tip(
        button(
            container(icons::win_minimize(10.5, TEXT_SECONDARY))
                .width(Length::Fill)
                .height(Length::Fill)
                .align_x(Alignment::Center)
                .align_y(Alignment::Center),
        )
        .on_press(Message::MinimizeWindow(main_id))
        .style(cap_btn_style(false))
        .width(Length::Fixed(46.0))
        .height(Length::Fixed(44.0))
        .padding(0),
        if is_cs { "Minimalizovat" } else { "Minimize" },
        tooltip::Position::Bottom,
    );

    let win_max = tip(
        button(
            container(if app.is_main_maximized {
                icons::restore_window(11.0, TEXT_SECONDARY)
            } else {
                icons::win_maximize(10.5, TEXT_SECONDARY)
            })
            .width(Length::Fill)
            .height(Length::Fill)
            .align_x(Alignment::Center)
            .align_y(Alignment::Center),
        )
        .on_press(Message::ToggleMaximize(main_id))
        .style(cap_btn_style(false))
        .width(Length::Fixed(46.0))
        .height(Length::Fixed(44.0))
        .padding(0),
        if app.is_main_maximized {
            if is_cs { "Obnovit" } else { "Restore" }
        } else if is_cs {
            "Maximalizovat"
        } else {
            "Maximize"
        },
        tooltip::Position::Bottom,
    );

    let win_close = tip(
        button(
            container(icons::close(11.0, TEXT_PRIMARY))
                .width(Length::Fill)
                .height(Length::Fill)
                .align_x(Alignment::Center)
                .align_y(Alignment::Center),
        )
        .on_press(Message::CloseWindow(main_id))
        .style(cap_btn_style(true))
        .width(Length::Fixed(46.0))
        .height(Length::Fixed(44.0))
        .padding(0),
        if is_cs { "Zavřít" } else { "Close" },
        tooltip::Position::Bottom,
    );

    // FULL-HEIGHT draggable spacers with double-click maximize/restore!
    let drag_left = mouse_area(
        container(space::horizontal())
            .width(Length::Fill)
            .height(Length::Fill),
    )
    .on_press(Message::DragWindow(main_id))
    .on_double_click(Message::ToggleMaximize(main_id));

    let drag_right = mouse_area(
        container(space::horizontal())
            .width(Length::Fill)
            .height(Length::Fill),
    )
    .on_press(Message::DragWindow(main_id))
    .on_double_click(Message::ToggleMaximize(main_id));

    let update_pill: Option<Element<'_, Message>> = app.ready_update.as_ref().map(|upd| {
        let on_accent = theme::on_color(pal.accent);
        let label = if is_cs {
            format!("Restartovat • v{}", upd.version)
        } else {
            format!("Restart • v{}", upd.version)
        };
        tip(
            button(
                row![
                    icons::download(12.0, on_accent),
                    text(label)
                        .size(11.5)
                        .font(theme::font_semibold())
                        .color(on_accent),
                ]
                .spacing(5)
                .align_y(Alignment::Center),
            )
            .on_press(Message::RestartToInstallUpdate)
            .style(theme::pill_button_style(true, pal.accent))
            .padding([4, 11]),
            if is_cs {
                "Aktualizace je stažena a připravena k instalaci"
            } else {
                "Update downloaded and ready to install"
            },
            tooltip::Position::Bottom,
        )
    });

    let mut right_items = row![].spacing(8).align_y(Alignment::Center);
    if let Some(pill) = update_pill {
        right_items = right_items.push(pill);
    }
    right_items = right_items.push(account_btn).push(settings_btn);

    let bar = row![
        container(
            row![brand, row![nav_back, nav_fwd].spacing(6)]
                .spacing(10)
                .align_y(Alignment::Center),
        )
        .padding(Padding {
            top: 0.0,
            right: 4.0,
            bottom: 0.0,
            left: 10.0,
        })
        .height(Length::Fill)
        .align_y(Alignment::Center),
        drag_left,
        container(search_box)
            .width(Length::FillPortion(6))
            .max_width(420.0)
            .height(Length::Fill)
            .align_x(Alignment::Center)
            .align_y(Alignment::Center),
        drag_right,
        container(right_items)
            .padding(Padding {
                top: 0.0,
                right: 8.0,
                bottom: 0.0,
                left: 4.0,
            })
            .height(Length::Fill)
            .align_y(Alignment::Center),
        row![win_min, win_max, win_close]
            .spacing(0)
            .height(Length::Fill),
    ]
    .spacing(0)
    .align_y(Alignment::Center)
    .height(Length::Fixed(44.0))
    .width(Length::Fill);

    let show_suggestions = !app.search_suggestions.is_empty()
        && !app.search_query.trim().is_empty()
        && app.route != Route::Search;

    // Always keep `bar` at `container -> Column -> child[0]` so Iced never discards
    // `text_input` focus state when suggestions appear, update, or disappear.
    let mut col = column![bar].spacing(0);

    if show_suggestions {
        let mut sugg_row = row![
            icons::search(12.0, TEXT_MUTED),
            text(s.quick_search).size(11).color(TEXT_MUTED),
        ]
        .spacing(6)
        .align_y(Alignment::Center);
        for (idx, sg) in app.search_suggestions.iter().take(6).enumerate() {
            let selected = idx == app.search_suggestion_selected;
            let fg = if selected {
                theme::on_color(pal.accent)
            } else {
                TEXT_PRIMARY
            };
            sugg_row = sugg_row.push(
                button(
                    text(theme::truncate_ellipsis(sg, 34))
                        .size(11)
                        .wrapping(text::Wrapping::None)
                        .font(theme::font_medium())
                        .color(fg),
                )
                .on_press(Message::SearchSuggestionClicked(sg.clone()))
                .style(theme::pill_button_style(selected, pal.accent))
                .padding([3, 10]),
            );
        }
        let dismiss_btn = tip(
            button(
                container(icons::close(11.0, TEXT_MUTED))
                    .width(22)
                    .height(22)
                    .align_x(Alignment::Center)
                    .align_y(Alignment::Center),
            )
            .on_press(Message::DismissSearchSuggestions)
            .style(theme::ghost_button_style)
            .padding(0),
            if is_cs { "Skrýt návrhy (Esc)" } else { "Dismiss suggestions (Esc)" },
            tooltip::Position::Bottom,
        );
        col = col.push(
            container(
                row![
                    crate::widgets::smooth_h(
                        iced::widget::scrollable(sugg_row)
                            .style(theme::subtle_scrollable_style)
                            .direction(iced::widget::scrollable::Direction::Horizontal(
                                iced::widget::scrollable::Scrollbar::new()
                                    .width(0)
                                    .scroller_width(0),
                            )),
                    ),
                    dismiss_btn,
                ]
                .spacing(6)
                .align_y(Alignment::Center),
            )
            .height(Length::Fixed(30.0))
            .padding(Padding::from([2, 16]))
            .width(Length::Fill)
            .align_y(Alignment::Center),
        );
    }

    container(col)
        .style(move |_| container::Style {
            background: Some(Background::Color(base_bg)),
            ..Default::default()
        })
        .width(Length::Fill)
        .into()
}
