use crate::server::App;
use std::net::TcpListener;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use tiny_http::{Response, Server};

/// Overlay, Stage, Control Panel, SSE, and audio already hold many sockets.
/// 64 leaves room for polls without letting a GET flood spawn without bound.
const MAX_HANDLERS: usize = 64;
static HANDLERS: AtomicUsize = AtomicUsize::new(0);

struct HandlerSlot;

impl Drop for HandlerSlot {
    fn drop(&mut self) {
        HANDLERS.fetch_sub(1, Ordering::SeqCst);
    }
}

fn try_handler_slot() -> Option<HandlerSlot> {
    loop {
        let n = HANDLERS.load(Ordering::SeqCst);
        if n >= MAX_HANDLERS {
            return None;
        }
        if HANDLERS
            .compare_exchange(n, n + 1, Ordering::SeqCst, Ordering::SeqCst)
            .is_ok()
        {
            return Some(HandlerSlot);
        }
    }
}

struct Runtime {
    server: Arc<Server>,
    worker: Option<JoinHandle<()>>,
}

static STATE: Mutex<Option<Runtime>> = Mutex::new(None);
static APP: Mutex<Option<Arc<App>>> = Mutex::new(None);
static PREFERRED_PORT: Mutex<u16> = Mutex::new(42420);
static ACTUAL_PORT: Mutex<u16> = Mutex::new(42420);
static BIND: Mutex<String> = Mutex::new(String::new());

pub fn init(app: Arc<App>, bind: String, port: u16) {
    *APP.lock().expect("app") = Some(app);
    *BIND.lock().expect("bind") = bind;
    *PREFERRED_PORT.lock().expect("port") = port;
}

pub fn start() -> Result<(), String> {
    let mut guard = STATE.lock().expect("http");
    if guard.is_some() {
        return Ok(());
    }
    let preferred = *PREFERRED_PORT.lock().expect("port");
    let bind = BIND.lock().expect("bind").clone();
    let (listener, port) = listen(&bind, preferred)?;
    *ACTUAL_PORT.lock().expect("port") = port;
    let server = Arc::new(Server::from_listener(listener, None).map_err(|e| e.to_string())?);
    let app = APP
        .lock()
        .expect("app")
        .clone()
        .ok_or("app not initialized")?;
    let srv = server.clone();
    let worker = std::thread::spawn(move || {
        for request in srv.incoming_requests() {
            let Some(slot) = try_handler_slot() else {
                let _ = request.respond(
                    Response::from_string("busy").with_status_code(503),
                );
                continue;
            };
            let app = app.clone();
            std::thread::spawn(move || {
                let _slot = slot;
                app.handle(request);
            });
        }
    });
    *guard = Some(Runtime {
        server,
        worker: Some(worker),
    });
    crate::log(format!("listening on {bind}:{port}"));
    Ok(())
}

pub fn stop() {
    let mut guard = STATE.lock().expect("http");
    if let Some(mut rt) = guard.take() {
        rt.server.unblock();
        if let Some(h) = rt.worker.take() {
            let _ = h.join();
        }
    }
}

pub fn serving_url(path: &str) -> String {
    let port = listen_port();
    format!("http://127.0.0.1:{port}{path}")
}

pub fn listen_port() -> u16 {
    *ACTUAL_PORT.lock().expect("port")
}

/// Saved config for tray startup. Defaults if the store is not up yet.
pub fn stored_config() -> crate::config::Config {
    APP.lock()
        .expect("app")
        .as_ref()
        .and_then(|app| app.store.get().ok())
        .unwrap_or_default()
}

fn listen(bind: &str, port: u16) -> Result<(TcpListener, u16), String> {
    TcpListener::bind(format!("{bind}:{port}"))
        .map(|l| (l, port))
        .map_err(|e| format!("cannot bind {bind}:{port}: {e}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bad_bind_is_not_port_in_use() {
        let err = listen("not-an-ip", 42420).unwrap_err();
        assert!(err.contains("cannot bind not-an-ip:42420"));
        assert!(!err.contains("already in use"));
    }

    #[test]
    fn handler_slots_stop_at_the_cap() {
        let mut held = Vec::new();
        for _ in 0..MAX_HANDLERS {
            held.push(try_handler_slot().expect("slot"));
        }
        assert!(try_handler_slot().is_none());
        held.pop();
        assert!(try_handler_slot().is_some());
    }
}
