pub mod auth_webview;
pub mod bridge;
pub mod discord;
pub mod dpapi;
pub mod hotkeys;
pub mod smtc;
pub mod tray;
pub mod window_style;

pub use bridge::{BridgeCommand, BridgeServer, BridgeSnapshot};
pub use discord::{DiscordPresence, PresenceUpdate};
pub use dpapi::{delete_encrypted_cookie, load_encrypted_cookie, save_encrypted_cookie};
pub use hotkeys::{HotkeyCommand, HotkeyManager};
pub use smtc::{SmtcCommand, SmtcController, SmtcMetadata};
pub use tray::{TrayCommand, TrayController};
pub use window_style::{
    apply_win11_window_style, is_window_actually_visible, set_app_user_model_id,
    set_start_with_windows,
};

/// Returns the current local timezone offset from UTC in seconds (e.g. +3600 for CET, +7200 for CEST).
pub fn local_utc_offset_secs() -> i64 {
    #[cfg(windows)]
    {
        use windows::Win32::System::Time::{GetTimeZoneInformation, TIME_ZONE_INFORMATION};
        let mut tzi = TIME_ZONE_INFORMATION::default();
        let id = unsafe { GetTimeZoneInformation(&mut tzi) };
        let extra = match id {
            1 => tzi.StandardBias, // TIME_ZONE_ID_STANDARD
            2 => tzi.DaylightBias, // TIME_ZONE_ID_DAYLIGHT
            _ => 0,
        };
        -((tzi.Bias + extra) as i64) * 60
    }
    #[cfg(not(windows))]
    {
        0
    }
}
