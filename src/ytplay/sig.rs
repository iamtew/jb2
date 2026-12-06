//! Hidden WebView2 runs YouTube player JS to unwrap `s` / `n`. Not the music player.

use serde::Deserialize;
use std::sync::mpsc::{self, Sender};
use std::sync::{Mutex, OnceLock};
use std::time::Duration;

#[cfg(windows)]
use windows::Win32::Foundation::HWND;
#[cfg(windows)]
use windows::Win32::UI::WindowsAndMessaging::{
    DispatchMessageW, PeekMessageW, TranslateMessage, MSG, PM_REMOVE,
};

struct Job {
    payload: String,
    reply: Sender<Result<(Option<String>, Option<String>, Option<String>, Option<String>), String>>,
}

static JOBS: OnceLock<Mutex<Sender<Job>>> = OnceLock::new();

#[derive(Deserialize)]
struct JobOut {
    s: Option<String>,
    n: Option<String>,
    botguard: Option<String>,
    pot: Option<String>,
    error: Option<String>,
}

pub fn unwrap(
    s: Option<&str>,
    n: Option<&str>,
) -> Result<(Option<String>, Option<String>), String> {
    if s.map(|v| v.is_empty()).unwrap_or(true) && n.map(|v| v.is_empty()).unwrap_or(true) {
        return Ok((None, None));
    }
    let payload = serde_json::json!({ "s": s, "n": n }).to_string();
    let (sig, nsig, _, _) = run_job(&payload, 20)?;
    Ok((sig, nsig))
}

pub fn botguard_run(challenge: &serde_json::Value) -> Result<String, String> {
    let payload = serde_json::json!({ "op": "botguard", "challenge": challenge }).to_string();
    let (_, _, botguard, _) = run_job(&payload, 25)?;
    botguard.filter(|s| !s.is_empty()).ok_or_else(|| "pot: empty botguard".to_string())
}

pub fn obtain_po_token(video_id: &str, integrity_js: &str) -> Result<String, String> {
    let payload = serde_json::json!({
        "op": "pot",
        "videoId": video_id,
        "integrity": integrity_js
    })
    .to_string();
    let (_, _, _, pot) = run_job(&payload, 20)?;
    pot.filter(|s| !s.is_empty()).ok_or_else(|| "pot: empty token".to_string())
}

fn run_job(
    payload: &str,
    timeout_secs: u64,
) -> Result<(Option<String>, Option<String>, Option<String>, Option<String>), String> {
    let tx = JOBS
        .get()
        .ok_or_else(|| "cipher unwrap: WebView2 not started".to_string())?;
    let tx = tx.lock().map_err(|_| "cipher unwrap: lock")?;
    let (reply, rx) = mpsc::channel();
    tx.send(Job {
        payload: payload.to_string(),
        reply,
    })
    .map_err(|_| "cipher unwrap: sig thread gone")?;
    drop(tx);
    rx.recv_timeout(Duration::from_secs(timeout_secs))
        .map_err(|_| "cipher unwrap: timeout")?
}

#[cfg(windows)]
pub fn boot(hwnd: HWND, origin: &str) {
    let (tx, rx) = mpsc::channel();
    let _ = JOBS.set(Mutex::new(tx));
    let origin = origin.trim_end_matches('/').to_string();
    let parent = hwnd;
    let _ = parent;
    std::thread::Builder::new()
        .name("jb2-sig".into())
        .spawn(move || {
            if let Err(e) = run_webview(&origin, rx) {
                crate::log(format!("internal player sig: {e}"));
            }
        })
        .ok();
}

#[cfg(not(windows))]
pub fn boot(_hwnd: (), _origin: &str) {}

#[cfg(windows)]
fn hidden_parent() -> Result<HWND, String> {
    use windows::core::w;
    use windows::Win32::Foundation::{LPARAM, LRESULT, WPARAM};
    use windows::Win32::System::LibraryLoader::GetModuleHandleW;
    use windows::Win32::UI::WindowsAndMessaging::{
        CreateWindowExW, DefWindowProcW, RegisterClassExW, CS_HREDRAW, CS_VREDRAW, WINDOW_EX_STYLE,
        WNDCLASSEXW, WS_OVERLAPPED,
    };
    unsafe extern "system" fn sig_proc(
        hwnd: HWND,
        msg: u32,
        wparam: WPARAM,
        lparam: LPARAM,
    ) -> LRESULT {
        DefWindowProcW(hwnd, msg, wparam, lparam)
    }
    unsafe {
        let instance = GetModuleHandleW(None).map_err(|e| e.to_string())?;
        let class = WNDCLASSEXW {
            cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
            style: CS_HREDRAW | CS_VREDRAW,
            lpfnWndProc: Some(sig_proc),
            hInstance: instance.into(),
            lpszClassName: w!("JB2Sig"),
            ..Default::default()
        };
        RegisterClassExW(&class);
        CreateWindowExW(
            WINDOW_EX_STYLE::default(),
            w!("JB2Sig"),
            w!("JB2 sig"),
            WS_OVERLAPPED,
            0,
            0,
            1,
            1,
            None,
            None,
            instance,
            None,
        )
        .map_err(|e| e.to_string())
    }
}

fn run_webview(origin: &str, rx: mpsc::Receiver<Job>) -> Result<(), String> {
    use webview2_com::{
        CoTaskMemPWSTR, CreateCoreWebView2ControllerCompletedHandler,
        CreateCoreWebView2EnvironmentCompletedHandler, ExecuteScriptCompletedHandler,
        Microsoft::Web::WebView2::Win32::*,
    };
    use windows::Win32::Foundation::E_POINTER;
    use windows::Win32::System::Com::{CoInitializeEx, COINIT_APARTMENTTHREADED};

    unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
    }

    let parent = hidden_parent()?;
    let url = format!("{origin}/sig.html");
    let (tx, env_rx) = mpsc::channel();
    CreateCoreWebView2EnvironmentCompletedHandler::wait_for_async_operation(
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
    .map_err(|e| format!("WebView2 env: {e}"))?;
    let env = env_rx
        .recv()
        .map_err(|_| "WebView2 env recv".to_string())?
        .map_err(|e| format!("WebView2 env: {e}"))?;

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

    let webview = unsafe {
        let _ = controller.SetIsVisible(false);
        controller
            .CoreWebView2()
            .map_err(|e| format!("WebView2 core: {e}"))?
    };
    let wide = CoTaskMemPWSTR::from(url.as_str());
    unsafe {
        webview
            .Navigate(*wide.as_ref().as_pcwstr())
            .map_err(|e| format!("WebView2 navigate: {e}"))?;
    }
    crate::log("internal player: hidden WebView2 ready for cipher unwrap");

    loop {
        pump();
        match rx.recv_timeout(Duration::from_millis(50)) {
            Ok(job) => {
                let script = format!(
                    "(async()=>{{try{{if(!window.jb2Job)return{{error:'not ready'}};return await window.jb2Job({});}}catch(e){{return{{error:String(e&&e.message||e)}};}}}})()",
                    job.payload
                );
                let (done_tx, done_rx) = mpsc::channel();
                let js = script.clone();
                let wv = webview.clone();
                let posted = ExecuteScriptCompletedHandler::wait_for_async_operation(
                    Box::new(move |handler| unsafe {
                        let js = CoTaskMemPWSTR::from(js.as_str());
                        wv.ExecuteScript(*js.as_ref().as_pcwstr(), &handler)
                            .map_err(webview2_com::Error::WindowsError)
                    }),
                    Box::new(move |error_code, result| {
                        let out = if error_code.is_err() {
                            Err(format!("exec: {error_code:?}"))
                        } else {
                            parse_unwrap(&result)
                        };
                        let _ = done_tx.send(out);
                        error_code
                    }),
                );
                let result = match posted {
                    Ok(()) => done_rx
                        .recv_timeout(Duration::from_secs(20))
                        .unwrap_or_else(|_| Err("exec timeout".into())),
                    Err(e) => Err(format!("ExecuteScript: {e}")),
                };
                let _ = job.reply.send(result);
            }
            Err(mpsc::RecvTimeoutError::Timeout) => {}
            Err(mpsc::RecvTimeoutError::Disconnected) => return Ok(()),
        }
    }
}

#[cfg(windows)]
fn pump() {
    unsafe {
        let mut msg = MSG::default();
        while PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE).as_bool() {
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }
}

fn parse_unwrap(
    raw: &str,
) -> Result<(Option<String>, Option<String>, Option<String>, Option<String>), String> {
    let raw = raw.trim().trim_matches('"');
    let unescaped = raw.replace("\\\"", "\"").replace("\\\\", "\\");
    let parsed: JobOut = serde_json::from_str(&unescaped)
        .or_else(|_| serde_json::from_str(raw))
        .map_err(|e| format!("sig json: {e} {raw}"))?;
    if let Some(err) = parsed.error.filter(|e| !e.is_empty()) {
        return Err(err);
    }
    Ok((
        empty_to_none(parsed.s),
        empty_to_none(parsed.n),
        empty_to_none(parsed.botguard),
        empty_to_none(parsed.pot),
    ))
}

fn empty_to_none(s: Option<String>) -> Option<String> {
    s.filter(|s| !s.is_empty())
}
