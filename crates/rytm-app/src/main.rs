#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod anim;
mod app;
mod i18n;
mod icons;
mod message;
mod self_test;
mod theme;
mod updater;
mod video;
mod views;
mod widgets;

use app::App;
use tracing_subscriber::EnvFilter;

fn main() -> iced::Result {
    tracing_subscriber::fmt()
        .with_env_filter(
            EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| EnvFilter::new("info,wgpu=warn,naga=warn")),
        )
        .init();

    // Register Windows AUMID so Taskbar, SMTC & FluentFlyout recognize RustyYTMusic cleanly
    rytm_windows::set_app_user_model_id("Rusty.YouTube-Music");

    iced::daemon(App::boot, App::update, App::view)
        .default_font(theme::font_regular())
        .title(App::title)
        .theme(App::theme)
        .subscription(App::subscription)
        .run()
}
