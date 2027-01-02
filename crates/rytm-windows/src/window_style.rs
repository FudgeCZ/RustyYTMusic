use anyhow::{Context, Result, bail};
use std::os::windows::ffi::OsStrExt;
use std::path::PathBuf;
use windows::Win32::Foundation::{CloseHandle, ERROR_ALREADY_EXISTS, GetLastError, HANDLE, HWND, RECT};
use windows::Win32::Graphics::Dwm::{
    DWM_WINDOW_CORNER_PREFERENCE, DWMWA_BORDER_COLOR, DWMWA_USE_IMMERSIVE_DARK_MODE,
    DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_DONOTROUND, DWMWCP_ROUND, DWMWINDOWATTRIBUTE,
    DwmSetWindowAttribute,
};
use windows::Win32::System::Com::{
    CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx,
    CoTaskMemFree, CoUninitialize,
};
use windows::Win32::UI::Shell::{
    FOS_FORCEFILESYSTEM, FOS_PICKFOLDERS, FileOpenDialog, IFileOpenDialog, SIGDN_FILESYSPATH,
    SetCurrentProcessExplicitAppUserModelID, ShellExecuteW,
};
use windows::Win32::UI::WindowsAndMessaging::{
    HWND_NOTOPMOST, HWND_TOPMOST, IsIconic, IsWindow, IsWindowVisible, IsZoomed, SPI_GETWORKAREA,
    SW_MAXIMIZE, SW_RESTORE, SW_SHOW, SW_SHOWNORMAL, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE,
    SetForegroundWindow, SetWindowPos, ShowWindow, SystemParametersInfoW,
};
use windows_core::{HSTRING, PCWSTR, w};

const DWMWA_USE_IMMERSIVE_DARK_MODE_BEFORE_20H1: DWMWINDOWATTRIBUTE = DWMWINDOWATTRIBUTE(19);
const HKEY_CURRENT_USER: *mut core::ffi::c_void = 0x8000_0001u32 as usize as *mut core::ffi::c_void;
const REG_SZ: u32 = 1;
const ERROR_SUCCESS: i32 = 0;
const ERROR_FILE_NOT_FOUND: i32 = 2;

#[link(name = "advapi32")]
unsafe extern "system" {
    fn RegSetKeyValueW(
        hkey: *mut core::ffi::c_void,
        lp_sub_key: *const u16,
        lp_value_name: *const u16,
        dw_type: u32,
        lp_data: *const core::ffi::c_void,
        cb_data: u32,
    ) -> i32;
    fn RegDeleteKeyValueW(
        hkey: *mut core::ffi::c_void,
        lp_sub_key: *const u16,
        lp_value_name: *const u16,
    ) -> i32;
}

#[link(name = "kernel32")]
unsafe extern "system" {
    fn CreateMutexW(
        lp_mutex_attributes: *const core::ffi::c_void,
        b_initial_owner: i32,
        lp_name: *const u16,
    ) -> *mut core::ffi::c_void;
}

fn to_wide_null(s: &str) -> Vec<u16> {
    std::ffi::OsStr::new(s)
        .encode_wide()
        .chain(std::iter::once(0))
        .collect()
}

/// Returns true if the native Win32 window exists, is currently visible, and is not minimized.
pub fn is_window_actually_visible(hwnd_raw: isize) -> bool {
    if hwnd_raw == 0 {
        return false;
    }
    let hwnd = HWND(hwnd_raw as *mut core::ffi::c_void);
    unsafe {
        IsWindow(Some(hwnd)).as_bool()
            && IsWindowVisible(hwnd).as_bool()
            && !IsIconic(hwnd).as_bool()
    }
}

/// Returns true if the native Win32 window exists and is currently maximized.
pub fn is_window_maximized(hwnd_raw: isize) -> bool {
    if hwnd_raw == 0 {
        return false;
    }
    let hwnd = HWND(hwnd_raw as *mut core::ffi::c_void);
    unsafe { IsWindow(Some(hwnd)).as_bool() && IsZoomed(hwnd).as_bool() }
}

/// Restores and shows a window while preserving maximized vs normal state.
pub fn restore_window_preserving_state(hwnd_raw: isize, was_maximized: bool) {
    if hwnd_raw == 0 {
        return;
    }
    let hwnd = HWND(hwnd_raw as *mut core::ffi::c_void);
    unsafe {
        if !IsWindow(Some(hwnd)).as_bool() {
            return;
        }
        let cmd = if was_maximized {
            SW_MAXIMIZE
        } else if IsIconic(hwnd).as_bool() {
            SW_RESTORE
        } else {
            SW_SHOW
        };
        let _ = ShowWindow(hwnd, cmd);
        let _ = SetForegroundWindow(hwnd);
    }
}

/// Enables or disables automatic launch at Windows sign-in via direct Win32 registry APIs
/// (`RegSetKeyValueW` / `RegDeleteKeyValueW` — lossless UTF-16, no `reg.exe` console flash).
pub fn set_start_with_windows(enabled: bool) -> Result<()> {
    let sub_key = to_wide_null(r"Software\Microsoft\Windows\CurrentVersion\Run");
    let value_name = to_wide_null("RustyYTMusic");

    let status = if enabled {
        let exe = std::env::current_exe().context("Could not resolve current executable path")?;
        let cmd_str = format!("\"{}\"", exe.display());
        let cmd_wide = to_wide_null(&cmd_str);
        let cb_data = u32::try_from(cmd_wide.len() * std::mem::size_of::<u16>())
            .context("Executable path exceeds u32::MAX bytes")?;
        unsafe {
            RegSetKeyValueW(
                HKEY_CURRENT_USER,
                sub_key.as_ptr(),
                value_name.as_ptr(),
                REG_SZ,
                cmd_wide.as_ptr() as *const core::ffi::c_void,
                cb_data,
            )
        }
    } else {
        let st = unsafe {
            RegDeleteKeyValueW(HKEY_CURRENT_USER, sub_key.as_ptr(), value_name.as_ptr())
        };
        if st == ERROR_FILE_NOT_FOUND {
            ERROR_SUCCESS
        } else {
            st
        }
    };

    if status != ERROR_SUCCESS {
        tracing::warn!("Failed to update startup registry key (Win32 error {status})");
        bail!("Failed to update startup registry key (Win32 error {status})");
    }
    Ok(())
}

/// Validates that `url` is a safe `https://` URL with no control chars, whitespace, or backslashes.
pub fn validate_https_url(url: &str) -> Result<()> {
    if url.is_empty() {
        bail!("URL must not be empty");
    }
    if url.len() > 2048 {
        bail!("URL exceeds maximum length");
    }
    if !url.starts_with("https://") {
        bail!("Only https:// URLs are allowed");
    }
    if url
        .chars()
        .any(|c| c.is_control() || c.is_whitespace() || c == '\\')
    {
        bail!("URL contains forbidden control characters, whitespace, or backslash");
    }
    let rest = &url["https://".len()..];
    let host = rest.split(['/', '?', '#']).next().unwrap_or("");
    if host.is_empty() || host.starts_with('-') || host.starts_with(':') {
        bail!("URL has an invalid host");
    }
    Ok(())
}

/// Opens an `https://` URL in the user's default browser via Win32 `ShellExecuteW` (no `cmd.exe`).
pub fn open_url_in_browser(url: &str) -> Result<()> {
    validate_https_url(url)?;
    let wide = HSTRING::from(url);
    let result = unsafe {
        ShellExecuteW(
            None,
            w!("open"),
            &wide,
            PCWSTR::null(),
            PCWSTR::null(),
            SW_SHOWNORMAL,
        )
    };
    let code = result.0 as isize;
    if code <= 32 {
        bail!("ShellExecuteW failed to open URL (error code {code})");
    }
    Ok(())
}

/// Shows a native Windows folder-picker dialog (`IFileOpenDialog` with `FOS_PICKFOLDERS`).
pub fn pick_folder_dialog(hwnd_raw: isize, title: &str) -> Option<PathBuf> {
    let coinit_ok = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED).is_ok() };
    let result = (|| -> Option<PathBuf> {
        let dialog: IFileOpenDialog =
            unsafe { CoCreateInstance(&FileOpenDialog, None, CLSCTX_INPROC_SERVER).ok()? };
        let opts = unsafe { dialog.GetOptions().ok()? };
        unsafe {
            dialog
                .SetOptions(opts | FOS_PICKFOLDERS | FOS_FORCEFILESYSTEM)
                .ok()?;
        }
        if !title.is_empty() {
            let _ = unsafe { dialog.SetTitle(&HSTRING::from(title)) };
        }
        let owner = if hwnd_raw != 0 {
            Some(HWND(hwnd_raw as *mut core::ffi::c_void))
        } else {
            None
        };
        if unsafe { dialog.Show(owner) }.is_err() {
            return None;
        }
        let item = unsafe { dialog.GetResult().ok()? };
        let path_ptr = unsafe { item.GetDisplayName(SIGDN_FILESYSPATH).ok()? };
        if path_ptr.is_null() {
            return None;
        }
        let path_str = unsafe { path_ptr.to_string().ok() };
        unsafe {
            CoTaskMemFree(Some(path_ptr.0 as _));
        }
        path_str.filter(|s| !s.is_empty()).map(PathBuf::from)
    })();
    if coinit_ok {
        unsafe {
            CoUninitialize();
        }
    }
    result
}

/// Holds a named Win32 single-instance mutex until dropped.
pub struct SingleInstanceGuard {
    handle: isize,
}

impl Drop for SingleInstanceGuard {
    fn drop(&mut self) {
        if self.handle != 0 {
            unsafe {
                let _ = CloseHandle(HANDLE(self.handle as *mut core::ffi::c_void));
            }
            self.handle = 0;
        }
    }
}

/// Acquires a named Win32 mutex for single-instance enforcement.
/// Returns `None` if another instance already holds `name` (`ERROR_ALREADY_EXISTS`) or creation fails.
pub fn acquire_single_instance_mutex(name: &str) -> Option<SingleInstanceGuard> {
    let wide = to_wide_null(name);
    let raw = unsafe { CreateMutexW(core::ptr::null(), 0, wide.as_ptr()) };
    if raw.is_null() {
        tracing::warn!("CreateMutexW failed for single-instance guard '{name}'");
        return None;
    }
    let last_err = unsafe { GetLastError() };
    if last_err == ERROR_ALREADY_EXISTS {
        unsafe {
            let _ = CloseHandle(HANDLE(raw));
        }
        return None;
    }
    Some(SingleInstanceGuard {
        handle: raw as isize,
    })
}

/// Returns the primary monitor work area as `(left, top, width, height)` in physical pixels.
pub fn get_primary_work_area() -> Option<(i32, i32, i32, i32)> {
    let mut rect = RECT::default();
    let ok = unsafe {
        SystemParametersInfoW(
            SPI_GETWORKAREA,
            0,
            Some(&mut rect as *mut RECT as *mut core::ffi::c_void),
            Default::default(),
        )
    };
    if ok.is_err() {
        return None;
    }
    let width = rect.right - rect.left;
    let height = rect.bottom - rect.top;
    if width <= 0 || height <= 0 {
        return None;
    }
    Some((rect.left, rect.top, width, height))
}

/// Toggles the Win32 `HWND_TOPMOST` flag on a window without activating or resizing it.
pub fn set_window_topmost(hwnd_raw: isize, topmost: bool) {
    if hwnd_raw == 0 {
        return;
    }
    let hwnd = HWND(hwnd_raw as *mut core::ffi::c_void);
    unsafe {
        if !IsWindow(Some(hwnd)).as_bool() {
            return;
        }
        let insert_after = if topmost {
            HWND_TOPMOST
        } else {
            HWND_NOTOPMOST
        };
        let _ = SetWindowPos(
            hwnd,
            Some(insert_after),
            0,
            0,
            0,
            0,
            SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
        );
    }
}

/// Sets the Windows AppUserModelID so Taskbar, SMTC, and FluentFlyout identify RustyYTMusic cleanly.
pub fn set_app_user_model_id(aumid: &str) {
    let wide = HSTRING::from(aumid);
    unsafe {
        let _ = SetCurrentProcessExplicitAppUserModelID(&wide);
    }
}

/// Applies Windows 10/11 dark mode (with pre-20H1 attr 19 fallback), native rounded corners
/// (disabled when maximized), and subtle dark border to a window HWND.
pub fn apply_win11_window_style(hwnd_raw: isize) {
    if hwnd_raw == 0 {
        return;
    }
    let hwnd = HWND(hwnd_raw as *mut core::ffi::c_void);
    unsafe {
        if !IsWindow(Some(hwnd)).as_bool() {
            return;
        }

        let dark: u32 = 1;
        if DwmSetWindowAttribute(
            hwnd,
            DWMWA_USE_IMMERSIVE_DARK_MODE,
            &dark as *const u32 as *const _,
            std::mem::size_of::<u32>() as u32,
        )
        .is_err()
        {
            let _ = DwmSetWindowAttribute(
                hwnd,
                DWMWA_USE_IMMERSIVE_DARK_MODE_BEFORE_20H1,
                &dark as *const u32 as *const _,
                std::mem::size_of::<u32>() as u32,
            );
        }

        let corner: DWM_WINDOW_CORNER_PREFERENCE = if IsZoomed(hwnd).as_bool() {
            DWMWCP_DONOTROUND
        } else {
            DWMWCP_ROUND
        };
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn validate_https_url_accepts_safe_urls() {
        assert!(validate_https_url("https://music.youtube.com/watch?v=dQw4w9WgXcQ&list=RD").is_ok());
        assert!(validate_https_url("https://github.com/FudgeCZ/RustyYTMusic/releases/tag/v0.6.1").is_ok());
        assert!(validate_https_url("https://example.com/search?q=hello%20world").is_ok());
    }

    #[test]
    fn validate_https_url_rejects_unsafe_urls() {
        assert!(validate_https_url("").is_err());
        assert!(validate_https_url("http://music.youtube.com/watch?v=abc").is_err());
        assert!(validate_https_url("file:///C:/Windows/System32/cmd.exe").is_err());
        assert!(validate_https_url("javascript:alert(1)").is_err());
        assert!(validate_https_url("https://example.com/a b").is_err());
        assert!(validate_https_url("https://example.com/a\nb").is_err());
        assert!(validate_https_url("https://example.com/a\0b").is_err());
        assert!(validate_https_url("https://example.com\\evil").is_err());
        assert!(validate_https_url("https://").is_err());
        assert!(validate_https_url("https://-flag.example").is_err());
        let too_long = format!("https://example.com/{}", "a".repeat(2050));
        assert!(validate_https_url(&too_long).is_err());
    }

    #[test]
    fn single_instance_mutex_blocks_duplicate_until_dropped() {
        let name = format!("Local\\RustyYTMusic_Test_{}", std::process::id());
        let first = acquire_single_instance_mutex(&name);
        assert!(first.is_some());
        let second = acquire_single_instance_mutex(&name);
        assert!(second.is_none());
        drop(first);
        let third = acquire_single_instance_mutex(&name);
        assert!(third.is_some());
    }
}
