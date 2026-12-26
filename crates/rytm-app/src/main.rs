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

#[cfg(windows)]
fn show_error_box(title: &str, msg: &str) {
    #[link(name = "user32")]
    unsafe extern "system" {
        fn MessageBoxW(
            hwnd: isize,
            lp_text: *const u16,
            lp_caption: *const u16,
            u_type: u32,
        ) -> i32;
    }
    let title_w: Vec<u16> = title.encode_utf16().chain(std::iter::once(0)).collect();
    let msg_w: Vec<u16> = msg.encode_utf16().chain(std::iter::once(0)).collect();
    const MB_ICONERROR: u32 = 0x0000_0010;
    unsafe {
        let _ = MessageBoxW(0, msg_w.as_ptr(), title_w.as_ptr(), MB_ICONERROR);
    }
}

#[cfg(not(windows))]
fn show_error_box(title: &str, msg: &str) {
    eprintln!("{title}: {msg}");
}

fn main() {
    tracing_subscriber::fmt()
        .with_env_filter(
            EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| EnvFilter::new("info,wgpu=warn,naga=warn")),
        )
        .init();

    // Ensure fatal panics in release builds (windows_subsystem = "windows") are surfaced to the user.
    std::panic::set_hook(Box::new(|info| {
        let msg = format!("RustyYTMusic encountered a fatal error:\n\n{info}");
        tracing::error!("{msg}");
        show_error_box("RustyYTMusic — Startup / Runtime Error", &msg);
    }));

    // Pre-validate core initialization so startup failures show a readable dialog instead of closing silently.
    if let Err(e) = rytm_core::AppPaths::init().and_then(|p| rytm_core::Database::open(&p.db_file).map(|_| ())) {
        let msg = format!("Failed to initialize RustyYTMusic data store:\n\n{e}");
        tracing::error!("{msg}");
        show_error_box("RustyYTMusic — Startup Error", &msg);
        std::process::exit(1);
    }

    // Register Windows AUMID so Taskbar, SMTC & FluentFlyout recognize RustyYTMusic cleanly
    rytm_windows::set_app_user_model_id("Rusty.YouTube-Music");

    if let Err(e) = iced::daemon(App::boot, App::update, App::view)
        .default_font(theme::font_regular())
        .title(App::title)
        .theme(App::theme)
        .subscription(App::subscription)
        .run()
    {
        let msg = format!("RustyYTMusic failed to start the UI runtime:\n\n{e}");
        tracing::error!("{msg}");
        show_error_box("RustyYTMusic — Startup Error", &msg);
        std::process::exit(1);
    }
}
