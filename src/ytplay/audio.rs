//! googlevideo Range buffer + rodio AAC decode.

use std::collections::VecDeque;
use std::io::{self, Read, Seek, SeekFrom};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::mpsc::{self, Receiver};
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant};

use rodio::Source;

use super::innertube;

pub struct HttpSeekBuf {
    state: Arc<BufState>,
    pos: u64,
    owner: bool,
}

struct BufState {
    inner: Mutex<Inner>,
    cv: Condvar,
    cancel: Arc<AtomicBool>,
}

struct Inner {
    data: Vec<u8>,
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

    fn take_want_restart(&mut self) -> Option<u64> {
        match self.want {
            Some(w) if w < self.base || w > self.buffered_end() => self.want.take(),
            _ => None,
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
            if let Some(err) = &g.err {
                return Err(io::Error::other(err.clone()));
            }
            let pos = self.pos;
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
            g = self.state.cv.wait(g).unwrap();
        }
    }
}

impl Seek for HttpSeekBuf {
    fn seek(&mut self, from: SeekFrom) -> io::Result<u64> {
        let g = self.state.inner.lock().unwrap();
        let end = g.total.unwrap_or(g.base + g.data.len() as u64);
        let next = match from {
            SeekFrom::Start(n) => n,
            SeekFrom::Current(delta) => self.pos.saturating_add_signed(delta),
            SeekFrom::End(delta) => end.saturating_add_signed(delta),
        };
        drop(g);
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
                            state.cv.notify_all();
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
        self.q.lock().unwrap().clear();
        match rx.recv_timeout(Duration::from_secs(8)) {
            Ok(Ok(())) => Ok(()),
            _ => Err(rodio::source::SeekError::NotSupported {
                underlying_source: "LiveStream",
            }),
        }
    }
}

/// Copies each sample the sink pulls. Volume is applied here because rodio scales after the source.
struct TapSource {
    inner: LiveStream,
    tap: crate::audio::PcmTap,
    volume: Arc<AtomicU32>,
}

impl Iterator for TapSource {
    type Item = f32;

    fn next(&mut self) -> Option<Self::Item> {
        let sample = self.inner.next()?;
        let volume = f32::from_bits(self.volume.load(Ordering::Relaxed)).clamp(0.0, 1.0);
        self.tap.push_sample(sample * volume);
        Some(sample)
    }
}

impl Source for TapSource {
    fn current_span_len(&self) -> Option<usize> {
        self.inner.current_span_len()
    }

    fn channels(&self) -> u16 {
        self.inner.channels()
    }

    fn sample_rate(&self) -> u32 {
        self.inner.sample_rate()
    }

    fn total_duration(&self) -> Option<Duration> {
        self.inner.total_duration()
    }

    fn try_seek(&mut self, pos: Duration) -> Result<(), rodio::source::SeekError> {
        self.inner.try_seek(pos)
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

pub fn live_decode(buf: HttpSeekBuf) -> Result<LiveStream, String> {
    let (byte_len, _) = buf.wait_buffered(32 * 1024)?;
    let state = buf.state.clone();
    let decoder = open_decoder(buf, byte_len)?;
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
    std::thread::Builder::new()
        .name("jb2-decode".into())
        .spawn(move || {
            let mut decoder = decoder;
            loop {
                if cancel_pump.load(Ordering::SeqCst) {
                    return;
                }
                if let Some(cmd) = seek_pump.lock().unwrap().take() {
                    q_pump.lock().unwrap().clear();
                    eof_pump.store(false, Ordering::SeqCst);
                    let r = decoder
                        .try_seek(cmd.pos)
                        .map_err(|err| format!("seek: {err}"));
                    let _ = cmd.done.send(r);
                }
                let Some(s) = decoder.next() else {
                    if cancel_pump.load(Ordering::SeqCst) {
                        return;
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
    })
}

pub struct NativeAudio {
    stream: rodio::OutputStream,
    sink: rodio::Sink,
    total: Option<f64>,
    clock_at: Instant,
    clock_offset: f64,
    clock_running: bool,
    /// A track was loaded into this device. `stop` keeps it; `unload` clears it.
    loaded: bool,
    /// Set from the cpal error callback. The stream does not recover on its own.
    broken: Arc<AtomicBool>,
    /// Fires once when the decoder appended in `load` ends. The playhead thread takes it.
    end_rx: Option<Receiver<()>>,
    tap: Option<crate::audio::PcmTap>,
    tap_volume: Arc<AtomicU32>,
    /// Name passed to `open_output`. Empty means this open followed Windows default.
    want: String,
    /// `output_target_name` at open. Empty want uses this to notice a Windows default change
    /// even when the default itself failed and a fallback device was opened.
    opened_target: String,
}

impl NativeAudio {
    pub fn new(volume: f32, tap: Option<crate::audio::PcmTap>, want: &str) -> Result<Self, String> {
        let broken = Arc::new(AtomicBool::new(false));
        let opened_target = output_target_name(want);
        let stream = open_output(&broken, want)?;
        let sink = rodio::Sink::connect_new(stream.mixer());
        let volume = volume.clamp(0.0, 1.0);
        sink.set_volume(volume);
        Ok(Self {
            stream,
            sink,
            total: None,
            clock_at: Instant::now(),
            clock_offset: 0.0,
            clock_running: false,
            loaded: false,
            broken,
            end_rx: None,
            tap,
            tap_volume: Arc::new(AtomicU32::new(volume.to_bits())),
            want: want.trim().to_string(),
            opened_target,
        })
    }

    /// Saved name this stream was opened for. Empty follows Windows default.
    pub fn want(&self) -> &str {
        &self.want
    }

    /// Target name at open. Empty want compares this to the current Windows default.
    pub fn opened_target(&self) -> &str {
        &self.opened_target
    }

    /// The output device reported an error. The next open must build a new stream.
    pub fn failed(&self) -> bool {
        self.broken.load(Ordering::SeqCst)
    }

    pub fn set_volume(&mut self, volume: f32) {
        let volume = volume.clamp(0.0, 1.0);
        self.sink.set_volume(volume);
        self.tap_volume.store(volume.to_bits(), Ordering::Relaxed);
    }

    /// True after `load` until `unload`. The device can be open while this is false.
    pub fn has_track(&self) -> bool {
        self.loaded
    }

    /// Swap the decoder on the open output stream.
    ///
    /// Always a new rodio sink. `append` after `stop` waits on the callback, and `Sink`
    /// does not expose that stopped flag, so an ended track cannot take the safe branch.
    pub fn load(&mut self, decoder: LiveStream, duration: Option<f64>) -> Result<(), String> {
        let volume = self.sink.volume();
        let sink = rodio::Sink::connect_new(self.stream.mixer());
        self.sink = sink;
        self.sink.set_volume(volume);
        let dec_dur = decoder.total_duration().map(|d| d.as_secs_f64());
        self.total = dec_dur.or(duration).filter(|d| *d > 0.0);
        if let Some(tap) = &self.tap {
            tap.set_format(decoder.sample_rate(), decoder.channels());
            self.sink.append(TapSource {
                inner: decoder,
                tap: tap.clone(),
                volume: Arc::clone(&self.tap_volume),
            });
        } else {
            self.sink.append(decoder);
        }
        // Queued after the song. `next` runs once the decoder returns None, which is the
        // sink end. The playhead thread waits on this instead of polling.
        let (tx, rx) = mpsc::channel();
        self.end_rx = Some(rx);
        self.sink
            .append(rodio::source::EmptyCallback::new(Box::new(move || {
                let _ = tx.send(());
            })));
        self.arm_clock(0.0, true);
        self.loaded = true;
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

    /// Drop the decoder and forget the track. The output stream stays open.
    pub fn unload(&mut self) {
        self.loaded = false;
        self.stop();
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

    /// One-shot. Armed by `load`. `None` after the playhead thread has taken it.
    pub fn take_end(&mut self) -> Option<Receiver<()>> {
        self.end_rx.take()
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

/// Host outputs for Settings. `default` marks the current Windows default.
pub fn list_output_devices() -> Vec<(String, bool)> {
    use rodio::cpal::traits::{DeviceTrait, HostTrait};
    let host = rodio::cpal::default_host();
    let default_name = host
        .default_output_device()
        .and_then(|device| device.name().ok())
        .unwrap_or_default();
    let mut devices = Vec::new();
    if let Ok(list) = host.output_devices() {
        for device in list {
            let Ok(name) = device.name() else { continue };
            if name.trim().is_empty() {
                continue;
            }
            let is_default =
                !default_name.is_empty() && name.eq_ignore_ascii_case(&default_name);
            devices.push((name, is_default));
        }
    }
    devices
}

/// Name `open_output` tries first. Blank or missing want uses the Windows default.
pub fn output_target_name(want: &str) -> String {
    let (default_name, listed) = host_output_names();
    first_output_name(want, &default_name, &listed)
}

fn host_output_names() -> (String, Vec<String>) {
    use rodio::cpal::traits::{DeviceTrait, HostTrait};
    // Read the default endpoint itself. The Settings list can miss it when a
    // name read fails, and follow-default still has to see Windows move.
    let default_name = rodio::cpal::default_host()
        .default_output_device()
        .and_then(|device| device.name().ok())
        .unwrap_or_default();
    let names = list_output_devices()
        .into_iter()
        .map(|(name, _)| name)
        .collect();
    (default_name, names)
}

/// First name to open. A listed name wins. Blank or missing uses `default`.
fn first_output_name(want: &str, default: &str, listed: &[String]) -> String {
    let want = want.trim();
    if !want.is_empty() {
        if let Some(name) = listed.iter().find(|name| name.eq_ignore_ascii_case(want)) {
            return name.clone();
        }
    }
    default.to_string()
}

/// Named device when it is present, otherwise the Windows default, then any other.
/// `open_default_stream` cannot take an error callback, and without one a dead
/// device stays dead for the rest of the process.
fn open_output(
    broken: &Arc<AtomicBool>,
    want: &str,
) -> Result<rodio::OutputStream, String> {
    use rodio::cpal::traits::{DeviceTrait, HostTrait};
    let host = rodio::cpal::default_host();
    let mut last = "audio output: no device".to_string();
    let open = |device: rodio::Device| {
        let flag = broken.clone();
        rodio::OutputStreamBuilder::from_device(device)
            .and_then(|b| {
                b.with_error_callback(move |err| {
                    flag.store(true, Ordering::SeqCst);
                    crate::log(format!("speaker output error: {err}"));
                })
                .open_stream_or_fallback()
            })
            .map_err(|e| format!("audio output: {e}"))
    };
    let want = want.trim();
    if !want.is_empty() {
        if let Ok(devices) = host.output_devices() {
            for device in devices {
                let name = device.name().unwrap_or_default();
                if name.eq_ignore_ascii_case(want) {
                    match open(device) {
                        Ok(stream) => return Ok(stream),
                        Err(e) => {
                            last = e;
                            break;
                        }
                    }
                }
            }
        }
        crate::log(format!(
            "speaker output {want} unavailable, using Windows default"
        ));
    }
    if let Some(device) = host.default_output_device() {
        match open(device) {
            Ok(stream) => return Ok(stream),
            Err(e) => last = e,
        }
    }
    let devices = host
        .output_devices()
        .map_err(|e| format!("audio output: {e}"))?;
    for device in devices {
        if let Ok(stream) = open(device) {
            return Ok(stream);
        }
    }
    Err(last)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn first_output_name_follows_want_then_default() {
        let listed = vec!["Speakers".into(), "ESI".into()];
        assert_eq!(first_output_name("", "Speakers", &listed), "Speakers");
        assert_eq!(first_output_name("esi", "Speakers", &listed), "ESI");
        assert_eq!(
            first_output_name("Missing", "Speakers", &listed),
            "Speakers"
        );
    }
}
