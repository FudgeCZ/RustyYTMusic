use anyhow::{Context, Result, bail};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use tokio::sync::oneshot;
use tracing::{debug, info, warn};
use webview2_com::Microsoft::Web::WebView2::Win32::{
    CreateCoreWebView2EnvironmentWithOptions, GetAvailableCoreWebView2BrowserVersionString,
    ICoreWebView2, ICoreWebView2_2, ICoreWebView2Controller, ICoreWebView2CookieList,
};
use webview2_com::{
    CreateCoreWebView2ControllerCompletedHandler, CreateCoreWebView2EnvironmentCompletedHandler,
    GetCookiesCompletedHandler, NavigationCompletedEventHandler,
};
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows::Win32::System::Com::{
    COINIT_APARTMENTTHREADED, CoInitializeEx, CoTaskMemFree, CoUninitialize,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::WindowsAndMessaging::{
    CW_USEDEFAULT, CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, GetClientRect,
    GetMessageW, IsWindow, KillTimer, MSG, PostMessageW, PostQuitMessage, RegisterClassW, SW_SHOW,
    SetTimer, ShowWindow, TranslateMessage, WM_APP, WM_CLOSE, WM_DESTROY, WM_SIZE, WM_TIMER,
    WNDCLASSW, WS_OVERLAPPEDWINDOW,
};
use windows_core::{HSTRING, Interface, PCWSTR, PWSTR, w};

const WM_AUTH_COMPLETE: u32 = WM_APP + 42;
const GRACE_TIMER_ID: usize = 1;
const GRACE_TIMEOUT_MS: u32 = 3_000;

static AUTH_DIALOG_ACTIVE: AtomicBool = AtomicBool::new(false);

struct ActiveDialogGuard;

impl Drop for ActiveDialogGuard {
    fn drop(&mut self) {
        AUTH_DIALOG_ACTIVE.store(false, Ordering::Release);
    }
}

/// Deletes the ephemeral WebView2 user-data directory so plaintext session cookies do not linger on disk.
pub fn clear_webview_auth_data(user_data_dir: &Path) -> Result<()> {
    if !user_data_dir.exists() {
        return Ok(());
    }
    std::fs::remove_dir_all(user_data_dir)
        .with_context(|| format!("Failed to clear WebView2 auth data at {}", user_data_dir.display()))?;
    Ok(())
}

/// Spawns an ephemeral native Windows WebView2 dialog pointed at `https://music.youtube.com`.
/// As soon as Google Sign-In completes and `SAPISID` + `SID` cookies are present (waiting up to
/// 3 seconds for `__Secure-*PSIDTS`), extracts the cookie header string, closes and destroys the
/// WebView2 window (0 MB leftover RAM), and resolves the returned channel.
pub fn launch_google_signin_dialog(user_data_dir: PathBuf) -> oneshot::Receiver<Result<String>> {
    let (tx, rx) = oneshot::channel();

    let spawned = std::thread::Builder::new()
        .name("rytm-google-signin".into())
        .spawn(move || {
            let res = run_webview2_login_loop(user_data_dir);
            let _ = tx.send(res);
        });
    if let Err(e) = spawned {
        warn!("Failed to spawn WebView2 sign-in thread: {e}");
    }

    rx
}

struct WindowState {
    controller: Option<ICoreWebView2Controller>,
    captured_cookie: Option<String>,
    grace_timer_armed: bool,
    closed: bool,
}

unsafe fn take_pwstr(ptr: PWSTR) -> String {
    if ptr.is_null() {
        return String::new();
    }
    let s = unsafe { ptr.to_string().unwrap_or_default() };
    unsafe {
        CoTaskMemFree(Some(ptr.0 as _));
    }
    s
}

fn is_youtube_music_url(url: &str) -> bool {
    const ORIGIN: &str = "https://music.youtube.com";
    if let Some(rest) = url.strip_prefix(ORIGIN) {
        rest.is_empty()
            || rest.starts_with('/')
            || rest.starts_with('?')
            || rest.starts_with('#')
    } else {
        false
    }
}

fn check_webview2_runtime_available() -> Result<String> {
    let mut version_ptr = PWSTR::null();
    let hr = unsafe {
        GetAvailableCoreWebView2BrowserVersionString(PCWSTR::null(), &mut version_ptr)
    };
    let version = unsafe { take_pwstr(version_ptr) };
    if hr.is_err() || version.trim().is_empty() {
        bail!(
            "Microsoft Edge WebView2 Evergreen Runtime is not installed or unavailable. \
             Install it from https://developer.microsoft.com/en-us/microsoft-edge/webview2/ and try again."
        );
    }
    Ok(version)
}

fn post_close_if_open(hwnd: HWND, state: &Arc<Mutex<WindowState>>, msg: u32) {
    let should_post = state.lock().map(|g| !g.closed).unwrap_or(false);
    if should_post && unsafe { IsWindow(Some(hwnd)).as_bool() } {
        unsafe {
            let _ = PostMessageW(Some(hwnd), msg, WPARAM(0), LPARAM(0));
        }
    }
}

fn run_webview2_login_loop(user_data_dir: PathBuf) -> Result<String> {
    if AUTH_DIALOG_ACTIVE
        .compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
        .is_err()
    {
        bail!("A Google Sign-In window is already open");
    }
    let _active_guard = ActiveDialogGuard;

    let coinit_ok = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED).is_ok() };

    let result = (|| -> Result<String> {
        let runtime_ver = check_webview2_runtime_available()?;
        info!("Using Microsoft Edge WebView2 runtime v{runtime_ver}");

        let hinstance = unsafe { GetModuleHandleW(None)? };
        let class_name = w!("RustyYTMusicAuthWindow");

        let wc = WNDCLASSW {
            lpfnWndProc: Some(auth_wnd_proc),
            hInstance: hinstance.into(),
            lpszClassName: class_name,
            ..Default::default()
        };
        unsafe {
            let _ = RegisterClassW(&wc);
        }

        let hwnd = unsafe {
            CreateWindowExW(
                Default::default(),
                class_name,
                w!("Sign in to YouTube Music — RustyYTMusic"),
                WS_OVERLAPPEDWINDOW,
                CW_USEDEFAULT,
                CW_USEDEFAULT,
                520,
                700,
                None,
                None,
                Some(hinstance.into()),
                None,
            )
            .context("Failed to create WebView2 login window")?
        };

        let state = Arc::new(Mutex::new(WindowState {
            controller: None,
            captured_cookie: None,
            grace_timer_armed: false,
            closed: false,
        }));

        CURRENT_STATE.with(|cell| {
            *cell.borrow_mut() = Some(state.clone());
        });

        unsafe {
            let _ = ShowWindow(hwnd, SW_SHOW);
        }

        let _ = std::fs::create_dir_all(&user_data_dir);
        let udf = HSTRING::from(user_data_dir.to_string_lossy().as_ref());
        let state_env = state.clone();

        let env_handler = CreateCoreWebView2EnvironmentCompletedHandler::create(Box::new(
            move |hr, env| {
                if hr.is_err() {
                    warn!("WebView2 environment creation failed: {:?}", hr);
                    post_close_if_open(hwnd, &state_env, WM_CLOSE);
                    return Ok(());
                }
                let Some(env) = env else {
                    warn!("WebView2 environment returned null");
                    post_close_if_open(hwnd, &state_env, WM_CLOSE);
                    return Ok(());
                };

                let state_ctrl = state_env.clone();
                let ctrl_handler = CreateCoreWebView2ControllerCompletedHandler::create(Box::new(
                    move |hr, ctrl| {
                        if hr.is_err() {
                            warn!("WebView2 controller creation failed: {:?}", hr);
                            post_close_if_open(hwnd, &state_ctrl, WM_CLOSE);
                            return Ok(());
                        }
                        let Some(ctrl) = ctrl else {
                            warn!("WebView2 controller returned null");
                            post_close_if_open(hwnd, &state_ctrl, WM_CLOSE);
                            return Ok(());
                        };

                        let is_closed = state_ctrl.lock().map(|g| g.closed).unwrap_or(true);
                        if is_closed || !unsafe { IsWindow(Some(hwnd)).as_bool() } {
                            unsafe {
                                let _ = ctrl.Close();
                            }
                            return Ok(());
                        }

                        let mut rect = RECT::default();
                        unsafe {
                            let _ = GetClientRect(hwnd, &mut rect);
                            let _ = ctrl.SetBounds(rect);
                            let _ = ctrl.SetIsVisible(true);
                        }

                        if let Ok(wv) = unsafe { ctrl.CoreWebView2() } {
                            let state_nav = state_ctrl.clone();
                            let wv_clone = wv.clone();
                            let mut token = 0i64;
                            let nav_handler = NavigationCompletedEventHandler::create(Box::new(
                                move |_, _| {
                                    let mut uri_ptr = PWSTR::null();
                                    let url = if unsafe { wv_clone.Source(&mut uri_ptr) }.is_ok() {
                                        unsafe { take_pwstr(uri_ptr) }
                                    } else {
                                        unsafe {
                                            let _ = take_pwstr(uri_ptr);
                                        }
                                        String::new()
                                    };
                                    if is_youtube_music_url(&url) {
                                        check_cookies_and_finish(
                                            &wv_clone,
                                            hwnd,
                                            state_nav.clone(),
                                        );
                                    }
                                    Ok(())
                                },
                            ));
                            unsafe {
                                let _ = wv.add_NavigationCompleted(&nav_handler, &mut token);
                                let _ = wv.Navigate(w!(
                                    "https://accounts.google.com/ServiceLogin?service=youtube&continue=https%3A%2F%2Fmusic.youtube.com%2F"
                                ));
                            }
                        }

                        let mut st = state_ctrl.lock().unwrap_or_else(|e| e.into_inner());
                        if st.closed {
                            drop(st);
                            unsafe {
                                let _ = ctrl.Close();
                            }
                        } else {
                            st.controller = Some(ctrl);
                        }
                        Ok(())
                    },
                ));

                unsafe {
                    let _ = env.CreateCoreWebView2Controller(hwnd, &ctrl_handler);
                }
                Ok(())
            },
        ));

        unsafe {
            CreateCoreWebView2EnvironmentWithOptions(
                PCWSTR::null(),
                PCWSTR::from_raw(udf.as_ptr()),
                None,
                &env_handler,
            )
            .context(
                "Microsoft Edge WebView2 Evergreen Runtime failed to initialize. \
                 Please repair or reinstall WebView2 Runtime and try again.",
            )?;
        }

        // Standard Win32 message loop: `> 0` avoids spinning infinitely on GetMessageW error (-1).
        let mut msg = MSG::default();
        unsafe {
            while GetMessageW(&mut msg, None, 0, 0).0 > 0 {
                let _ = TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
        }

        let captured = {
            let mut st = state.lock().unwrap_or_else(|e| e.into_inner());
            st.closed = true;
            let ctrl = st.controller.take();
            let cookie = st.captured_cookie.take();
            drop(st);
            if let Some(ctrl) = ctrl {
                unsafe {
                    let _ = ctrl.Close();
                }
            }
            cookie
        };

        CURRENT_STATE.with(|cell| {
            *cell.borrow_mut() = None;
        });

        if captured.is_some() {
            if let Err(e) = clear_webview_auth_data(&user_data_dir) {
                debug!("Could not immediately wipe WebView2 auth UDF after sign-in: {e}");
            }
        }

        captured.context("Sign-in window closed before YouTube Music cookies were captured")
    })();

    if coinit_ok {
        unsafe {
            CoUninitialize();
        }
    }
    result
}

fn check_cookies_and_finish(wv: &ICoreWebView2, hwnd: HWND, state: Arc<Mutex<WindowState>>) {
    let Ok(wv2) = wv.cast::<ICoreWebView2_2>() else {
        return;
    };
    let Ok(mgr) = (unsafe { wv2.CookieManager() }) else {
        return;
    };

    let handler = GetCookiesCompletedHandler::create(Box::new(
        move |hr, list: Option<ICoreWebView2CookieList>| {
            if hr.is_err() {
                return Ok(());
            }
            let Some(list) = list else {
                return Ok(());
            };
            let mut count = 0u32;
            if unsafe { list.Count(&mut count) }.is_err() {
                return Ok(());
            }

            let mut pairs = Vec::new();
            let mut has_sapisid = false;
            let mut has_sid = false;
            let mut has_psidts = false;

            for i in 0..count {
                if let Ok(cookie) = unsafe { list.GetValueAtIndex(i) } {
                    let mut name_ptr = PWSTR::null();
                    let mut val_ptr = PWSTR::null();
                    let name_ok = unsafe { cookie.Name(&mut name_ptr) }.is_ok();
                    let val_ok = unsafe { cookie.Value(&mut val_ptr) }.is_ok();
                    let name = unsafe { take_pwstr(name_ptr) };
                    let val = unsafe { take_pwstr(val_ptr) };
                    if !name_ok || !val_ok {
                        continue;
                    }
                    if name == "SAPISID"
                        || name == "__Secure-3PAPISID"
                        || name == "__Secure-1PAPISID"
                    {
                        has_sapisid = has_sapisid || !val.is_empty();
                    }
                    if name == "SID" || name == "__Secure-3PSID" || name == "__Secure-1PSID" {
                        has_sid = has_sid || !val.is_empty();
                    }
                    if name == "__Secure-1PSIDTS" || name == "__Secure-3PSIDTS" {
                        has_psidts = has_psidts || !val.is_empty();
                    }
                    if !name.is_empty() && !val.is_empty() {
                        pairs.push(format!("{name}={val}"));
                    }
                }
            }

            if has_sapisid && has_sid {
                info!(
                    "Captured {} YouTube Music cookies via WebView2 (has_psidts={has_psidts})",
                    pairs.len()
                );
                let mut should_complete = false;
                let mut arm_timer = false;
                if let Ok(mut guard) = state.lock() {
                    if !guard.closed {
                        guard.captured_cookie = Some(pairs.join("; "));
                        if has_psidts {
                            should_complete = true;
                        } else if !guard.grace_timer_armed {
                            guard.grace_timer_armed = true;
                            arm_timer = true;
                        }
                    }
                }

                if should_complete {
                    post_close_if_open(hwnd, &state, WM_AUTH_COMPLETE);
                } else if arm_timer && unsafe { IsWindow(Some(hwnd)).as_bool() } {
                    // Grace fallback: if Google omits __Secure-*PSIDTS, finish cleanly after 3s.
                    unsafe {
                        let _ = SetTimer(Some(hwnd), GRACE_TIMER_ID, GRACE_TIMEOUT_MS, None);
                    }
                }
            }
            Ok(())
        },
    ));

    unsafe {
        let _ = mgr.GetCookies(w!("https://music.youtube.com"), &handler);
    }
}

thread_local! {
    static CURRENT_STATE: std::cell::RefCell<Option<Arc<Mutex<WindowState>>>> =
        const { std::cell::RefCell::new(None) };
}

unsafe extern "system" fn auth_wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match msg {
        WM_SIZE => {
            CURRENT_STATE.with(|cell| {
                if let Some(st) = cell.borrow().as_ref() {
                    let ctrl = st
                        .lock()
                        .ok()
                        .and_then(|g| if g.closed { None } else { g.controller.clone() });
                    if let Some(ctrl) = ctrl {
                        if unsafe { IsWindow(Some(hwnd)).as_bool() } {
                            let mut rect = RECT::default();
                            unsafe {
                                let _ = GetClientRect(hwnd, &mut rect);
                                let _ = ctrl.SetBounds(rect);
                            }
                        }
                    }
                }
            });
            LRESULT(0)
        }
        WM_TIMER => {
            if wparam.0 == GRACE_TIMER_ID {
                unsafe {
                    let _ = KillTimer(Some(hwnd), GRACE_TIMER_ID);
                }
                let ready = CURRENT_STATE.with(|cell| {
                    cell.borrow()
                        .as_ref()
                        .and_then(|st| st.lock().ok().map(|g| !g.closed && g.captured_cookie.is_some()))
                        .unwrap_or(false)
                });
                if ready {
                    info!("Completing WebView2 sign-in after grace timeout (no PSIDTS cookie sent)");
                    unsafe {
                        let _ = PostMessageW(Some(hwnd), WM_AUTH_COMPLETE, WPARAM(0), LPARAM(0));
                    }
                }
            }
            LRESULT(0)
        }
        WM_AUTH_COMPLETE | WM_CLOSE => {
            unsafe {
                let _ = KillTimer(Some(hwnd), GRACE_TIMER_ID);
            }
            // Close WebView2 controller BEFORE destroying the host HWND.
            let ctrl = CURRENT_STATE.with(|cell| {
                cell.borrow().as_ref().and_then(|st| {
                    let mut g = st.lock().ok()?;
                    g.closed = true;
                    g.controller.take()
                })
            });
            if let Some(ctrl) = ctrl {
                unsafe {
                    let _ = ctrl.Close();
                }
            }
            unsafe {
                let _ = DestroyWindow(hwnd);
            }
            LRESULT(0)
        }
        WM_DESTROY => {
            unsafe {
                PostQuitMessage(0);
            }
            LRESULT(0)
        }
        _ => unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exact_youtube_music_origin_matching() {
        assert!(is_youtube_music_url("https://music.youtube.com"));
        assert!(is_youtube_music_url("https://music.youtube.com/"));
        assert!(is_youtube_music_url("https://music.youtube.com/?hl=cs"));
        assert!(is_youtube_music_url("https://music.youtube.com#home"));
        assert!(!is_youtube_music_url("https://music.youtube.com.evil.example/"));
        assert!(!is_youtube_music_url("http://music.youtube.com/"));
    }
}
