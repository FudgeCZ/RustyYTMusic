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
