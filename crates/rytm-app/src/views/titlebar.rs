use crate::app::App;
use crate::i18n;
use crate::icons;
use crate::message::{ActivePopover, Message, Route};
use crate::theme::{self, TEXT_MUTED, TEXT_PRIMARY, TEXT_SECONDARY};
use iced::border::Radius;
use iced::widget::{button, column, container, mouse_area, row, space, text, text_input};
use iced::{Alignment, Background, Border, Color, Element, Length, Padding, window};

pub fn view<'a>(app: &'a App, main_id: window::Id) -> Element<'a, Message> {
    let pal = app.palette();
    let s = i18n::tr(app.settings.language);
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

    let nav_back = nav_btn(
        icons::chevron_left(15.0, if app.can_go_back() { TEXT_PRIMARY } else { TEXT_MUTED }).into(),
        app.can_go_back().then_some(Message::NavBack),
    );
    let nav_fwd = nav_btn(
        icons::chevron_right(15.0, if app.can_go_forward() { TEXT_PRIMARY } else { TEXT_MUTED }).into(),
        app.can_go_forward().then_some(Message::NavForward),
    );

    let search_box = container(
        row![
            icons::search(15.0, TEXT_SECONDARY),
            text_input(s.search_placeholder, &app.search_query)
                .id(crate::app::search_input_id())
                .on_input(Message::SearchInputChanged)
                .on_submit(Message::SearchSubmit)
                .style(theme::inner_search_input_style)
                .padding([6, 4])
                .size(13)
                .width(Length::Fill),
        ]
        .spacing(8)
        .align_y(Alignment::Center)
        .padding([0, 14]),
    )
    .width(Length::Fill)
    .max_width(420.0)
    .height(Length::Fixed(32.0))
    .align_y(Alignment::Center)
    .style(|_| container::Style {
        background: Some(Background::Color(Color::from_rgba(1.0, 1.0, 1.0, 0.08))),
        border: Border {
            color: Color::from_rgba(1.0, 1.0, 1.0, 0.09),
            width: 1.0,
            radius: Radius::from(16.0),
        },
        ..Default::default()
    });

    let account_label = if app.account.signed_in {
        app.account
            .display_name
            .as_deref()
            .unwrap_or("Account")
            .to_string()
    } else {
        s.sign_in.to_string()
    };

    let account_btn = button(
        row![
            icons::user(
                13.0,
                if app.account.signed_in { TEXT_PRIMARY } else { pal.accent },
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
    .padding([5, 13]);

    let settings_btn = button(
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
    .padding(0);

    // Native Windows 11 caption buttons — flush right up to the TOP and RIGHT edges of the window!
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

    let win_min = button(
        container(icons::win_minimize(12.0, TEXT_SECONDARY))
            .width(Length::Fill)
            .height(Length::Fill)
            .align_x(Alignment::Center)
            .align_y(Alignment::Center),
    )
    .on_press(Message::MinimizeWindow(main_id))
    .style(cap_btn_style(false))
    .width(Length::Fixed(46.0))
    .height(Length::Fixed(44.0))
    .padding(0);

    let win_max = button(
        container(icons::win_maximize(12.0, TEXT_SECONDARY))
            .width(Length::Fill)
            .height(Length::Fill)
            .align_x(Alignment::Center)
            .align_y(Alignment::Center),
    )
    .on_press(Message::ToggleMaximize(main_id))
    .style(cap_btn_style(false))
    .width(Length::Fixed(46.0))
    .height(Length::Fixed(44.0))
    .padding(0);

    let win_close = button(
        container(icons::close(12.0, TEXT_PRIMARY))
            .width(Length::Fill)
            .height(Length::Fill)
            .align_x(Alignment::Center)
            .align_y(Alignment::Center),
    )
    .on_press(Message::CloseWindow(main_id))
    .style(cap_btn_style(true))
    .width(Length::Fixed(48.0))
    .height(Length::Fixed(44.0))
    .padding(0);

    // FULL-HEIGHT draggable spacers (previous space::horizontal() had height 0!)
    let drag_left = mouse_area(
        container(space::horizontal())
            .width(Length::Fill)
            .height(Length::Fill),
    )
    .on_press(Message::DragWindow(main_id));

    let drag_right = mouse_area(
        container(space::horizontal())
            .width(Length::Fill)
            .height(Length::Fill),
    )
    .on_press(Message::DragWindow(main_id));

    let update_pill: Option<Element<'_, Message>> = app.ready_update.as_ref().map(|upd| {
        button(
            row![
                icons::download(12.0, pal.m3.on_primary),
                text(format!("Restart • v{}", upd.version))
                    .size(11.5)
                    .font(theme::font_semibold()),
            ]
            .spacing(5)
            .align_y(Alignment::Center),
        )
        .on_press(Message::RestartToInstallUpdate)
        .style(theme::pill_button_style(true, pal.accent))
        .padding([4, 11])
        .into()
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
    let mut col = column![bar].spacing(if show_suggestions { 2 } else { 0 });

    if show_suggestions {
        let mut sugg_row = row![
            icons::search(12.0, TEXT_MUTED),
            text(s.quick_search).size(11).color(TEXT_MUTED),
        ]
        .spacing(6)
        .align_y(Alignment::Center);
        for sg in app.search_suggestions.iter().take(5) {
            sugg_row = sugg_row.push(
                button(
                    text(theme::truncate_ellipsis(sg, 36))
                        .size(11)
                        .wrapping(text::Wrapping::None)
                        .font(theme::font_medium())
                        .color(TEXT_PRIMARY),
                )
                .on_press(Message::SearchSuggestionClicked(sg.clone()))
                .style(theme::pill_button_style(false, pal.accent))
                .padding([4, 11]),
            );
        }
        col = col.push(
            container(
                crate::widgets::smooth_h(
                    iced::widget::scrollable(sugg_row)
                        .style(theme::subtle_scrollable_style)
                        .direction(iced::widget::scrollable::Direction::Horizontal(
                            iced::widget::scrollable::Scrollbar::new().width(0).scroller_width(0),
                        )),
                ),
            )
            .padding(Padding::from([4, 16]))
            .width(Length::Fill),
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
