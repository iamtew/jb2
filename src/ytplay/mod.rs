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
        let pos = g.audio.as_ref().map(|a| a.pos()).unwrap_or(0.0);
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
            "hasSignal": g.index.is_some()
        })
    }

    pub fn queue_items(&self) -> Vec<Value> {
        let g = self.inner.lock().expect("player");
        g.queue
            .iter()
            .enumerate()
            .map(|(i, t)| {
                json!({
                    "title": t.title,
                    "artist": t.artist,
                    "videoId": t.video_id,
                    "queueIndex": i,
                    "kind": t.kind,
                    "duration": t.duration
                })
            })
            .collect()
    }

    pub fn queue_len(&self) -> usize {
        self.inner.lock().expect("player").queue.len()
    }

    pub fn current_video_id(&self) -> String {
        let g = self.inner.lock().expect("player");
        g.index
            .and_then(|i| g.queue.get(i))
            .map(|t| t.video_id.clone())
            .unwrap_or_default()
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

    pub fn set_last_error(&self, err: impl Into<String>) {
        self.inner.lock().expect("player").last_error = err.into();
    }

    pub fn play_pause(&self, play: bool) -> Result<(), String> {
        let mut g = self.inner.lock().expect("player");
        if let Some(a) = g.audio.as_mut() {
            if play {
                a.play();
                g.paused = false;
            } else {
                a.pause();
                g.paused = true;
            }
        }
        drop(g);
        self.emit_song();
        Ok(())
    }

    pub fn seek(&self, seconds: f64) -> Result<(), String> {
        let (mut audio, gen) = {
            let mut g = self.inner.lock().expect("player");
            (g.audio.take(), g.generation)
        };
        if let Some(a) = audio.as_mut() {
            let _ = a.seek(seconds)?;
        }
        {
            let mut g = self.inner.lock().expect("player");
            if g.generation == gen && g.audio.is_none() {
                g.audio = audio;
            }
        }
        self.emit_song();
        Ok(())
    }

    pub fn skip(&self, delta: i32) -> Result<(), String> {
        let next_id = {
            let mut g = self.inner.lock().expect("player");
            let Some(i) = g.index else {
                return Ok(());
            };
            let n = i as i32 + delta;
            if n < 0 || n as usize >= g.queue.len() {
                if delta > 0 {
                    pause_end(&mut g);
                    drop(g);
                    self.emit_song();
                }
                return Ok(());
            }
            g.queue[n as usize].video_id.clone()
        };
        self.play_index_of(&next_id)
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
            let id = g.queue[index.min(g.queue.len() - 1)].video_id.clone();
            drop(g);
            return self.play_index_of(&id);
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

    /// Insert after current + earlier requests. `now` inserts after current and plays.
    pub fn enqueue(&self, track: Track, now: bool) -> Result<usize, String> {
        let play_id = track.video_id.clone();
        let idle = {
            let mut g = self.inner.lock().expect("player");
            if now {
                let at = g.index.map(|i| i + 1).unwrap_or(0).min(g.queue.len());
                g.queue.insert(at, track);
                true
            } else {
                let at = insert_slot(&g);
                g.queue.insert(at, track);
                g.index.is_none()
            }
        };
        if now || idle {
            self.play_index_of(&play_id)?;
        }
        let g = self.inner.lock().expect("player");
        Ok(g.queue
            .iter()
            .position(|t| t.video_id == play_id)
            .unwrap_or(0))
    }

    pub fn play_video(
        &self,
        video_id: &str,
        title: &str,
        artist: &str,
        duration: i32,
    ) -> Result<(), String> {
        self.enqueue(Track::from_ids(video_id, title, artist, duration), true)?;
        Ok(())
    }

    pub fn play_index_of(&self, video_id: &str) -> Result<(), String> {
        let (url, ua, meta, gen) = {
            let mut g = self.inner.lock().expect("player");
            let idx = g
                .queue
                .iter()
                .position(|t| t.video_id.eq_ignore_ascii_case(video_id))
                .ok_or_else(|| "video not in queue".to_string())?;
            g.index = Some(idx);
            g.paused = false;
            g.loading = true;
            g.last_error.clear();
            g.generation += 1;
            if let Some(a) = g.audio.as_mut() {
                a.stop();
            }
            let meta = g.queue[idx].clone();
            let gen = g.generation;
            let innertube = g.innertube.clone();
            drop(g);
            let (url, ua) = match innertube.audio_url(&meta.video_id) {
                Ok(v) => v,
                Err(e) => {
                    self.fail_play(gen, &e);
                    return Err(e);
                }
            };
            let g = self.inner.lock().expect("player");
            if g.generation != gen {
                return Ok(());
            }
            (url, ua, meta, gen)
        };
        let buf = audio::HttpSeekBuf::start(url, ua, 0);
        let decoder = match audio::live_decode(buf) {
            Ok(d) => d,
            Err(e) => {
                self.fail_play(gen, &e);
                return Err(e);
            }
        };
        {
            let mut g = self.inner.lock().expect("player");
            if g.generation != gen {
                return Ok(());
            }
            if g.audio.is_none() {
                match NativeAudio::new() {
                    Ok(a) => g.audio = Some(a),
                    Err(e) => {
                        g.loading = false;
                        g.paused = true;
                        g.last_error = e.clone();
                        return Err(e);
                    }
                }
            }
            let dur = if meta.duration > 0 {
                Some(meta.duration as f64)
            } else {
                None
            };
            if let Err(e) = g.audio.as_mut().expect("audio").load(decoder, dur) {
                g.loading = false;
                g.paused = true;
                g.last_error = e.clone();
                return Err(e);
            }
            g.paused = false;
            g.loading = false;
            g.last_error.clear();
        }
        self.emit_song();
        Ok(())
    }

    fn fail_play(&self, gen: u64, err: &str) {
        let mut g = self.inner.lock().expect("player");
        if g.generation == gen {
            g.loading = false;
            g.paused = true;
            g.last_error = err.to_string();
        }
    }

    fn run_clock(&self) {
        loop {
            thread::sleep(Duration::from_millis(400));
            let (ended, live) = {
                let g = self.inner.lock().expect("player");
                let live = g.generation > 0;
                let ended = live
                    && !g.paused
                    && !g.loading
                    && g.audio.as_ref().map(|a| a.empty()).unwrap_or(false)
                    && g.index.is_some();
                (ended, live)
            };
            if ended {
                let _ = self.skip(1);
            }
            if live {
                self.emit_song();
            }
        }
    }

    fn emit_song(&self) {
        self.events.emit("song", &self.now());
    }
}

fn pause_end(g: &mut Inner) {
    g.paused = true;
    g.loading = false;
    if let Some(a) = g.audio.as_mut() {
        a.stop();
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
        };
        assert_eq!(insert_slot(&g), 1);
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
    }
}
