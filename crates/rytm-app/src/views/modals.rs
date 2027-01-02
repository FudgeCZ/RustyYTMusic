use crate::app::App;
use crate::i18n;
use crate::icons;
use crate::message::{ActivePopover, ContextMenuTarget, Message};
use crate::theme::{self, TEXT_MUTED, TEXT_PRIMARY, TEXT_SECONDARY};
use crate::widgets::smooth_v;
use iced::border::Radius;
use iced::widget::{
    button, column, container, mouse_area, opaque, row, rule, scrollable, slider, space, stack,
    text, text_input, toggler,
};
use iced::{Alignment, Background, Border, Color, Element, Length};
use rytm_core::{AppLanguage, EqSettings, LikeStatus, MediaCardKind};

pub fn overlay_view(app: &App) -> Option<Element<'_, Message>> {
    // Ensure scrim is always visibly dark even if a popover opened without triggering popover_t.
    let t = if app.anim.popover_t > 0.0 {
        app.anim.eased_popover().clamp(0.0, 1.0)
    } else {
        1.0
    };
    let lift = (1.0 - t) * 20.0;
    let backdrop_a = 0.64 * t;

    let (card, dismiss): (Element<'_, Message>, Message) = if let Some(target) = &app.context_menu {
        (context_menu_card(app, target), Message::CloseContextMenu)
    } else {
        let d = Message::SetPopover(ActivePopover::None);
        let c = match app.popover {
            ActivePopover::None => return None,
            ActivePopover::AudioDsp => audio_dsp_card(app),
            ActivePopover::SleepTimer => sleep_timer_card(app),
            ActivePopover::AuthModal => auth_modal_card(app),
            ActivePopover::CreateLocalPlaylist => create_local_playlist_card(app),
            ActivePopover::FfmpegMissing => ffmpeg_missing_card(app),
            ActivePopover::CommandPalette => command_palette_card(app),
            ActivePopover::Shortcuts => shortcuts_card(app),
            ActivePopover::ConfirmResetSettings => confirm_modal_card(
                app,
                i18n::tr(app.settings.language).reset_defaults,
                i18n::tr(app.settings.language).reset_confirm.to_string(),
                Message::ResetSettingsDefaults,
            ),
            ActivePopover::ConfirmClearCache => confirm_modal_card(
                app,
                i18n::tr(app.settings.language).streaming_cache,
                i18n::tr(app.settings.language).clear_cache_confirm.to_string(),
                Message::ClearAudioCache,
            ),
            ActivePopover::ConfirmSignOut => confirm_modal_card(
                app,
                if app.settings.language == AppLanguage::Czech {
                    "Odhlásit se"
                } else {
                    "Sign Out"
                },
                i18n::tr(app.settings.language).sign_out_confirm.to_string(),
                Message::SignOut,
            ),
            ActivePopover::RemoveAllOfflineConfirm => {
                let lang = app.settings.language;
                let count = i18n::tracks_label(lang, app.offline_tracks.len());
                let mb = app.offline_size_bytes as f64 / (1024.0 * 1024.0);
                let body = if lang == AppLanguage::Czech {
                    format!(
                        "Opravdu chcete odstranit všechny stažené offline skladby ({count}, {mb:.1} MB)?"
                    )
                } else {
                    format!(
                        "Remove all downloaded offline tracks ({count}, {mb:.1} MB)? This frees disk space immediately."
                    )
                };
                confirm_modal_card(
                    app,
                    i18n::tr(lang).remove_all_offline,
                    body,
                    Message::RemoveOfflineAll,
                )
            }
            ActivePopover::EditLocalPlaylist => edit_local_playlist_card(app),
            ActivePopover::AddToPlaylistPicker => add_to_playlist_picker_card(app),
        };
        (c, d)
    };

    // Full-window sibling scrim layer in `stack!` so the dim overlay never slides down during lift
    // and clicks outside the card reliably dismiss without leaking underneath.
    let scrim = mouse_area(
        container(space::horizontal())
            .width(Length::Fill)
            .height(Length::Fill)
            .style(move |_| container::Style {
                background: Some(Background::Color(Color::from_rgba(0.0, 0.0, 0.0, backdrop_a))),
                ..Default::default()
            }),
    )
    .on_press(dismiss);

    let card_layer = container(
        column![
            space::vertical().height(Length::Fixed(lift.max(0.0))),
            card,
        ]
        .width(Length::Fill)
        .align_x(Alignment::Center),
    )
    .width(Length::Fill)
    .height(Length::Fill)
    .padding([18, 18])
    .align_x(Alignment::Center)
    .align_y(Alignment::Center);

    Some(
        opaque(
            stack![scrim, card_layer]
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

fn destructive_btn_style(_theme: &iced::Theme, status: button::Status) -> button::Style {
    let base = theme::STATUS_ERROR;
    let bg = match status {
        button::Status::Hovered => Color::from_rgb(
            (base.r + 0.06).min(1.0),
            (base.g + 0.05).min(1.0),
            (base.b + 0.05).min(1.0),
        ),
        button::Status::Pressed => Color::from_rgb(base.r * 0.85, base.g * 0.85, base.b * 0.85),
        button::Status::Disabled => Color::from_rgba(base.r, base.g, base.b, 0.35),
        _ => base,
    };
    button::Style {
        background: Some(Background::Color(bg)),
        text_color: theme::on_color(bg),
        border: Border {
            radius: Radius::from(theme::RAD_PILL),
            ..Default::default()
        },
        ..Default::default()
    }
}

fn media_card_url(card: &rytm_core::MediaCard) -> String {
    match card.kind {
        MediaCardKind::Song | MediaCardKind::Video => {
            format!("https://music.youtube.com/watch?v={}", card.id)
        }
        MediaCardKind::Artist => format!("https://music.youtube.com/channel/{}", card.id),
        MediaCardKind::Playlist | MediaCardKind::Album => {
            let list_id = card.id.strip_prefix("VL").unwrap_or(&card.id);
            if list_id.starts_with("MPREb_") {
                format!("https://music.youtube.com/browse/{list_id}")
            } else {
                format!("https://music.youtube.com/playlist?list={list_id}")
            }
        }
    }
}

fn context_menu_card<'a>(app: &'a App, target: &'a ContextMenuTarget) -> Element<'a, Message> {
    let pal = app.palette();
    let lang = app.settings.language;
    let is_cs = lang == AppLanguage::Czech;
    let s = i18n::tr(lang);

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

    let mut menu = column![].spacing(2).width(Length::Fixed(316.0));

    match target {
        ContextMenuTarget::Track(track) => {
            let liked = track.like_status == LikeStatus::Liked || app.is_track_liked(&track.video_id);
            let is_offline = app.offline_tracks.iter().any(|t| t.video_id == track.video_id);
            let is_current = app
                .queue
                .current
                .as_ref()
                .is_some_and(|c| c.video_id == track.video_id);
            let yt_url = format!("https://music.youtube.com/watch?v={}", track.video_id);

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
                            .color(TEXT_SECONDARY),
                    ]
                    .spacing(1)
                    .clip(true)
                    .padding([8, 12]),
                )
                .push(rule::horizontal(1).style(theme::hairline_rule_style))
                .push(item_btn(
                    icons::play(14.0, TEXT_PRIMARY),
                    if is_cs { "Přehrát nyní" } else { "Play Now" }.into(),
                    Message::PlayTrack {
                        track: track.clone(),
                        context_label: None,
                    },
                ))
                .push(item_btn(
                    icons::skip_forward(14.0, TEXT_SECONDARY),
                    if is_cs { "Přehrát jako další" } else { "Play Next" }.into(),
                    Message::PlayNext(track.clone()),
                ))
                .push(item_btn(
                    icons::queue(14.0, TEXT_SECONDARY),
                    if is_cs { "Přidat do fronty" } else { "Add to Queue" }.into(),
                    Message::AddToQueue(track.clone()),
                ))
                .push(item_btn(
                    icons::radio(14.0, TEXT_SECONDARY),
                    if is_cs { "Spustit rádio ze skladby" } else { "Start Song Radio" }.into(),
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
                        if is_cs { "Odebrat z oblíbených" } else { "Remove Like" }
                    } else if is_cs {
                        "Přidat do oblíbených"
                    } else {
                        "Like Song"
                    }
                    .into(),
                    Message::ToggleLike(track.clone()),
                ))
                .push(item_btn(
                    icons::thumbs_down(14.0, TEXT_SECONDARY),
                    s.dislike.into(),
                    Message::ToggleDislike(track.clone()),
                ))
                .push(item_btn(
                    icons::plus_circle(14.0, TEXT_SECONDARY),
                    if is_cs { "Přidat do playlistu…" } else { "Add to Playlist…" }.into(),
                    Message::OpenAddToPlaylistPicker(track.clone()),
                ))
                .push(if is_offline {
                    item_btn(
                        icons::trash(14.0, theme::STATUS_ERROR),
                        if is_cs { "Odstranit z offline" } else { "Remove from Offline" }.into(),
                        Message::RemoveOffline(track.video_id.clone()),
                    )
                } else {
                    item_btn(
                        icons::download(14.0, TEXT_SECONDARY),
                        if is_cs { "Stáhnout pro offline" } else { "Download for Offline" }.into(),
                        Message::DownloadOffline(track.clone()),
                    )
                })
                .push(item_btn(
                    icons::eye_off(14.0, TEXT_SECONDARY),
                    if is_cs {
                        "Vynechat z automatického přehrávání"
                    } else {
                        "Exclude from Autoplay"
                    }
                    .into(),
                    Message::ExcludeFromAutoplay(track.video_id.clone()),
                ));

            if let Some(artist) = track.artists.first() {
                if let Some(bid) = &artist.browse_id {
                    menu = menu.push(item_btn(
                        icons::user(14.0, TEXT_SECONDARY),
                        if is_cs {
                            format!("Přejít na interpreta ({})", artist.name)
                        } else {
                            format!("Go to Artist ({})", artist.name)
                        },
                        Message::OpenArtist(bid.clone()),
                    ));
                }
            }
            if let Some(album) = &track.album {
                if let Some(bid) = &album.browse_id {
                    menu = menu.push(item_btn(
                        icons::disc(14.0, TEXT_SECONDARY),
                        if is_cs {
                            format!("Přejít na album ({})", album.name)
                        } else {
                            format!("Go to Album ({})", album.name)
                        },
                        Message::OpenPlaylist(bid.clone()),
                    ));
                }
            }

            menu = menu
                .push(rule::horizontal(1).style(theme::hairline_rule_style))
                .push(item_btn(
                    icons::external_link(14.0, TEXT_SECONDARY),
                    s.open_in_browser.into(),
                    Message::OpenInBrowser(yt_url),
                ))
                .push(item_btn(
                    icons::copy(14.0, TEXT_SECONDARY),
                    s.copy_title_artist.into(),
                    Message::CopyTitleArtist(track.clone()),
                ));

            if is_current && app.position_ms > 1000 {
                menu = menu.push(item_btn(
                    icons::clock(14.0, TEXT_SECONDARY),
                    s.copy_link_at_time.into(),
                    Message::CopyTrackLinkAtTime(track.clone(), app.position_ms / 1000),
                ));
            }

            menu = menu.push(item_btn(
                icons::link(14.0, TEXT_SECONDARY),
                if is_cs {
                    "Kopírovat odkaz YouTube Music"
                } else {
                    "Copy YouTube Music Link"
                }
                .into(),
                Message::CopyTrackLink(track.video_id.clone()),
            ));
        }
        ContextMenuTarget::Playlist(pl) => {
            let pinned = app.pinned_playlists.iter().any(|p| p.id == pl.id);
            let is_local = app.local_playlists.iter().any(|p| p.id == pl.id);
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
                    .padding([8, 12]),
                )
                .push(rule::horizontal(1).style(theme::hairline_rule_style))
                .push(item_btn(
                    icons::play(14.0, TEXT_PRIMARY),
                    if is_cs { "Otevřít playlist" } else { "Open Playlist" }.into(),
                    Message::OpenPlaylist(pl.id.clone()),
                ))
                .push(item_btn(
                    icons::pin(14.0, if pinned { pal.accent } else { TEXT_SECONDARY }),
                    if pinned {
                        if is_cs { "Odepnout z panelu" } else { "Unpin from Sidebar" }
                    } else if is_cs {
                        "Připnout do panelu"
                    } else {
                        "Pin to Sidebar"
                    }
                    .into(),
                    Message::TogglePinPlaylist(pl.clone()),
                ));

            if is_local {
                menu = menu
                    .push(rule::horizontal(1).style(theme::hairline_rule_style))
                    .push(item_btn(
                        icons::edit(14.0, TEXT_SECONDARY),
                        s.rename.into(),
                        Message::OpenEditLocalPlaylist(pl.id.clone()),
                    ))
                    .push(item_btn(
                        icons::copy(14.0, TEXT_SECONDARY),
                        s.duplicate.into(),
                        Message::DuplicateLocalPlaylist(pl.id.clone()),
                    ))
                    .push(item_btn(
                        icons::trash(14.0, theme::STATUS_ERROR),
                        s.delete.into(),
                        Message::DeleteLocalPlaylist(pl.id.clone()),
                    ));
            } else {
                let list_id = pl.id.strip_prefix("VL").unwrap_or(&pl.id);
                let url = if list_id.starts_with("MPREb_") {
                    format!("https://music.youtube.com/browse/{list_id}")
                } else {
                    format!("https://music.youtube.com/playlist?list={list_id}")
                };
                menu = menu
                    .push(rule::horizontal(1).style(theme::hairline_rule_style))
                    .push(item_btn(
                        icons::external_link(14.0, TEXT_SECONDARY),
                        s.open_in_browser.into(),
                        Message::OpenInBrowser(url),
                    ));
            }
        }
        ContextMenuTarget::Album(card)
        | ContextMenuTarget::Artist(card)
        | ContextMenuTarget::Card(card) => {
            let open_icon = match card.kind {
                MediaCardKind::Artist => icons::user(14.0, TEXT_PRIMARY),
                MediaCardKind::Album => icons::disc(14.0, TEXT_PRIMARY),
                MediaCardKind::Playlist => icons::music_note(14.0, TEXT_PRIMARY),
                _ => icons::play(14.0, TEXT_PRIMARY),
            };
            let open_label = match card.kind {
                MediaCardKind::Artist => if is_cs { "Otevřít interpreta" } else { "Open Artist" },
                MediaCardKind::Album => if is_cs { "Otevřít album" } else { "Open Album" },
                MediaCardKind::Playlist => if is_cs { "Otevřít playlist" } else { "Open Playlist" },
                _ => if is_cs { "Přehrát" } else { "Play" },
            };
            menu = menu
                .push(
                    column![
                        text(theme::truncate_ellipsis(&card.title, 34))
                            .size(13)
                            .wrapping(text::Wrapping::None)
                            .font(theme::font_semibold())
                            .color(TEXT_PRIMARY),
                        text(theme::truncate_ellipsis(&card.subtitle, 40))
                            .size(11)
                            .wrapping(text::Wrapping::None)
                            .color(TEXT_SECONDARY),
                    ]
                    .spacing(1)
                    .clip(true)
                    .padding([8, 12]),
                )
                .push(rule::horizontal(1).style(theme::hairline_rule_style))
                .push(item_btn(
                    open_icon,
                    open_label.into(),
                    Message::OpenCard(card.clone()),
                ))
                .push(item_btn(
                    icons::external_link(14.0, TEXT_SECONDARY),
                    s.open_in_browser.into(),
                    Message::OpenInBrowser(media_card_url(card)),
                ));
        }
    }

    opaque(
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
    )
    .into()
}

fn audio_dsp_card(app: &App) -> Element<'_, Message> {
    let pal = app.palette();
    let s = &app.settings;
    let is_cs = s.language == AppLanguage::Czech;
    let tr = i18n::tr(s.language);

    let eq_accent = if s.eq.enabled {
        pal.accent
    } else {
        Color::from_rgba(1.0, 1.0, 1.0, 0.22)
    };
    let eq_label_color = if s.eq.enabled {
        TEXT_SECONDARY
    } else {
        Color::from_rgba(TEXT_MUTED.r, TEXT_MUTED.g, TEXT_MUTED.b, 0.50)
    };
    let eq_val_color = if s.eq.enabled {
        TEXT_PRIMARY
    } else {
        Color::from_rgba(TEXT_MUTED.r, TEXT_MUTED.g, TEXT_MUTED.b, 0.48)
    };

    let mut presets = row![].spacing(5);
    for (name, _) in EqSettings::presets() {
        let is_selected = s.eq.enabled && s.eq.preset_name == name;
        let fg = if is_selected {
            theme::on_color(eq_accent)
        } else if s.eq.enabled {
            TEXT_PRIMARY
        } else {
            eq_label_color
        };
        presets = presets.push(
            button(
                text(name)
                    .size(11.0)
                    .font(theme::font_medium())
                    .color(fg),
            )
            .on_press(Message::ApplyEqPreset(name.to_string()))
            .style(theme::pill_button_style(is_selected, eq_accent))
            .padding([5, 9]),
        );
    }

    let mut bands = column![].spacing(9);
    for (i, label) in EqSettings::LABELS.iter().enumerate() {
        let v = s.eq.bands_db[i];
        bands = bands.push(
            row![
                text(*label)
                    .size(12)
                    .color(eq_label_color)
                    .width(Length::Fixed(64.0)),
                slider(-12.0_f32..=12.0_f32, v, move |val| Message::SetEqBand(i, val))
                    .step(0.5_f32)
                    .style(theme::accent_slider_style(eq_accent))
                    .width(Length::Fill),
                text(format!("{:+.1} dB", v))
                    .size(11)
                    .font(theme::font_mono())
                    .align_x(Alignment::End)
                    .color(eq_val_color)
                    .width(Length::Fixed(58.0)),
            ]
            .spacing(10)
            .align_y(Alignment::Center),
        );
    }

    let speeds = [0.75f32, 1.0, 1.25, 1.5, 2.0];
    let mut speed_row = row![
        text(if is_cs { "Rychlost" } else { "Speed" })
            .size(12)
            .color(TEXT_SECONDARY),
        space::horizontal(),
    ]
    .spacing(6)
    .align_y(Alignment::Center);
    for sp in speeds {
        let active = (s.playback_speed - sp).abs() < 0.02;
        speed_row = speed_row.push(
            button(
                text(format!("{sp}×"))
                    .size(11.5)
                    .font(theme::font_mono())
                    .color(if active {
                        theme::on_color(pal.accent)
                    } else {
                        TEXT_PRIMARY
                    }),
            )
            .on_press(Message::SetPlaybackSpeed(sp))
            .style(theme::pill_button_style(active, pal.accent))
            .padding([4, 10]),
        );
    }

    // Audio Output Device selector chips
    let mut dev_col = column![].spacing(6);
    dev_col = dev_col.push(
        row![
            icons::speaker(13.0, TEXT_SECONDARY),
            text(tr.audio_output)
                .size(12)
                .font(theme::font_semibold())
                .color(TEXT_SECONDARY),
            space::horizontal(),
            button(
                container(icons::refresh(13.0, TEXT_SECONDARY))
                    .width(24)
                    .height(24)
                    .align_x(Alignment::Center)
                    .align_y(Alignment::Center),
            )
            .on_press(Message::RefreshOutputDevices)
            .style(theme::ghost_button_style)
            .padding(0),
        ]
        .spacing(6)
        .align_y(Alignment::Center),
    );
    let mut dev_chips = iced::widget::row![].spacing(6);
    let default_active = app.selected_output_device.is_none();
    dev_chips = dev_chips.push(
        button(
            text(if is_cs { "Výchozí systémové" } else { "System Default" })
                .size(11.0)
                .font(theme::font_medium())
                .color(if default_active {
                    theme::on_color(pal.accent)
                } else {
                    TEXT_PRIMARY
                }),
        )
        .on_press(Message::SetOutputDevice(None))
        .style(theme::pill_button_style(default_active, pal.accent))
        .padding([4, 10]),
    );
    for dev in &app.output_devices {
        let active = app.selected_output_device.as_deref() == Some(dev.as_str());
        dev_chips = dev_chips.push(
            button(
                text(theme::truncate_ellipsis(dev, 24))
                    .size(11.0)
                    .wrapping(text::Wrapping::None)
                    .font(theme::font_medium())
                    .color(if active {
                        theme::on_color(pal.accent)
                    } else {
                        TEXT_PRIMARY
                    }),
            )
            .on_press(Message::SetOutputDevice(Some(dev.clone())))
            .style(theme::pill_button_style(active, pal.accent))
            .padding([4, 10]),
        );
    }
    dev_col = dev_col.push(
        iced::widget::scrollable(dev_chips)
            .style(theme::subtle_scrollable_style)
            .direction(scrollable::Direction::Horizontal(
                scrollable::Scrollbar::new().width(0).scroller_width(0),
            )),
    );

    let crossfade_label = if s.crossfade_secs == 0 {
        if is_cs { "Vypnuto".into() } else { "Off".into() }
    } else {
        format!("{} s", s.crossfade_secs)
    };

    let dsp_body = column![
        row![
            icons::sliders(16.0, pal.accent),
            text(if is_cs {
                "Zvukové DSP a ekvalizér"
            } else {
                "Audio DSP & Equalizer"
            })
            .size(16.5)
            .font(theme::font_bold())
            .color(TEXT_PRIMARY),
            space::horizontal(),
            modal_close_btn(Message::SetPopover(ActivePopover::None)),
        ]
        .spacing(8)
        .align_y(Alignment::Center),
        row![
            text(if is_cs {
                "Zapnout 5pásmový EQ"
            } else {
                "Enable 5-Band EQ"
            })
            .size(13)
            .color(TEXT_SECONDARY),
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
            text(if is_cs { "Prolnutí" } else { "Crossfade" })
                .size(12)
                .color(TEXT_SECONDARY)
                .width(Length::Fixed(64.0)),
            slider(0u8..=12u8, s.crossfade_secs, Message::SetCrossfade)
                .style(theme::accent_slider_style(pal.accent))
                .width(Length::Fill),
            text(crossfade_label)
                .size(11)
                .font(theme::font_mono())
                .align_x(Alignment::End)
                .color(if s.crossfade_secs == 0 {
                    TEXT_MUTED
                } else {
                    TEXT_PRIMARY
                })
                .width(Length::Fixed(58.0)),
        ]
        .spacing(10)
        .align_y(Alignment::Center),
        row![
            text(if is_cs {
                "Normalizace hlasitosti"
            } else {
                "Loudness Normalization"
            })
            .size(12)
            .color(TEXT_SECONDARY),
            space::horizontal(),
            toggler(s.normalize_loudness)
                .on_toggle(Message::ToggleNormalize)
                .style(theme::accent_toggler_style(pal.accent)),
        ]
        .align_y(Alignment::Center),
        row![
            text(if is_cs { "Mono zvuk" } else { "Mono Audio" })
                .size(12)
                .color(TEXT_SECONDARY),
            space::horizontal(),
            toggler(s.mono_audio)
                .on_toggle(Message::ToggleMonoAudio)
                .style(theme::accent_toggler_style(pal.accent)),
        ]
        .align_y(Alignment::Center),
        rule::horizontal(1).style(theme::hairline_rule_style),
        dev_col,
    ]
    .spacing(12)
    .width(Length::Fixed(476.0));

    opaque(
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
        .max_height(560.0)
        .style(theme::popover_style)
        .padding(20),
    )
    .into()
}

fn sleep_timer_card(app: &App) -> Element<'_, Message> {
    let pal = app.palette();
    let is_cs = app.settings.language == AppLanguage::Czech;
    let tr = i18n::tr(app.settings.language);
    let rem_secs = app.sleep_remaining_secs();
    let is_active = rem_secs.is_some() || app.is_sleep_end_of_track();

    let opts: [(Option<u32>, u64, String, bool); 5] = [
        (
            Some(15),
            15,
            if is_cs { "15 minut".into() } else { "15 minutes".into() },
            false,
        ),
        (
            Some(30),
            30,
            if is_cs { "30 minut".into() } else { "30 minutes".into() },
            false,
        ),
        (
            Some(45),
            45,
            if is_cs { "45 minut".into() } else { "45 minutes".into() },
            false,
        ),
        (
            Some(60),
            60,
            if is_cs { "60 minut".into() } else { "60 minutes".into() },
            false,
        ),
        (Some(0), 0, tr.end_of_track.into(), true),
    ];

    let mut col = column![
        row![
            icons::moon(16.0, pal.accent),
            text(if is_cs { "Časovač vypnutí" } else { "Sleep Timer" })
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
    .width(Length::Fixed(320.0));

    if is_active {
        let status_text = if app.is_sleep_end_of_track() {
            tr.end_of_track.to_string()
        } else if let Some(secs) = rem_secs {
            format!("{:02}:{:02}", secs / 60, secs % 60)
        } else {
            String::new()
        };
        col = col.push(
            container(
                row![
                    text(format!(
                        "{}: {}",
                        if is_cs { "Aktivní" } else { "Active" },
                        status_text
                    ))
                    .size(12)
                    .font(theme::font_mono())
                    .color(pal.accent),
                    space::horizontal(),
                    button(
                        text("+5 min")
                            .size(11.0)
                            .font(theme::font_semibold())
                            .color(theme::on_color(pal.accent)),
                    )
                    .on_press(Message::AddSleepMinutes(5))
                    .style(theme::pill_button_style(true, pal.accent))
                    .padding([3, 9]),
                ]
                .align_y(Alignment::Center),
            )
            .padding([6, 10])
            .style(move |_| container::Style {
                background: Some(Background::Color(Color::from_rgba(
                    pal.accent.r,
                    pal.accent.g,
                    pal.accent.b,
                    0.14,
                ))),
                border: Border {
                    color: Color::from_rgba(pal.accent.r, pal.accent.g, pal.accent.b, 0.30),
                    width: 1.0,
                    radius: Radius::from(theme::RAD_SM),
                },
                ..Default::default()
            }),
        );
    }

    for (mins_opt, mins_u64, lbl, is_eot) in opts {
        let preset_active = if is_eot {
            app.is_sleep_end_of_track()
        } else {
            app.is_sleep_preset_active(mins_u64)
        };
        col = col.push(
            button(
                row![
                    text(lbl)
                        .size(13)
                        .font(if preset_active {
                            theme::font_semibold()
                        } else {
                            theme::font_medium()
                        })
                        .color(if preset_active {
                            pal.accent
                        } else {
                            TEXT_PRIMARY
                        }),
                    space::horizontal(),
                    if preset_active {
                        container(icons::check(13.0, pal.accent))
                    } else {
                        container(space::horizontal().width(0))
                    },
                ]
                .align_y(Alignment::Center),
            )
            .on_press(Message::SetSleepTimer(mins_opt))
            .style(theme::row_button_style(preset_active))
            .padding([8, 12])
            .width(Length::Fill),
        );
    }

    // Custom minutes input
    let custom_valid = app
        .sleep_custom_minutes
        .trim()
        .parse::<u64>()
        .is_ok_and(|n| (1..=720).contains(&n));
    col = col
        .push(rule::horizontal(1).style(theme::hairline_rule_style))
        .push(
            row![
                text_input(
                    if is_cs { "Vlastní minuty…" } else { "Custom mins…" },
                    &app.sleep_custom_minutes,
                )
                .on_input(Message::SetSleepCustomMinutes)
                .on_submit_maybe(custom_valid.then_some(Message::ApplySleepCustomMinutes))
                .style(theme::search_input_style)
                .padding([6, 12])
                .size(12)
                .width(Length::Fill),
                button(
                    text(if is_cs { "Nastavit" } else { "Set" })
                        .size(11.5)
                        .font(theme::font_semibold())
                        .color(if custom_valid {
                            theme::on_color(pal.accent)
                        } else {
                            TEXT_MUTED
                        }),
                )
                .on_press_maybe(custom_valid.then_some(Message::ApplySleepCustomMinutes))
                .style(theme::pill_button_style(custom_valid, pal.accent))
                .padding([6, 14]),
            ]
            .spacing(8)
            .align_y(Alignment::Center),
        );

    // Fade-out duration chips
    let mut fade_row = row![
        text(if is_cs { "Ztišení:" } else { "Fade out:" })
            .size(11.5)
            .color(TEXT_SECONDARY),
        space::horizontal(),
    ]
    .spacing(5)
    .align_y(Alignment::Center);
    for secs in [3u8, 10u8, 30u8] {
        let active = app.settings.sleep_fade_secs == secs;
        fade_row = fade_row.push(
            button(
                text(format!("{secs}s"))
                    .size(11.0)
                    .font(theme::font_mono())
                    .color(if active {
                        theme::on_color(pal.accent)
                    } else {
                        TEXT_PRIMARY
                    }),
            )
            .on_press(Message::SetSleepFadeSecs(secs))
            .style(theme::pill_button_style(active, pal.accent))
            .padding([3, 9]),
        );
    }

    col = col
        .push(fade_row)
        .push(rule::horizontal(1).style(theme::hairline_rule_style))
        .push(
            button(
                text(if is_cs {
                    "Vypnout časovač"
                } else {
                    "Turn off Sleep Timer"
                })
                .size(13)
                .font(theme::font_medium())
                .color(if is_active { TEXT_PRIMARY } else { TEXT_MUTED }),
            )
            .on_press_maybe(is_active.then_some(Message::SetSleepTimer(None)))
            .style(theme::ghost_button_style)
            .padding([8, 12])
            .width(Length::Fill),
        );

    opaque(container(col).style(theme::popover_style).padding(18)).into()
}

fn auth_modal_card(app: &App) -> Element<'_, Message> {
    let pal = app.palette();
    let is_cs = app.settings.language == AppLanguage::Czech;
    let has_cookie = !app.manual_cookie_input.trim().is_empty();
    let on_accent = theme::on_color(pal.accent);

    let header = row![
        icons::yt_music_logo(22.0),
        text(if is_cs {
            "Účet YouTube Music"
        } else {
            "YouTube Music Account"
        })
        .size(18)
        .font(theme::font_bold())
        .color(TEXT_PRIMARY),
        space::horizontal(),
        modal_close_btn(Message::SetPopover(ActivePopover::None)),
    ]
    .spacing(10)
    .align_y(Alignment::Center);

    let cookie_field = row![
        text_input("SID=...; SAPISID=...;", &app.manual_cookie_input)
            .on_input(Message::ManualCookieInputChanged)
            .on_submit_maybe(has_cookie.then_some(Message::SaveManualCookie))
            .secure(!app.cookie_visible)
            .style(theme::search_input_style)
            .padding([8, 14])
            .size(12)
            .width(Length::Fill),
        button(
            container(if app.cookie_visible {
                icons::eye_off(15.0, TEXT_SECONDARY)
            } else {
                icons::eye(15.0, TEXT_SECONDARY)
            })
            .width(30)
            .height(30)
            .align_x(Alignment::Center)
            .align_y(Alignment::Center),
        )
        .on_press(Message::ToggleCookieVisibility)
        .style(theme::secondary_button_style)
        .padding(0),
    ]
    .spacing(6)
    .align_y(Alignment::Center);

    let auth_body = if app.account.signed_in {
        let name = app
            .account
            .display_name
            .as_deref()
            .unwrap_or(if is_cs { "Účet Google" } else { "Google Account" });
        let handle = app.account.handle.as_deref().unwrap_or("");
        column![
            header,
            container(
                row![
                    container(icons::user(22.0, on_accent))
                        .width(46)
                        .height(46)
                        .align_x(Alignment::Center)
                        .align_y(Alignment::Center)
                        .style(move |_| container::Style {
                            background: Some(Background::Color(pal.accent)),
                            border: Border {
                                radius: Radius::from(23.0),
                                ..Default::default()
                            },
                            ..Default::default()
                        }),
                    column![
                        text(name)
                            .size(15.5)
                            .font(theme::font_bold())
                            .color(TEXT_PRIMARY),
                        if !handle.is_empty() {
                            text(handle).size(12).color(TEXT_SECONDARY)
                        } else {
                            text(if is_cs { "Synchronizace aktivní" } else { "Sync active" })
                                .size(12)
                                .color(TEXT_SECONDARY)
                        },
                    ]
                    .spacing(2)
                    .width(Length::Fill),
                    container(
                        text(if is_cs { "Připojeno" } else { "Connected" })
                            .size(11)
                            .font(theme::font_semibold())
                            .color(theme::STATUS_SUCCESS),
                    )
                    .padding([4, 10])
                    .style(|_| container::Style {
                        background: Some(Background::Color(Color::from_rgba(
                            theme::STATUS_SUCCESS.r,
                            theme::STATUS_SUCCESS.g,
                            theme::STATUS_SUCCESS.b,
                            0.14,
                        ))),
                        border: Border {
                            color: Color::from_rgba(
                                theme::STATUS_SUCCESS.r,
                                theme::STATUS_SUCCESS.g,
                                theme::STATUS_SUCCESS.b,
                                0.32,
                            ),
                            width: 1.0,
                            radius: Radius::from(theme::RAD_PILL),
                        },
                        ..Default::default()
                    }),
                ]
                .spacing(12)
                .align_y(Alignment::Center),
            )
            .padding(14)
            .width(Length::Fill)
            .style(theme::card_style(pal)),
            text(if is_cs {
                "Vaše cookies jsou šifrovány pomocí Windows DPAPI a zůstávají výhradně v tomto počítači."
            } else {
                "Your cookies are encrypted with Windows DPAPI and stay strictly on this PC."
            })
            .size(12)
            .color(TEXT_SECONDARY),
            rule::horizontal(1).style(theme::hairline_rule_style),
            text(if is_cs {
                "Obnovit nebo nahradit cookie:"
            } else {
                "Update or replace cookie header:"
            })
            .size(11)
            .color(TEXT_MUTED),
            cookie_field,
            row![
                button(
                    text(if is_cs { "Odhlásit se" } else { "Sign Out" })
                        .size(12)
                        .font(theme::font_semibold()),
                )
                .on_press(Message::SetPopover(ActivePopover::ConfirmSignOut))
                .style(destructive_btn_style)
                .padding([7, 16]),
                space::horizontal(),
                button(
                    text(if is_cs { "Uložit cookie" } else { "Save Cookie" })
                        .size(12)
                        .font(theme::font_medium()),
                )
                .on_press_maybe(has_cookie.then_some(Message::SaveManualCookie))
                .style(theme::pill_button_style(has_cookie, pal.accent))
                .padding([7, 16]),
            ]
            .align_y(Alignment::Center),
        ]
        .spacing(13)
        .width(Length::Fixed(470.0))
    } else {
        column![
            header,
            text(if is_cs {
                "Přihlaste se pro personalizovanou domovskou stránku, knihovnu, oblíbené skladby a playlisty. Cookies jsou šifrovány pomocí Windows DPAPI a zůstávají výhradně v tomto počítači."
            } else {
                "Sign in for personalized Home, Library, Liked Songs, and Playlists. Cookies are encrypted via Windows DPAPI and stay strictly on your PC."
            })
            .size(12)
            .color(TEXT_SECONDARY),
            button(
                row![
                    icons::user(15.0, on_accent),
                    text(if is_cs {
                        "Přihlásit se přes Google (WebView2)"
                    } else {
                        "Sign in with Google (WebView2 Popup)"
                    })
                    .size(13)
                    .font(theme::font_semibold())
                    .color(on_accent),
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
                    text(if is_cs {
                        "Importovat z YouTube Music Desktop App"
                    } else {
                        "Import from YouTube Music Desktop App"
                    })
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
            text(if is_cs {
                "Nebo vložte hlavičku Cookie (musí obsahovat SAPISID a SID):"
            } else {
                "Or paste Cookie header string (must contain SAPISID & SID):"
            })
            .size(11)
            .color(TEXT_MUTED),
            cookie_field,
            row![
                button(
                    text(if is_cs {
                        "Zůstat anonymní"
                    } else {
                        "Stay Anonymous"
                    })
                    .size(12)
                    .font(theme::font_medium())
                    .color(TEXT_SECONDARY),
                )
                .on_press(Message::SetPopover(ActivePopover::None))
                .style(theme::ghost_button_style)
                .padding([6, 12]),
                space::horizontal(),
                button(
                    text(if is_cs { "Uložit cookie" } else { "Save Cookie" })
                        .size(12)
                        .font(theme::font_medium()),
                )
                .on_press_maybe(has_cookie.then_some(Message::SaveManualCookie))
                .style(theme::pill_button_style(has_cookie, pal.accent))
                .padding([7, 16]),
            ]
            .align_y(Alignment::Center),
        ]
        .spacing(12)
        .width(Length::Fixed(470.0))
    };

    opaque(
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
    )
    .into()
}

fn create_local_playlist_card(app: &App) -> Element<'_, Message> {
    let pal = app.palette();
    let is_cs = app.settings.language == AppLanguage::Czech;
    let tr = i18n::tr(app.settings.language);
    let has_title = !app.new_playlist_title.trim().is_empty();

    let mut actions = row![
        space::horizontal(),
        button(
            text(tr.cancel)
                .size(12)
                .font(theme::font_medium())
                .color(TEXT_SECONDARY),
        )
        .on_press(Message::SetPopover(ActivePopover::None))
        .style(theme::ghost_button_style)
        .padding([6, 12]),
    ]
    .spacing(8)
    .align_y(Alignment::Center);

    if app.account.signed_in {
        actions = actions.push(
            button(
                text(if is_cs {
                    "Vytvořit na YT Music"
                } else {
                    "Create on YouTube Music"
                })
                .size(12)
                .font(theme::font_medium()),
            )
            .on_press_maybe(has_title.then_some(Message::CreateRemotePlaylistSubmit))
            .style(theme::secondary_button_style)
            .padding([6, 14]),
        );
    }

    actions = actions.push(
        button(
            text(if is_cs { "Vytvořit" } else { "Create" })
                .size(12)
                .font(theme::font_medium()),
        )
        .on_press_maybe(has_title.then_some(Message::CreateLocalPlaylistSubmit))
        .style(theme::pill_button_style(has_title, pal.accent))
        .padding([6, 18]),
    );

    opaque(
        container(
            column![
                row![
                    icons::plus(16.0, pal.accent),
                    text(if is_cs {
                        "Nový playlist"
                    } else {
                        "Create Playlist"
                    })
                    .size(16.5)
                    .font(theme::font_bold())
                    .color(TEXT_PRIMARY),
                    space::horizontal(),
                    modal_close_btn(Message::SetPopover(ActivePopover::None)),
                ]
                .spacing(8)
                .align_y(Alignment::Center),
                text(if is_cs {
                    "Lokální playlisty se ukládají offline pouze v tomto počítači."
                } else {
                    "Local playlists are stored offline on this PC."
                })
                .size(11.5)
                .color(TEXT_MUTED),
                text_input(
                    if is_cs { "Název playlistu…" } else { "Playlist name…" },
                    &app.new_playlist_title,
                )
                .on_input(Message::CreateLocalPlaylistTitleChanged)
                .on_submit_maybe(has_title.then_some(Message::CreateLocalPlaylistSubmit))
                .style(theme::search_input_style)
                .padding([8, 14])
                .size(13),
                actions,
            ]
            .spacing(12)
            .width(Length::Fixed(if app.account.signed_in { 440.0 } else { 370.0 })),
        )
        .style(theme::popover_style)
        .padding(20),
    )
    .into()
}

fn edit_local_playlist_card(app: &App) -> Element<'_, Message> {
    let pal = app.palette();
    let is_cs = app.settings.language == AppLanguage::Czech;
    let tr = i18n::tr(app.settings.language);
    let has_title = !app.edit_playlist_title.trim().is_empty();

    opaque(
        container(
            column![
                row![
                    icons::edit(16.0, pal.accent),
                    text(if is_cs {
                        "Upravit lokální playlist"
                    } else {
                        "Edit Local Playlist"
                    })
                    .size(16.5)
                    .font(theme::font_bold())
                    .color(TEXT_PRIMARY),
                    space::horizontal(),
                    modal_close_btn(Message::SetPopover(ActivePopover::None)),
                ]
                .spacing(8)
                .align_y(Alignment::Center),
                text_input(
                    if is_cs { "Název playlistu" } else { "Playlist title" },
                    &app.edit_playlist_title,
                )
                .on_input(Message::EditLocalPlaylistTitleChanged)
                .on_submit_maybe(has_title.then_some(Message::EditLocalPlaylistSubmit))
                .style(theme::search_input_style)
                .padding([8, 14])
                .size(13),
                text_input(
                    if is_cs { "Popis (volitelné)" } else { "Description (optional)" },
                    &app.edit_playlist_desc,
                )
                .on_input(Message::EditLocalPlaylistDescChanged)
                .on_submit_maybe(has_title.then_some(Message::EditLocalPlaylistSubmit))
                .style(theme::search_input_style)
                .padding([8, 14])
                .size(12.5),
                row![
                    space::horizontal(),
                    button(
                        text(tr.cancel)
                            .size(12)
                            .font(theme::font_medium())
                            .color(TEXT_SECONDARY),
                    )
                    .on_press(Message::SetPopover(ActivePopover::None))
                    .style(theme::ghost_button_style)
                    .padding([6, 12]),
                    button(
                        text(tr.save)
                            .size(12)
                            .font(theme::font_semibold()),
                    )
                    .on_press_maybe(has_title.then_some(Message::EditLocalPlaylistSubmit))
                    .style(theme::pill_button_style(has_title, pal.accent))
                    .padding([6, 18]),
                ]
                .spacing(8)
                .align_y(Alignment::Center),
            ]
            .spacing(12)
            .width(Length::Fixed(390.0)),
        )
        .style(theme::popover_style)
        .padding(20),
    )
    .into()
}

fn add_to_playlist_picker_card(app: &App) -> Element<'_, Message> {
    let pal = app.palette();
    let is_cs = app.settings.language == AppLanguage::Czech;
    let Some(track) = &app.add_to_playlist_track else {
        return opaque(
            container(
                column![
                    text(if is_cs { "Žádná skladba" } else { "No track selected" })
                        .size(14)
                        .color(TEXT_SECONDARY),
                    button(text("OK").size(12))
                        .on_press(Message::SetPopover(ActivePopover::None))
                        .style(theme::secondary_button_style)
                        .padding([6, 14]),
                ]
                .spacing(10),
            )
            .style(theme::popover_style)
            .padding(20),
        )
        .into();
    };

    let mut list = column![].spacing(4);

    if !app.local_playlists.is_empty() {
        list = list.push(
            text(if is_cs {
                "LOKÁLNÍ PLAYLISTY"
            } else {
                "LOCAL PLAYLISTS"
            })
            .size(10.5)
            .font(theme::font_semibold())
            .color(TEXT_MUTED),
        );
        for lp in &app.local_playlists {
            list = list.push(
                button(
                    row![
                        icons::music_note(14.0, TEXT_SECONDARY),
                        text(theme::truncate_ellipsis(&lp.title, 34))
                            .size(13)
                            .wrapping(text::Wrapping::None)
                            .font(theme::font_medium())
                            .color(TEXT_PRIMARY),
                        space::horizontal(),
                        icons::plus(13.0, pal.accent),
                    ]
                    .spacing(10)
                    .align_y(Alignment::Center),
                )
                .on_press(Message::AddTrackToLocalPlaylist {
                    playlist_id: lp.id.clone(),
                    track: track.clone(),
                })
                .style(theme::row_button_style(false))
                .padding([8, 10])
                .width(Length::Fill),
            );
        }
    }

    if app.account.signed_in && !app.remote_playlists.is_empty() {
        list = list.push(space::vertical().height(6)).push(
            text("YOUTUBE MUSIC")
                .size(10.5)
                .font(theme::font_semibold())
                .color(TEXT_MUTED),
        );
        for rp in app
            .remote_playlists
            .iter()
            .filter(|p| p.id != "LM" && p.id != "VLLM")
        {
            list = list.push(
                button(
                    row![
                        icons::music_note(14.0, pal.m3.primary),
                        text(theme::truncate_ellipsis(&rp.title, 34))
                            .size(13)
                            .wrapping(text::Wrapping::None)
                            .font(theme::font_medium())
                            .color(TEXT_PRIMARY),
                        space::horizontal(),
                        icons::plus(13.0, pal.accent),
                    ]
                    .spacing(10)
                    .align_y(Alignment::Center),
                )
                .on_press(Message::AddTrackToRemotePlaylist {
                    playlist_id: rp.id.clone(),
                    track: track.clone(),
                })
                .style(theme::row_button_style(false))
                .padding([8, 10])
                .width(Length::Fill),
            );
        }
    }

    if app.local_playlists.is_empty()
        && (!app.account.signed_in || app.remote_playlists.is_empty())
    {
        list = list.push(
            text(if is_cs {
                "Zatím nemáte žádné playlisty."
            } else {
                "No playlists yet."
            })
            .size(12.5)
            .color(TEXT_MUTED),
        );
    }

    opaque(
        container(
            column![
                row![
                    icons::plus_circle(16.0, pal.accent),
                    text(if is_cs {
                        "Přidat do playlistu"
                    } else {
                        "Add to Playlist"
                    })
                    .size(16.5)
                    .font(theme::font_bold())
                    .color(TEXT_PRIMARY),
                    space::horizontal(),
                    modal_close_btn(Message::SetPopover(ActivePopover::None)),
                ]
                .spacing(8)
                .align_y(Alignment::Center),
                text(theme::truncate_ellipsis(
                    &format!("{} — {}", track.title, track.artist_display()),
                    48,
                ))
                .size(11.5)
                .color(TEXT_SECONDARY),
                rule::horizontal(1).style(theme::hairline_rule_style),
                container(
                    smooth_v(
                        scrollable(list)
                            .style(theme::subtle_scrollable_style)
                            .direction(scrollable::Direction::Vertical(
                                scrollable::Scrollbar::new()
                                    .width(4)
                                    .scroller_width(4)
                                    .margin(2),
                            )),
                    ),
                )
                .max_height(320.0)
                .width(Length::Fill),
                rule::horizontal(1).style(theme::hairline_rule_style),
                button(
                    row![
                        icons::plus(14.0, pal.accent),
                        text(if is_cs {
                            "Vytvořit nový playlist"
                        } else {
                            "Create New Playlist"
                        })
                        .size(12.5)
                        .font(theme::font_semibold())
                        .color(TEXT_PRIMARY),
                    ]
                    .spacing(8)
                    .align_y(Alignment::Center),
                )
                .on_press(Message::SetPopover(ActivePopover::CreateLocalPlaylist))
                .style(theme::secondary_button_style)
                .padding([8, 12])
                .width(Length::Fill),
            ]
            .spacing(10)
            .width(Length::Fixed(390.0)),
        )
        .style(theme::popover_style)
        .padding(20),
    )
    .into()
}

fn command_palette_card(app: &App) -> Element<'_, Message> {
    let pal = app.palette();
    let is_cs = app.settings.language == AppLanguage::Czech;
    let tr = i18n::tr(app.settings.language);
    let items = app.command_palette_items();

    let mut list = column![].spacing(3);
    if items.is_empty() {
        list = list.push(
            container(
                text(tr.no_results_found)
                    .size(12.5)
                    .color(TEXT_MUTED),
            )
            .padding([16, 12])
            .width(Length::Fill)
            .align_x(Alignment::Center),
        );
    } else {
        for (idx, (label, hint, msg)) in items.into_iter().enumerate() {
            let selected = idx == app.command_palette_selected;
            list = list.push(
                button(
                    row![
                        text(theme::truncate_ellipsis(&label, 42))
                            .size(13)
                            .wrapping(text::Wrapping::None)
                            .font(if selected {
                                theme::font_semibold()
                            } else {
                                theme::font_medium()
                            })
                            .color(if selected {
                                pal.m3.on_primary_container
                            } else {
                                TEXT_PRIMARY
                            }),
                        space::horizontal(),
                        text(hint)
                            .size(11)
                            .font(theme::font_mono())
                            .color(TEXT_MUTED),
                    ]
                    .spacing(10)
                    .align_y(Alignment::Center),
                )
                .on_press(msg)
                .style(theme::m3_nav_button_style(selected, pal))
                .padding([8, 12])
                .width(Length::Fill),
            );
        }
    }

    opaque(
        container(
            column![
                row![
                    icons::command(16.0, pal.accent),
                    text(tr.command_palette)
                        .size(15.5)
                        .font(theme::font_bold())
                        .color(TEXT_PRIMARY),
                    space::horizontal(),
                    modal_close_btn(Message::SetPopover(ActivePopover::None)),
                ]
                .spacing(8)
                .align_y(Alignment::Center),
                text_input(
                    if is_cs {
                        "Zadejte příkaz, skladbu nebo stránku…"
                    } else {
                        "Type a command, route, or action…"
                    },
                    &app.command_palette_query,
                )
                .on_input(Message::CommandPaletteInputChanged)
                .on_submit(Message::CommandPaletteSubmit)
                .style(theme::search_input_style)
                .padding([9, 14])
                .size(13.5),
                container(
                    smooth_v(
                        scrollable(list)
                            .style(theme::subtle_scrollable_style)
                            .direction(scrollable::Direction::Vertical(
                                scrollable::Scrollbar::new()
                                    .width(4)
                                    .scroller_width(4)
                                    .margin(2),
                            )),
                    ),
                )
                .max_height(320.0)
                .width(Length::Fill),
                rule::horizontal(1).style(theme::hairline_rule_style),
                text(if is_cs {
                    "↑↓ Pohyb  •  Enter Spustit  •  Esc Zavřít"
                } else {
                    "↑↓ Navigate  •  Enter Run  •  Esc Close"
                })
                .size(11)
                .font(theme::font_mono())
                .color(TEXT_MUTED),
            ]
            .spacing(10)
            .width(Length::Fixed(520.0)),
        )
        .style(theme::popover_style)
        .padding(18),
    )
    .into()
}

fn shortcuts_card(app: &App) -> Element<'_, Message> {
    let pal = app.palette();
    let is_cs = app.settings.language == AppLanguage::Czech;
    let tr = i18n::tr(app.settings.language);

    let key_row = |keys: &'static str, desc: &'static str| {
        row![
            container(
                text(keys)
                    .size(11.0)
                    .font(theme::font_mono())
                    .color(TEXT_PRIMARY),
            )
            .padding([3, 7])
            .style(|_| container::Style {
                background: Some(Background::Color(Color::from_rgba(1.0, 1.0, 1.0, 0.08))),
                border: Border {
                    color: Color::from_rgba(1.0, 1.0, 1.0, 0.14),
                    width: 1.0,
                    radius: Radius::from(5.0),
                },
                ..Default::default()
            }),
            space::horizontal(),
            text(desc).size(12).color(TEXT_SECONDARY),
        ]
        .spacing(10)
        .align_y(Alignment::Center)
    };

    let left_col = column![
        text(if is_cs { "V aplikaci" } else { "In-App" })
            .size(11)
            .font(theme::font_semibold())
            .color(pal.accent),
        key_row("Ctrl+K", if is_cs { "Paleta příkazů" } else { "Command palette" }),
        key_row("Ctrl+F", if is_cs { "Hledat" } else { "Focus search" }),
        key_row("Space", if is_cs { "Přehrát / pauza" } else { "Play / pause" }),
        key_row("← / →", if is_cs { "Posun ±5 s" } else { "Seek ±5s" }),
        key_row("↑ / ↓", if is_cs { "Hlasitost" } else { "Volume" }),
        key_row("M", if is_cs { "Ztlumit" } else { "Mute" }),
        key_row("L", if is_cs { "Oblíbená skladba" } else { "Like track" }),
        key_row("F11", if is_cs { "Zen režim" } else { "Zen theater" }),
        key_row("Esc", if is_cs { "Zavřít okno / panel" } else { "Dismiss overlay" }),
    ]
    .spacing(8)
    .width(Length::FillPortion(1));

    let right_col = column![
        text(if is_cs { "Globální zkratky" } else { "Global Hotkeys" })
            .size(11)
            .font(theme::font_semibold())
            .color(pal.accent),
        key_row("Ctrl+Alt+P", if is_cs { "Přehrát / pauza" } else { "Play / pause" }),
        key_row("Ctrl+Alt+N", if is_cs { "Další skladba" } else { "Next track" }),
        key_row("Ctrl+Alt+B", if is_cs { "Předchozí skladba" } else { "Previous track" }),
        key_row("Ctrl+Alt+M", if is_cs { "Mini přehrávač" } else { "Mini player" }),
        key_row("Ctrl+Alt+L", if is_cs { "Oblíbená skladba" } else { "Like track" }),
    ]
    .spacing(8)
    .width(Length::FillPortion(1));

    let mut body = column![
        row![
            icons::keyboard(17.0, pal.accent),
            text(tr.shortcuts_title)
                .size(16.5)
                .font(theme::font_bold())
                .color(TEXT_PRIMARY),
            space::horizontal(),
            modal_close_btn(Message::SetPopover(ActivePopover::None)),
        ]
        .spacing(8)
        .align_y(Alignment::Center),
        rule::horizontal(1).style(theme::hairline_rule_style),
        row![left_col, right_col].spacing(24),
    ]
    .spacing(12)
    .width(Length::Fixed(560.0));

    if !app.hotkey_conflicts.is_empty() {
        body = body.push(
            container(
                row![
                    icons::warning(14.0, theme::STATUS_WARNING),
                    text(format!(
                        "{}: {}",
                        if is_cs {
                            "Obsazené globální zkratky"
                        } else {
                            "Conflicting global hotkeys"
                        },
                        app.hotkey_conflicts.join(", ")
                    ))
                    .size(11.5)
                    .color(theme::STATUS_WARNING),
                ]
                .spacing(8)
                .align_y(Alignment::Center),
            )
            .padding([8, 12])
            .width(Length::Fill)
            .style(|_| container::Style {
                background: Some(Background::Color(Color::from_rgba(
                    theme::STATUS_WARNING.r,
                    theme::STATUS_WARNING.g,
                    theme::STATUS_WARNING.b,
                    0.12,
                ))),
                border: Border {
                    color: Color::from_rgba(
                        theme::STATUS_WARNING.r,
                        theme::STATUS_WARNING.g,
                        theme::STATUS_WARNING.b,
                        0.32,
                    ),
                    width: 1.0,
                    radius: Radius::from(theme::RAD_SM),
                },
                ..Default::default()
            }),
        );
    }

    opaque(container(body).style(theme::popover_style).padding(20)).into()
}

fn confirm_modal_card<'a>(
    app: &'a App,
    title: &'a str,
    body_text: String,
    confirm_msg: Message,
) -> Element<'a, Message> {
    let tr = i18n::tr(app.settings.language);
    opaque(
        container(
            column![
                row![
                    icons::warning(18.0, theme::STATUS_ERROR),
                    text(title)
                        .size(16.0)
                        .font(theme::font_bold())
                        .color(TEXT_PRIMARY),
                    space::horizontal(),
                    modal_close_btn(Message::SetPopover(ActivePopover::None)),
                ]
                .spacing(10)
                .align_y(Alignment::Center),
                text(body_text).size(13).color(TEXT_SECONDARY),
                row![
                    space::horizontal(),
                    button(
                        text(tr.cancel)
                            .size(12.5)
                            .font(theme::font_medium())
                            .color(TEXT_SECONDARY),
                    )
                    .on_press(Message::SetPopover(ActivePopover::None))
                    .style(theme::ghost_button_style)
                    .padding([7, 14]),
                    button(
                        text(tr.confirm)
                            .size(12.5)
                            .font(theme::font_semibold()),
                    )
                    .on_press(confirm_msg)
                    .style(destructive_btn_style)
                    .padding([7, 18]),
                ]
                .spacing(8)
                .align_y(Alignment::Center),
            ]
            .spacing(14)
            .width(Length::Fixed(400.0)),
        )
        .style(theme::popover_style)
        .padding(22),
    )
    .into()
}

fn ffmpeg_missing_card(app: &App) -> Element<'_, Message> {
    let pal = app.palette();
    let is_cs = app.settings.language == AppLanguage::Czech;
    let tr = i18n::tr(app.settings.language);
    let dismiss = Message::SetPopover(ActivePopover::None);

    let body: Element<'_, Message> = if app.ffmpeg_downloading {
        let (frac, label) = app
            .ffmpeg_progress
            .as_ref()
            .map(|p| (p.progress_fraction(), p.status_label()))
            .unwrap_or((
                0.0,
                if is_cs {
                    "Zahajuji stahování…".to_string()
                } else {
                    "Starting download…".to_string()
                },
            ));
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
                            border: Border {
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
            border: Border {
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
            text(if is_cs {
                "Zdroj: gyan.dev (ověřeno kontrolním součtem SHA-256). Přehrávání videa začne automaticky po dokončení."
            } else {
                "Source: gyan.dev (SHA-256 verified). Video playback will start automatically when ready."
            })
            .size(11.5)
            .color(TEXT_MUTED),
            row![
                space::horizontal(),
                button(
                    text(tr.cancel_download)
                        .size(12)
                        .font(theme::font_medium()),
                )
                .on_press(Message::CancelFfmpegDownload)
                .style(destructive_btn_style)
                .padding([6, 14]),
            ],
        ]
        .spacing(10)
        .into()
    } else {
        let mut col = column![
            text(if is_cs {
                "Přehrávání videa vyžaduje FFmpeg pro lokální dekódování snímků. Chcete jej stáhnout automaticky do složky dat aplikace (~80 MB, jednorázově)?"
            } else {
                "Video playback needs FFmpeg to decode music video frames locally. Download it automatically to RustyYTMusic's app data folder (~80 MB, one-time)?"
            })
            .size(12.5)
            .color(TEXT_SECONDARY),
            text(if is_cs {
                "Stahuje se přes HTTPS z gyan.dev s kontrolou SHA-256."
            } else {
                "Downloaded over HTTPS from gyan.dev with SHA-256 verification."
            })
            .size(11.0)
            .color(TEXT_MUTED),
        ]
        .spacing(10);

        if let Some(err) = &app.ffmpeg_error {
            col = col.push(
                container(
                    text(if is_cs {
                        format!("Stahování selhalo: {err}")
                    } else {
                        format!("Download failed: {err}")
                    })
                    .size(11.5)
                    .color(Color::from_rgb(1.0, 0.55, 0.55)),
                )
                .width(Length::Fill)
                .padding([8, 12])
                .style(|_| container::Style {
                    background: Some(Background::Color(Color::from_rgba(0.9, 0.25, 0.25, 0.14))),
                    border: Border {
                        radius: 8.0.into(),
                        width: 1.0,
                        color: Color::from_rgba(1.0, 0.4, 0.4, 0.28),
                    },
                    ..Default::default()
                }),
            );
        }

        let primary_label = if app.ffmpeg_error.is_some() {
            if is_cs { "Zkusit znovu" } else { "Retry Download" }
        } else if is_cs {
            "Stáhnout FFmpeg"
        } else {
            "Download FFmpeg"
        };

        col = col.push(
            row![
                button(
                    text(if is_cs {
                        "Už se neptat (jen zvuk)"
                    } else {
                        "Don't ask again (audio only)"
                    })
                    .size(11.5)
                    .font(theme::font_medium())
                    .color(TEXT_MUTED),
                )
                .on_press(Message::SetVideoAudioOnly(true))
                .style(theme::ghost_button_style)
                .padding([6, 8]),
                space::horizontal(),
                button(
                    text(if is_cs { "Jen zvuk" } else { "Audio Only" })
                        .size(12)
                        .font(theme::font_medium())
                        .color(TEXT_SECONDARY),
                )
                .on_press(Message::DismissFfmpegPrompt)
                .style(theme::ghost_button_style)
                .padding([7, 12]),
                button(
                    text(primary_label)
                        .size(12)
                        .font(theme::font_semibold())
                        .color(theme::on_color(pal.accent)),
                )
                .on_press(Message::StartFfmpegDownload)
                .style(theme::pill_button_style(true, pal.accent))
                .padding([7, 16]),
            ]
            .spacing(6)
            .align_y(Alignment::Center),
        );

        col.into()
    };

    opaque(
        container(
            column![
                row![
                    icons::download(18.0, pal.accent),
                    text(if is_cs {
                        "Pro video je potřeba FFmpeg"
                    } else {
                        "FFmpeg Required for Video"
                    })
                    .size(16.5)
                    .font(theme::font_bold())
                    .color(TEXT_PRIMARY),
                    space::horizontal(),
                    modal_close_btn(dismiss),
                ]
                .spacing(9)
                .align_y(Alignment::Center),
                body,
            ]
            .spacing(14)
            .width(Length::Fixed(460.0)),
        )
        .style(theme::popover_style)
        .padding(22),
    )
    .into()
}
