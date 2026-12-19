use crate::app::App;
use crate::icons;
use crate::message::Message;
use crate::theme::{self, TEXT_MUTED, TEXT_PRIMARY, TEXT_SECONDARY};
use crate::widgets::SeekBar;
use iced::border::Radius;
use iced::gradient::Linear;
use iced::widget::{button, column, container, image, mouse_area, row, space, text};
use iced::{Alignment, Background, Border, Color, ContentFit, Element, Gradient, Length, Radians, window};
use rytm_audio::PlaybackState;
use rytm_core::LikeStatus;

/// Compact always-on-top floating Mini-Player window with rounded artwork, crisp SVG controls,
/// ambient gradient backdrop, progress bar, and 2-line live synced lyrics.
pub fn view<'a>(app: &'a App, mini_id: window::Id) -> Element<'a, Message> {
    let pal = app.palette();
    let c1 = Color::from_rgb(
        (pal.ambient.r * 0.45).clamp(0.06, 0.24),
        (pal.ambient.g * 0.45).clamp(0.06, 0.22),
        (pal.ambient.b * 0.45).clamp(0.08, 0.26),
    );
    let c2 = Color::from_rgb(0.05, 0.05, 0.06);

    let (title, artist, liked, thumb_el): (String, String, bool, Element<'_, Message>) =
        if let Some(track) = &app.queue.current {
            let thumb: Element<'_, Message> = track
                .thumbnail_url
                .as_ref()
                .and_then(|u| app.art_cache.get(u))
                .map(|h| {
                    image(h.clone())
                        .width(68)
                        .height(68)
                        .border_radius(8.0)
                        .content_fit(ContentFit::Cover)
                        .into()
                })
                .unwrap_or_else(|| {
                    container(icons::music_note(22.0, TEXT_MUTED))
                        .width(68)
                        .height(68)
                        .align_x(Alignment::Center)
                        .align_y(Alignment::Center)
                        .style(theme::art_placeholder_style)
                        .into()
                });
            (
                track.title.clone(),
                track.artist_display(),
                track.like_status == LikeStatus::Liked,
                thumb,
            )
        } else {
            (
                "Rusty YouTube Music".into(),
                "Ready to play".into(),
                false,
                container(icons::music_note(22.0, TEXT_MUTED))
                    .width(68)
                    .height(68)
                    .align_x(Alignment::Center)
                    .align_y(Alignment::Center)
                    .style(theme::art_placeholder_style)
                    .into(),
            )
        };

    let (cur_lyric, next_lyric) = app.current_two_lyric_lines();

    let play_icon = if app.playback_state == PlaybackState::Playing {
        icons::pause(14.0, TEXT_PRIMARY)
    } else {
        icons::play(14.0, TEXT_PRIMARY)
    };

    let mut controls = row![
        button(
            container(icons::skip_back(13.0, TEXT_PRIMARY))
                .width(26)
                .height(26)
                .align_x(Alignment::Center)
                .align_y(Alignment::Center),
        )
        .on_press(Message::PrevTrack)
        .style(theme::ghost_button_style)
        .padding(0),
        button(
            container(play_icon)
                .width(Length::Fill)
                .height(Length::Fill)
                .align_x(Alignment::Center)
                .align_y(Alignment::Center),
        )
        .on_press(Message::TogglePlayPause)
        .style(theme::play_circle_button_style(pal.accent))
        .width(30)
        .height(30)
        .padding(0),
        button(
            container(icons::skip_forward(13.0, TEXT_PRIMARY))
                .width(26)
                .height(26)
                .align_x(Alignment::Center)
                .align_y(Alignment::Center),
        )
        .on_press(Message::NextTrack)
        .style(theme::ghost_button_style)
        .padding(0),
    ]
    .spacing(6)
    .align_y(Alignment::Center);

    if let Some(track) = &app.queue.current {
        controls = controls.push(
            button(
                container(if liked {
                    icons::heart_filled(14.0, pal.accent)
                } else {
                    icons::heart(14.0, TEXT_SECONDARY)
                })
                .width(26)
                .height(26)
                .align_x(Alignment::Center)
                .align_y(Alignment::Center),
            )
            .on_press(Message::ToggleLike(track.clone()))
            .style(theme::ghost_button_style)
            .padding(0),
        );
    }

    let close_btn = button(
        container(icons::close(11.0, TEXT_SECONDARY))
            .width(24)
            .height(24)
            .align_x(Alignment::Center)
            .align_y(Alignment::Center),
    )
    .on_press(Message::CloseMiniPlayer)
    .style(theme::ghost_button_style)
    .padding(0);

    let top_row = row![
        thumb_el,
        column![
            row![
                mouse_area(
                    column![
                        text(title).size(13).color(TEXT_PRIMARY),
                        text(artist).size(11).color(TEXT_SECONDARY),
                    ]
                    .spacing(1)
                    .width(Length::Fill),
                )
                .on_press(Message::DragWindow(mini_id)),
                close_btn,
            ]
            .align_y(Alignment::Start),
            controls,
        ]
        .spacing(7)
        .width(Length::Fill),
    ]
    .spacing(12)
    .align_y(Alignment::Center);

    let progress = (app.position_ms as f32 / app.duration_ms.max(1) as f32).clamp(0.0, 1.0);

    let lyrics_strip = column![
        text(cur_lyric).size(12).color(TEXT_PRIMARY),
        text(next_lyric).size(11).color(TEXT_SECONDARY),
    ]
    .spacing(2);

    container(
        column![
            top_row,
            SeekBar::new(progress, pal.accent, 10.0, Message::SeekRatio).view(),
            lyrics_strip,
            space::vertical(),
        ]
        .spacing(7),
    )
    .padding(12)
    .width(Length::Fill)
    .height(Length::Fill)
    .style(move |_| container::Style {
        background: Some(Background::Gradient(Gradient::Linear(
            Linear::new(Radians(std::f32::consts::FRAC_PI_4 * 1.4))
                .add_stop(0.0, c1)
                .add_stop(1.0, c2),
        ))),
        border: Border {
            color: Color::from_rgba(1.0, 1.0, 1.0, 0.14),
            width: 1.0,
            radius: Radius::from(12.0),
        },
        ..Default::default()
    })
    .into()
}
