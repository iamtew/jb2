//! googlevideo Range buffer + rodio AAC decode.

use std::collections::VecDeque;
use std::io::{self, Read, Seek, SeekFrom};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant};

use rodio::Source;

use super::innertube;

/// Keep enough of byte 0 for MP4 `moov` after a Range jump into `mdat`.
const HEAD_KEEP: usize = 256 * 1024;

pub struct HttpSeekBuf {
    state: Arc<BufState>,
    pos: u64,
    owner: bool,
}

struct BufState {
    inner: Mutex<Inner>,
    cv: Condvar,
    cancel: Arc<AtomicBool>,
    interrupt: AtomicBool,
}

struct Inner {
    data: Vec<u8>,
    head: Vec<u8>,
    base: u64,
    total: Option<u64>,
    duration: Option<f64>,
    want: Option<u64>,
    range_eof: bool,
    opened: bool,
    err: Option<String>,
}

impl Inner {
    fn buffered_end(&self) -> u64 {
        self.base + self.data.len() as u64
    }

    fn is_complete(&self) -> bool {
        self.total
            .map(|t| self.buffered_end() >= t)
            .unwrap_or(false)
    }

    fn in_head(&self, pos: u64) -> bool {
        pos < self.head.len() as u64
    }

    fn capture_head(&mut self) {
        if self.base != 0 {
            return;
        }
        let n = self.data.len().min(HEAD_KEEP);
        if n > self.head.len() {
            self.head.clear();
            self.head.extend_from_slice(&self.data[..n]);
        }
    }

    fn take_want_restart(&mut self) -> Option<u64> {
        let w = self.want?;
        if self.in_head(w) {
            self.want = None;
            return None;
        }
        if w < self.base || w > self.buffered_end() {
            self.want.take()
        } else {
            None
        }
    }

    fn begin_get(&mut self, start: u64, byte_len: Option<u64>, duration: Option<f64>) {
        if let Some(n) = byte_len {
            self.total = Some(n);
        }
        if duration.is_some() {
            self.duration = duration;
        }
        let cont = start == self.buffered_end();
        if !cont {
            self.capture_head();
            self.base = start;
            self.data.clear();
        }
        self.range_eof = false;
        self.opened = true;
        self.want = None;
    }
}

impl HttpSeekBuf {
    pub fn start(url: String, ua: &'static str, start: u64) -> Self {
        let buf = Self::with_base(start);
        let state = buf.state.clone();
        let cookie = super::session::cookie_header();
        let _ = std::thread::Builder::new()
            .name("jb2-http".into())
            .spawn(move || fill_loop(url, ua, state, cookie));
        buf
    }

    fn with_base(base: u64) -> Self {
        Self {
            state: Arc::new(BufState {
                inner: Mutex::new(Inner {
                    data: Vec::new(),
                    head: Vec::new(),
                    base,
                    total: None,
                    duration: None,
                    want: None,
                    range_eof: false,
                    opened: false,
                    err: None,
                }),
                cv: Condvar::new(),
                cancel: Arc::new(AtomicBool::new(false)),
                interrupt: AtomicBool::new(false),
            }),
            pos: base,
            owner: true,
        }
    }

    pub fn wait_buffered(&self, min: usize) -> Result<(Option<u64>, Option<f64>), String> {
        let mut g = self.state.inner.lock().unwrap();
        while !g.opened && g.err.is_none() && !self.state.cancel.load(Ordering::SeqCst) {
            g = self.state.cv.wait(g).unwrap();
        }
        if let Some(err) = &g.err {
            return Err(err.clone());
        }
        while g.data.len() < min
            && !g.range_eof
            && g.err.is_none()
            && !self.state.cancel.load(Ordering::SeqCst)
        {
            g = self.state.cv.wait(g).unwrap();
        }
        if let Some(err) = &g.err {
            return Err(err.clone());
        }
        Ok((g.total, g.duration))
    }

    fn share(&self) -> Self {
        Self {
            state: self.state.clone(),
            pos: self.pos,
            owner: false,
        }
    }

    fn from_state(state: Arc<BufState>, pos: u64) -> Self {
        Self {
            state,
            pos,
            owner: false,
        }
    }
}

impl Drop for HttpSeekBuf {
    fn drop(&mut self) {
        if self.owner {
            self.state.cancel.store(true, Ordering::SeqCst);
            self.state.cv.notify_all();
        }
    }
}

impl Read for HttpSeekBuf {
    fn read(&mut self, out: &mut [u8]) -> io::Result<usize> {
        if out.is_empty() {
            return Ok(0);
        }
        let mut g = self.state.inner.lock().unwrap();
        loop {
            if self.state.cancel.load(Ordering::SeqCst) {
                return Ok(0);
            }
            if self.state.interrupt.load(Ordering::SeqCst) {
                return Err(io::Error::from(io::ErrorKind::Interrupted));
            }
            if let Some(err) = &g.err {
                return Err(io::Error::other(err.clone()));
            }
            let pos = self.pos;
            if g.in_head(pos) {
                let off = pos as usize;
                let n = (g.head.len() - off).min(out.len());
                out[..n].copy_from_slice(&g.head[off..off + n]);
                self.pos += n as u64;
                return Ok(n);
            }
            let end = g.base + g.data.len() as u64;
            if pos >= g.base && pos < end {
                let off = (pos - g.base) as usize;
                let n = (end - pos).min(out.len() as u64) as usize;
                out[..n].copy_from_slice(&g.data[off..off + n]);
                self.pos += n as u64;
                return Ok(n);
            }
            if g.total.map(|t| pos >= t).unwrap_or(false) {
                return Ok(0);
            }
            if pos < g.base || pos > end {
                g.want = Some(pos);
                g.range_eof = false;
                self.state.cv.notify_all();
            } else if g.range_eof {
                return Ok(0);
            }
            g = self
                .state
                .cv
                .wait_timeout(g, Duration::from_millis(50))
                .unwrap()
                .0;
        }
    }
}

impl Seek for HttpSeekBuf {
    fn seek(&mut self, from: SeekFrom) -> io::Result<u64> {
        let g = self.state.inner.lock().unwrap();
        let end = g.total.unwrap_or(g.buffered_end());
        let next = match from {
            SeekFrom::Start(n) => n,
            SeekFrom::Current(delta) => self.pos.saturating_add_signed(delta),
            SeekFrom::End(delta) => end.saturating_add_signed(delta),
        };
        drop(g);
        // Only move the cursor. Setting `want` here made the decoder's open-time
        // SeekFrom::End jump the Range GET to EOF and wipe the start of the file.
        self.pos = next;
        Ok(next)
    }
}

fn fill_loop(url: String, ua: &'static str, state: Arc<BufState>, cookie: Option<String>) {
    let mut start = {
        let g = state.inner.lock().unwrap();
        g.base
    };
    let mut stalls = 0u8;
    loop {
        if state.cancel.load(Ordering::SeqCst) {
            return;
        }
        {
            let mut g = state.inner.lock().unwrap();
            if let Some(w) = g.take_want_restart() {
                start = w;
            }
        }
        match innertube::audio_get(&url, ua, start, cookie.as_deref()) {
            Err(err) => {
                let retry = {
                    let mut g = state.inner.lock().unwrap();
                    let next = g.buffered_end();
                    if !g.is_complete() && stalls < 8 && next > 0 {
                        stalls += 1;
                        Some(next)
                    } else {
                        g.err = Some(err);
                        g.opened = true;
                        state.cv.notify_all();
                        None
                    }
                };
                match retry {
                    Some(next) => {
                        start = next;
                        std::thread::sleep(Duration::from_millis(200));
                        continue;
                    }
                    None => return,
                }
            }
            Ok((mut reader, byte_len, duration)) => {
                {
                    let mut g = state.inner.lock().unwrap();
                    g.begin_get(start, byte_len, duration);
                    state.cv.notify_all();
                }
                let mut chunk = [0u8; 16 * 1024];
                loop {
                    if state.cancel.load(Ordering::SeqCst) {
                        return;
                    }
                    {
                        let mut g = state.inner.lock().unwrap();
                        if let Some(w) = g.take_want_restart() {
                            start = w;
                            break;
                        }
                    }
                    match reader.read(&mut chunk) {
                        Ok(0) => {
                            let mut g = state.inner.lock().unwrap();
                            if !g.is_complete() && stalls < 8 {
                                stalls += 1;
                                start = g.buffered_end();
                                g.range_eof = false;
                                state.cv.notify_all();
                                break;
                            }
                            g.range_eof = true;
                            state.cv.notify_all();
                            loop {
                                if state.cancel.load(Ordering::SeqCst) {
                                    return;
                                }
                                if let Some(w) = g.take_want_restart() {
                                    start = w;
                                    break;
                                }
                                g = state
                                    .cv
                                    .wait_timeout(g, Duration::from_millis(50))
                                    .unwrap()
                                    .0;
                            }
                            break;
                        }
                        Ok(n) => {
                            stalls = 0;
                            let mut g = state.inner.lock().unwrap();
                            g.data.extend_from_slice(&chunk[..n]);
                            g.capture_head();
                            state.cv.notify_all();
                            if let Some(w) = g.take_want_restart() {
                                start = w;
                                break;
                            }
                        }
                        Err(_) => {
                            let mut g = state.inner.lock().unwrap();
                            if g.is_complete() || stalls >= 8 {
                                g.err = Some("stream body".into());
                                g.opened = true;
                                state.cv.notify_all();
                                return;
                            }
                            stalls += 1;
                            start = g.buffered_end();
                            state.cv.notify_all();
                            break;
                        }
                    }
                }
            }
        }
    }
}

struct SeekCmd {
    pos: Duration,
    done: std::sync::mpsc::SyncSender<Result<(), String>>,
}

pub struct LiveStream {
    q: Arc<Mutex<VecDeque<f32>>>,
    eof: Arc<AtomicBool>,
    state: Arc<BufState>,
    seek: Arc<Mutex<Option<SeekCmd>>>,
    channels: u16,
    sample_rate: u32,
    total: Option<Duration>,
    _owner: HttpSeekBuf,
}

impl Drop for LiveStream {
    fn drop(&mut self) {
        self.state.cancel.store(true, Ordering::SeqCst);
        self.state.cv.notify_all();
    }
}

impl Iterator for LiveStream {
    type Item = f32;

    fn next(&mut self) -> Option<Self::Item> {
        if let Ok(mut q) = self.q.lock() {
            if let Some(s) = q.pop_front() {
                return Some(s);
            }
        }
        if self.eof.load(Ordering::SeqCst) || self.state.cancel.load(Ordering::SeqCst) {
            return None;
        }
        Some(0.0)
    }
}

impl Source for LiveStream {
    fn current_span_len(&self) -> Option<usize> {
        None
    }

    fn channels(&self) -> u16 {
        self.channels
    }

    fn sample_rate(&self) -> u32 {
        self.sample_rate
    }

    fn total_duration(&self) -> Option<Duration> {
        self.total
    }

    fn try_seek(&mut self, pos: Duration) -> Result<(), rodio::source::SeekError> {
        let (done, rx) = std::sync::mpsc::sync_channel(1);
        *self.seek.lock().unwrap() = Some(SeekCmd { pos, done });
        self.state.interrupt.store(true, Ordering::SeqCst);
        self.state.cv.notify_all();
        self.q.lock().unwrap().clear();
        match rx.recv_timeout(Duration::from_secs(8)) {
            Ok(Ok(())) => Ok(()),
            _ => {
                self.state.interrupt.store(false, Ordering::SeqCst);
                self.state.cv.notify_all();
                Err(rodio::source::SeekError::NotSupported {
                    underlying_source: "LiveStream",
                })
            }
        }
    }
}

fn open_decoder(
    buf: HttpSeekBuf,
    byte_len: Option<u64>,
) -> Result<rodio::Decoder<HttpSeekBuf>, String> {
    let mut b = rodio::Decoder::builder().with_data(buf);
    if let Some(n) = byte_len.filter(|n| *n > 0) {
        b = b.with_byte_len(n).with_seekable(true);
    }
    b.build().map_err(|err| format!("audio decode: {err}"))
}

fn seek_decoder(
    decoder: &mut rodio::Decoder<HttpSeekBuf>,
    pos: Duration,
    state: &Arc<BufState>,
) -> Result<(), String> {
    if decoder.try_seek(pos).is_ok() {
        return Ok(());
    }
    let byte_len = state.inner.lock().unwrap().total;
    let mut next = open_decoder(HttpSeekBuf::from_state(state.clone(), 0), byte_len)?;
    next.try_seek(pos).map_err(|err| format!("seek: {err}"))?;
    *decoder = next;
    Ok(())
}

pub fn live_decode(buf: HttpSeekBuf) -> Result<LiveStream, String> {
    let (byte_len, _) = buf.wait_buffered(32 * 1024)?;
    let state = buf.state.clone();
    let decoder = open_decoder(buf.share(), byte_len)?;
    let channels = decoder.channels();
    let sample_rate = decoder.sample_rate();
    if channels == 0 || sample_rate == 0 {
        return Err("audio decode: empty format".into());
    }
    let total = decoder.total_duration();
    let q = Arc::new(Mutex::new(VecDeque::new()));
    let eof = Arc::new(AtomicBool::new(false));
    let seek = Arc::new(Mutex::new(Option::<SeekCmd>::None));
    let cap = (sample_rate as usize)
        .saturating_mul(channels as usize)
        .max(1);
    let q_pump = q.clone();
    let eof_pump = eof.clone();
    let seek_pump = seek.clone();
    let cancel_pump = state.cancel.clone();
    let state_pump = state.clone();
    std::thread::Builder::new()
        .name("jb2-decode".into())
        .spawn(move || {
            let mut decoder = decoder;
            loop {
                if cancel_pump.load(Ordering::SeqCst) {
                    return;
                }
                if let Some(cmd) = seek_pump.lock().unwrap().take() {
                    state_pump.interrupt.store(false, Ordering::SeqCst);
                    q_pump.lock().unwrap().clear();
                    eof_pump.store(false, Ordering::SeqCst);
                    let r = seek_decoder(&mut decoder, cmd.pos, &state_pump);
                    if r.is_ok() {
                        if let Some(s) = decoder.next() {
                            q_pump.lock().unwrap().push_back(s);
                        }
                    }
                    let _ = cmd.done.send(r);
                    continue;
                }
                if state_pump.interrupt.load(Ordering::SeqCst) {
                    std::thread::sleep(Duration::from_millis(1));
                    continue;
                }
                let Some(s) = decoder.next() else {
                    if cancel_pump.load(Ordering::SeqCst) {
                        return;
                    }
                    if state_pump.interrupt.load(Ordering::SeqCst)
                        || seek_pump.lock().unwrap().is_some()
                    {
                        continue;
                    }
                    eof_pump.store(true, Ordering::SeqCst);
                    loop {
                        if cancel_pump.load(Ordering::SeqCst) {
                            return;
                        }
                        if seek_pump.lock().unwrap().is_some() {
                            break;
                        }
                        std::thread::sleep(Duration::from_millis(5));
                    }
                    continue;
                };
                loop {
                    if cancel_pump.load(Ordering::SeqCst) {
                        return;
                    }
                    if seek_pump.lock().unwrap().is_some() {
                        break;
                    }
                    let n = q_pump.lock().unwrap().len();
                    if n < cap {
                        q_pump.lock().unwrap().push_back(s);
                        break;
                    }
                    std::thread::sleep(Duration::from_millis(5));
                }
            }
        })
        .map_err(|err| format!("decode thread: {err}"))?;
    let t0 = Instant::now();
    loop {
        if state.cancel.load(Ordering::SeqCst) {
            return Err("stream cancelled".into());
        }
        if q.lock().unwrap().front().is_some() {
            break;
        }
        if eof.load(Ordering::SeqCst) {
            return Err("audio decode: no samples".into());
        }
        if t0.elapsed() > Duration::from_secs(20) {
            state.cancel.store(true, Ordering::SeqCst);
            state.cv.notify_all();
            return Err("audio decode: timeout".into());
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    Ok(LiveStream {
        q,
        eof,
        state,
        seek,
        channels,
        sample_rate,
        total,
        _owner: buf,
    })
}

pub struct NativeAudio {
    _stream: rodio::OutputStream,
    sink: rodio::Sink,
    total: Option<f64>,
    clock_at: Instant,
    clock_offset: f64,
    clock_running: bool,
}

impl NativeAudio {
    pub fn new(volume: f32) -> Result<Self, String> {
        let stream = rodio::OutputStreamBuilder::open_default_stream()
            .map_err(|e| format!("audio output: {e}"))?;
        let sink = rodio::Sink::connect_new(stream.mixer());
        sink.set_volume(volume.clamp(0.0, 1.0));
        Ok(Self {
            _stream: stream,
            sink,
            total: None,
            clock_at: Instant::now(),
            clock_offset: 0.0,
            clock_running: false,
        })
    }

    pub fn set_volume(&mut self, volume: f32) {
        self.sink.set_volume(volume.clamp(0.0, 1.0));
    }

    pub fn load(&mut self, decoder: LiveStream, duration: Option<f64>) -> Result<(), String> {
        let dec_dur = decoder.total_duration().map(|d| d.as_secs_f64());
        self.total = dec_dur.or(duration).filter(|d| *d > 0.0);
        self.sink.append(decoder);
        self.arm_clock(0.0, true);
        self.sink.play();
        Ok(())
    }

    pub fn play(&mut self) {
        if !self.clock_running {
            self.arm_clock(self.playhead(), true);
        }
        self.sink.play();
    }

    pub fn pause(&mut self) {
        if self.clock_running {
            self.arm_clock(self.playhead(), false);
        }
        self.sink.pause();
    }

    pub fn stop(&mut self) {
        self.arm_clock(0.0, false);
        self.sink.stop();
        self.total = None;
    }

    pub fn seek(&mut self, seconds: f64) -> Result<(), String> {
        let mut seconds = seconds.max(0.0);
        if let Some(total) = self.total {
            seconds = seconds.min((total - 0.25).max(0.0));
        }
        if self.sink.empty() {
            return Err("seek: empty".into());
        }
        self.sink
            .try_seek(Duration::from_secs_f64(seconds))
            .map_err(|err| format!("seek: {err}"))?;
        self.arm_clock(seconds, self.clock_running);
        Ok(())
    }

    pub fn pos(&self) -> f64 {
        self.playhead()
    }

    pub fn total(&self) -> f64 {
        self.total.unwrap_or(0.0)
    }

    pub fn empty(&self) -> bool {
        self.sink.empty()
    }

    fn arm_clock(&mut self, offset: f64, running: bool) {
        self.clock_offset = offset.max(0.0);
        self.clock_at = Instant::now();
        self.clock_running = running;
    }

    fn playhead(&self) -> f64 {
        let mut t = self.clock_offset;
        if self.clock_running {
            t += self.clock_at.elapsed().as_secs_f64();
        }
        if let Some(total) = self.total {
            t.min(total)
        } else {
            t
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn inner() -> Inner {
        Inner {
            data: Vec::new(),
            head: Vec::new(),
            base: 0,
            total: None,
            duration: None,
            want: None,
            range_eof: false,
            opened: false,
            err: None,
        }
    }

    #[test]
    fn begin_get_keeps_head_prefix() {
        let mut g = inner();
        g.data = vec![7; 300];
        g.begin_get(1_000_000, Some(2_000_000), None);
        assert_eq!(g.head.len(), 300);
        assert_eq!(g.head[0], 7);
        assert_eq!(g.base, 1_000_000);
        assert!(g.data.is_empty());
    }

    #[test]
    fn begin_get_caps_head_at_keep() {
        let mut g = inner();
        g.data = vec![1; HEAD_KEEP + 50];
        g.begin_get(9_000, Some(20_000), None);
        assert_eq!(g.head.len(), HEAD_KEEP);
        assert_eq!(g.base, 9_000);
    }

    #[test]
    fn take_want_skips_head_bytes() {
        let mut g = inner();
        g.head = vec![0; 100];
        g.base = 1_000;
        g.want = Some(50);
        assert!(g.take_want_restart().is_none());
        assert!(g.want.is_none());
    }

    #[test]
    fn seek_to_end_does_not_set_want() {
        let mut buf = HttpSeekBuf::with_base(0);
        {
            let mut g = buf.state.inner.lock().unwrap();
            g.total = Some(1_000_000);
            g.data = vec![0; 32 * 1024];
        }
        buf.seek(SeekFrom::End(0)).unwrap();
        assert_eq!(buf.pos, 1_000_000);
        assert!(buf.state.inner.lock().unwrap().want.is_none());
        buf.seek(SeekFrom::Start(0)).unwrap();
        assert_eq!(buf.pos, 0);
        assert!(buf.state.inner.lock().unwrap().want.is_none());
    }

    #[test]
    fn capture_head_grows_while_base_is_zero() {
        let mut g = inner();
        g.data = vec![3; 80];
        g.capture_head();
        assert_eq!(g.head.len(), 80);
        g.data = vec![3; 120];
        g.capture_head();
        assert_eq!(g.head.len(), 120);
        g.base = 500;
        g.data = vec![9; 200];
        g.capture_head();
        assert_eq!(g.head.len(), 120);
    }
}
