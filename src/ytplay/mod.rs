//! In-process YouTube speaker: InnerTube URL, rodio AAC, local queue.

mod audio;
mod innertube;
pub mod login;
pub mod session;
pub mod sig;

use crate::events::EventBus;
use serde_json::{json, Value};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;

use audio::NativeAudio;
use innertube::Innertube;

#[derive(Clone, Debug)]
pub struct Track {
    pub video_id: String,
    pub title: String,
    pub artist: String,
    pub duration: i32,
    pub kind: String,
}

impl Track {
    pub fn from_ids(video_id: &str, title: &str, artist: &str, duration: i32) -> Self {
        Self {
            video_id: video_id.to_string(),
            title: title.to_string(),
            artist: artist.to_string(),
            duration,
            kind: "request".into(),
        }
    }

    pub fn as_seed(mut self) -> Self {
        self.kind = "seed".into();
        self
    }
}

struct Inner {
    innertube: Innertube,
    audio: Option<NativeAudio>,
    queue: Vec<Track>,
    index: Option<usize>,
    paused: bool,
    loading: bool,
    generation: u64,
    last_error: String,
    volume: f32,
    /// Last non-zero percent. Mute applies 0; unmute restores this.
    last_unmuted: i32,
    /// Playhead to publish while `audio` is taken out for a blocking seek.
    seek_pos: Option<f64>,
    audio_itag: i64,
    audio_bitrate: i64,
    audio_stream: String,
    /// Stored preset: "" | low | normal | high. Effective ceiling is chosen at play time.
    audio_quality: String,
}

pub struct Hub {
    inner: Mutex<Inner>,
    events: EventBus,
}

impl Hub {
    pub fn new(events: EventBus) -> Arc<Self> {
        let hub = Arc::new(Self {
            inner: Mutex::new(Inner {
                innertube: Innertube::new(),
                audio: None,
                queue: Vec::new(),
                index: None,
                paused: true,
                loading: false,
                generation: 0,
                last_error: String::new(),
                volume: 1.0,
                last_unmuted: 100,
                seek_pos: None,
                audio_itag: 0,
                audio_bitrate: 0,
                audio_stream: String::new(),
                audio_quality: String::new(),
            }),
            events,
        });
        let tick = Arc::clone(&hub);
        thread::Builder::new()
            .name("jb2-playhead".into())
            .spawn(move || tick.run_clock())
            .ok();
        hub
    }

    pub fn player_script(&self) -> Option<String> {
        let innertube = self.inner.lock().expect("player").innertube.clone();
        innertube.prime();
        innertube.player_js()
    }

    pub fn now(&self) -> Value {
        let g = self.inner.lock().expect("player");
        let (title, artist, video_id, duration) = match g.index.and_then(|i| g.queue.get(i)) {
            Some(t) => (
                t.title.clone(),
                t.artist.clone(),
                t.video_id.clone(),
                t.duration as f64,
            ),
            None => (String::new(), String::new(), String::new(), 0.0),
        };
        let pos = g
            .audio
            .as_ref()
            .map(|a| a.pos())
            .or(g.seek_pos)
            .unwrap_or(0.0);
        let total = g
            .audio
            .as_ref()
            .map(|a| a.total())
            .filter(|d| *d > 0.0)
            .unwrap_or(duration);
        json!({
            "videoId": video_id,
            "title": title,
            "artist": artist,
            "paused": g.paused,
            "position": pos,
            "duration": total,
            "hasSignal": g.index.is_some(),
            "audioItag": g.audio_itag,
            "audioBitrate": g.audio_bitrate,
            "audioStream": g.audio_stream,
            "lastError": g.last_error,
        })
    }

    pub fn queue_items(&self) -> Vec<Value> {
        let g = self.inner.lock().expect("player");
        g.queue
            .iter()
            .enumerate()
            .map(|(i, t)| {
                let kind = match g.index {
                    Some(cur) if i == cur => "current",
                    Some(cur) if i < cur => "previous",
                    _ => "next",
                };
                json!({
                    "title": t.title,
                    "artist": t.artist,
                    "videoId": t.video_id,
                    "queueIndex": i,
                    "kind": kind,
                    "duration": t.duration
                })
            })
            .collect()
    }

    pub fn current_video_id(&self) -> String {
        let g = self.inner.lock().expect("player");
        g.index
            .and_then(|i| g.queue.get(i))
            .map(|t| t.video_id.clone())
            .unwrap_or_default()
    }

    /// Paused or no current row. Loading a track is not silent (`paused` is false then).
    pub fn is_silent(&self) -> bool {
        let g = self.inner.lock().expect("player");
        g.paused || g.index.is_none()
    }

    pub fn contains(&self, video_id: &str) -> bool {
        let g = self.inner.lock().expect("player");
        g.queue
            .iter()
            .any(|t| t.video_id.eq_ignore_ascii_case(video_id))
    }

    pub fn search(&self, query: &str) -> Result<Value, String> {
        let innertube = self.inner.lock().expect("player").innertube.clone();
        innertube.search(query)
    }

    pub fn last_error(&self) -> String {
        self.inner.lock().expect("player").last_error.clone()
    }

    pub fn audio_stream(&self) -> (i64, i64, String) {
        let g = self.inner.lock().expect("player");
        (g.audio_itag, g.audio_bitrate, g.audio_stream.clone())
    }

    pub fn set_last_error(&self, err: impl Into<String>) {
        self.inner.lock().expect("player").last_error = err.into();
    }

    /// Stored preset for the next track. Does not reopen the stream that is playing.
    pub fn set_audio_quality(&self, stored: &str) {
        self.inner.lock().expect("player").audio_quality =
            crate::config::normalize_audio_quality(stored).to_string();
    }

    pub fn set_volume(&self, pct: i32) {
        let pct = pct.clamp(0, 100);
        let v = pct as f32 / 100.0;
        let mut g = self.inner.lock().expect("player");
        if pct > 0 {
            g.last_unmuted = pct;
        }
        g.volume = v;
        if let Some(a) = g.audio.as_mut() {
            a.set_volume(v);
        }
    }

    /// Silence at 0, or restore the last non-zero percent. Returns the applied percent.
    pub fn toggle_mute(&self) -> i32 {
        let (current, last) = {
            let g = self.inner.lock().expect("player");
            ((g.volume * 100.0).round() as i32, g.last_unmuted)
        };
        let next = if current == 0 { last } else { 0 };
        self.set_volume(next);
        next
    }

    pub fn play_pause(&self, play: bool) -> Result<(), String> {
        let retry = {
            let mut g = self.inner.lock().expect("player");
            if play {
                if g.audio.is_none() && g.seek_pos.is_none() && !g.loading && g.index.is_some() {
                    g.index
                } else {
                    g.paused = false;
                    if let Some(a) = g.audio.as_mut() {
                        a.play();
                    }
                    None
                }
            } else {
                g.paused = true;
                if let Some(a) = g.audio.as_mut() {
                    a.pause();
                }
                None
            }
        };
        if let Some(idx) = retry {
            return self.play_at(idx);
        }
        self.emit_song();
        Ok(())
    }

    pub fn seek(&self, seconds: f64) -> Result<(), String> {
        let seconds = seconds.max(0.0);
        let (audio, gen) = {
            let mut g = self.inner.lock().expect("player");
            g.seek_pos = Some(seconds);
            (g.audio.take(), g.generation)
        };
        let Some(mut audio) = audio else {
            self.emit_song();
            return Ok(());
        };
        let mut target = seconds;
        let mut seek_err;
        loop {
            seek_err = audio.seek(target).err();
            let mut g = self.inner.lock().expect("player");
            if g.generation != gen {
                break;
            }
            apply_sink(&mut audio, &g);
            if let Some(next) = g.seek_pos {
                if (next - target).abs() > f64::EPSILON {
                    target = next;
                    continue;
                }
            }
            if g.audio.is_none() {
                g.audio = Some(audio);
            }
            g.seek_pos = None;
            break;
        }
        self.emit_song();
        match seek_err {
            Some(e) => Err(e),
            None => Ok(()),
        }
    }

    pub fn skip(&self, delta: i32) -> Result<(), String> {
        self.skip_delta(delta, false)
    }

    pub fn remove_at(&self, index: usize) -> Result<(), String> {
        let mut g = self.inner.lock().expect("player");
        if index >= g.queue.len() {
            return Err("bad queue index".into());
        }
        let current = g.index.unwrap_or(0);
        g.queue.remove(index);
        if g.queue.is_empty() {
            g.index = None;
            pause_end(&mut g);
            drop(g);
            self.emit_song();
            return Ok(());
        }
        if index < current {
            g.index = Some(current - 1);
        } else if index == current {
            let at = index.min(g.queue.len() - 1);
            drop(g);
            return self.play_at(at);
        }
        Ok(())
    }

    pub fn move_item(&self, from: usize, to: usize) -> Result<(), String> {
        let mut g = self.inner.lock().expect("player");
        if from >= g.queue.len() || to > g.queue.len() {
            return Err("bad queue index".into());
        }
        let item = g.queue.remove(from);
        let insert = if from < to { to - 1 } else { to }.min(g.queue.len());
        g.queue.insert(insert, item);
        if let Some(i) = g.index {
            g.index = Some(adjust_index(i, from, to, g.queue.len()));
        }
        Ok(())
    }

    pub fn clear_upcoming(&self) {
        let mut g = self.inner.lock().expect("player");
        if let Some(i) = g.index {
            g.queue.truncate(i + 1);
        } else {
            g.queue.clear();
        }
    }

    pub fn queue_ids(&self) -> Vec<String> {
        let g = self.inner.lock().expect("player");
        g.queue
            .iter()
            .map(|t| t.video_id.to_ascii_lowercase())
            .collect()
    }

    pub fn current_index(&self) -> i32 {
        let g = self.inner.lock().expect("player");
        g.index.map(|i| i as i32).unwrap_or(-1)
    }

    /// Insert after current + earlier requests. `now` inserts after current and plays.
    pub fn enqueue(&self, track: Track, now: bool) -> Result<usize, String> {
        self.push_track(track, now, false)
    }

    /// Chat request: optional drop of upcoming seed, then insert.
    pub fn enqueue_request(&self, track: Track, now: bool, clear_seed: bool) -> Result<usize, String> {
        self.push_track(track, now, clear_seed)
    }

    fn push_track(&self, track: Track, now: bool, clear_seed: bool) -> Result<usize, String> {
        let (at, load) = {
            let mut g = self.inner.lock().expect("player");
            if clear_seed {
                clear_upcoming_seed(&mut g);
            }
            let at = if now {
                g.index.map(|i| i + 1).unwrap_or(0).min(g.queue.len())
            } else if track.kind == "seed" {
                g.queue.len()
            } else {
                insert_slot(&g)
            };
            g.queue.insert(at, track);
            let load = if now {
                Some(begin_play(&mut g, at)?)
            } else {
                None
            };
            (at, load)
        };
        if let Some(load) = load {
            // Row is in the list even if the URL fails; Play retries.
            let _ = self.finish_play(load);
        }
        Ok(at)
    }

    pub fn play_index_of(&self, video_id: &str) -> Result<(), String> {
        let idx = {
            let g = self.inner.lock().expect("player");
            g.queue
                .iter()
                .position(|t| t.video_id.eq_ignore_ascii_case(video_id))
                .ok_or_else(|| "video not in queue".to_string())?
        };
        self.play_at(idx)
    }

    pub fn play_at(&self, idx: usize) -> Result<(), String> {
        let load = {
            let mut g = self.inner.lock().expect("player");
            begin_play(&mut g, idx)?
        };
        self.finish_play(load)
    }

    fn skip_delta(&self, delta: i32, only_if_ended: bool) -> Result<(), String> {
        let load = {
            let mut g = self.inner.lock().expect("player");
            if only_if_ended && !is_ended(&g) {
                return Ok(());
            }
            let Some(i) = g.index else {
                return Ok(());
            };
            let n = i as i32 + delta;
            if n < 0 || n as usize >= g.queue.len() {
                if delta > 0 {
                    pause_end(&mut g);
                    drop(g);
                    self.emit_song();
                    self.emit_queue_refresh();
                }
                return Ok(());
            }
            Some(begin_play(&mut g, n as usize)?)
        };
        if let Some(load) = load {
            self.finish_play(load)?;
        }
        Ok(())
    }

    fn finish_play(&self, load: (Track, u64, Innertube)) -> Result<(), String> {
        let (meta, gen, innertube) = load;
        let stored = self.inner.lock().expect("player").audio_quality.clone();
        let ceiling = innertube::AudioCeiling::from_effective(
            crate::config::effective_audio_quality(&stored, session::snapshot().premium),
        );
        let picks = match innertube.audio_urls(&meta.video_id, ceiling) {
            Ok(v) => v,
            Err(e) => {
                self.fail_play(gen, &e);
                return Err(e);
            }
        };
        {
            let g = self.inner.lock().expect("player");
            if g.generation != gen {
                return Ok(());
            }
        }
        let mut last = "no playable audio URL from Innertube".to_string();
        let mut opened = None;
        for picked in picks {
            let itag = picked.itag;
            let bitrate = picked.bitrate;
            let label = picked.label;
            let buf = audio::HttpSeekBuf::start(picked.url, picked.ua, 0);
            match audio::live_decode(buf) {
                Ok(d) => {
                    crate::log(format!(
                        "speaker {label} {}",
                        if picked.ua == innertube::UA_WEB {
                            "web"
                        } else {
                            "plain"
                        }
                    ));
                    opened = Some((d, itag, bitrate, label));
                    break;
                }
                Err(e) => {
                    crate::log(format!("speaker skip itag {itag}: {e}"));
                    last = e;
                }
            }
        }
        let Some((decoder, itag, bitrate, label)) = opened else {
            self.fail_play(gen, &last);
            return Err(last);
        };
        {
            let mut g = self.inner.lock().expect("player");
            if g.generation != gen {
                return Ok(());
            }
            let mut audio = match NativeAudio::new(g.volume) {
                Ok(a) => a,
                Err(e) => {
                    g.loading = false;
                    g.paused = true;
                    g.last_error = e.clone();
                    clear_stream(&mut g);
                    return Err(e);
                }
            };
            let dur = if meta.duration > 0 {
                Some(meta.duration as f64)
            } else {
                None
            };
            if let Err(e) = audio.load(decoder, dur) {
                g.loading = false;
                g.paused = true;
                g.last_error = e.clone();
                clear_stream(&mut g);
                return Err(e);
            }
            apply_sink(&mut audio, &g);
            g.audio = Some(audio);
            g.loading = false;
            g.last_error.clear();
            g.audio_itag = itag;
            g.audio_bitrate = bitrate;
            g.audio_stream = label;
        }
        self.emit_song();
        self.emit_queue_refresh();
        Ok(())
    }

    fn fail_play(&self, gen: u64, err: &str) {
        let mut g = self.inner.lock().expect("player");
        if g.generation == gen {
            g.loading = false;
            g.paused = true;
            g.last_error = err.to_string();
            clear_stream(&mut g);
        }
    }

    fn run_clock(&self) {
        loop {
            thread::sleep(Duration::from_millis(400));
            let (ended, live) = {
                let g = self.inner.lock().expect("player");
                (is_ended(&g), g.generation > 0)
            };
            if ended {
                let _ = self.skip_delta(1, true);
            }
            if live {
                self.emit_song();
            }
        }
    }

    fn emit_song(&self) {
        self.events.emit("song", &self.now());
    }

    fn emit_queue_refresh(&self) {
        self.events.emit("queue", &json!({"refresh": true}));
    }
}

fn clear_stream(g: &mut Inner) {
    g.audio_itag = 0;
    g.audio_bitrate = 0;
    g.audio_stream.clear();
}

fn pause_end(g: &mut Inner) {
    g.paused = true;
    g.loading = false;
    if let Some(a) = g.audio.as_mut() {
        a.stop();
    }
}

fn apply_sink(audio: &mut NativeAudio, g: &Inner) {
    audio.set_volume(g.volume);
    if g.paused {
        audio.pause();
    } else {
        audio.play();
    }
}

fn is_ended(g: &Inner) -> bool {
    g.generation > 0
        && !g.paused
        && !g.loading
        && g.audio.as_ref().map(|a| a.empty()).unwrap_or(false)
        && g.index.is_some()
}

/// Claim this row before Innertube. Later loads with an older generation stop.
fn begin_play(g: &mut Inner, idx: usize) -> Result<(Track, u64, Innertube), String> {
    if idx >= g.queue.len() {
        return Err("bad queue index".into());
    }
    g.index = Some(idx);
    g.paused = false;
    g.loading = true;
    g.last_error.clear();
    g.generation += 1;
    g.audio = None;
    g.seek_pos = None;
    clear_stream(g);
    Ok((g.queue[idx].clone(), g.generation, g.innertube.clone()))
}

fn clear_upcoming_seed(g: &mut Inner) {
    let start = g.index.map(|i| i + 1).unwrap_or(0);
    let mut i = start;
    while i < g.queue.len() {
        if g.queue[i].kind == "request" {
            i += 1;
        } else {
            g.queue.remove(i);
        }
    }
}

fn insert_slot(g: &Inner) -> usize {
    let Some(i) = g.index else {
        return g.queue.len();
    };
    let mut at = i + 1;
    while at < g.queue.len() && g.queue[at].kind == "request" {
        at += 1;
    }
    at
}

fn adjust_index(index: usize, from: usize, to: usize, len: usize) -> usize {
    if index == from {
        let insert_at = if from < to { to - 1 } else { to };
        return insert_at.min(len.saturating_sub(1));
    }
    let mut i = index;
    if from < index {
        i -= 1;
    }
    let insert_at = if from < to { to - 1 } else { to };
    if insert_at <= i {
        i += 1;
    }
    i.min(len.saturating_sub(1))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn insert_after_current() {
        let g = Inner {
            innertube: Innertube::new(),
            audio: None,
            queue: vec![
                Track::from_ids("a", "A", "", 1),
                Track::from_ids("b", "B", "", 1).as_seed(),
            ],
            index: Some(0),
            paused: true,
            loading: false,
            generation: 0,
            last_error: String::new(),
            volume: 1.0,
            last_unmuted: 100,
            seek_pos: None,
            audio_itag: 0,
            audio_bitrate: 0,
            audio_stream: String::new(),
            audio_quality: String::new(),
        };
        assert_eq!(insert_slot(&g), 1);
    }

    #[test]
    fn seed_enqueue_appends_in_order() {
        let hub = Hub::new(EventBus::new());
        {
            let mut g = hub.inner.lock().expect("player");
            g.queue.push(Track::from_ids("p", "P", "", 1));
            g.index = Some(0);
        }
        hub.enqueue(Track::from_ids("a", "A", "", 1).as_seed(), false)
            .expect("a");
        hub.enqueue(Track::from_ids("b", "B", "", 1).as_seed(), false)
            .expect("b");
        hub.enqueue(Track::from_ids("c", "C", "", 1).as_seed(), false)
            .expect("c");
        let ids = hub.queue_ids();
        assert_eq!(ids, ["p", "a", "b", "c"]);
    }

    #[test]
    fn clear_upcoming_seed_keeps_requests() {
        let mut g = Inner {
            innertube: Innertube::new(),
            audio: None,
            queue: vec![
                Track::from_ids("p", "P", "", 1),
                Track::from_ids("r", "R", "", 1),
                Track::from_ids("s", "S", "", 1).as_seed(),
            ],
            index: Some(0),
            paused: true,
            loading: false,
            generation: 0,
            last_error: String::new(),
            volume: 1.0,
            last_unmuted: 100,
            seek_pos: None,
            audio_itag: 0,
            audio_bitrate: 0,
            audio_stream: String::new(),
            audio_quality: String::new(),
        };
        clear_upcoming_seed(&mut g);
        assert_eq!(
            g.queue.iter().map(|t| t.video_id.as_str()).collect::<Vec<_>>(),
            ["p", "r"]
        );
    }

    #[test]
    fn insert_after_requests_before_seed() {
        let g = Inner {
            innertube: Innertube::new(),
            audio: None,
            queue: vec![
                Track::from_ids("a", "A", "", 1),
                Track::from_ids("b", "B", "", 1),
                Track::from_ids("c", "C", "", 1).as_seed(),
            ],
            index: Some(0),
            paused: true,
            loading: false,
            generation: 0,
            last_error: String::new(),
            volume: 1.0,
            last_unmuted: 100,
            seek_pos: None,
            audio_itag: 0,
            audio_bitrate: 0,
            audio_stream: String::new(),
            audio_quality: String::new(),
        };
        assert_eq!(insert_slot(&g), 2);
    }

    #[test]
    fn skip_past_last_pauses() {
        let hub = Hub::new(EventBus::new());
        {
            let mut g = hub.inner.lock().expect("player");
            g.queue.push(Track::from_ids("a", "A", "", 1));
            g.index = Some(0);
            g.paused = false;
            g.generation = 1;
        }
        hub.skip(1).expect("skip");
        let now = hub.now();
        assert_eq!(now["paused"], true);
        assert_eq!(now["videoId"], "a");
        assert!(hub.is_silent());
    }

    #[test]
    fn silent_when_paused_with_index() {
        let hub = Hub::new(EventBus::new());
        {
            let mut g = hub.inner.lock().expect("player");
            g.queue.push(Track::from_ids("a", "A", "", 1));
            g.index = Some(0);
            g.paused = true;
        }
        assert!(hub.is_silent());
        {
            let mut g = hub.inner.lock().expect("player");
            g.paused = false;
        }
        assert!(!hub.is_silent());
    }

    #[test]
    fn queue_kinds_follow_index_not_row_role() {
        let hub = Hub::new(EventBus::new());
        {
            let mut g = hub.inner.lock().expect("player");
            g.queue.push(Track::from_ids("same", "A", "", 1));
            g.queue.push(Track::from_ids("same", "B", "", 1).as_seed());
            g.index = Some(1);
        }
        let items = hub.queue_items();
        assert_eq!(items[0]["kind"], "previous");
        assert_eq!(items[1]["kind"], "current");
        assert_eq!(items[0]["videoId"], items[1]["videoId"]);
        assert_eq!(items[1]["title"], "B");
    }

    #[test]
    fn begin_play_clears_seek_pos_and_advances_generation() {
        let mut g = Inner {
            innertube: Innertube::new(),
            audio: None,
            queue: vec![
                Track::from_ids("a", "A", "", 1),
                Track::from_ids("b", "B", "", 1),
                Track::from_ids("c", "C", "", 1),
            ],
            index: Some(0),
            paused: true,
            loading: false,
            generation: 1,
            last_error: String::new(),
            volume: 1.0,
            last_unmuted: 100,
            seek_pos: Some(42.0),
            audio_itag: 0,
            audio_bitrate: 0,
            audio_stream: String::new(),
            audio_quality: String::new(),
        };
        let (_, gen1, _) = begin_play(&mut g, 1).expect("first");
        assert_eq!(g.index, Some(1));
        assert_eq!(g.seek_pos, None);
        assert_eq!(gen1, 2);
        let (_, gen2, _) = begin_play(&mut g, 2).expect("second");
        assert_eq!(g.index, Some(2));
        assert!(gen2 > gen1);
    }

    #[test]
    fn ended_is_false_without_audio() {
        let g = Inner {
            innertube: Innertube::new(),
            audio: None,
            queue: vec![Track::from_ids("a", "A", "", 1)],
            index: Some(0),
            paused: false,
            loading: false,
            generation: 1,
            last_error: String::new(),
            volume: 1.0,
            last_unmuted: 100,
            seek_pos: Some(10.0),
            audio_itag: 0,
            audio_bitrate: 0,
            audio_stream: String::new(),
            audio_quality: String::new(),
        };
        assert!(!is_ended(&g));
    }

    #[test]
    fn play_pause_records_pause_without_audio() {
        let hub = Hub::new(EventBus::new());
        {
            let mut g = hub.inner.lock().expect("player");
            g.queue.push(Track::from_ids("a", "A", "", 1));
            g.index = Some(0);
            g.generation = 1;
            g.seek_pos = Some(5.0);
            g.paused = false;
        }
        hub.play_pause(false).expect("pause");
        let g = hub.inner.lock().expect("player");
        assert!(g.paused);
        assert_eq!(g.seek_pos, Some(5.0));
    }

    #[test]
    fn now_keeps_seek_target_without_audio() {
        let hub = Hub::new(EventBus::new());
        {
            let mut g = hub.inner.lock().expect("player");
            g.queue.push(Track::from_ids("a", "A", "", 90));
            g.index = Some(0);
            g.generation = 1;
            g.seek_pos = Some(42.0);
        }
        let now = hub.now();
        assert_eq!(now["position"], 42.0);
        assert_eq!(now["videoId"], "a");
    }

    #[test]
    fn toggle_mute_restores_last_nonzero() {
        let hub = Hub::new(EventBus::new());
        hub.set_volume(40);
        assert_eq!(hub.toggle_mute(), 0);
        assert_eq!(hub.toggle_mute(), 40);
        hub.set_volume(0);
        assert_eq!(hub.toggle_mute(), 40);
    }
}
