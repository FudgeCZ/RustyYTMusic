use windows::Win32::Foundation::HWND;
use windows::Win32::Graphics::Dwm::{
    DWM_WINDOW_CORNER_PREFERENCE, DWMWA_BORDER_COLOR, DWMWA_USE_IMMERSIVE_DARK_MODE,
    DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_ROUND, DwmSetWindowAttribute,
};
use windows::Win32::UI::Shell::SetCurrentProcessExplicitAppUserModelID;
use windows::Win32::UI::WindowsAndMessaging::{IsIconic, IsWindowVisible};
use windows_core::HSTRING;

/// Returns true if the native Win32 window is currently visible and not minimized.
pub fn is_window_actually_visible(hwnd_raw: isize) -> bool {
    if hwnd_raw == 0 {
        return false;
    }
    let hwnd = HWND(hwnd_raw as *mut core::ffi::c_void);
    unsafe { IsWindowVisible(hwnd).as_bool() && !IsIconic(hwnd).as_bool() }
}

/// Enables or disables automatic launch at Windows sign-in via HKCU Run registry key.
pub fn set_start_with_windows(enabled: bool) {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;

    let Ok(exe) = std::env::current_exe() else {
        return;
    };
    let key_path = r"HKCU\Software\Microsoft\Windows\CurrentVersion\Run";
    let value_name = "RustyYTMusic";
    let res = if enabled {
        let cmd = format!("\"{}\"", exe.display());
        std::process::Command::new("reg")
            .args(["add", key_path, "/v", value_name, "/t", "REG_SZ", "/d", &cmd, "/f"])
            .creation_flags(CREATE_NO_WINDOW)
            .status()
    } else {
        std::process::Command::new("reg")
            .args(["delete", key_path, "/v", value_name, "/f"])
            .creation_flags(CREATE_NO_WINDOW)
            .status()
    };
    if let Err(e) = res {
        tracing::warn!("Failed to update startup registry key: {e}");
    }
}

/// Sets the Windows AppUserModelID so Taskbar, SMTC, and FluentFlyout identify RustyYTMusic cleanly.
pub fn set_app_user_model_id(aumid: &str) {
    let wide = HSTRING::from(aumid);
    unsafe {
        let _ = SetCurrentProcessExplicitAppUserModelID(&wide);
    }
}

/// Applies Windows 11 dark mode, native rounded corners, and subtle dark border to a window HWND.
pub fn apply_win11_window_style(hwnd_raw: isize) {
    if hwnd_raw == 0 {
        return;
    }
    let hwnd = HWND(hwnd_raw as *mut core::ffi::c_void);
    unsafe {
        let dark: u32 = 1;
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_USE_IMMERSIVE_DARK_MODE,
            &dark as *const u32 as *const _,
            std::mem::size_of::<u32>() as u32,
        );

        let corner: DWM_WINDOW_CORNER_PREFERENCE = DWMWCP_ROUND;
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_WINDOW_CORNER_PREFERENCE,
            &corner as *const DWM_WINDOW_CORNER_PREFERENCE as *const _,
            std::mem::size_of::<DWM_WINDOW_CORNER_PREFERENCE>() as u32,
        );

        // COLORREF is 0x00BBGGRR (#282828)
        let border_color: u32 = 0x0028_2828;
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_BORDER_COLOR,
            &border_color as *const u32 as *const _,
            std::mem::size_of::<u32>() as u32,
        );
    }
}
