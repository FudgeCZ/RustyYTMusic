use crate::app::App;
use crate::icons;
use crate::message::{ActivePopover, ContextMenuTarget, Message};
use crate::theme::{self, TEXT_MUTED, TEXT_PRIMARY, TEXT_SECONDARY};
use crate::widgets::smooth_v;
use iced::widget::{
    button, column, container, mouse_area, opaque, row, rule, scrollable, slider, space, text,
    text_input, toggler,
};
use iced::{Alignment, Background, Color, Element, Length};
use rytm_core::{EqSettings, LikeStatus};

pub fn overlay_view(app: &App) -> Option<Element<'_, Message>> {
    let t = app.anim.eased_popover();
    let lift = (1.0 - t) * 26.0;
    let backdrop_a = 0.58 * t.clamp(0.0, 1.0);
    let inner = if let Some(target) = &app.context_menu {
        context_menu_overlay(app, target, backdrop_a)
    } else {
        match app.popover {
            ActivePopover::None => return None,
            ActivePopover::AudioDsp => audio_dsp_popover(app, backdrop_a),
            ActivePopover::SleepTimer => sleep_timer_popover(app, backdrop_a),
            ActivePopover::AuthModal => auth_modal(app, backdrop_a),
            ActivePopover::CreateLocalPlaylist => create_local_playlist_modal(app, backdrop_a),
            ActivePopover::FfmpegMissing => ffmpeg_missing_modal(app, backdrop_a),
        }
    };
    // Keep `backdrop` covering 100% of the window at all times (move `lift` inside)
    // and wrap in `opaque` so clicks/scrolls never leak through to the page underneath.
    Some(
        opaque(
            container(
                column![
                    space::vertical().height(Length::Fixed(lift.max(0.0))),
                    inner,
                ]
                .width(Length::Fill)
                .height(Length::Fill),
            )
            .width(Length::Fill)
            .height(Length::Fill),
        )
        .into(),
    )
}

fn modal_close_btn<'a>(msg: Message) -> Element<'a, Message> {
    button(
        container(icons::close(13.0, TEXT_SECONDARY))
            .width(Length::Fill)
            .height(Length::Fill)
            .align_x(Alignment::Center)
            .align_y(Alignment::Center),
    )
    .on_press(msg)
    .style(theme::ghost_button_style)
    .width(Length::Fixed(28.0))
    .height(Length::Fixed(28.0))
    .padding(0)
    .into()
}

fn backdrop<'a>(
    inner: Element<'a, Message>,
    dismiss: Message,
    backdrop_a: f32,
) -> Element<'a, Message> {
    mouse_area(
        container(inner)
            .width(Length::Fill)
            .height(Length::Fill)
            .padding([16, 16])
            .align_x(Alignment::Center)
            .align_y(Alignment::Center)
            .style(move |_| container::Style {
                background: Some(Background::Color(Color::from_rgba(0.0, 0.0, 0.0, backdrop_a))),
                ..Default::default()
            }),
    )
    .on_press(dismiss)
    .into()
}

fn context_menu_overlay<'a>(
    app: &'a App,
    target: &'a ContextMenuTarget,
    backdrop_a: f32,
) -> Element<'a, Message> {
    let pal = app.palette();
    let item_btn = |icon_el: iced::widget::Svg<'a, iced::Theme>, label: String, msg: Message| {
        button(
            row![
                icon_el,
                text(theme::truncate_ellipsis(&label, 34))
                    .size(13)
                    .wrapping(text::Wrapping::None)
                    .font(theme::font_medium())
                    .color(TEXT_PRIMARY),
            ]
            .spacing(10)
            .align_y(Alignment::Center),
        )
        .on_press(msg)
        .style(theme::ghost_button_style)
        .padding([8, 12])
        .width(Length::Fill)
    };

    let mut menu = column![].spacing(2).width(Length::Fixed(310.0));

    match target {
        ContextMenuTarget::Track(track) => {
            let liked = track.like_status == LikeStatus::Liked;
            menu = menu
                .push(
                    column![
                        text(theme::truncate_ellipsis(&track.title, 34))
                            .size(13)
                            .wrapping(text::Wrapping::None)
                            .font(theme::font_semibold())
                            .color(TEXT_PRIMARY),
                        text(theme::truncate_ellipsis(&track.artist_display(), 40))
                            .size(11)
                            .wrapping(text::Wrapping::None)
                            .color(TEXT_MUTED),
                    ]
                    .spacing(1)
                    .clip(true)
                    .padding([8, 12]),
                )
                .push(rule::horizontal(1).style(theme::hairline_rule_style))
                .push(item_btn(
                    icons::play(14.0, TEXT_PRIMARY),
                    "Play Now".into(),
                    Message::PlayTrack {
                        track: track.clone(),
                        context_label: None,
                    },
                ))
                .push(item_btn(
                    icons::skip_forward(14.0, TEXT_SECONDARY),
                    "Play Next".into(),
                    Message::PlayNext(track.clone()),
                ))
                .push(item_btn(
                    icons::queue(14.0, TEXT_SECONDARY),
                    "Add to Queue".into(),
                    Message::AddToQueue(track.clone()),
                ))
                .push(item_btn(
                    icons::radio(14.0, TEXT_SECONDARY),
                    "Start Song Radio".into(),
                    Message::StartRadio(track.clone()),
                ))
                .push(rule::horizontal(1).style(theme::hairline_rule_style))
                .push(item_btn(
                    if liked {
                        icons::heart_filled(14.0, pal.accent)
                    } else {
                        icons::heart(14.0, TEXT_SECONDARY)
                    },
                    if liked {
                        "Remove Like".into()
                    } else {
                        "Like Song".into()
                    },
                    Message::ToggleLike(track.clone()),
                ))
                .push(item_btn(
                    icons::download(14.0, TEXT_SECONDARY),
                    "Download for Offline".into(),
                    Message::DownloadOffline(track.clone()),
                ));

            if let Some(artist) = track.artists.first() {
                if let Some(bid) = &artist.browse_id {
                    menu = menu.push(item_btn(
                        icons::user(14.0, TEXT_SECONDARY),
                        format!("Go to Artist ({})", artist.name),
                        Message::OpenArtist(bid.clone()),
                    ));
                }
            }
            if let Some(album) = &track.album {
                if let Some(bid) = &album.browse_id {
                    menu = menu.push(item_btn(
                        icons::disc(14.0, TEXT_SECONDARY),
                        format!("Go to Album ({})", album.name),
                        Message::OpenPlaylist(bid.clone()),
                    ));
                }
            }

            if !app.local_playlists.is_empty() {
                menu = menu.push(rule::horizontal(1).style(theme::hairline_rule_style));
                for lp in app.local_playlists.iter().take(4) {
                    menu = menu.push(item_btn(
                        icons::plus(14.0, TEXT_SECONDARY),
                        format!("Add to '{}'", lp.title),
                        Message::AddTrackToLocalPlaylist {
                            playlist_id: lp.id.clone(),
                            track: track.clone(),
                        },
                    ));
                }
            }

            menu = menu.push(rule::horizontal(1).style(theme::hairline_rule_style)).push(item_btn(
                icons::link(14.0, TEXT_SECONDARY),
                "Copy YouTube Music Link".into(),
                Message::CopyTrackLink(track.video_id.clone()),
            ));
        }
        ContextMenuTarget::Playlist(pl) => {
            let pinned = app.pinned_playlists.iter().any(|p| p.id == pl.id);
            menu = menu
                .push(
                    container(
                        text(theme::truncate_ellipsis(&pl.title, 34))
                            .size(13)
                            .wrapping(text::Wrapping::None)
                            .font(theme::font_semibold())
                            .color(TEXT_PRIMARY),
                    )
                    .clip(true)
                    .padding([6, 12]),
                )
                .push(rule::horizontal(1).style(theme::hairline_rule_style))
                .push(item_btn(
                    icons::music_note(14.0, TEXT_PRIMARY),
                    "Open Playlist".into(),
                    Message::OpenPlaylist(pl.id.clone()),
                ))
                .push(item_btn(
                    icons::pin(14.0, if pinned { pal.accent } else { TEXT_SECONDARY }),
                    if pinned {
                        "Unpin from Sidebar".into()
                    } else {
                        "Pin to Sidebar".into()
                    },
                    Message::TogglePinPlaylist(pl.clone()),
                ));
        }
    }

    let card = opaque(
        container(
            smooth_v(
                scrollable(menu)
                    .style(theme::subtle_scrollable_style)
                    .direction(scrollable::Direction::Vertical(
                        scrollable::Scrollbar::new()
                            .width(4)
                            .scroller_width(4)
                            .margin(2),
                    )),
            ),
        )
        .max_height(520.0)
        .style(theme::popover_style)
        .padding(8),
    );

    backdrop(card.into(), Message::CloseContextMenu, backdrop_a)
}

fn audio_dsp_popover(app: &App, backdrop_a: f32) -> Element<'_, Message> {
    let pal = app.palette();
    let s = &app.settings;
    let eq_accent = if s.eq.enabled {
        pal.accent
    } else {
        Color::from_rgba(1.0, 1.0, 1.0, 0.28)
    };
    let eq_label_color = if s.eq.enabled { TEXT_SECONDARY } else { TEXT_MUTED };

    let mut presets = row![].spacing(6);
    for (name, _) in EqSettings::presets() {
        presets = presets.push(
            button(text(name).size(11.5).font(theme::font_medium()))
                .on_press(Message::ApplyEqPreset(name.to_string()))
                .style(theme::pill_button_style(s.eq.preset_name == name, eq_accent))
                .padding([5, 11]),
        );
    }

    let mut bands = column![].spacing(9);
    for (i, label) in EqSettings::LABELS.iter().enumerate() {
        let v = s.eq.bands_db[i];
        bands = bands.push(
            row![
                text(*label).size(12).color(eq_label_color).width(Length::Fixed(64.0)),
                slider(-12.0_f32..=12.0_f32, v, move |val| Message::SetEqBand(i, val))
                    .step(0.5_f32)
                    .style(theme::accent_slider_style(eq_accent))
                    .width(Length::Fill),
                text(format!("{:+.1} dB", v))
                    .size(11)
                    .font(theme::font_medium())
                    .align_x(Alignment::End)
                    .color(if s.eq.enabled { TEXT_PRIMARY } else { TEXT_MUTED })
                    .width(Length::Fixed(54.0)),
            ]
            .spacing(10)
            .align_y(Alignment::Center),
        );
    }

    let speeds = [0.75f32, 1.0, 1.25, 1.5, 2.0];
    let mut speed_row = row![
        text("Speed").size(12).color(TEXT_SECONDARY),
        space::horizontal(),
    ]
    .spacing(6)
    .align_y(Alignment::Center);
    for sp in speeds {
        speed_row = speed_row.push(
            button(text(format!("{sp}×")).size(11.5).font(theme::font_medium()))
                .on_press(Message::SetPlaybackSpeed(sp))
                .style(theme::pill_button_style(
                    (s.playback_speed - sp).abs() < 0.02,
                    pal.accent,
                ))
                .padding([4, 10]),
        );
    }

    let dsp_body = column![
        row![
            icons::sliders(16.0, pal.accent),
            text("Audio DSP & Equalizer")
                .size(16.5)
                .font(theme::font_bold())
                .color(TEXT_PRIMARY),
            space::horizontal(),
            modal_close_btn(Message::SetPopover(ActivePopover::None)),
        ]
        .spacing(8)
        .align_y(Alignment::Center),
        row![
            text("Enable 5-Band EQ").size(13).color(TEXT_SECONDARY),
            space::horizontal(),
            toggler(s.eq.enabled)
                .on_toggle(Message::ToggleEq)
                .style(theme::accent_toggler_style(pal.accent)),
        ]
        .align_y(Alignment::Center),
        presets,
        bands,
        rule::horizontal(1).style(theme::hairline_rule_style),
        speed_row,
        row![
            text("Crossfade").size(12).color(TEXT_SECONDARY).width(Length::Fixed(64.0)),
            slider(0u8..=12u8, s.crossfade_secs, Message::SetCrossfade)
                .style(theme::accent_slider_style(pal.accent))
                .width(Length::Fill),
            text(format!("{} s", s.crossfade_secs))
                .size(11)
                .font(theme::font_medium())
                .align_x(Alignment::End)
                .color(TEXT_PRIMARY)
                .width(Length::Fixed(54.0)),
        ]
        .spacing(10)
        .align_y(Alignment::Center),
        row![
            text("Loudness Normalization").size(12).color(TEXT_SECONDARY),
            space::horizontal(),
            toggler(s.normalize_loudness)
                .on_toggle(Message::ToggleNormalize)
                .style(theme::accent_toggler_style(pal.accent)),
        ]
        .align_y(Alignment::Center),
    ]
    .spacing(13)
    .width(Length::Fixed(460.0));

    let card = opaque(
        container(
            smooth_v(
                scrollable(dsp_body)
                    .style(theme::subtle_scrollable_style)
                    .direction(scrollable::Direction::Vertical(
                        scrollable::Scrollbar::new()
                            .width(4)
                            .scroller_width(4)
                            .margin(2),
                    )),
            ),
        )
        .max_height(540.0)
        .style(theme::popover_style)
        .padding(20),
    );

    backdrop(card.into(), Message::SetPopover(ActivePopover::None), backdrop_a)
}

fn sleep_timer_popover(app: &App, backdrop_a: f32) -> Element<'_, Message> {
    let pal = app.palette();
    let is_active = app.sleep_timer_remaining_label().is_some();
    let opts = [
        (Some(15), "15 minutes"),
        (Some(30), "30 minutes"),
        (Some(45), "45 minutes"),
        (Some(60), "60 minutes"),
        (Some(0), "End of current track"),
    ];

    let mut col = column![
        row![
            icons::moon(16.0, pal.accent),
            text("Sleep Timer")
                .size(16.5)
                .font(theme::font_bold())
                .color(TEXT_PRIMARY),
            space::horizontal(),
            modal_close_btn(Message::SetPopover(ActivePopover::None)),
        ]
        .spacing(8)
        .align_y(Alignment::Center),
        rule::horizontal(1).style(theme::hairline_rule_style),
    ]
    .spacing(6)
    .width(Length::Fixed(290.0));

    if let Some(rem) = app.sleep_timer_remaining_label() {
        col = col.push(
            container(
                text(format!("Active: {rem}"))
                    .size(12)
                    .font(theme::font_semibold())
                    .color(pal.accent),
            )
            .padding([2, 12]),
        );
    }

    for (mins, lbl) in opts {
        col = col.push(
            button(text(lbl).size(13).font(theme::font_medium()).color(TEXT_PRIMARY))
                .on_press(Message::SetSleepTimer(mins))
                .style(theme::ghost_button_style)
                .padding([9, 12])
                .width(Length::Fill),
        );
    }

    col = col
        .push(rule::horizontal(1).style(theme::hairline_rule_style))
        .push(
            button(
                text("Turn off Sleep Timer")
                    .size(13)
                    .font(theme::font_medium())
                    .color(if is_active { TEXT_PRIMARY } else { TEXT_MUTED }),
            )
            .on_press_maybe(is_active.then_some(Message::SetSleepTimer(None)))
            .style(theme::ghost_button_style)
            .padding([9, 12])
            .width(Length::Fill),
        );

    let card = opaque(container(col).style(theme::popover_style).padding(18));
    backdrop(card.into(), Message::SetPopover(ActivePopover::None), backdrop_a)
}

fn auth_modal(app: &App, backdrop_a: f32) -> Element<'_, Message> {
    let pal = app.palette();
    let has_cookie = !app.manual_cookie_input.trim().is_empty();
    let auth_body = column![
        row![
            icons::yt_music_logo(22.0),
            text("YouTube Music Account")
                .size(18)
                .font(theme::font_bold())
                .color(TEXT_PRIMARY),
            space::horizontal(),
            modal_close_btn(Message::SetPopover(ActivePopover::None)),
        ]
        .spacing(10)
        .align_y(Alignment::Center),
        text("Sign in for personalized Home, Library, Liked Songs, and Playlists. Cookies are encrypted via Windows DPAPI and stay strictly on your PC.")
            .size(12)
            .color(TEXT_SECONDARY),
        button(
            row![
                icons::user(15.0, TEXT_PRIMARY),
                text("Sign in with Google (WebView2 Popup)")
                    .size(13)
                    .font(theme::font_medium()),
            ]
            .spacing(9)
            .align_y(Alignment::Center),
        )
        .on_press(Message::StartGoogleSignIn)
        .style(theme::pill_button_style(true, pal.accent))
        .padding([10, 16])
        .width(Length::Fill),
        button(
            row![
                icons::download(15.0, TEXT_PRIMARY),
                text("Import from YouTube Music Desktop App")
                    .size(13)
                    .font(theme::font_medium())
                    .color(TEXT_PRIMARY),
            ]
            .spacing(9)
            .align_y(Alignment::Center),
        )
        .on_press(Message::ImportYtmDesktopCookies)
        .style(theme::secondary_button_style)
        .padding([9, 16])
        .width(Length::Fill),
        rule::horizontal(1).style(theme::hairline_rule_style),
        text("Or paste Cookie header string (must contain SAPISID & SID):")
            .size(11)
            .color(TEXT_MUTED),
        text_input("SID=...; SAPISID=...;", &app.manual_cookie_input)
            .on_input(Message::ManualCookieInputChanged)
            .secure(true)
            .style(theme::search_input_style)
            .padding([8, 14])
            .size(12),
        row![
            if app.account.signed_in {
                button(text("Sign Out").size(12).font(theme::font_medium()).color(TEXT_SECONDARY))
                    .on_press(Message::SignOut)
                    .style(theme::ghost_button_style)
                    .padding([6, 12])
            } else {
                button(text("Stay Anonymous").size(12).font(theme::font_medium()).color(TEXT_SECONDARY))
                    .on_press(Message::SetPopover(ActivePopover::None))
                    .style(theme::ghost_button_style)
                    .padding([6, 12])
            },
            space::horizontal(),
            button(text("Save Cookie").size(12).font(theme::font_medium()))
                .on_press(Message::SaveManualCookie)
                .style(theme::pill_button_style(has_cookie, pal.accent))
                .padding([7, 16]),
        ]
        .align_y(Alignment::Center),
    ]
    .spacing(12)
    .width(Length::Fixed(470.0));

    let card = opaque(
        container(
            smooth_v(
                scrollable(auth_body)
                    .style(theme::subtle_scrollable_style)
                    .direction(scrollable::Direction::Vertical(
                        scrollable::Scrollbar::new()
                            .width(4)
                            .scroller_width(4)
                            .margin(2),
                    )),
            ),
        )
        .max_height(540.0)
        .style(theme::popover_style)
        .padding(22),
    );

    backdrop(card.into(), Message::SetPopover(ActivePopover::None), backdrop_a)
}

fn create_local_playlist_modal(app: &App, backdrop_a: f32) -> Element<'_, Message> {
    let pal = app.palette();
    let has_title = !app.new_playlist_title.trim().is_empty();
    let card = opaque(
        container(
            column![
                row![
                    icons::plus(16.0, pal.accent),
                    text("Create Local Playlist")
                        .size(16.5)
                        .font(theme::font_bold())
                        .color(TEXT_PRIMARY),
                    space::horizontal(),
                    modal_close_btn(Message::SetPopover(ActivePopover::None)),
                ]
                .spacing(8)
                .align_y(Alignment::Center),
                text_input("Playlist name...", &app.new_playlist_title)
                    .on_input(Message::CreateLocalPlaylistTitleChanged)
                    .on_submit(Message::CreateLocalPlaylistSubmit)
                    .style(theme::search_input_style)
                    .padding([8, 14])
                    .size(13),
                row![
                    space::horizontal(),
                    button(text("Cancel").size(12).font(theme::font_medium()).color(TEXT_SECONDARY))
                        .on_press(Message::SetPopover(ActivePopover::None))
                        .style(theme::ghost_button_style)
                        .padding([6, 12]),
                    button(text("Create").size(12).font(theme::font_medium()))
                        .on_press(Message::CreateLocalPlaylistSubmit)
                        .style(theme::pill_button_style(has_title, pal.accent))
                        .padding([6, 18]),
                ]
                .spacing(8),
            ]
            .spacing(14)
            .width(Length::Fixed(360.0)),
        )
        .style(theme::popover_style)
        .padding(20),
    );

    backdrop(card.into(), Message::SetPopover(ActivePopover::None), backdrop_a)
}

fn ffmpeg_missing_modal(app: &App, backdrop_a: f32) -> Element<'_, Message> {
    let pal = app.palette();
    let dismiss = Message::SetPopover(ActivePopover::None);

    let body: Element<'_, Message> = if app.ffmpeg_downloading {
        let (frac, label) = app
            .ffmpeg_progress
            .as_ref()
            .map(|p| (p.progress_fraction(), p.status_label()))
            .unwrap_or((0.0, "Starting download…".to_string()));
        let fill_pct = (frac.clamp(0.0, 1.0) * 100.0).round() as u16;
        let remain_pct = 100u16.saturating_sub(fill_pct);
        let accent = pal.accent;

        let bar = container(
            if fill_pct == 0 {
                row![space::horizontal().width(Length::Fill)].width(Length::Fill)
            } else {
                row![
                    container(space::horizontal())
                        .width(Length::FillPortion(fill_pct))
                        .height(Length::Fixed(6.0))
                        .style(move |_| container::Style {
                            background: Some(Background::Color(accent)),
                            border: iced::Border {
                                radius: 3.0.into(),
                                ..Default::default()
                            },
                            ..Default::default()
                        }),
                    container(space::horizontal())
                        .width(Length::FillPortion(remain_pct))
                        .height(Length::Fixed(6.0)),
                ]
                .width(Length::Fill)
            },
        )
        .width(Length::Fill)
        .height(Length::Fixed(6.0))
        .style(|_| container::Style {
            background: Some(Background::Color(Color::from_rgba(1.0, 1.0, 1.0, 0.12))),
            border: iced::Border {
                radius: 3.0.into(),
                ..Default::default()
            },
            ..Default::default()
        });

        column![
            text(label)
                .size(12.5)
                .font(theme::font_medium())
                .color(TEXT_PRIMARY),
            bar,
            text("This happens once. Video playback will start automatically when ready.")
                .size(11.5)
                .color(TEXT_MUTED),
        ]
        .spacing(10)
        .into()
    } else {
        let mut col = column![
            text("Video playback needs FFmpeg to decode music video frames locally. Download it automatically to RustyYTMusic's app data folder (~80 MB, one-time)?")
                .size(12.5)
                .color(TEXT_SECONDARY),
        ]
        .spacing(12);

        if let Some(err) = &app.ffmpeg_error {
            col = col.push(
                container(
                    text(format!("Download failed: {err}"))
                        .size(11.5)
                        .color(Color::from_rgb(1.0, 0.55, 0.55)),
                )
                .width(Length::Fill)
                .padding([8, 12])
                .style(|_| container::Style {
                    background: Some(Background::Color(Color::from_rgba(0.9, 0.25, 0.25, 0.14))),
                    border: iced::Border {
                        radius: 8.0.into(),
                        width: 1.0,
                        color: Color::from_rgba(1.0, 0.4, 0.4, 0.28),
                    },
                    ..Default::default()
                }),
            );
        }

        let primary_label = if app.ffmpeg_error.is_some() {
            "Retry Download"
        } else {
            "Download FFmpeg"
        };

        col = col.push(
            row![
                space::horizontal(),
                button(
                    text("Play Audio Only")
                        .size(12)
                        .font(theme::font_medium())
                        .color(TEXT_SECONDARY),
                )
                .on_press(dismiss.clone())
                .style(theme::ghost_button_style)
                .padding([7, 14]),
                button(text(primary_label).size(12).font(theme::font_medium()))
                    .on_press(Message::StartFfmpegDownload)
                    .style(theme::pill_button_style(true, pal.accent))
                    .padding([7, 18]),
            ]
            .spacing(8)
            .align_y(Alignment::Center),
        );

        col.into()
    };

    let card = opaque(
        container(
            column![
                row![
                    icons::download(18.0, pal.accent),
                    text("FFmpeg Required for Video")
                        .size(16.5)
                        .font(theme::font_bold())
                        .color(TEXT_PRIMARY),
                    space::horizontal(),
                    modal_close_btn(dismiss.clone()),
                ]
                .spacing(9)
                .align_y(Alignment::Center),
                body,
            ]
            .spacing(14)
            .width(Length::Fixed(420.0)),
        )
        .style(theme::popover_style)
        .padding(22),
    );

    backdrop(card.into(), dismiss, backdrop_a)
}
