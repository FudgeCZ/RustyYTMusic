use anyhow::{Context, Result};
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use tokio::sync::oneshot;
use tracing::{info, warn};
use webview2_com::Microsoft::Web::WebView2::Win32::{
    CreateCoreWebView2EnvironmentWithOptions, ICoreWebView2, ICoreWebView2_2,
    ICoreWebView2Controller, ICoreWebView2CookieList,
};
use webview2_com::{
    CreateCoreWebView2ControllerCompletedHandler, CreateCoreWebView2EnvironmentCompletedHandler,
    GetCookiesCompletedHandler, NavigationCompletedEventHandler,
};
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows::Win32::System::Com::{COINIT_APARTMENTTHREADED, CoInitializeEx, CoUninitialize};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::WindowsAndMessaging::{
    CW_USEDEFAULT, CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, GetClientRect,
    GetMessageW, IsWindow, MSG, PostMessageW, PostQuitMessage, RegisterClassW, SW_SHOW, ShowWindow,
    TranslateMessage, WM_APP, WM_CLOSE, WM_DESTROY, WM_SIZE, WNDCLASSW, WS_OVERLAPPEDWINDOW,
};
use windows_core::{HSTRING, Interface, PCWSTR, PWSTR, w};

const WM_AUTH_COMPLETE: u32 = WM_APP + 42;

/// Spawns an ephemeral native Windows WebView2 dialog pointed at `https://music.youtube.com`.
/// As soon as Google Sign-In completes and `SAPISID` + `SID` cookies are present,
/// extracts the cookie header string, closes and destroys the WebView2 window (0 MB leftover RAM),
/// and resolves the returned channel.
pub fn launch_google_signin_dialog(user_data_dir: PathBuf) -> oneshot::Receiver<Result<String>> {
    let (tx, rx) = oneshot::channel();

    std::thread::Builder::new()
        .name("rytm-google-signin".into())
        .spawn(move || {
            let res = run_webview2_login_loop(user_data_dir);
            let _ = tx.send(res);
        })
        .ok();

    rx
}

struct WindowState {
    controller: Option<ICoreWebView2Controller>,
    captured_cookie: Option<String>,
    closed: bool,
}

fn run_webview2_login_loop(user_data_dir: PathBuf) -> Result<String> {
    unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
    }

    let result = (|| -> Result<String> {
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
            closed: false,
        }));

        // Store raw HWND-safe state pointer in thread-local for WndProc resize/close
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
                    unsafe {
                        let _ = PostMessageW(Some(hwnd), WM_CLOSE, WPARAM(0), LPARAM(0));
                    }
                    return Ok(());
                }
                let Some(env) = env else {
                    warn!("WebView2 environment returned null");
                    unsafe {
                        let _ = PostMessageW(Some(hwnd), WM_CLOSE, WPARAM(0), LPARAM(0));
                    }
                    return Ok(());
                };

                let state_ctrl = state_env.clone();
                let ctrl_handler = CreateCoreWebView2ControllerCompletedHandler::create(Box::new(
                    move |hr, ctrl| {
                        if hr.is_err() {
                            warn!("WebView2 controller creation failed: {:?}", hr);
                            unsafe {
                                let _ = PostMessageW(Some(hwnd), WM_CLOSE, WPARAM(0), LPARAM(0));
                            }
                            return Ok(());
                        }
                        let Some(ctrl) = ctrl else {
                            warn!("WebView2 controller returned null");
                            unsafe {
                                let _ = PostMessageW(Some(hwnd), WM_CLOSE, WPARAM(0), LPARAM(0));
                            }
                            return Ok(());
                        };

                        let is_closed = state_ctrl
                            .lock()
                            .map(|g| g.closed)
                            .unwrap_or(true);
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
                                        let s = unsafe { uri_ptr.to_string().unwrap_or_default() };
                                        unsafe {
                                            windows::Win32::System::Com::CoTaskMemFree(Some(
                                                uri_ptr.0 as _,
                                            ));
                                        }
                                        s
                                    } else {
                                        String::new()
                                    };
                                    if url.starts_with("https://music.youtube.com") {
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
            .context("WebView2 runtime not available on this Windows machine")?;
        }

        // Standard Win32 message loop for the modal login window
        let mut msg = MSG::default();
        unsafe {
            while GetMessageW(&mut msg, None, 0, 0).as_bool() {
                let _ = TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
        }

        // Explicitly close WebView2 controller so zero WebView2 processes linger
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

        captured.context("Sign-in window closed before YouTube Music cookies were captured")
    })();

    unsafe {
        CoUninitialize();
    }
    result
}

fn check_cookies_and_finish(
    wv: &ICoreWebView2,
    hwnd: HWND,
    state: Arc<Mutex<WindowState>>,
) {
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
                    if unsafe { cookie.Name(&mut name_ptr) }.is_ok()
                        && unsafe { cookie.Value(&mut val_ptr) }.is_ok()
                    {
                        let name = unsafe { name_ptr.to_string().unwrap_or_default() };
                        let val = unsafe { val_ptr.to_string().unwrap_or_default() };
                        unsafe {
                            windows::Win32::System::Com::CoTaskMemFree(Some(name_ptr.0 as _));
                            windows::Win32::System::Com::CoTaskMemFree(Some(val_ptr.0 as _));
                        }
                        if name == "SAPISID"
                            || name == "__Secure-3PAPISID"
                            || name == "__Secure-1PAPISID"
                        {
                            has_sapisid = has_sapisid || !val.is_empty();
                        }
                        if name == "SID"
                            || name == "__Secure-3PSID"
                            || name == "__Secure-1PSID"
                        {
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
            }

            if has_sapisid && has_sid {
                info!(
                    "Captured {} YouTube Music cookies via WebView2 (has_psidts={has_psidts})",
                    pairs.len()
                );
                if let Ok(mut guard) = state.lock() {
                    guard.captured_cookie = Some(pairs.join("; "));
                }
                // Only auto-close once PSIDTS is present so Google accepts the session
                // for personalized Home, Library, and Liked Songs.
                if has_psidts && unsafe { IsWindow(Some(hwnd)).as_bool() } {
                    unsafe {
                        let _ = PostMessageW(Some(hwnd), WM_AUTH_COMPLETE, WPARAM(0), LPARAM(0));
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
        WM_AUTH_COMPLETE | WM_CLOSE => {
            CURRENT_STATE.with(|cell| {
                if let Some(st) = cell.borrow().as_ref() {
                    if let Ok(mut g) = st.lock() {
                        g.closed = true;
                    }
                }
            });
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
