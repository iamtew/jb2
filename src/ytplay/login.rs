//! Visible WebView2 for Google / YouTube login. Not the hidden cipher view.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc;
use std::time::{Duration, Instant};

use super::session::{self, CookieRow};

static OPEN: AtomicBool = AtomicBool::new(false);

const LOGIN_URL: &str = "https://www.youtube.com/channel_switcher";
const MUSIC_URL: &str = "https://music.youtube.com/";
const HOSTS: [&str; 5] = [
    "https://music.youtube.com/",
    "https://www.youtube.com/",
    "https://youtube.com/",
    "https://www.google.com/",
    "https://accounts.google.com/",
];

pub fn start() -> Result<String, String> {
    #[cfg(not(windows))]
    {
        return Err("YouTube login needs Windows WebView2".into());
    }
    #[cfg(windows)]
    {
        start_windows()
    }
}

#[cfg(windows)]
fn start_windows() -> Result<String, String> {
    if OPEN.swap(true, Ordering::SeqCst) {
        return Ok("Login window is already open.".into());
    }
    let (ready_tx, ready_rx) = mpsc::channel();
    std::thread::Builder::new()
        .name("jb2-yt-login".into())
        .spawn(move || {
            let result = run_window(ready_tx);
            OPEN.store(false, Ordering::SeqCst);
            if let Err(e) = result {
                crate::log(format!("youtube login: {e}"));
            }
        })
        .map_err(|e| {
            OPEN.store(false, Ordering::SeqCst);
            format!("youtube login thread: {e}")
        })?;
    // POST used to return before CreateCoreWebView2Environment. A missing
    // Runtime then looked like a successful open. Wait for that env result.
    match ready_rx.recv() {
        Ok(Ok(())) => Ok(
            "Login window opened. Pick the YouTube channel that should play music, then close the window."
                .into(),
        ),
        Ok(Err(e)) => {
            OPEN.store(false, Ordering::SeqCst);
            Err(e)
        }
        Err(_) => {
            OPEN.store(false, Ordering::SeqCst);
            Err("youtube login thread gone".into())
        }
    }
}

#[cfg(windows)]
fn run_window(ready: mpsc::Sender<Result<(), String>>) -> Result<(), String> {
    use webview2_com::{
        CoTaskMemPWSTR, CreateCoreWebView2ControllerCompletedHandler,
        CreateCoreWebView2EnvironmentCompletedHandler, Microsoft::Web::WebView2::Win32::*,
    };
    use windows::core::w;
    use windows::core::Interface;
    use windows::Win32::Foundation::{E_POINTER, HWND, LPARAM, LRESULT, WPARAM};
    use windows::Win32::System::Com::{CoInitializeEx, COINIT_APARTMENTTHREADED};
    use windows::Win32::System::LibraryLoader::GetModuleHandleW;
    use windows::Win32::UI::WindowsAndMessaging::{
        CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, PeekMessageW,
        PostQuitMessage, RegisterClassExW, ShowWindow, TranslateMessage, CS_HREDRAW, CS_VREDRAW,
        MSG, PM_REMOVE, SW_SHOW, WINDOW_EX_STYLE, WM_DESTROY, WM_QUIT, WNDCLASSEXW,
        WS_OVERLAPPEDWINDOW, WS_VISIBLE,
    };

    unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
    }

    unsafe extern "system" fn proc(
        hwnd: HWND,
        msg: u32,
        wparam: WPARAM,
        lparam: LPARAM,
    ) -> LRESULT {
        match msg {
            WM_DESTROY => {
                PostQuitMessage(0);
                LRESULT(0)
            }
            _ => unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) },
        }
    }

    let parent = match unsafe {
        let instance = match GetModuleHandleW(None) {
            Ok(instance) => instance,
            Err(e) => {
                let msg = e.to_string();
                let _ = ready.send(Err(msg.clone()));
                return Err(msg);
            }
        };
        let class = WNDCLASSEXW {
            cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
            style: CS_HREDRAW | CS_VREDRAW,
            lpfnWndProc: Some(proc),
            hInstance: instance.into(),
            lpszClassName: w!("JB2YtLogin"),
            ..Default::default()
        };
        RegisterClassExW(&class);
        CreateWindowExW(
            WINDOW_EX_STYLE::default(),
            w!("JB2YtLogin"),
            w!("JB2 YouTube login"),
            WS_OVERLAPPEDWINDOW | WS_VISIBLE,
            80,
            80,
            900,
            700,
            None,
            None,
            instance,
            None,
        )
        .map_err(|e| e.to_string())
    } {
        Ok(hwnd) => hwnd,
        Err(e) => {
            let _ = ready.send(Err(e.clone()));
            return Err(e);
        }
    };
    unsafe {
        let _ = ShowWindow(parent, SW_SHOW);
    }

    let (tx, env_rx) = mpsc::channel();
    let env_created = CreateCoreWebView2EnvironmentCompletedHandler::wait_for_async_operation(
        Box::new(|handler| unsafe {
            CreateCoreWebView2Environment(&handler).map_err(webview2_com::Error::WindowsError)
        }),
        Box::new(move |error_code, environment| {
            error_code?;
            tx.send(environment.ok_or_else(|| windows::core::Error::from(E_POINTER)))
                .expect("env");
            Ok(())
        }),
    )
    .map_err(|e| format!("WebView2 env: {e}"));
    let env = match env_created {
        Ok(()) => env_rx
            .recv()
            .map_err(|_| "WebView2 env recv".to_string())
            .and_then(|got| got.map_err(|e| format!("WebView2 env: {e}"))),
        Err(e) => Err(e),
    };
    let env = match env {
        Ok(env) => {
            super::sig::clear_runtime_note();
            let _ = ready.send(Ok(()));
            env
        }
        Err(e) => {
            let msg = if super::sig::env_missing_runtime(&e) {
                super::sig::note_missing_runtime();
                super::sig::MISSING_RUNTIME.to_string()
            } else {
                e
            };
            let _ = ready.send(Err(msg.clone()));
            unsafe {
                let _ = DestroyWindow(parent);
            }
            return Err(msg);
        }
    };

    let (tx, ctl_rx) = mpsc::channel();
    CreateCoreWebView2ControllerCompletedHandler::wait_for_async_operation(
        Box::new(move |handler| unsafe {
            env.CreateCoreWebView2Controller(parent, &handler)
                .map_err(webview2_com::Error::WindowsError)
        }),
        Box::new(move |error_code, controller| {
            error_code?;
            tx.send(controller.ok_or_else(|| windows::core::Error::from(E_POINTER)))
                .expect("ctl");
            Ok(())
        }),
    )
    .map_err(|e| format!("WebView2 controller: {e}"))?;
    let controller = ctl_rx
        .recv()
        .map_err(|_| "WebView2 controller recv".to_string())?
        .map_err(|e| format!("WebView2 controller: {e}"))?;

    unsafe {
        let _ = controller.SetIsVisible(true);
        size_webview(&controller, parent)?;
    }
    let webview = unsafe {
        controller
            .CoreWebView2()
            .map_err(|e| format!("WebView2 core: {e}"))?
    };
    let wv2: ICoreWebView2_2 = webview
        .cast()
        .map_err(|e| format!("WebView2 cookies: {e}"))?;
    let mgr = unsafe {
        wv2.CookieManager()
            .map_err(|e| format!("WebView2 cookie manager: {e}"))?
    };
    if session::take_forget_webview() {
        match unsafe { mgr.DeleteAllCookies() } {
            Ok(()) => session::clear_forget_webview(),
            Err(e) => crate::log(format!("youtube login forget: {e}")),
        }
    }
    let wide = CoTaskMemPWSTR::from(LOGIN_URL);
    unsafe {
        webview
            .Navigate(*wide.as_ref().as_pcwstr())
            .map_err(|e| format!("WebView2 navigate: {e}"))?;
    }
    crate::log("youtube login: window ready");

    let mut last = Instant::now() - Duration::from_secs(2);
    let mut saved = false;
    let mut opened_music = false;
    loop {
        unsafe {
            let mut msg = MSG::default();
            while PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE).as_bool() {
                if msg.message == WM_QUIT {
                    return Ok(());
                }
                let _ = TranslateMessage(&msg);
                let _ = DispatchMessageW(&msg);
            }
        }
        if last.elapsed() >= Duration::from_millis(700) {
            last = Instant::now();
            match dump_cookies(&mgr) {
                Ok(rows) if session::looks_ready(&rows) => {
                    if let Err(e) = session::save_rows(&rows) {
                        crate::log(format!("youtube login save: {e}"));
                    } else if !saved {
                        crate::log("youtube login: cookies saved");
                        saved = true;
                    }
                    if !opened_music {
                        opened_music = true;
                        let music = CoTaskMemPWSTR::from(MUSIC_URL);
                        if let Err(e) = unsafe { webview.Navigate(*music.as_ref().as_pcwstr()) } {
                            crate::log(format!("youtube login music: {e}"));
                        } else {
                            crate::log("youtube login: opening YouTube Music");
                        }
                    }
                }
                Ok(_) => {}
                Err(e) => crate::log(format!("youtube login cookies: {e}")),
            }
        }
        std::thread::sleep(Duration::from_millis(40));
    }
}

#[cfg(windows)]
fn size_webview(
    controller: &webview2_com::Microsoft::Web::WebView2::Win32::ICoreWebView2Controller,
    hwnd: windows::Win32::Foundation::HWND,
) -> Result<(), String> {
    use windows::Win32::Foundation::RECT;
    use windows::Win32::UI::WindowsAndMessaging::GetClientRect;
    let mut rc = RECT::default();
    unsafe {
        GetClientRect(hwnd, &mut rc).map_err(|e| e.to_string())?;
        controller.SetBounds(rc).map_err(|e| e.to_string())?;
    }
    Ok(())
}

#[cfg(windows)]
fn dump_cookies(
    mgr: &webview2_com::Microsoft::Web::WebView2::Win32::ICoreWebView2CookieManager,
) -> Result<Vec<CookieRow>, String> {
    let mut all = Vec::new();
    for host in HOSTS {
        all.extend(cookies_for(mgr, host)?);
    }
    Ok(all)
}

#[cfg(windows)]
fn cookies_for(
    mgr: &webview2_com::Microsoft::Web::WebView2::Win32::ICoreWebView2CookieManager,
    uri: &str,
) -> Result<Vec<CookieRow>, String> {
    use webview2_com::{take_pwstr, CoTaskMemPWSTR, GetCookiesCompletedHandler};
    use windows::core::PWSTR;
    use windows::Win32::Foundation::BOOL;

    let (tx, rx) = mpsc::channel();
    let mgr = mgr.clone();
    let uri_owned = uri.to_string();
    GetCookiesCompletedHandler::wait_for_async_operation(
        Box::new(move |handler| unsafe {
            let uri = CoTaskMemPWSTR::from(uri_owned.as_str());
            mgr.GetCookies(*uri.as_ref().as_pcwstr(), &handler)
                .map_err(webview2_com::Error::WindowsError)
        }),
        Box::new(move |error_code, list| {
            error_code?;
            let _ = tx.send(list);
            Ok(())
        }),
    )
    .map_err(|e| format!("GetCookies: {e}"))?;
    let list = rx
        .recv_timeout(Duration::from_secs(5))
        .map_err(|_| "GetCookies recv".to_string())?
        .ok_or_else(|| "GetCookies empty".to_string())?;

    let mut count = 0u32;
    unsafe {
        list.Count(&mut count).map_err(|e| e.to_string())?;
    }
    let mut rows = Vec::new();
    for i in 0..count {
        let cookie = unsafe { list.GetValueAtIndex(i).map_err(|e| e.to_string())? };
        let mut name = PWSTR::null();
        let mut value = PWSTR::null();
        let mut domain = PWSTR::null();
        let mut path = PWSTR::null();
        let mut expires = 0.0f64;
        let mut secure = BOOL::default();
        let mut session = BOOL::default();
        unsafe {
            cookie.Name(&mut name).map_err(|e| e.to_string())?;
            cookie.Value(&mut value).map_err(|e| e.to_string())?;
            cookie.Domain(&mut domain).map_err(|e| e.to_string())?;
            cookie.Path(&mut path).map_err(|e| e.to_string())?;
            cookie.Expires(&mut expires).map_err(|e| e.to_string())?;
            cookie.IsSecure(&mut secure).map_err(|e| e.to_string())?;
            cookie.IsSession(&mut session).map_err(|e| e.to_string())?;
        }
        rows.push(CookieRow {
            domain: take_pwstr(domain),
            path: take_pwstr(path),
            secure: secure.as_bool(),
            expires: if session.as_bool() { 0 } else { expires as i64 },
            name: take_pwstr(name),
            value: take_pwstr(value),
        });
    }
    Ok(rows)
}
