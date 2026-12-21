use serde_json::Value;
use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::RecvTimeoutError;
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant};

/// Pad an SSE frame to one TCP segment.
///
/// ponytail: tiny_http has no set_nodelay. Windows delayed-ACK holds a short
/// write ~200ms. Spaces go on a `:` comment line so EventSource ignores them.
pub fn pad_sse_frame(frame: &str) -> String {
    let mut s = frame.trim_end().to_string();
    s.push_str("\n:");
    if s.len() + 2 < 1600 {
        s.push_str(&" ".repeat(1600 - 2 - s.len()));
    }
    s.push_str("\n\n");
    s
}

/// ponytail: overlay + Stage + a handful of Admin docks.
const MAX_SUBSCRIBERS: usize = 16;
/// ponytail: 32 queued queue/chat/other frames per tab. Overlay and song keep the latest.
const MAILBOX_CAP: usize = 32;

struct Frame {
    kind: String,
    body: String,
}

struct Mailbox {
    frames: Mutex<VecDeque<Frame>>,
    cv: Condvar,
    closed: AtomicBool,
}

impl Mailbox {
    fn new() -> Arc<Self> {
        Arc::new(Self {
            frames: Mutex::new(VecDeque::new()),
            cv: Condvar::new(),
            closed: AtomicBool::new(false),
        })
    }

    fn push(&self, kind: &str, body: String) -> bool {
        if self.closed.load(Ordering::SeqCst) {
            return false;
        }
        let mut frames = self.frames.lock().expect("mailbox");
        if kind == "overlay" || kind == "song" {
            frames.retain(|frame| frame.kind != kind);
            frames.push_back(Frame {
                kind: kind.to_string(),
                body,
            });
        } else {
            frames.push_back(Frame {
                kind: kind.to_string(),
                body,
            });
            loop {
                let queued = frames
                    .iter()
                    .filter(|frame| frame.kind != "overlay" && frame.kind != "song")
                    .count();
                if queued <= MAILBOX_CAP {
                    break;
                }
                let Some(i) = frames
                    .iter()
                    .position(|frame| frame.kind != "overlay" && frame.kind != "song")
                else {
                    break;
                };
                frames.remove(i);
            }
        }
        self.cv.notify_one();
        true
    }
}

/// Receiver for one `/api/events` subscriber.
pub struct EventRx {
    inner: Arc<Mailbox>,
}

impl Drop for EventRx {
    fn drop(&mut self) {
        self.inner.closed.store(true, Ordering::SeqCst);
        self.inner.cv.notify_all();
    }
}

impl EventRx {
    pub fn recv_timeout(&self, timeout: Duration) -> Result<String, RecvTimeoutError> {
        let deadline = Instant::now() + timeout;
        let mut frames = self.inner.frames.lock().expect("mailbox");
        loop {
            if let Some(frame) = frames.pop_front() {
                return Ok(frame.body);
            }
            if self.inner.closed.load(Ordering::SeqCst) {
                return Err(RecvTimeoutError::Disconnected);
            }
            let now = Instant::now();
            if now >= deadline {
                return Err(RecvTimeoutError::Timeout);
            }
            let waited = self
                .inner
                .cv
                .wait_timeout(frames, deadline.saturating_duration_since(now))
                .expect("mailbox");
            frames = waited.0;
            if waited.1.timed_out() && frames.is_empty() {
                return Err(RecvTimeoutError::Timeout);
            }
        }
    }
}

#[derive(Clone)]
pub struct EventBus {
    clients: Arc<Mutex<Vec<Arc<Mailbox>>>>,
}

impl EventBus {
    pub fn new() -> Self {
        Self {
            clients: Arc::new(Mutex::new(Vec::new())),
        }
    }

    pub fn emit(&self, kind: &str, data: &Value) {
        let frame = format!("event: {kind}\ndata: {data}\n\n");
        let mut clients = self.clients.lock().expect("events");
        clients.retain(|mailbox| mailbox.push(kind, frame.clone()));
    }

    pub fn subscribe(&self) -> Option<EventRx> {
        let mut clients = self.clients.lock().expect("events");
        clients.retain(|mailbox| !mailbox.closed.load(Ordering::SeqCst));
        if clients.len() >= MAX_SUBSCRIBERS {
            return None;
        }
        let mailbox = Mailbox::new();
        clients.push(Arc::clone(&mailbox));
        Some(EventRx { inner: mailbox })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use std::time::Duration;

    #[test]
    fn bus_broadcasts_and_drops_dead() {
        let bus = EventBus::new();
        let rx = bus.subscribe().unwrap();
        bus.emit("queue", &json!({}));
        let frame = rx.recv_timeout(Duration::from_secs(1)).unwrap();
        assert!(frame.contains("event: queue"), "{frame}");
        assert!(frame.contains("data: {}"), "{frame}");
        drop(rx);
        bus.emit("queue", &json!({}));
    }

    #[test]
    fn bus_caps_subscribers() {
        let bus = EventBus::new();
        let mut held = Vec::new();
        for _ in 0..MAX_SUBSCRIBERS {
            held.push(bus.subscribe().unwrap());
        }
        assert!(bus.subscribe().is_none());
        drop(held);
        assert!(bus.subscribe().is_some());
    }

    #[test]
    fn bus_keeps_overlay_frames_when_slow() {
        let bus = EventBus::new();
        let rx = bus.subscribe().unwrap();
        for i in 0..32 {
            bus.emit("overlay", &json!({ "x": i }));
        }
        let mut last = String::new();
        let mut overlays = 0;
        while let Ok(frame) = rx.recv_timeout(Duration::from_millis(10)) {
            if frame.contains("event: overlay") {
                overlays += 1;
                last = frame;
            }
        }
        assert_eq!(overlays, 1, "{last}");
        assert!(last.contains("\"x\":31"), "{last}");
    }

    #[test]
    fn bus_caps_queue_frames_when_slow() {
        let bus = EventBus::new();
        let rx = bus.subscribe().unwrap();
        for i in 0..(MAILBOX_CAP + 8) {
            bus.emit("queue", &json!({ "n": i }));
        }
        let mut queues = 0;
        let mut last = String::new();
        while let Ok(frame) = rx.recv_timeout(Duration::from_millis(10)) {
            if frame.contains("event: queue") {
                queues += 1;
                last = frame;
            }
        }
        assert_eq!(queues, MAILBOX_CAP);
        assert!(last.contains(&format!("\"n\":{}", MAILBOX_CAP + 7)), "{last}");
    }

    #[test]
    fn pad_sse_frame_comment_and_size() {
        let padded = pad_sse_frame("event: overlay\ndata: {\"x\":1}\n\n");
        assert!(padded.contains("event: overlay"), "{padded}");
        assert!(padded.contains("data: {\"x\":1}"), "{padded}");
        assert!(padded.contains("\n:"), "{padded}");
        assert!(padded.len() >= 1600, "{}", padded.len());
        assert!(padded.ends_with("\n\n"));
        let data_line = padded
            .lines()
            .find(|line| line.starts_with("data: "))
            .unwrap();
        assert_eq!(data_line, "data: {\"x\":1}");
    }
}
