//! Hidden WebView2 runs YouTube player JS to unwrap `s` / `n`. Not the music player.

use serde::Deserialize;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{self, Sender};
use std::sync::Mutex;
use std::time::{Duration, Instant};

const POT_JS: &str = include_str!("../../webroot/pot.js");
// HTML on www.youtube.com. /about/ redirects to about.youtube (wrong origin).
const YT_ORIGIN_PAGE: &str = "https://www.youtube.com/t/terms";
// Caller wait covers a navigate (15s) plus the page work. Mint leaves the
// hidden view on YouTube, so the next unwrap navigates back to sig.html first.
// loadvm can navigate twice: terms for origin, then the watch page.
const UNWRAP_WAIT_SECS: u64 = 45;
const LOADVM_WAIT_SECS: u64 = 60;
const POT_WAIT_SECS: u64 = 30;

#[cfg(windows)]
use windows::Win32::Foundation::HWND;
#[cfg(windows)]
use windows::Win32::UI::WindowsAndMessaging::{
    DispatchMessageW, PeekMessageW, TranslateMessage, MSG, PM_REMOVE,
};

struct Job {
    payload: String,
    reply: Sender<
        Result<
            (
                Option<String>,
                Option<String>,
                Option<String>,
                Option<String>,
            ),
            String,
        >,
    >,
}

/// Live job sender. Replaced when the cipher thread dies so a later unwrap can boot again.
static JOBS: Mutex<Option<Sender<Job>>> = Mutex::new(None);
/// Origin passed to [`boot`]. A restart uses the same `sig.html` URL.
static ORIGIN: Mutex<String> = Mutex::new(String::new());
/// One spawn at a time. Two hidden views must not run.
static BOOT: Mutex<()> = Mutex::new(());
/// True while `jb2-sig` is inside [`run_webview`] or still starting.
static THREAD_LIVE: AtomicBool = AtomicBool::new(false);
/// Bumped on each spawn so a dying thread does not clear a newer sender.
static THREAD_GEN: AtomicU64 = AtomicU64::new(0);
/// Empty when a WebView2 environment started. The YouTube tab sentence when it did not.
static RUNTIME_NOTE: Mutex<String> = Mutex::new(String::new());
/// True after `sig.html` has loaded on the live hidden view.
static CIPHER_READY: AtomicBool = AtomicBool::new(false);
/// Hub clears prepare misses when the cipher page first comes up.
static READY_HOOK: Mutex<Option<Box<dyn Fn() + Send + Sync>>> = Mutex::new(None);

/// YouTube tab copy when Login or the cipher window cannot start WebView2.
pub const MISSING_RUNTIME: &str = "The WebView2 Runtime is missing. Install it from https://developer.microsoft.com/microsoft-edge/webview2/. Play still works at Normal.";

pub fn webview_runtime_note() -> String {
    RUNTIME_NOTE
        .lock()
        .map(|note| note.clone())
        .unwrap_or_default()
}

pub fn note_missing_runtime() {
    if let Ok(mut note) = RUNTIME_NOTE.lock() {
        *note = MISSING_RUNTIME.to_string();
    }
}

pub fn clear_runtime_note() {
    if let Ok(mut note) = RUNTIME_NOTE.lock() {
        note.clear();
    }
}

/// `CreateCoreWebView2Environment` is the Runtime check. A page load miss is not.
pub fn env_missing_runtime(err: &str) -> bool {
    err.to_ascii_lowercase().contains("webview2 env")
}

/// Cipher unwrap can run. False while the hidden page is down or not loaded.
pub fn cipher_ready() -> bool {
    CIPHER_READY.load(Ordering::SeqCst)
}

/// Called once from the hub so a late-ready cipher page can retry a neighbor.
pub fn set_ready_hook(hook: Box<dyn Fn() + Send + Sync>) {
    if let Ok(mut slot) = READY_HOOK.lock() {
        *slot = Some(hook);
    }
}

fn mark_cipher_ready() {
    let was = CIPHER_READY.swap(true, Ordering::SeqCst);
    if was {
        return;
    }
    crate::log("internal player: hidden WebView2 ready for cipher unwrap");
    if let Ok(hook) = READY_HOOK.lock() {
        if let Some(ready) = hook.as_ref() {
            ready();
        }
    }
}

fn mark_cipher_down() {
    CIPHER_READY.store(false, Ordering::SeqCst);
}
// One hidden page. Mint is Create, loadvm, botguard, GenerateIT, then pot.
// Cipher unwrap navigates that page to sig.html and drops the VM. Hold this
// across a whole mint and across unwrap so play and preload cannot interleave.
static PAGE: Mutex<()> = Mutex::new(());

/// Exclusive use of the hidden WebView page. Mint holds this from Create
/// through pot. Unwrap holds it for the cipher job.
pub fn page_guard() -> std::sync::MutexGuard<'static, ()> {
    PAGE.lock().unwrap_or_else(|e| e.into_inner())
}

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
    let _page = page_guard();
    let (sig, nsig, _, _) = run_job(&payload, UNWRAP_WAIT_SECS)?;
    Ok((sig, nsig))
}

pub fn botguard_run(
    challenge: &serde_json::Value,
    video_id: &str,
    binding: &str,
) -> Result<String, String> {
    let script = challenge
        .pointer("/interpreterJavascript/privateDoNotAccessOrElseSafeScriptWrappedValue")
        .and_then(|v| v.as_str())
        .unwrap_or("");
    if script.is_empty() {
        return Err("pot: empty VM script".into());
    }
    let global = challenge
        .get("globalName")
        .and_then(|v| v.as_str())
        .unwrap_or("");
    let program = challenge
        .get("program")
        .and_then(|v| v.as_str())
        .unwrap_or("");
    let hash = challenge
        .get("interpreterHash")
        .and_then(|v| v.as_str())
        .unwrap_or("");
    run_job(
        &serde_json::json!({
            "op": "loadvm",
            "script": script,
            "globalName": global,
            "interpreterHash": hash,
            "page": format!("https://music.youtube.com/watch?v={video_id}")
        })
        .to_string(),
        LOADVM_WAIT_SECS,
    )?;
    let (_, _, botguard, _) = run_job(
        &serde_json::json!({
            "op": "botguard",
            "program": program,
            "globalName": global,
            "videoId": binding
        })
        .to_string(),
        POT_WAIT_SECS,
    )?;
    botguard
        .filter(|s| !s.is_empty() && s != "\"\"")
        .ok_or_else(|| "pot: empty botguard".to_string())
}

pub fn obtain_po_token(video_id: &str, integrity: &[u8]) -> Result<String, String> {
    let payload = serde_json::json!({
        "op": "pot",
        "videoId": video_id,
        "integrityBytes": integrity
    })
    .to_string();
    let (_, _, _, pot) = run_job(&payload, POT_WAIT_SECS)?;
    pot.filter(|s| !s.is_empty())
        .ok_or_else(|| "pot: empty token".to_string())
}

fn run_job(payload: &str, timeout_secs: u64) -> JobReply {
    match send_and_recv(payload, timeout_secs) {
        Err(err) if err.contains("sig thread gone") || err.contains("WebView2 not started") => {
            // Runtime install or a crashed view: start one new thread, then send again.
            ensure_sig_thread();
            send_and_recv(payload, timeout_secs)
        }
        other => other,
    }
}

fn send_and_recv(payload: &str, timeout_secs: u64) -> JobReply {
    let rx = send_job(payload)?;
    recv_job(rx, timeout_secs)
}

type JobReply = Result<
    (
        Option<String>,
        Option<String>,
        Option<String>,
        Option<String>,
    ),
    String,
>;

fn send_job(payload: &str) -> Result<mpsc::Receiver<JobReply>, String> {
    ensure_sig_thread();
    let jobs = JOBS.lock().map_err(|_| "cipher unwrap: lock")?;
    let tx = jobs
        .as_ref()
        .ok_or_else(|| "cipher unwrap: WebView2 not started".to_string())?;
    let (reply, rx) = mpsc::channel();
    tx.send(Job {
        payload: payload.to_string(),
        reply,
    })
    .map_err(|_| "cipher unwrap: sig thread gone")?;
    Ok(rx)
}

fn recv_job(
    rx: mpsc::Receiver<JobReply>,
    timeout_secs: u64,
) -> JobReply {
    rx.recv_timeout(Duration::from_secs(timeout_secs))
        .map_err(|e| match e {
            mpsc::RecvTimeoutError::Timeout => "cipher unwrap: timeout".to_string(),
            mpsc::RecvTimeoutError::Disconnected => "cipher unwrap: sig thread gone".to_string(),
        })?
}

#[cfg(windows)]
pub fn boot(_hwnd: HWND, origin: &str) {
    if let Ok(mut slot) = ORIGIN.lock() {
        *slot = origin.trim_end_matches('/').to_string();
    }
    ensure_sig_thread();
}

/// Start `jb2-sig` when no live thread holds the job queue.
fn ensure_sig_thread() {
    #[cfg(not(windows))]
    {
        return;
    }
    #[cfg(windows)]
    {
        let _boot = BOOT.lock().unwrap_or_else(|e| e.into_inner());
        if THREAD_LIVE.load(Ordering::SeqCst) {
            return;
        }
        let origin = ORIGIN
            .lock()
            .map(|slot| slot.clone())
            .unwrap_or_default();
        if origin.is_empty() {
            return;
        }
        let (tx, rx) = mpsc::channel();
        if let Ok(mut jobs) = JOBS.lock() {
            *jobs = Some(tx);
        }
        let gen = THREAD_GEN.fetch_add(1, Ordering::SeqCst) + 1;
        THREAD_LIVE.store(true, Ordering::SeqCst);
        let spawned = std::thread::Builder::new()
            .name("jb2-sig".into())
            .spawn(move || {
                if let Err(e) = run_webview(&origin, rx) {
                    crate::log(format!("internal player sig: {e}"));
                }
                mark_cipher_down();
                // Same lock as spawn. A newer boot must not lose its sender.
                let _boot = BOOT.lock().unwrap_or_else(|e| e.into_inner());
                if THREAD_GEN.load(Ordering::SeqCst) == gen {
                    THREAD_LIVE.store(false, Ordering::SeqCst);
                    if let Ok(mut jobs) = JOBS.lock() {
                        *jobs = None;
                    }
                }
            });
        if spawned.is_err() {
            THREAD_LIVE.store(false, Ordering::SeqCst);
            if THREAD_GEN.load(Ordering::SeqCst) == gen {
                if let Ok(mut jobs) = JOBS.lock() {
                    *jobs = None;
                }
            }
        }
    }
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
        CreateCoreWebView2ControllerCompletedHandler,
        CreateCoreWebView2EnvironmentCompletedHandler, Microsoft::Web::WebView2::Win32::*,
    };
    use windows::Win32::Foundation::E_POINTER;
    use windows::Win32::System::Com::{CoInitializeEx, COINIT_APARTMENTTHREADED};

    unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
    }

    let parent = hidden_parent()?;
    let url = format!("{origin}/sig.html");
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
            clear_runtime_note();
            env
        }
        Err(e) => {
            if env_missing_runtime(&e) {
                note_missing_runtime();
            }
            return Err(e);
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

    let webview = unsafe {
        let _ = controller.SetIsVisible(false);
        controller
            .CoreWebView2()
            .map_err(|e| format!("WebView2 core: {e}"))?
    };
    if let Err(e) = seed_session_cookies(&webview) {
        crate::log(format!("sig cookies: {e}"));
    }
    // The recv loop must not run on about:blank. A job that lands before
    // jb2Unwrap exists fails the unwrap, and High then keeps plaintext 140.
    let mut sig_page = true;
    if let Err(e) = navigate_wait(&webview, &url) {
        crate::log(format!("sig page: {e}"));
        sig_page = false;
    }
    if sig_page {
        mark_cipher_ready();
    }

    let mut on_youtube = false;
    loop {
        pump();
        match rx.recv_timeout(Duration::from_millis(50)) {
            Ok(job) => {
                let op = payload_op(&job.payload);
                let pot = matches!(op, "botguard" | "pot" | "loadvm");
                crate::log(format!(
                    "sig job op={op} payload_len={}",
                    job.payload.len()
                ));
                if pot && !on_youtube {
                    if let Err(e) = navigate_wait(&webview, YT_ORIGIN_PAGE) {
                        let _ = job.reply.send(Err(e));
                        continue;
                    }
                    on_youtube = true;
                } else if !pot && (on_youtube || !sig_page) {
                    if let Err(e) = navigate_wait(&webview, &url) {
                        let _ = job.reply.send(Err(e));
                        continue;
                    }
                    on_youtube = false;
                    sig_page = true;
                    mark_cipher_ready();
                }
                // ExecuteScript does not wait on the page Promise (result is `{}`).
                // Fire the job and poll, same as the pot mint.
                let result = if op == "loadvm" {
                    run_loadvm(&webview, &job.payload)
                } else if pot {
                    run_page_poll(&webview, &job.payload, 25, "jb2PotJob")
                } else {
                    run_page_poll(&webview, &job.payload, 25, "jb2Job")
                };
                if pot {
                    match &result {
                        Ok((_, _, bg, p)) => crate::log(format!(
                            "sig pot ok op={op} botguard_len={} pot_len={}",
                            bg.as_ref().map(|s| s.len()).unwrap_or(0),
                            p.as_ref().map(|s| s.len()).unwrap_or(0)
                        )),
                        Err(e) => crate::log(format!("sig pot err op={op}: {e}")),
                    }
                } else {
                    match &result {
                        Ok((s, n, _, _)) => crate::log(format!(
                            "sig unwrap s_len={} n_len={}",
                            s.as_ref().map(|v| v.len()).unwrap_or(0),
                            n.as_ref().map(|v| v.len()).unwrap_or(0)
                        )),
                        Err(e) => crate::log(format!("sig unwrap err: {e}")),
                    }
                }
                let _ = job.reply.send(result);
            }
            Err(mpsc::RecvTimeoutError::Timeout) => {}
            Err(mpsc::RecvTimeoutError::Disconnected) => return Ok(()),
        }
    }
}

fn seed_session_cookies(
    webview: &webview2_com::Microsoft::Web::WebView2::Win32::ICoreWebView2,
) -> Result<(), String> {
    use webview2_com::CoTaskMemPWSTR;
    use webview2_com::Microsoft::Web::WebView2::Win32::ICoreWebView2_2;
    use windows::core::Interface;

    let Some(header) = super::session::cookie_header() else {
        return Ok(());
    };
    let wv2: ICoreWebView2_2 = webview.cast().map_err(|e| format!("cookie iface: {e}"))?;
    let mgr = unsafe {
        wv2.CookieManager()
            .map_err(|e| format!("cookie mgr: {e}"))?
    };
    let mut n = 0u32;
    for part in header.split(';') {
        let Some((name, value)) = part.trim().split_once('=') else {
            continue;
        };
        if name.is_empty() {
            continue;
        }
        let domain = ".youtube.com";
        let cookie = unsafe {
            let name_w = CoTaskMemPWSTR::from(name);
            let value_w = CoTaskMemPWSTR::from(value);
            let domain_w = CoTaskMemPWSTR::from(domain);
            let path_w = CoTaskMemPWSTR::from("/");
            mgr.CreateCookie(
                *name_w.as_ref().as_pcwstr(),
                *value_w.as_ref().as_pcwstr(),
                *domain_w.as_ref().as_pcwstr(),
                *path_w.as_ref().as_pcwstr(),
            )
            .map_err(|e| format!("create cookie: {e}"))?
        };
        unsafe {
            mgr.AddOrUpdateCookie(&cookie)
                .map_err(|e| format!("set cookie: {e}"))?;
        }
        n += 1;
    }
    crate::log(format!("sig cookies seeded {n}"));
    Ok(())
}

fn payload_op(payload: &str) -> &str {
    if payload.contains("\"op\":\"loadvm\"") {
        "loadvm"
    } else if payload.contains("\"op\":\"botguard\"") {
        "botguard"
    } else if payload.contains("\"op\":\"pot\"") {
        "pot"
    } else {
        "sig"
    }
}

fn run_loadvm(
    webview: &webview2_com::Microsoft::Web::WebView2::Win32::ICoreWebView2,
    payload: &str,
) -> Result<
    (
        Option<String>,
        Option<String>,
        Option<String>,
        Option<String>,
    ),
    String,
> {
    let v: serde_json::Value =
        serde_json::from_str(payload).map_err(|e| format!("loadvm json: {e}"))?;
    let script = v
        .get("script")
        .and_then(|s| s.as_str())
        .ok_or_else(|| "loadvm: no script".to_string())?;
    let global = v.get("globalName").and_then(|s| s.as_str()).unwrap_or("");
    if let Some(page) = v
        .get("page")
        .and_then(|s| s.as_str())
        .filter(|s| !s.is_empty())
    {
        navigate_wait(webview, page)?;
    }
    let _ = exec_js(webview, POT_JS, 10, false);
    crate::log(format!(
        "sig loadvm script={} global={global}",
        script.len()
    ));
    let _ = exec_js(webview, script, 10, false);
    let check = format!(
        "(function(){{var n={}; var g=n&&window[n]; return {{botguard:(g&&g.a)?'ok':'missing',host:location.href}};}})()",
        serde_json::to_string(global).unwrap_or_else(|_| "\"\"".into())
    );
    exec_js(webview, &check, 5, true)
}

fn run_page_poll(
    webview: &webview2_com::Microsoft::Web::WebView2::Win32::ICoreWebView2,
    payload: &str,
    timeout_secs: u64,
    entry: &str,
) -> Result<
    (
        Option<String>,
        Option<String>,
        Option<String>,
        Option<String>,
    ),
    String,
> {
    let _ = exec_js(webview, POT_JS, 10, false);
    let arg = js_json_parse_arg(payload);
    let entry_js = serde_json::to_string(entry).unwrap_or_else(|_| "\"\"".into());
    // YouTube pages break ExecuteScript's Promise wait (result is `{}`). Fire and poll.
    let start = format!(
        "(function(){{window.__jb2PotOut=null;window.__jb2PotErr=null;var fn=window[{entry_js}];if(typeof fn!=='function'){{window.__jb2PotErr='missing '+{entry_js};return {{wait:true}};}}fn(JSON.parse({arg})).then(function(r){{window.__jb2PotOut=r;}},function(e){{window.__jb2PotErr=String(e&&e.message||e);}});return {{wait:true}};}})()"
    );
    let kicked = exec_raw(webview, &start, 5)?;
    crate::log(format!("sig pot start len={}", kicked.len()));
    let deadline = Instant::now() + Duration::from_secs(timeout_secs);
    loop {
        pump();
        let raw = exec_raw(
            webview,
            "(function(){if(window.__jb2PotErr)return {error:String(window.__jb2PotErr),href:location.href}; if(window.__jb2PotOut)return window.__jb2PotOut; return {wait:true};})()",
            5,
        )?;
        if !raw.contains("\"wait\":true") && raw != "{}" && raw != "null" {
            crate::log(format!("sig pot poll len={}", raw.len()));
            return parse_unwrap(&raw);
        }
        if Instant::now() >= deadline {
            return Err(format!("pot: snapshot timeout len={}", raw.len()));
        }
        std::thread::sleep(Duration::from_millis(50));
    }
}

fn js_json_parse_arg(json: &str) -> String {
    serde_json::to_string(json).unwrap_or_else(|_| "\"{}\"".into())
}

fn exec_js(
    webview: &webview2_com::Microsoft::Web::WebView2::Win32::ICoreWebView2,
    script: &str,
    timeout_secs: u64,
    log_raw: bool,
) -> Result<
    (
        Option<String>,
        Option<String>,
        Option<String>,
        Option<String>,
    ),
    String,
> {
    let raw = exec_raw(webview, script, timeout_secs)?;
    if log_raw {
        crate::log(format!("sig exec raw len={}", raw.len()));
    }
    parse_unwrap(&raw)
}

fn exec_raw(
    webview: &webview2_com::Microsoft::Web::WebView2::Win32::ICoreWebView2,
    script: &str,
    timeout_secs: u64,
) -> Result<String, String> {
    use webview2_com::{CoTaskMemPWSTR, ExecuteScriptCompletedHandler};
    let (done_tx, done_rx) = mpsc::channel();
    let js = script.to_string();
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
                Ok(result.to_string())
            };
            let _ = done_tx.send(out);
            error_code
        }),
    );
    match posted {
        Ok(()) => done_rx
            .recv_timeout(Duration::from_secs(timeout_secs))
            .unwrap_or_else(|_| Err("exec timeout".into())),
        Err(e) => Err(format!("ExecuteScript: {e}")),
    }
}

fn navigate_wait(
    webview: &webview2_com::Microsoft::Web::WebView2::Win32::ICoreWebView2,
    url: &str,
) -> Result<(), String> {
    use webview2_com::{CoTaskMemPWSTR, NavigationCompletedEventHandler};
    let (tx, rx) = mpsc::channel();
    let done = tx;
    let handler = NavigationCompletedEventHandler::create(Box::new(move |_sender, _args| {
        let _ = done.send(());
        Ok(())
    }));
    let mut token = Default::default();
    unsafe {
        webview
            .add_NavigationCompleted(&handler, &mut token)
            .map_err(|e| format!("nav handler: {e}"))?;
        let wide = CoTaskMemPWSTR::from(url);
        webview
            .Navigate(*wide.as_ref().as_pcwstr())
            .map_err(|e| format!("navigate: {e}"))?;
    }
    let start = Instant::now();
    loop {
        pump();
        if rx.try_recv().is_ok() {
            break;
        }
        if start.elapsed() > Duration::from_secs(15) {
            let _ = unsafe { webview.remove_NavigationCompleted(token) };
            return Err("navigate timeout".into());
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    let _ = unsafe { webview.remove_NavigationCompleted(token) };
    std::thread::sleep(Duration::from_millis(400));
    Ok(())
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
) -> Result<
    (
        Option<String>,
        Option<String>,
        Option<String>,
        Option<String>,
    ),
    String,
> {
    let parsed: JobOut = job_out_from_exec(raw)?;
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

fn job_out_from_exec(raw: &str) -> Result<JobOut, String> {
    let raw = raw.trim();
    if let Ok(v) = serde_json::from_str::<serde_json::Value>(raw) {
        match v {
            serde_json::Value::String(inner) => serde_json::from_str(&inner)
                .map_err(|e| format!("sig json: {e} len={}", inner.len())),
            serde_json::Value::Object(_) => serde_json::from_value(v).map_err(|e| e.to_string()),
            serde_json::Value::Null => Err("sig json: null".into()),
            other => Err(format!("sig json: unexpected len={}", other.to_string().len())),
        }
    } else {
        let unescaped = raw
            .trim_matches('"')
            .replace("\\\"", "\"")
            .replace("\\\\", "\\");
        serde_json::from_str(&unescaped).map_err(|e| format!("sig json: {e} len={}", raw.len()))
    }
}

fn empty_to_none(s: Option<String>) -> Option<String> {
    s.filter(|s| !s.is_empty())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_exec_object() {
        let out = parse_unwrap(r#"{"botguard":"abc","pot":""}"#).expect("obj");
        assert_eq!(out.2.as_deref(), Some("abc"));
    }

    #[test]
    fn parse_exec_string_wrapped() {
        let out = parse_unwrap(r#""{\"botguard\":\"abc\"}""#).expect("str");
        assert_eq!(out.2.as_deref(), Some("abc"));
    }

    #[test]
    fn parse_exec_error() {
        let err = parse_unwrap(r#"{"error":"botguard: empty snapshot"}"#).unwrap_err();
        assert!(err.contains("empty snapshot"));
    }

    #[test]
    fn missing_runtime_is_the_env_file_miss() {
        assert!(env_missing_runtime("WebView2 env: 0x80070002"));
        assert!(env_missing_runtime("WebView2 env recv"));
        assert!(!env_missing_runtime("sig page: timeout"));
        assert!(!env_missing_runtime("WebView2 controller: boom"));
        assert_eq!(
            MISSING_RUNTIME,
            "The WebView2 Runtime is missing. Install it from https://developer.microsoft.com/microsoft-edge/webview2/. Play still works at Normal."
        );
    }

    #[test]
    fn unwrap_without_boot_is_not_started() {
        // Tests must not call CreateCoreWebView2Environment. No origin means no thread.
        let err = unwrap(Some("s"), None).unwrap_err();
        assert!(err.contains("WebView2 not started"));
        assert!(!THREAD_LIVE.load(Ordering::SeqCst));
        assert!(!cipher_ready());
    }

    #[test]
    fn page_guard_serializes_holders() {
        use std::sync::atomic::{AtomicUsize, Ordering};
        use std::sync::Arc;
        let live = Arc::new(AtomicUsize::new(0));
        let max = Arc::new(AtomicUsize::new(0));
        let mut joins = Vec::new();
        for _ in 0..4 {
            let live = live.clone();
            let max = max.clone();
            joins.push(std::thread::spawn(move || {
                let _page = page_guard();
                let n = live.fetch_add(1, Ordering::SeqCst) + 1;
                max.fetch_max(n, Ordering::SeqCst);
                std::thread::sleep(Duration::from_millis(20));
                live.fetch_sub(1, Ordering::SeqCst);
            }));
        }
        for join in joins {
            join.join().expect("holder");
        }
        assert_eq!(max.load(Ordering::SeqCst), 1);
    }
}
