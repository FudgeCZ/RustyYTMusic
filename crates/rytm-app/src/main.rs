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
use std::sync::atomic::{AtomicBool, Ordering};
use tracing_subscriber::EnvFilter;

static PANIC_SHOWN: AtomicBool = AtomicBool::new(false);

#[cfg(windows)]
fn show_message_box(title: &str, msg: &str, u_type: u32) {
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
    unsafe {
        let _ = MessageBoxW(0, msg_w.as_ptr(), title_w.as_ptr(), u_type);
    }
}

#[cfg(windows)]
fn show_error_box(title: &str, msg: &str) {
    const MB_ICONERROR: u32 = 0x0000_0010;
    show_message_box(title, msg, MB_ICONERROR);
}

#[cfg(windows)]
fn show_info_box(title: &str, msg: &str) {
    const MB_ICONINFORMATION: u32 = 0x0000_0040;
    show_message_box(title, msg, MB_ICONINFORMATION);
}

#[cfg(not(windows))]
fn show_error_box(title: &str, msg: &str) {
    eprintln!("{title}: {msg}");
}

#[cfg(not(windows))]
fn show_info_box(title: &str, msg: &str) {
    eprintln!("{title}: {msg}");
}

fn is_self_test_invocation() -> bool {
    std::env::var_os("RYTM_SELF_TEST_DIR").is_some()
        || std::env::args().any(|a| a == "--self-test")
}

fn main() {
    tracing_subscriber::fmt()
        .with_env_filter(
            EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| EnvFilter::new("info,wgpu=warn,naga=warn")),
        )
        .init();

    // Ensure fatal panics in release builds (windows_subsystem = "windows") are surfaced once
    // to the user without spawning concurrent modal storms.
    std::panic::set_hook(Box::new(|info| {
        let msg = format!("RustyYTMusic encountered a fatal error:\n\n{info}");
        tracing::error!("{msg}");
        if !PANIC_SHOWN.swap(true, Ordering::SeqCst) {
            show_error_box("RustyYTMusic — Startup / Runtime Error", &msg);
        }
    }));

    // Enforce single instance so two processes never collide on library.db or localhost bridge port.
    let Some(_single_instance) =
        rytm_windows::acquire_single_instance_mutex("Local\\RustyYTMusic_SingleInstance")
    else {
        tracing::info!("Another instance of RustyYTMusic is already running; exiting.");
        if !is_self_test_invocation() {
            show_info_box(
                "RustyYTMusic",
                "RustyYTMusic is already running.",
            );
        }
        return;
    };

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
