use iced::widget::{svg, Svg};
use iced::{Color, Theme};

fn icon_svg<'a>(raw: &'static [u8], size: f32, color: Color) -> Svg<'a, Theme> {
    svg(svg::Handle::from_memory(raw))
        .width(size)
        .height(size)
        .content_fit(iced::ContentFit::Contain)
        .style(move |_, _| svg::Style { color: Some(color) })
}

pub fn play<'a>(size: f32, color: Color) -> Svg<'a, Theme> {
    icon_svg(
        br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="currentColor"><path d="M8.2 4.8v14.4c0 .8.9 1.3 1.6.9l10.8-7.2c.6-.4.6-1.4 0-1.8L9.8 3.9c-.7-.4-1.6.1-1.6.9z"/></svg>"#,
        size,
        color,
    )
}

pub fn pause<'a>(size: f32, color: Color) -> Svg<'a, Theme> {
    icon_svg(
        br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="currentColor"><rect x="6" y="4" width="4.5" height="16" rx="1.4"/><rect x="13.5" y="4" width="4.5" height="16" rx="1.4"/></svg>"#,
        size,
        color,
    )
}

pub fn skip_back<'a>(size: f32, color: Color) -> Svg<'a, Theme> {
    icon_svg(
        br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="currentColor"><rect x="5" y="5" width="2.4" height="14" rx="1"/><path d="M18.6 5.6 9.5 11.2c-.6.4-.6 1.2 0 1.6l9.1 5.6c.7.4 1.5-.1 1.5-.9V6.5c0-.8-.8-1.3-1.5-.9z"/></svg>"#,
        size,
        color,
    )
}

pub fn skip_forward<'a>(size: f32, color: Color) -> Svg<'a, Theme> {
    icon_svg(
        br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="currentColor"><rect x="16.6" y="5" width="2.4" height="14" rx="1"/><path d="M5.4 5.6 14.5 11.2c.6.4.6 1.2 0 1.6l-9.1 5.6c-.7.4-1.5-.1-1.5-.9V6.5c0-.8.8-1.3 1.5-.9z"/></svg>"#,
        size,
        color,
    )
}

pub fn shuffle<'a>(size: f32, color: Color) -> Svg<'a, Theme> {
    icon_svg(
        br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><polyline points="16 3 21 3 21 8"/><line x1="4" y1="20" x2="21" y2="3"/><polyline points="21 16 21 21 16 21"/><line x1="15" y1="15" x2="21" y2="21"/><line x1="4" y1="4" x2="9" y2="9"/></svg>"#,
        size,
        color,
    )
}

pub fn repeat<'a>(size: f32, color: Color) -> Svg<'a, Theme> {
    icon_svg(
        br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><polyline points="16.5 3 20 6 16.5 9"/><path d="M4 11V9a3 3 0 0 1 3-3h13"/><polyline points="7.5 21 4 18 7.5 15"/><path d="M20 13v2a3 3 0 0 1-3 3H4"/></svg>"#,
        size,
        color,
    )
}

pub fn repeat_one<'a>(size: f32, color: Color) -> Svg<'a, Theme> {
    icon_svg(
        br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><polyline points="16.5 3 20 6 16.5 9"/><path d="M4 11V9a3 3 0 0 1 3-3h13"/><polyline points="7.5 21 4 18 7.5 15"/><path d="M20 13v2a3 3 0 0 1-3 3H4"/><path d="M11 10.5l1.5-1V14.5"/><line x1="11" y1="14.5" x2="14" y2="14.5"/></svg>"#,
        size,
        color,
    )
}

pub fn heart<'a>(size: f32, color: Color) -> Svg<'a, Theme> {
    icon_svg(
        br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M20.84 4.61a5.5 5.5 0 0 0-7.78 0L12 5.67l-1.06-1.06a5.5 5.5 0 0 0-7.78 7.78L12 21.23l8.84-8.84a5.5 5.5 0 0 0 0-7.78z"/></svg>"#,
        size,
        color,
    )
}

pub fn heart_filled<'a>(size: f32, color: Color) -> Svg<'a, Theme> {
    icon_svg(
        br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="currentColor"><path d="M20.84 4.61a5.5 5.5 0 0 0-7.78 0L12 5.67l-1.06-1.06a5.5 5.5 0 0 0-7.78 7.78L12 21.23l8.84-8.84a5.5 5.5 0 0 0 0-7.78z"/></svg>"#,
        size,
        color,
    )
}

pub fn home<'a>(size: f32, color: Color) -> Svg<'a, Theme> {
    icon_svg(
        br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M3 10.5 12 3l9 7.5V20a1 1 0 0 1-1 1h-5.5v-6.5h-5V21H4a1 1 0 0 1-1-1z"/></svg>"#,
        size,
        color,
    )
}

pub fn compass<'a>(size: f32, color: Color) -> Svg<'a, Theme> {
    icon_svg(
        br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><circle cx="12" cy="12" r="9.5"/><polygon points="16.2 7.8 14.1 14.1 7.8 16.2 9.9 9.9 16.2 7.8"/></svg>"#,
        size,
        color,
    )
}

pub fn library<'a>(size: f32, color: Color) -> Svg<'a, Theme> {
    icon_svg(
        br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M4 19V5"/><path d="M8.5 19V5"/><path d="M13 19V5"/><path d="M16.8 6.2l3.4 12.6"/></svg>"#,
        size,
        color,
    )
}

pub fn mic<'a>(size: f32, color: Color) -> Svg<'a, Theme> {
    icon_svg(
        br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><rect x="9" y="2.5" width="6" height="11" rx="3"/><path d="M5 10.5a7 7 0 0 0 14 0"/><line x1="12" y1="17.5" x2="12" y2="21.5"/><line x1="8.5" y1="21.5" x2="15.5" y2="21.5"/></svg>"#,
        size,
        color,
    )
}

pub fn queue<'a>(size: f32, color: Color) -> Svg<'a, Theme> {
    icon_svg(
        br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><line x1="4" y1="6" x2="20" y2="6"/><line x1="4" y1="12" x2="15" y2="12"/><line x1="4" y1="18" x2="11" y2="18"/><polygon points="16 14 21 17 16 20 16 14" fill="currentColor" stroke="none"/></svg>"#,
        size,
        color,
    )
}

pub fn volume_high<'a>(size: f32, color: Color) -> Svg<'a, Theme> {
    icon_svg(
        br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><polygon points="11 5 6 9 2 9 2 15 6 15 11 19 11 5"/><path d="M15.5 8.5a5 5 0 0 1 0 7"/><path d="M18.8 5.2a9.5 9.5 0 0 1 0 13.6"/></svg>"#,
        size,
        color,
    )
}

pub fn volume_low<'a>(size: f32, color: Color) -> Svg<'a, Theme> {
    icon_svg(
        br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><polygon points="11 5 6 9 2 9 2 15 6 15 11 19 11 5"/><path d="M15.5 8.5a5 5 0 0 1 0 7"/></svg>"#,
        size,
        color,
    )
}

pub fn volume_mute<'a>(size: f32, color: Color) -> Svg<'a, Theme> {
    icon_svg(
        br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><polygon points="11 5 6 9 2 9 2 15 6 15 11 19 11 5"/><line x1="22" y1="9" x2="16" y2="15"/><line x1="16" y1="9" x2="22" y2="15"/></svg>"#,
        size,
        color,
    )
}

pub fn search<'a>(size: f32, color: Color) -> Svg<'a, Theme> {
    icon_svg(
        br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><circle cx="11" cy="11" r="7.5"/><line x1="20.5" y1="20.5" x2="16.5" y2="16.5"/></svg>"#,
        size,
        color,
    )
}

pub fn settings<'a>(size: f32, color: Color) -> Svg<'a, Theme> {
    icon_svg(
        br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><g transform="translate(1.2 1.2) scale(0.9)"><circle cx="12" cy="12" r="3"/><path d="M19.4 15a1.65 1.65 0 0 0 .33 1.82l.06.06a2 2 0 1 1-2.83 2.83l-.06-.06a1.65 1.65 0 0 0-1.82-.33 1.65 1.65 0 0 0-1 1.51V21a2 2 0 1 1-4 0v-.09a1.65 1.65 0 0 0-1-1.51 1.65 1.65 0 0 0-1.82.33l-.06.06a2 2 0 1 1-2.83-2.83l.06-.06a1.65 1.65 0 0 0 .33-1.82 1.65 1.65 0 0 0-1.51-1H3a2 2 0 1 1 0-4h.09a1.65 1.65 0 0 0 1.51-1 1.65 1.65 0 0 0-.33-1.82l-.06-.06a2 2 0 1 1 2.83-2.83l.06.06a1.65 1.65 0 0 0 1.82.33H9a1.65 1.65 0 0 0 1-1.51V3a2 2 0 1 1 4 0v.09a1.65 1.65 0 0 0 1 1.51 1.65 1.65 0 0 0 1.82-.33l.06-.06a2 2 0 1 1 2.83 2.83l-.06.06a1.65 1.65 0 0 0-.33 1.82V9c.26.6.77 1.02 1.51 1H21a2 2 0 1 1 0 4h-.09a1.65 1.65 0 0 0-1.51 1z"/></g></svg>"#,
        size,
        color,
    )
}

pub fn sliders<'a>(size: f32, color: Color) -> Svg<'a, Theme> {
    icon_svg(
        br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round"><line x1="5" y1="20" x2="5" y2="14"/><line x1="5" y1="10" x2="5" y2="4"/><line x1="12" y1="20" x2="12" y2="12"/><line x1="12" y1="8" x2="12" y2="4"/><line x1="19" y1="20" x2="19" y2="15"/><line x1="19" y1="11" x2="19" y2="4"/><line x1="2.5" y1="14" x2="7.5" y2="14"/><line x1="9.5" y1="8" x2="14.5" y2="8"/><line x1="16.5" y1="15" x2="21.5" y2="15"/></svg>"#,
        size,
        color,
    )
}

pub fn moon<'a>(size: f32, color: Color) -> Svg<'a, Theme> {
    icon_svg(
        br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M21 12.79A9 9 0 1 1 11.21 3 7 7 0 0 0 21 12.79z"/></svg>"#,
        size,
        color,
    )
}

pub fn mini_player<'a>(size: f32, color: Color) -> Svg<'a, Theme> {
    icon_svg(
        br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><rect x="2.5" y="4.5" width="19" height="15" rx="2.5"/><rect x="11.5" y="10.5" width="7" height="6" rx="1" fill="currentColor" stroke="none"/></svg>"#,
        size,
        color,
    )
}

pub fn download<'a>(size: f32, color: Color) -> Svg<'a, Theme> {
    icon_svg(
        br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M21 15v4a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2v-4"/><polyline points="7 10 12 15 17 10"/><line x1="12" y1="15" x2="12" y2="3"/></svg>"#,
        size,
        color,
    )
}

pub fn check<'a>(size: f32, color: Color) -> Svg<'a, Theme> {
    icon_svg(
        br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.5" stroke-linecap="round" stroke-linejoin="round"><polyline points="20 6 9 17 4 12"/></svg>"#,
        size,
        color,
    )
}

pub fn pin<'a>(size: f32, color: Color) -> Svg<'a, Theme> {
    icon_svg(
        br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><line x1="12" y1="17" x2="12" y2="22"/><path d="M5 17h14v-1.76a2 2 0 0 0-1.11-1.79l-1.78-.9A2 2 0 0 1 15 10.76V6h1a2 2 0 0 0 0-4H8a2 2 0 0 0 0 4h1v4.76a2 2 0 0 1-1.11 1.79l-1.78.9A2 2 0 0 0 5 15.24Z"/></svg>"#,
        size,
        color,
    )
}

pub fn plus<'a>(size: f32, color: Color) -> Svg<'a, Theme> {
    icon_svg(
        br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.2" stroke-linecap="round"><line x1="12" y1="5" x2="12" y2="19"/><line x1="5" y1="12" x2="19" y2="12"/></svg>"#,
        size,
        color,
    )
}

pub fn more<'a>(size: f32, color: Color) -> Svg<'a, Theme> {
    icon_svg(
        br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="currentColor"><circle cx="5.5" cy="12" r="1.8"/><circle cx="12" cy="12" r="1.8"/><circle cx="18.5" cy="12" r="1.8"/></svg>"#,
        size,
        color,
    )
}

pub fn chevron_left<'a>(size: f32, color: Color) -> Svg<'a, Theme> {
    icon_svg(
        br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.2" stroke-linecap="round" stroke-linejoin="round"><polyline points="15 18 9 12 15 6"/></svg>"#,
        size,
        color,
    )
}

pub fn chevron_right<'a>(size: f32, color: Color) -> Svg<'a, Theme> {
    icon_svg(
        br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.2" stroke-linecap="round" stroke-linejoin="round"><polyline points="9 18 15 12 9 6"/></svg>"#,
        size,
        color,
    )
}

pub fn close<'a>(size: f32, color: Color) -> Svg<'a, Theme> {
    icon_svg(
        br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round"><line x1="18" y1="6" x2="6" y2="18"/><line x1="6" y1="6" x2="18" y2="18"/></svg>"#,
        size,
        color,
    )
}

pub fn win_minimize<'a>(size: f32, color: Color) -> Svg<'a, Theme> {
    icon_svg(
        br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round"><line x1="5" y1="12" x2="19" y2="12"/></svg>"#,
        size,
        color,
    )
}

pub fn win_maximize<'a>(size: f32, color: Color) -> Svg<'a, Theme> {
    icon_svg(
        br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linejoin="round"><rect x="5.5" y="5.5" width="13" height="13" rx="1.8"/></svg>"#,
        size,
        color,
    )
}

pub fn trash<'a>(size: f32, color: Color) -> Svg<'a, Theme> {
    icon_svg(
        br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><polyline points="3 6 5 6 21 6"/><path d="M19 6l-1 14a2 2 0 0 1-2 2H8a2 2 0 0 1-2-2L5 6"/><path d="M10 11v6"/><path d="M14 11v6"/></svg>"#,
        size,
        color,
    )
}

pub fn music_note<'a>(size: f32, color: Color) -> Svg<'a, Theme> {
    icon_svg(
        br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M9 18V5l12-2v13"/><circle cx="6" cy="18" r="3"/><circle cx="18" cy="16" r="3"/></svg>"#,
        size,
        color,
    )
}

pub fn radio<'a>(size: f32, color: Color) -> Svg<'a, Theme> {
    icon_svg(
        br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round"><circle cx="12" cy="12" r="2.2" fill="currentColor"/><path d="M16.24 7.76a6 6 0 0 1 0 8.49"/><path d="M7.76 16.24a6 6 0 0 1 0-8.49"/><path d="M19.07 4.93a10 10 0 0 1 0 14.14"/><path d="M4.93 19.07a10 10 0 0 1 0-14.14"/></svg>"#,
        size,
        color,
    )
}

pub fn arrow_up<'a>(size: f32, color: Color) -> Svg<'a, Theme> {
    icon_svg(
        br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.2" stroke-linecap="round" stroke-linejoin="round"><polyline points="18 15 12 9 6 15"/></svg>"#,
        size,
        color,
    )
}

pub fn arrow_down<'a>(size: f32, color: Color) -> Svg<'a, Theme> {
    icon_svg(
        br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.2" stroke-linecap="round" stroke-linejoin="round"><polyline points="6 9 12 15 18 9"/></svg>"#,
        size,
        color,
    )
}

pub fn link<'a>(size: f32, color: Color) -> Svg<'a, Theme> {
    icon_svg(
        br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M10 13a5 5 0 0 0 7.54.54l3-3a5 5 0 0 0-7.07-7.07l-1.72 1.71"/><path d="M14 11a5 5 0 0 0-7.54-.54l-3 3a5 5 0 0 0 7.07 7.07l1.71-1.71"/></svg>"#,
        size,
        color,
    )
}

pub fn user<'a>(size: f32, color: Color) -> Svg<'a, Theme> {
    icon_svg(
        br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M20 21v-2a4 4 0 0 0-4-4H8a4 4 0 0 0-4 4v2"/><circle cx="12" cy="7" r="4"/></svg>"#,
        size,
        color,
    )
}

pub fn disc<'a>(size: f32, color: Color) -> Svg<'a, Theme> {
    icon_svg(
        br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2"><circle cx="12" cy="12" r="9.5"/><circle cx="12" cy="12" r="2.8"/></svg>"#,
        size,
        color,
    )
}

#[allow(dead_code)]
pub fn expand<'a>(size: f32, color: Color) -> Svg<'a, Theme> {
    icon_svg(
        br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><polyline points="15 3 21 3 21 9"/><polyline points="9 21 3 21 3 15"/><line x1="21" y1="3" x2="14" y2="10"/><line x1="3" y1="21" x2="10" y2="14"/></svg>"#,
        size,
        color,
    )
}

pub fn sidebar_toggle<'a>(size: f32, color: Color) -> Svg<'a, Theme> {
    icon_svg(
        br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><rect x="3" y="4" width="18" height="16" rx="2.5"/><line x1="9" y1="4" x2="9" y2="20"/></svg>"#,
        size,
        color,
    )
}

pub fn clock<'a>(size: f32, color: Color) -> Svg<'a, Theme> {
    icon_svg(
        br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><circle cx="12" cy="12" r="9.5"/><polyline points="12 7 12 12 15.5 14"/></svg>"#,
        size,
        color,
    )
}

pub fn bar_chart<'a>(size: f32, color: Color) -> Svg<'a, Theme> {
    icon_svg(
        br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><line x1="6" y1="20" x2="6" y2="14"/><line x1="12" y1="20" x2="12" y2="4"/><line x1="18" y1="20" x2="18" y2="10"/></svg>"#,
        size,
        color,
    )
}

pub fn shrink<'a>(size: f32, color: Color) -> Svg<'a, Theme> {
    icon_svg(
        br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><polyline points="4 14 10 14 10 20"/><polyline points="20 10 14 10 14 4"/><line x1="14" y1="10" x2="21" y2="3"/><line x1="3" y1="21" x2="10" y2="14"/></svg>"#,
        size,
        color,
    )
}

pub fn grid_icon<'a>(size: f32, color: Color) -> Svg<'a, Theme> {
    icon_svg(
        br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><rect x="3" y="3" width="7" height="7" rx="1.5"/><rect x="14" y="3" width="7" height="7" rx="1.5"/><rect x="3" y="14" width="7" height="7" rx="1.5"/><rect x="14" y="14" width="7" height="7" rx="1.5"/></svg>"#,
        size,
        color,
    )
}

pub fn list_icon<'a>(size: f32, color: Color) -> Svg<'a, Theme> {
    icon_svg(
        br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><line x1="8" y1="6" x2="21" y2="6"/><line x1="8" y1="12" x2="21" y2="12"/><line x1="8" y1="18" x2="21" y2="18"/><circle cx="4" cy="6" r="1" fill="currentColor"/><circle cx="4" cy="12" r="1" fill="currentColor"/><circle cx="4" cy="18" r="1" fill="currentColor"/></svg>"#,
        size,
        color,
    )
}

pub fn mode_switch<'a>(size: f32, color: Color) -> Svg<'a, Theme> {
    icon_svg(
        br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><rect x="3" y="5" width="18" height="14" rx="2.5"/><line x1="3" y1="11" x2="21" y2="11"/></svg>"#,
        size,
        color,
    )
}

pub fn yt_music_logo<'a>(size: f32) -> Svg<'a, Theme> {
    svg(svg::Handle::from_memory(
        br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 32 32"><circle cx="16" cy="16" r="15" fill="#FF0033"/><circle cx="16" cy="16" r="9.6" fill="none" stroke="#FFFFFF" stroke-width="1.6"/><path d="M13.2 11.4 21 16l-7.8 4.6V11.4z" fill="#FFFFFF"/></svg>"##,
    ))
    .width(size)
    .height(size)
    .content_fit(iced::ContentFit::Contain)
}

#[allow(dead_code)]
pub fn thumbs_down<'a>(size: f32, color: Color) -> Svg<'a, Theme> {
    icon_svg(
        br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M17 14V3"/><path d="M9 18.12 10 14H4.17a2 2 0 0 1-1.92-2.56l2.33-8A2 2 0 0 1 6.5 2H20a2 2 0 0 1 2 2v8a2 2 0 0 1-2 2h-2.76a2 2 0 0 0-1.79 1.11L12 22a3.13 3.13 0 0 1-3-3.88Z"/></svg>"#,
        size,
        color,
    )
}

#[allow(dead_code)]
pub fn edit<'a>(size: f32, color: Color) -> Svg<'a, Theme> {
    icon_svg(
        br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M12 20h9"/><path d="M16.5 3.5a2.12 2.12 0 0 1 3 3L7 19l-4 1 1-4Z"/></svg>"#,
        size,
        color,
    )
}

#[allow(dead_code)]
pub fn external_link<'a>(size: f32, color: Color) -> Svg<'a, Theme> {
    icon_svg(
        br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M15 3h6v6"/><path d="M10 14 21 3"/><path d="M18 13v6a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2V8a2 2 0 0 1 2-2h6"/></svg>"#,
        size,
        color,
    )
}

#[allow(dead_code)]
pub fn copy<'a>(size: f32, color: Color) -> Svg<'a, Theme> {
    icon_svg(
        br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><rect x="9" y="9" width="12" height="12" rx="2"/><path d="M5 15H4a2 2 0 0 1-2-2V4a2 2 0 0 1 2-2h9a2 2 0 0 1 2 2v1"/></svg>"#,
        size,
        color,
    )
}

#[allow(dead_code)]
pub fn folder<'a>(size: f32, color: Color) -> Svg<'a, Theme> {
    icon_svg(
        br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M4 20h16a2 2 0 0 0 2-2V8a2 2 0 0 0-2-2h-7.9a2 2 0 0 1-1.69-.9l-.81-1.2A2 2 0 0 0 7.93 3H4a2 2 0 0 0-2 2v13a2 2 0 0 0 2 2Z"/></svg>"#,
        size,
        color,
    )
}

#[allow(dead_code)]
pub fn undo<'a>(size: f32, color: Color) -> Svg<'a, Theme> {
    icon_svg(
        br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><polyline points="9 14 4 9 9 4"/><path d="M20 20v-7a4 4 0 0 0-4-4H4"/></svg>"#,
        size,
        color,
    )
}

#[allow(dead_code)]
pub fn warning<'a>(size: f32, color: Color) -> Svg<'a, Theme> {
    icon_svg(
        br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="m21.73 18-8-14a2 2 0 0 0-3.48 0l-8 14A2 2 0 0 0 4 21h16a2 2 0 0 0 1.73-3Z"/><line x1="12" y1="9" x2="12" y2="13"/><line x1="12" y1="17" x2="12.01" y2="17"/></svg>"#,
        size,
        color,
    )
}

#[allow(dead_code)]
pub fn info<'a>(size: f32, color: Color) -> Svg<'a, Theme> {
    icon_svg(
        br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><circle cx="12" cy="12" r="9.5"/><line x1="12" y1="16" x2="12" y2="12"/><line x1="12" y1="8" x2="12.01" y2="8"/></svg>"#,
        size,
        color,
    )
}

#[allow(dead_code)]
pub fn refresh<'a>(size: f32, color: Color) -> Svg<'a, Theme> {
    icon_svg(
        br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M21 12a9 9 0 0 0-9-9 9.75 9.75 0 0 0-6.74 2.74L3 8"/><polyline points="3 3 3 8 8 8"/><path d="M3 12a9 9 0 0 0 9 9 9.75 9.75 0 0 0 6.74-2.74L21 16"/><polyline points="16 16 21 16 21 21"/></svg>"#,
        size,
        color,
    )
}

#[allow(dead_code)]
pub fn speaker<'a>(size: f32, color: Color) -> Svg<'a, Theme> {
    icon_svg(
        br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><rect x="4.5" y="2.5" width="15" height="19" rx="2"/><circle cx="12" cy="14" r="4"/><line x1="12" y1="6.5" x2="12.01" y2="6.5"/></svg>"#,
        size,
        color,
    )
}

#[allow(dead_code)]
pub fn command<'a>(size: f32, color: Color) -> Svg<'a, Theme> {
    icon_svg(
        br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M15 6v12a3 3 0 1 0 3-3H6a3 3 0 1 0 3 3V6a3 3 0 1 0-3 3h12a3 3 0 1 0-3-3"/></svg>"#,
        size,
        color,
    )
}

#[allow(dead_code)]
pub fn keyboard<'a>(size: f32, color: Color) -> Svg<'a, Theme> {
    icon_svg(
        br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><rect x="2" y="5" width="20" height="14" rx="2"/><line x1="6" y1="9.5" x2="6.01" y2="9.5"/><line x1="10" y1="9.5" x2="10.01" y2="9.5"/><line x1="14" y1="9.5" x2="14.01" y2="9.5"/><line x1="18" y1="9.5" x2="18.01" y2="9.5"/><line x1="8" y1="14.5" x2="16" y2="14.5"/></svg>"#,
        size,
        color,
    )
}

#[allow(dead_code)]
pub fn restore_window<'a>(size: f32, color: Color) -> Svg<'a, Theme> {
    icon_svg(
        br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><rect x="4.5" y="8" width="11.5" height="11.5" rx="1.8"/><path d="M8.5 8V6a1.5 1.5 0 0 1 1.5-1.5h8A1.5 1.5 0 0 1 19.5 6v8a1.5 1.5 0 0 1-1.5 1.5h-2"/></svg>"#,
        size,
        color,
    )
}

#[allow(dead_code)]
pub fn plus_circle<'a>(size: f32, color: Color) -> Svg<'a, Theme> {
    icon_svg(
        br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><circle cx="12" cy="12" r="9.5"/><line x1="12" y1="8" x2="12" y2="16"/><line x1="8" y1="12" x2="16" y2="12"/></svg>"#,
        size,
        color,
    )
}

#[allow(dead_code)]
pub fn bell<'a>(size: f32, color: Color) -> Svg<'a, Theme> {
    icon_svg(
        br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M6 8a6 6 0 0 1 12 0c0 7 3 9 3 9H3s3-2 3-9"/><path d="M10.3 21a1.94 1.94 0 0 0 3.4 0"/></svg>"#,
        size,
        color,
    )
}

#[allow(dead_code)]
pub fn eye<'a>(size: f32, color: Color) -> Svg<'a, Theme> {
    icon_svg(
        br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M2.5 12s3.5-7 9.5-7 9.5 7 9.5 7-3.5 7-9.5 7-9.5-7-9.5-7Z"/><circle cx="12" cy="12" r="3"/></svg>"#,
        size,
        color,
    )
}

#[allow(dead_code)]
pub fn eye_off<'a>(size: f32, color: Color) -> Svg<'a, Theme> {
    icon_svg(
        br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M9.88 9.88a3 3 0 1 0 4.24 4.24"/><path d="M10.73 5.08A10.43 10.43 0 0 1 12 5c6 0 9.5 7 9.5 7a13.16 13.16 0 0 1-1.67 2.68"/><path d="M6.61 6.61A13.526 13.526 0 0 0 2.5 12s3.5 7 9.5 7a9.74 9.74 0 0 0 5.39-1.61"/><line x1="2.5" y1="2.5" x2="21.5" y2="21.5"/></svg>"#,
        size,
        color,
    )
}
