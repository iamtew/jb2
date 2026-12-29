//! In-process YouTube speaker: InnerTube URL, rodio AAC, local queue.

mod audio;
pub(crate) mod innertube;
pub mod login;
pub mod session;
pub mod sig;

use crate::events::EventBus;
use serde_json::{json, Value};
use std::collections::HashSet;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Mutex, Weak};
use std::thread;
use std::time::Duration;

use audio::NativeAudio;
use innertube::{Innertube, PickedAudio};

#[derive(Clone, Debug)]
pub struct Track {
    pub video_id: String,
    pub title: String,
    pub artist: String,
    pub duration: i32,
    pub kind: String,
    /// Twitch display name. Empty for seed, the panel, and Streamer.bot without `by`.
    pub requester: String,
    /// Control Panel Add / Play now. Not chat, not seed, not Streamer.bot.
    pub panel: bool,
}

impl Track {
    pub fn from_ids(video_id: &str, title: &str, artist: &str, duration: i32) -> Self {
        Self {
            video_id: video_id.to_string(),
            title: title.to_string(),
            artist: artist.to_string(),
            duration,
            kind: "request".into(),
            requester: String::new(),
            panel: false,
        }
    }

    pub fn requested_by(mut self, name: &str) -> Self {
        self.requester = name.trim().to_string();
        self
    }

    pub fn from_panel(mut self) -> Self {
        self.panel = true;
        self
    }

    pub fn as_seed(mut self) -> Self {
        self.kind = "seed".into();
        self
    }

    pub fn label(&self) -> String {
        song_label(&self.artist, &self.title)
    }
}

pub fn song_label(artist: &str, title: &str) -> String {
    let artist = artist.trim();
    let title = title.trim();
    if !artist.is_empty() && !title.is_empty() {
        format!("{artist} - {title}")
    } else if !title.is_empty() {
        title.to_string()
    } else if !artist.is_empty() {
        artist.to_string()
    } else {
        "that song".into()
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
    /// Pending playhead. Wins over the device clock, including while the device is kept across a load.
    seek_pos: Option<f64>,
    audio_itag: i64,
    audio_bitrate: i64,
    audio_stream: String,
    /// Stored preset: "" | low | normal | high. Effective ceiling is chosen at play time.
    audio_quality: String,
    /// Unit tests have no output device. Production builds do not have this field.
    #[cfg(test)]
    sink_ended: bool,
}

/// One resolved row. `opened` is a decoder already filling, so the next start is a sink load.
struct Prepared {
    video_id: String,
    picks: Vec<PickedAudio>,
    opened: Option<OpenedAudio>,
}

struct OpenedAudio {
    decoder: audio::LiveStream,
    itag: i64,
    bitrate: i64,
    label: String,
    via: &'static str,
}

struct PrepSlot {
    gen: u64,
    inflight: Option<(u64, String)>,
    /// Next row, then previous. Not the rest of the queue.
    ready: Vec<Prepared>,
    /// Came back empty for the current neighbors. Dropped when they are no longer wanted.
    /// Cipher ready clears this so a miss while the page was down can try again.
    /// ponytail: no retry timer. A new neighbor tries again.
    missed: Vec<String>,
    /// Cipher page was up when the in-flight prepare started.
    inflight_cipher_ready: bool,
}

struct QueueNote {
    hold: bool,
    dirty: bool,
}

/// Binds a seed add. Dropped at the end of the batch, not with `let _`.
#[must_use = "bind this or the batch notifies immediately"]
pub struct QueueBatch<'a> {
    hub: &'a Hub,
}

impl Drop for QueueBatch<'_> {
    fn drop(&mut self) {
        let flush = {
            let mut note = self.hub.queue_note.lock().expect("queue note");
            note.hold = false;
            let dirty = note.dirty;
            note.dirty = false;
            dirty
        };
        if flush {
            self.hub.notify_queue();
        }
    }
}

enum Started {
    Playing,
    Stale,
    /// Generation moved before the decoder was attached. Caller puts it back.
    Rejected(OpenedAudio),
    Failed(String),
}

pub struct Hub {
    me: Weak<Hub>,
    inner: Mutex<Inner>,
    events: EventBus,
    queue_listener: Mutex<Option<Arc<dyn Fn() + Send + Sync>>>,
    /// Seed add holds the listener so sqlite and the queue event run once.
    queue_note: Mutex<QueueNote>,
    track_listener: Mutex<Option<Arc<dyn Fn(Track) + Send + Sync>>>,
    /// Last video id that began playback. Same id does not announce again.
    started_id: Mutex<String>,
    prep: Mutex<PrepSlot>,
    prep_cv: Condvar,
    /// Seek holds the only output device outside `Inner`.
    audio_out: AtomicBool,
    audio_cv: Condvar,
    /// Play, pause, install, and seek put the device back. The end itself is the sink signal.
    play_cv: Condvar,
    /// Overlay visualizer copies sink samples from this tap. Tests leave it empty.
    viz_tap: Mutex<Option<crate::audio::PcmTap>>,
    /// Saved speaker name. Empty follows the Windows default.
    speaker_device: Mutex<String>,
    /// One retarget at a time. The watcher and a Settings save can both ask.
    speaker_swap: Mutex<()>,
}

impl Hub {
    pub fn new(events: EventBus) -> Arc<Self> {
        let hub = Arc::new_cyclic(|me| Self {
            me: me.clone(),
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
                #[cfg(test)]
                sink_ended: false,
            }),
            events,
            queue_listener: Mutex::new(None),
            queue_note: Mutex::new(QueueNote {
                hold: false,
                dirty: false,
            }),
            track_listener: Mutex::new(None),
            started_id: Mutex::new(String::new()),
            prep: Mutex::new(PrepSlot {
                gen: 0,
                inflight: None,
                ready: Vec::new(),
                missed: Vec::new(),
                inflight_cipher_ready: false,
            }),
            prep_cv: Condvar::new(),
            audio_out: AtomicBool::new(false),
            audio_cv: Condvar::new(),
            play_cv: Condvar::new(),
            viz_tap: Mutex::new(None),
            speaker_device: Mutex::new(String::new()),
            speaker_swap: Mutex::new(()),
        });
        let tick = Arc::clone(&hub);
        thread::Builder::new()
            .name("jb2-playhead".into())
            .spawn(move || tick.run_clock())
            .ok();
        #[cfg(not(test))]
        {
            let watch = Arc::clone(&hub);
            thread::Builder::new()
                .name("jb2-speaker".into())
                .spawn(move || watch.watch_output())
                .ok();
        }
        // A High preload before sig.html is up is a miss. Retry those neighbors once.
        let prep = Arc::clone(&hub);
        sig::set_ready_hook(Box::new(move || prep.retry_prepare_after_cipher()));
        hub
    }

    /// Settings name. Empty follows the Windows default, including while a song is playing.
    pub fn set_speaker_device(&self, name: &str) {
        let name = name.trim().to_string();
        *self.speaker_device.lock().expect("speaker device") = name;
        self.retarget_output();
    }

    fn speaker_want(&self) -> String {
        self.speaker_device.lock().expect("speaker device").clone()
    }

    pub fn player_script(&self) -> Option<String> {
        let innertube = self.inner.lock().expect("player").innertube.clone();
        innertube.prime();
        innertube.player_js()
    }

    /// Music-page download off the play thread. A miss leaves the cache empty;
    /// `audio_urls` calls `ensure_player_js` again.
    #[cfg(not(test))]
    pub fn prime_player_js(&self) {
        let tube = self.inner.lock().expect("player").innertube.clone();
        let spawned = thread::Builder::new()
            .name("jb2-prime".into())
            .spawn(move || {
                crate::log("player js: prime");
                tube.prime();
            });
        if spawned.is_err() {
            crate::log("player js: prime did not start");
        }
    }

    pub fn now(&self) -> Value {
        let g = self.inner.lock().expect("player");
        let (title, artist, video_id, duration, requester) =
            match g.index.and_then(|i| g.queue.get(i)) {
                Some(t) => (
                    t.title.clone(),
                    t.artist.clone(),
                    t.video_id.clone(),
                    t.duration as f64,
                    t.requester.clone(),
                ),
                None => (
                    String::new(),
                    String::new(),
                    String::new(),
                    0.0,
                    String::new(),
                ),
            };
        let open = !video_id.is_empty();
        // The sink can still be the previous song. Report the claimed row.
        let pos = if !open {
            0.0
        } else if g.loading {
            g.seek_pos.unwrap_or(0.0)
        } else {
            g.seek_pos
                .or_else(|| g.audio.as_ref().map(|a| a.pos()))
                .unwrap_or(0.0)
        };
        let total = if !open {
            0.0
        } else if g.loading {
            duration
        } else {
            g.audio
                .as_ref()
                .map(|a| a.total())
                .filter(|d| *d > 0.0)
                .unwrap_or(duration)
        };
        json!({
            "videoId": video_id,
            "title": title,
            "artist": artist,
            "paused": g.paused,
            "loading": g.loading,
            "position": pos,
            "duration": total,
            "hasSignal": open,
            "requester": requester,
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
                    // Track.kind. Live `kind` stays the position. sqlite still stores this under `kind`.
                    "role": t.kind,
                    "duration": t.duration,
                    "requester": t.requester,
                    "panel": t.panel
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

    pub fn search_continuation(&self, continuation: &str) -> Result<Value, String> {
        let innertube = self.inner.lock().expect("player").innertube.clone();
        innertube.search_continuation(continuation)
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

    /// Remove login. Neighbor URLs and warm decoders still hold the old cookie.
    pub fn drop_prepare(&self) {
        self.invalidate_prepare();
        let loaded = {
            let g = self.inner.lock().expect("player");
            track_loaded(&g)
        };
        if loaded {
            self.kick_prepare();
        }
    }

    #[cfg(test)]
    pub fn stored_audio_quality(&self) -> String {
        self.inner.lock().expect("player").audio_quality.clone()
    }

    /// Stored preset for the next track. Does not reopen the stream that is playing.
    pub fn set_audio_quality(&self, stored: &str) {
        let next = crate::config::normalize_audio_quality(stored).to_string();
        let changed = {
            let mut g = self.inner.lock().expect("player");
            if g.audio_quality == next {
                false
            } else {
                g.audio_quality = next;
                true
            }
        };
        if changed {
            self.invalidate_prepare();
            self.kick_prepare();
        }
    }

    pub fn set_viz_tap(&self, tap: crate::audio::PcmTap) {
        *self.viz_tap.lock().expect("viz tap") = Some(tap);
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
            let retry = if play {
                if !track_loaded(&g) && g.seek_pos.is_none() && !g.loading {
                    match g.index.filter(|i| *i < g.queue.len()) {
                        Some(i) => Some(i),
                        None => {
                            // Nothing loaded. Play does not invent a track.
                            g.paused = true;
                            None
                        }
                    }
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
            };
            self.play_cv.notify_all();
            retry
        };
        if let Some(idx) = retry {
            return self.play_at(idx);
        }
        self.emit_song();
        if play {
            self.kick_prepare();
        }
        Ok(())
    }

    pub fn seek(&self, seconds: f64) -> Result<(), String> {
        self.seek_at(seconds, None)
    }

    /// `only_gen` ignores the seek when playback has already moved on.
    fn seek_at(&self, seconds: f64, only_gen: Option<u64>) -> Result<(), String> {
        let seconds = seconds.max(0.0);
        let (audio, gen) = {
            let mut g = self.inner.lock().expect("player");
            if only_gen.is_some_and(|want| g.generation != want) {
                return Ok(());
            }
            g.seek_pos = Some(seconds);
            // No claimed decoder yet, or a switch is still playing the previous
            // song: leave that device. install applies seek_pos to the new row.
            let audio = if seek_holds_device(g.loading, track_loaded(&g)) {
                self.audio_out.store(true, Ordering::SeqCst);
                g.audio.take()
            } else {
                None
            };
            (audio, g.generation)
        };
        let Some(mut audio) = audio else {
            self.emit_song();
            return Ok(());
        };
        // Wakes install if this seek panics. Dropped after the device is back in `Inner`.
        let _out = AudioOutGuard { hub: self };
        let mut target = seconds;
        let mut seek_err;
        loop {
            seek_err = audio.seek(target).err();
            let mut g = self.inner.lock().expect("player");
            if g.generation != gen {
                // Skip won. Stop the old decoder and hand the same device to install.
                audio.unload();
                if g.audio.is_none() {
                    g.audio = Some(audio);
                }
                self.play_cv.notify_all();
                break;
            }
            apply_sink(&mut audio, g.volume, g.paused);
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
            self.play_cv.notify_all();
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
        let play_here = {
            let mut g = self.inner.lock().expect("player");
            if index >= g.queue.len() {
                return Err("bad queue index".into());
            }
            let current = g.index;
            g.queue.remove(index);
            if g.queue.is_empty() {
                g.index = None;
                pause_end(&mut g);
                // A retarget still resolving must not reload the row we just dropped.
                g.generation = g.generation.wrapping_add(1);
                drop(g);
                self.emit_song();
                self.changed();
                return Ok(());
            }
            match current {
                Some(cur) if index < cur => {
                    g.index = Some(cur - 1);
                    None
                }
                Some(cur) if index == cur => Some(index.min(g.queue.len() - 1)),
                _ => None,
            }
        };
        if let Some(at) = play_here {
            return self.play_at(at);
        }
        self.changed();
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
        drop(g);
        self.changed();
        Ok(())
    }

    /// Stop and empty the list. Pause keeps a song; clear does not.
    pub fn clear_queue(&self) {
        {
            let mut g = self.inner.lock().expect("player");
            g.queue.clear();
            g.index = None;
            stop_loaded(&mut g);
            // A play still resolving must not load the song we just dropped.
            g.generation = g.generation.wrapping_add(1);
            self.play_cv.notify_all();
            self.audio_cv.notify_all();
        }
        self.invalidate_prepare();
        self.emit_song();
        self.changed();
    }

    pub fn queue_ids(&self) -> Vec<String> {
        let g = self.inner.lock().expect("player");
        g.queue
            .iter()
            .map(|t| t.video_id.to_ascii_lowercase())
            .collect()
    }

    /// Shuffle upcoming seed rows whose ids are in `ids`, among the slots they
    /// already occupy. Current and Previous stay. One lock for the read and the
    /// write: the playhead can skip without `queue_lock`, and a snapshot taken
    /// before that skip must not rewrite the row that just became current.
    /// One notify for the whole rewrite. `move_item` once per swap would bump
    /// the queue listener many times.
    pub fn shuffle_upcoming_seed<F>(&self, ids: &HashSet<String>, mut shuffle: F) -> usize
    where
        F: FnMut(&mut [Track]),
    {
        let n = {
            let mut g = self.inner.lock().expect("player");
            let start = g.index.map(|i| i + 1).unwrap_or(0);
            let mut slots = Vec::new();
            for i in start..g.queue.len() {
                let track = &g.queue[i];
                if track.kind == "seed" && ids.contains(&track.video_id.to_ascii_lowercase()) {
                    slots.push(i);
                }
            }
            if slots.is_empty() {
                return 0;
            }
            let mut picked: Vec<Track> = slots.iter().map(|&i| g.queue[i].clone()).collect();
            shuffle(&mut picked);
            for (n, &slot) in slots.iter().enumerate() {
                g.queue[slot] = picked[n].clone();
            }
            slots.len()
        };
        self.changed();
        n
    }

    pub fn current_index(&self) -> i32 {
        let g = self.inner.lock().expect("player");
        g.index.map(|i| i as i32).unwrap_or(-1)
    }

    /// Unplayed requests, then how many of those belong to `requester`.
    pub fn waiting_counts(&self, requester: &str) -> (usize, usize) {
        let g = self.inner.lock().expect("player");
        waiting_request_counts(&g.queue, g.index, requester)
    }

    /// Drop the viewer's latest request that has not started. The playing row stays.
    pub fn take_latest_unplayed(&self, requester: &str) -> Result<Track, String> {
        let who = requester.trim();
        if who.is_empty() {
            return Err("you have no song waiting.".into());
        }
        let found = {
            let g = self.inner.lock().expect("player");
            let start = g.index.map(|i| i + 1).unwrap_or(0);
            g.queue
                .iter()
                .enumerate()
                .rev()
                .find(|(i, t)| {
                    *i >= start && t.kind == "request" && t.requester.eq_ignore_ascii_case(who)
                })
                .map(|(i, t)| (i, t.clone()))
        };
        let Some((idx, track)) = found else {
            return Err("you have no song waiting.".into());
        };
        self.remove_at(idx)?;
        Ok(track)
    }

    pub fn export_queue(&self) -> Value {
        let g = self.inner.lock().expect("player");
        let items: Vec<Value> = g
            .queue
            .iter()
            .map(|t| {
                json!({
                    "videoId": t.video_id,
                    "title": t.title,
                    "artist": t.artist,
                    "duration": t.duration,
                    "kind": t.kind,
                    "requester": t.requester,
                    "panel": t.panel,
                })
            })
            .collect();
        json!({
            "index": g.index,
            "items": items,
        })
    }

    /// Load a saved list and leave it paused. Sets the started id so play does not announce.
    pub fn restore_queue(&self, raw: &str) -> Result<(), String> {
        let v: Value = serde_json::from_str(raw).map_err(|e| e.to_string())?;
        let arr = v
            .get("items")
            .and_then(|x| x.as_array())
            .ok_or_else(|| "queue snapshot has no items".to_string())?;
        let mut queue = Vec::new();
        for row in arr {
            let id = row
                .get("videoId")
                .and_then(|x| x.as_str())
                .unwrap_or("")
                .trim();
            if id.is_empty() {
                continue;
            }
            let mut track = Track::from_ids(
                id,
                row.get("title").and_then(|x| x.as_str()).unwrap_or(""),
                row.get("artist").and_then(|x| x.as_str()).unwrap_or(""),
                row.get("duration").and_then(|x| x.as_i64()).unwrap_or(0) as i32,
            );
            if row.get("kind").and_then(|x| x.as_str()) == Some("seed") {
                track = track.as_seed();
            }
            let by = row.get("requester").and_then(|x| x.as_str()).unwrap_or("");
            if !by.is_empty() {
                track = track.requested_by(by);
            }
            if row.get("panel").and_then(|x| x.as_bool()) == Some(true) {
                track = track.from_panel();
            }
            queue.push(track);
        }
        let index = v
            .get("index")
            .and_then(|x| x.as_u64())
            .map(|n| n as usize)
            .filter(|i| *i < queue.len());
        let started = index
            .and_then(|i| queue.get(i))
            .map(|t| t.video_id.clone())
            .unwrap_or_default();
        {
            let mut g = self.inner.lock().expect("player");
            g.queue = queue;
            g.index = index;
            g.paused = true;
            g.loading = false;
            g.audio = None;
            g.seek_pos = None;
        }
        *self.started_id.lock().expect("started") = started;
        self.kick_prepare();
        Ok(())
    }

    pub fn set_queue_listener(&self, f: Arc<dyn Fn() + Send + Sync>) {
        *self.queue_listener.lock().expect("queue listener") = Some(f);
    }

    pub fn set_track_listener(&self, f: Arc<dyn Fn(Track) + Send + Sync>) {
        *self.track_listener.lock().expect("track listener") = Some(f);
    }

    /// Batch queue edits. The listener runs once on drop if a row changed.
    pub fn queue_batch(&self) -> QueueBatch<'_> {
        self.queue_note.lock().expect("queue note").hold = true;
        QueueBatch { hub: self }
    }

    fn changed(&self) {
        {
            let mut note = self.queue_note.lock().expect("queue note");
            if note.hold {
                note.dirty = true;
                return;
            }
        }
        self.notify_queue();
    }

    fn notify_queue(&self) {
        let listener = self.queue_listener.lock().expect("queue listener").clone();
        if let Some(listener) = listener {
            listener();
        }
        self.kick_prepare();
    }

    fn maybe_announce(&self, track: &Track) {
        let id = track.video_id.trim();
        if id.is_empty() {
            return;
        }
        {
            let mut started = self.started_id.lock().expect("started");
            if started.eq_ignore_ascii_case(id) {
                return;
            }
            *started = id.to_string();
        }
        if track.kind != "request" {
            return;
        }
        if track.title.trim().is_empty() && track.artist.trim().is_empty() {
            return;
        }
        let listener = self.track_listener.lock().expect("track listener").clone();
        if let Some(listener) = listener {
            listener(track.clone());
        }
    }

    /// Insert after current + earlier requests. `now` inserts after current and plays.
    pub fn enqueue(&self, track: Track, now: bool) -> Result<usize, String> {
        self.push_track(track, now, false)
    }

    /// Chat request: optional drop of upcoming seed, then insert.
    pub fn enqueue_request(
        &self,
        track: Track,
        now: bool,
        clear_seed: bool,
    ) -> Result<usize, String> {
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
        // The row is claimed even if the URL fails. Play retries.
        if load.is_some() {
            self.emit_song();
        }
        self.changed();
        if let Some(load) = load {
            self.spawn_finish(load);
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
        self.emit_song();
        self.changed();
        self.spawn_finish(load);
        Ok(())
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
                    // A retarget still resolving must not reload the row we just left.
                    g.generation = g.generation.wrapping_add(1);
                    drop(g);
                    self.emit_song();
                }
                return Ok(());
            }
            Some(begin_play(&mut g, n as usize)?)
        };
        if let Some(load) = load {
            self.emit_song();
            self.changed();
            self.spawn_finish(load);
        }
        Ok(())
    }

    fn finish_play(&self, load: (Track, u64, Innertube)) -> Result<(), String> {
        let (meta, gen, innertube) = load;
        if !self.generation_is(gen) {
            return Ok(());
        }
        if let Some(mut ready) = self.wait_prepared(&meta.video_id, gen) {
            if let Some(opened) = ready.opened.take() {
                crate::log(format!("speaker {} {}", opened.label, opened.via));
                match self.install(gen, &meta, opened) {
                    Started::Playing | Started::Stale => return Ok(()),
                    Started::Rejected(opened) => {
                        ready.opened = Some(opened);
                        self.restore_prepared(ready);
                        return Ok(());
                    }
                    Started::Failed(_) if !self.generation_is(gen) => return Ok(()),
                    Started::Failed(_) => {}
                }
            }
            match self.open_picks(gen, &meta, ready.picks) {
                Started::Playing | Started::Stale | Started::Rejected(_) => return Ok(()),
                Started::Failed(_) if !self.generation_is(gen) => return Ok(()),
                Started::Failed(_) => {}
            }
        }
        // wait_prepared returns None when a newer click won. Do not walk that row.
        if !self.generation_is(gen) {
            return Ok(());
        }
        let ceiling = self.tube_and_ceiling().1;
        let picks = match innertube.audio_urls(&meta.video_id, ceiling) {
            Ok(v) => v,
            Err(e) => {
                self.fail_play(gen, &e);
                return Err(e);
            }
        };
        match self.open_picks(gen, &meta, picks) {
            Started::Playing | Started::Stale | Started::Rejected(_) => Ok(()),
            Started::Failed(e) => {
                self.fail_play(gen, &e);
                Err(e)
            }
        }
    }

    fn open_picks(&self, gen: u64, meta: &Track, picks: Vec<PickedAudio>) -> Started {
        if !self.generation_is(gen) {
            return Started::Stale;
        }
        let mut last = "no playable audio URL from Innertube".to_string();
        for picked in picks {
            if !self.generation_is(gen) {
                return Started::Stale;
            }
            let via = if picked.ua == innertube::UA_WEB {
                "web"
            } else {
                "plain"
            };
            let itag = picked.itag;
            let bitrate = picked.bitrate;
            let label = picked.label;
            let buf = audio::HttpSeekBuf::start(picked.url, picked.ua, 0);
            match audio::live_decode(buf) {
                Ok(decoder) => {
                    crate::log(format!("speaker {label} {via}"));
                    return match self.install(
                        gen,
                        meta,
                        OpenedAudio {
                            decoder,
                            itag,
                            bitrate,
                            label,
                            via,
                        },
                    ) {
                        // This decoder was opened for this attempt. A newer play resolves its own.
                        Started::Rejected(opened) => {
                            drop(opened);
                            Started::Stale
                        }
                        other => other,
                    };
                }
                Err(e) => {
                    crate::log(format!("speaker skip itag {itag}: {e}"));
                    last = e;
                }
            }
        }
        Started::Failed(last)
    }

    fn install(&self, gen: u64, meta: &Track, opened: OpenedAudio) -> Started {
        let pending_seek = {
            let mut g = self.inner.lock().expect("player");
            // Seek took the device out. Opening another one plays two tracks at once.
            while g.generation == gen && g.audio.is_none() && self.audio_out.load(Ordering::SeqCst)
            {
                g = self.audio_cv.wait(g).expect("audio");
            }
            if g.generation != gen {
                return Started::Rejected(opened);
            }
            let OpenedAudio {
                decoder,
                itag,
                bitrate,
                label,
                via: _,
            } = opened;
            let dur = if meta.duration > 0 {
                Some(meta.duration as f64)
            } else {
                None
            };
            let volume = g.volume;
            let paused = g.paused;
            // One output stream. A prepared handoff only loads the next decoder.
            // A dead device, a Settings change, or a Windows default move needs a new open.
            let want = self.speaker_want();
            if g.audio
                .as_ref()
                .is_some_and(|a| Self::output_stale(a, &want))
            {
                g.audio = None;
            }
            if g.audio.is_none() {
                crate::log("speaker output open");
                let tap = self.viz_tap.lock().expect("viz tap").clone();
                match NativeAudio::new(volume, tap, &want) {
                    Ok(a) => g.audio = Some(a),
                    Err(e) => return Started::Failed(e),
                }
            }
            let audio = g.audio.as_mut().expect("output device");
            if let Err(e) = audio.load(decoder, dur) {
                return Started::Failed(e);
            }
            apply_sink(audio, volume, paused);
            let pending_seek = g.seek_pos.take();
            g.loading = false;
            g.last_error.clear();
            g.audio_itag = itag;
            g.audio_bitrate = bitrate;
            g.audio_stream = label;
            self.play_cv.notify_all();
            pending_seek
        };
        if let Some(seconds) = pending_seek {
            let _ = self.seek_at(seconds, Some(gen));
        }
        self.emit_song();
        self.maybe_announce(meta);
        self.kick_prepare();
        Started::Playing
    }

    fn fail_play(&self, gen: u64, err: &str) {
        let matched = {
            let mut g = self.inner.lock().expect("player");
            if g.generation != gen {
                false
            } else {
                g.loading = false;
                g.paused = true;
                // Play retries only when nothing is loaded and no seek is pending.
                g.seek_pos = None;
                g.last_error = err.to_string();
                clear_stream(&mut g);
                // The claim left the previous decoder playing. Do not resume it under this row.
                if let Some(a) = g.audio.as_mut() {
                    a.unload();
                }
                self.play_cv.notify_all();
                true
            }
        };
        if matched {
            crate::log(format!("speaker: {err}"));
            self.emit_song();
            self.kick_prepare();
        }
    }

    fn generation_is(&self, gen: u64) -> bool {
        self.inner.lock().expect("player").generation == gen
    }

    fn tube_and_ceiling(&self) -> (Innertube, innertube::AudioCeiling) {
        let g = self.inner.lock().expect("player");
        let ceiling = innertube::AudioCeiling::from_effective(
            crate::config::effective_audio_quality(&g.audio_quality, session::snapshot().premium),
        );
        (g.innertube.clone(), ceiling)
    }

    fn spawn_finish(&self, load: (Track, u64, Innertube)) {
        let gen = load.1;
        let Some(hub) = self.me.upgrade() else {
            self.fail_play(gen, "player stopped");
            return;
        };
        let spawned = thread::Builder::new()
            .name("jb2-open".into())
            .spawn(move || {
                let _ = hub.finish_play(load);
            })
            .is_ok();
        if !spawned {
            self.fail_play(gen, "could not start playback");
        }
    }

    /// Next row, then previous, while a track is loaded.
    /// The current row when paused and nothing is loaded.
    /// One job at a time. A loading switch does not clear a job already running.
    fn kick_prepare(&self) {
        let wanted = {
            let g = self.inner.lock().expect("player");
            prepare_target_ids(&g.queue, g.index, g.loading, g.paused, track_loaded(&g))
        };
        if wanted.is_empty() {
            return;
        }
        let mut slot = self.prep.lock().expect("prep");
        slot.ready
            .retain(|p| wanted.iter().any(|id| id.eq_ignore_ascii_case(&p.video_id)));
        slot.missed
            .retain(|id| wanted.iter().any(|want| want.eq_ignore_ascii_case(id)));
        let inflight = slot.inflight.as_ref().map(|(_, id)| id.as_str());
        let Some(video_id) = next_prepare_id(&wanted, &slot.ready, inflight, &slot.missed) else {
            return;
        };
        slot.gen = slot.gen.wrapping_add(1);
        let gen = slot.gen;
        slot.inflight = Some((gen, video_id.clone()));
        slot.inflight_cipher_ready = sig::cipher_ready();
        drop(slot);
        self.spawn_prepare(gen, video_id);
    }

    fn spawn_prepare(&self, gen: u64, video_id: String) {
        let Some(hub) = self.me.upgrade() else {
            self.store_prepared(gen, None);
            return;
        };
        let spawned = thread::Builder::new()
            .name("jb2-prepare".into())
            .spawn(move || {
                // A panic must still clear inflight, or play waits forever.
                let prepared = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                    hub.resolve_prepared(&video_id)
                }))
                .unwrap_or(None);
                hub.store_prepared(gen, prepared);
            })
            .is_ok();
        if !spawned {
            self.store_prepared(gen, None);
        }
    }

    fn resolve_prepared(&self, video_id: &str) -> Option<Prepared> {
        fetch_prepared(self, video_id)
    }

    fn store_prepared(&self, gen: u64, prepared: Option<Prepared>) {
        let discard = prepared.as_ref().is_some_and(|p| {
            let g = self.inner.lock().expect("player");
            let current = g
                .index
                .and_then(|i| g.queue.get(i))
                .map(|t| t.video_id.as_str());
            let next = g
                .index
                .and_then(|i| g.queue.get(i + 1))
                .map(|t| t.video_id.as_str());
            let previous = g
                .index
                .and_then(|i| i.checked_sub(1))
                .and_then(|i| g.queue.get(i))
                .map(|t| t.video_id.as_str());
            discard_prepared_playback(
                current,
                next,
                previous,
                &p.video_id,
                g.loading,
                track_loaded(&g),
            )
        });
        let mut slot = self.prep.lock().expect("prep");
        let missed_id = if prepared.is_none() && slot.gen == gen {
            slot.inflight
                .as_ref()
                .filter(|(g, _)| *g == gen)
                .map(|(_, id)| id.clone())
        } else {
            None
        };
        let started_ready = slot.inflight_cipher_ready;
        if slot.inflight.as_ref().is_some_and(|(g, _)| *g == gen) {
            slot.inflight = None;
        }
        if let Some(id) = &missed_id {
            // The page came up while this job was in flight. The ready hook
            // already cleared missed; do not put this id back on that list.
            if record_prepare_miss(started_ready, sig::cipher_ready())
                && !slot.missed.iter().any(|have| have.eq_ignore_ascii_case(id))
            {
                slot.missed.push(id.clone());
            }
        }
        let stored = if slot.gen == gen && !discard {
            if let Some(p) = prepared {
                remember_prepared(&mut slot.ready, p);
                true
            } else {
                false
            }
        } else {
            false
        };
        self.prep_cv.notify_all();
        drop(slot);
        // A hit starts the other neighbor. A miss does not retry that id.
        if stored || missed_id.is_some() {
            self.kick_prepare();
        }
    }

    /// Block only while this video's prepare is still in flight. A newer play does not take it.
    /// Unwrap and pot can outlast 25s, so this waits for that job instead of starting a second walk.
    fn wait_prepared(&self, video_id: &str, play_gen: u64) -> Option<Prepared> {
        loop {
            if !self.generation_is(play_gen) {
                return None;
            }
            let mut slot = self.prep.lock().expect("prep");
            if let Some(ready) = take_prepared(&mut slot.ready, video_id) {
                drop(slot);
                if !self.generation_is(play_gen) {
                    self.restore_prepared(ready);
                    return None;
                }
                return Some(ready);
            }
            let waiting = slot
                .inflight
                .as_ref()
                .is_some_and(|(_, id)| id.eq_ignore_ascii_case(video_id));
            if !waiting {
                return None;
            }
            let (guard, _) = self
                .prep_cv
                .wait_timeout(slot, Duration::from_millis(200))
                .expect("prep");
            drop(guard);
        }
    }

    fn invalidate_prepare(&self) {
        let mut slot = self.prep.lock().expect("prep");
        slot.gen = slot.gen.wrapping_add(1);
        slot.inflight = None;
        slot.ready.clear();
        slot.missed.clear();
        self.prep_cv.notify_all();
    }

    /// Cipher page just loaded. Neighbors that missed while it was down can try again.
    fn retry_prepare_after_cipher(&self) {
        let mut slot = self.prep.lock().expect("prep");
        slot.missed.clear();
        drop(slot);
        self.kick_prepare();
    }

    fn restore_prepared(&self, prepared: Prepared) {
        let mut slot = self.prep.lock().expect("prep");
        let missing = !slot
            .ready
            .iter()
            .any(|p| p.video_id.eq_ignore_ascii_case(&prepared.video_id));
        if missing {
            remember_prepared(&mut slot.ready, prepared);
            self.prep_cv.notify_all();
        }
    }

    fn run_clock(&self) {
        loop {
            let rx = {
                let mut g = self.inner.lock().expect("player");
                if is_ended(&g) {
                    drop(g);
                    self.clock_wake();
                    continue;
                }
                let rx = if sink_playing(&g) {
                    g.audio.as_mut().and_then(|a| a.take_end())
                } else {
                    None
                };
                if let Some(rx) = rx {
                    rx
                } else {
                    // ponytail: 2s ceiling if a notify is missed. The sink callback is the end
                    // detector, not this timer.
                    let (_g, _) = self
                        .play_cv
                        .wait_timeout(g, Duration::from_secs(2))
                        .expect("play");
                    continue;
                }
            };
            let _ = rx.recv();
            self.settle_end();
        }
    }

    /// A position change is not a song event. An ended sink still advances.
    fn clock_wake(&self) {
        let ended = {
            let g = self.inner.lock().expect("player");
            is_ended(&g)
        };
        if ended {
            let _ = self.skip_delta(1, true);
        }
    }

    /// `empty()` flips in the same audio callback that sends the end signal, a moment later.
    fn settle_end(&self) {
        for _ in 0..20 {
            let ready = {
                let g = self.inner.lock().expect("player");
                is_ended(&g) || g.paused || g.loading || !track_loaded(&g)
            };
            if ready {
                break;
            }
            thread::sleep(Duration::from_millis(1));
        }
        self.clock_wake();
    }

    fn emit_song(&self) {
        self.events.emit("song", &self.now());
    }

    /// Follow Windows default, recover a dead stream, and apply a Settings change.
    /// Tests do not start this thread.
    #[cfg(not(test))]
    fn watch_output(&self) {
        loop {
            thread::sleep(Duration::from_secs(1));
            self.retarget_output();
        }
    }

    /// True when the open stream is no longer the one Settings asked for.
    /// A named device that fell back stays on that fallback until save or a dead stream.
    fn output_stale(audio: &NativeAudio, want: &str) -> bool {
        if audio.failed() || audio.want() != want {
            return true;
        }
        if want.is_empty() {
            let target = audio::output_target_name("");
            return !target.is_empty() && !audio.opened_target().eq_ignore_ascii_case(&target);
        }
        false
    }

    /// Drop the open stream and open the current choice. A loaded row keeps its playhead.
    fn retarget_output(&self) {
        let _swap = self.speaker_swap.lock().expect("speaker swap");
        let want = self.speaker_want();
        let resume = {
            let mut g = self.inner.lock().expect("player");
            while g.audio.is_none() && self.audio_out.load(Ordering::SeqCst) {
                g = self.audio_cv.wait(g).expect("audio");
            }
            if g.loading {
                return;
            }
            let Some(audio) = g.audio.as_ref() else {
                return;
            };
            if !Self::output_stale(audio, &want) {
                return;
            }
            let loaded = track_loaded(&g);
            let pos = audio.pos();
            let gen = g.generation;
            let meta = g.index.and_then(|i| g.queue.get(i)).cloned();
            let volume = g.volume;
            self.audio_out.store(true, Ordering::SeqCst);
            g.audio = None;
            if loaded {
                g.loading = true;
                g.seek_pos = Some(pos);
            }
            (loaded, gen, meta, volume)
        };
        let _out = AudioOutGuard { hub: self };
        let (loaded, gen, meta, volume) = resume;
        let tap = self.viz_tap.lock().expect("viz tap").clone();
        match NativeAudio::new(volume, tap, &want) {
            Ok(opened) => {
                let mut g = self.inner.lock().expect("player");
                if g.audio.is_none() {
                    crate::log("speaker output open");
                    g.audio = Some(opened);
                }
            }
            Err(e) => {
                crate::log(format!("speaker output: {e}"));
                if loaded {
                    self.fail_play(gen, &e);
                }
                return;
            }
        }
        if !loaded {
            return;
        }
        let Some(meta) = meta else {
            let mut g = self.inner.lock().expect("player");
            g.loading = false;
            g.seek_pos = None;
            return;
        };
        self.emit_song();
        let innertube = self.inner.lock().expect("player").innertube.clone();
        let _ = self.finish_play((meta, gen, innertube));
    }
}

/// Host outputs for Settings. `default` marks the current Windows default.
pub fn list_output_devices() -> Vec<(String, bool)> {
    audio::list_output_devices()
}

fn clear_stream(g: &mut Inner) {
    g.audio_itag = 0;
    g.audio_bitrate = 0;
    g.audio_stream.clear();
}

fn pause_end(g: &mut Inner) {
    g.paused = true;
    g.loading = false;
    // Play retries only when nothing is loaded and no seek is pending.
    g.seek_pos = None;
    if let Some(a) = g.audio.as_mut() {
        a.stop();
    }
}

/// Drop the decoder. The output device stays open for the next song.
fn stop_loaded(g: &mut Inner) {
    g.paused = true;
    g.loading = false;
    g.seek_pos = None;
    clear_stream(g);
    if let Some(a) = g.audio.as_mut() {
        a.unload();
    }
}

/// Clears `Hub::audio_out` under the player lock so a waiting `install` cannot miss the wake.
struct AudioOutGuard<'a> {
    hub: &'a Hub,
}

impl Drop for AudioOutGuard<'_> {
    fn drop(&mut self) {
        let _g = self.hub.inner.lock().expect("player");
        self.hub.audio_out.store(false, Ordering::SeqCst);
        self.hub.audio_cv.notify_all();
    }
}

/// A track is in the sink. The device may be open before the first load and between tracks.
fn track_loaded(g: &Inner) -> bool {
    g.audio.as_ref().is_some_and(|a| a.has_track())
}

/// Scrub the open decoder. A loading switch keeps the previous song in that
/// decoder, so the scrub waits for the claimed row.
fn seek_holds_device(loading: bool, loaded: bool) -> bool {
    loaded && !loading
}

fn apply_sink(audio: &mut NativeAudio, volume: f32, paused: bool) {
    audio.set_volume(volume);
    if paused {
        audio.pause();
    } else {
        audio.play();
    }
}

fn is_ended(g: &Inner) -> bool {
    g.generation > 0 && !g.paused && !g.loading && sink_done(g) && g.index.is_some()
}

fn sink_done(g: &Inner) -> bool {
    if g.audio.as_ref().is_some_and(|a| a.empty()) {
        return true;
    }
    #[cfg(test)]
    {
        g.sink_ended && g.audio.is_none()
    }
    #[cfg(not(test))]
    {
        false
    }
}

fn sink_playing(g: &Inner) -> bool {
    !g.paused && !g.loading && track_loaded(g)
}

/// Some: these picks (and any warm decoder) are for this video. None: resolve again.
/// The other ready neighbor stays.
fn take_prepared(ready: &mut Vec<Prepared>, video_id: &str) -> Option<Prepared> {
    let pos = ready
        .iter()
        .position(|p| p.video_id.eq_ignore_ascii_case(video_id))?;
    Some(ready.remove(pos))
}

fn remember_prepared(ready: &mut Vec<Prepared>, prepared: Prepared) {
    if let Some(existing) = ready
        .iter_mut()
        .find(|p| p.video_id.eq_ignore_ascii_case(&prepared.video_id))
    {
        *existing = prepared;
    } else {
        ready.push(prepared);
    }
}

#[cfg(test)]
fn fetch_prepared(_hub: &Hub, _video_id: &str) -> Option<Prepared> {
    // Queue edits in unit tests must not open YouTube.
    None
}

/// A High list with no itag 141 is a cipher miss (helper not up, or the hook
/// threw). Keeping it makes play install plaintext 140 and never unwrap again.
fn high_prepare_usable(ceiling: innertube::AudioCeiling, itags: &[i64]) -> bool {
    ceiling != innertube::AudioCeiling::High || itags.contains(&141)
}

/// High play wants itag 141. A warm 140 would install and never retry 141.
fn high_opened_usable(ceiling: innertube::AudioCeiling, itag: i64) -> bool {
    ceiling != innertube::AudioCeiling::High || itag == 141
}

#[cfg(not(test))]
fn fetch_prepared(hub: &Hub, video_id: &str) -> Option<Prepared> {
    let (innertube, ceiling) = hub.tube_and_ceiling();
    let picks = innertube.audio_urls(video_id, ceiling).ok()?;
    let itags: Vec<i64> = picks.iter().map(|p| p.itag).collect();
    if !high_prepare_usable(ceiling, &itags) {
        crate::log(format!(
            "speaker preload skip {video_id}: high had no itag 141"
        ));
        return None;
    }
    let mut opened = None;
    for picked in &picks {
        let buf = audio::HttpSeekBuf::start(picked.url.clone(), picked.ua, 0);
        match audio::live_decode(buf) {
            Ok(decoder) => {
                let via = if picked.ua == innertube::UA_WEB {
                    "web"
                } else {
                    "plain"
                };
                crate::log(format!("speaker preload {} {via}", picked.label));
                opened = Some(OpenedAudio {
                    decoder,
                    itag: picked.itag,
                    bitrate: picked.bitrate,
                    label: picked.label.clone(),
                    via,
                });
                break;
            }
            Err(e) => crate::log(format!("speaker preload skip itag {}: {e}", picked.itag)),
        }
    }
    if let Some(opened_audio) = &opened {
        if !high_opened_usable(ceiling, opened_audio.itag) {
            crate::log(format!(
                "speaker preload skip {video_id}: high opened itag {}",
                opened_audio.itag
            ));
            opened = None;
        }
    }
    Some(Prepared {
        video_id: video_id.to_string(),
        picks,
        opened,
    })
}

/// Drop a preload of the row already playing. Keep it when that video is also next or previous.
fn discard_prepared_playback(
    current: Option<&str>,
    next: Option<&str>,
    previous: Option<&str>,
    prepared_id: &str,
    loading: bool,
    has_audio: bool,
) -> bool {
    if loading || !has_audio {
        return false;
    }
    let same = current.is_some_and(|id| id.eq_ignore_ascii_case(prepared_id));
    let neighbor = next.is_some_and(|id| id.eq_ignore_ascii_case(prepared_id))
        || previous.is_some_and(|id| id.eq_ignore_ascii_case(prepared_id));
    same && !neighbor
}

/// Next, then previous, while a track is loaded.
/// The current row when paused and nothing is loaded yet. Nothing while loading.
fn prepare_target_ids(
    queue: &[Track],
    index: Option<usize>,
    loading: bool,
    paused: bool,
    has_audio: bool,
) -> Vec<String> {
    if loading {
        return Vec::new();
    }
    let Some(idx) = index else {
        return Vec::new();
    };
    if paused && !has_audio {
        return queue
            .get(idx)
            .map(|t| vec![t.video_id.clone()])
            .unwrap_or_default();
    }
    if !has_audio {
        return Vec::new();
    }
    let mut ids = Vec::with_capacity(2);
    if let Some(id) = queue.get(idx + 1).map(|t| t.video_id.clone()) {
        ids.push(id);
    }
    if let Some(id) = idx
        .checked_sub(1)
        .and_then(|i| queue.get(i))
        .map(|t| t.video_id.clone())
    {
        if !ids.iter().any(|have| have.eq_ignore_ascii_case(&id)) {
            ids.push(id);
        }
    }
    ids
}

/// Keep a miss unless the cipher page came up after this job started.
fn record_prepare_miss(started_ready: bool, ready_now: bool) -> bool {
    started_ready || !ready_now
}

/// First missing neighbor. None while a job is already in flight, or the id already came back empty.
fn next_prepare_id(
    wanted: &[String],
    ready: &[Prepared],
    inflight: Option<&str>,
    missed: &[String],
) -> Option<String> {
    if inflight.is_some() {
        return None;
    }
    wanted
        .iter()
        .find(|id| {
            !missed.iter().any(|miss| miss.eq_ignore_ascii_case(id))
                && !ready.iter().any(|p| p.video_id.eq_ignore_ascii_case(id))
        })
        .cloned()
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
    // Keep this decoder until install replaces the sink. A cold open stays audible.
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

fn waiting_request_counts(
    queue: &[Track],
    index: Option<usize>,
    requester: &str,
) -> (usize, usize) {
    let start = index.map(|i| i + 1).unwrap_or(0);
    let who = requester.trim();
    let mut total = 0;
    let mut mine = 0;
    for track in queue.iter().skip(start) {
        if track.kind != "request" {
            continue;
        }
        total += 1;
        if !who.is_empty() && track.requester.eq_ignore_ascii_case(who) {
            mine += 1;
        }
    }
    (total, mine)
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
            sink_ended: false,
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
            sink_ended: false,
        };
        clear_upcoming_seed(&mut g);
        assert_eq!(
            g.queue
                .iter()
                .map(|t| t.video_id.as_str())
                .collect::<Vec<_>>(),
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
            sink_ended: false,
        };
        assert_eq!(insert_slot(&g), 2);
    }

    #[test]
    fn clear_queue_unloads_the_player() {
        let hub = Hub::new(EventBus::new());
        {
            let mut g = hub.inner.lock().expect("player");
            g.queue.push(Track::from_ids("old", "Old", "A", 10));
            g.queue.push(Track::from_ids("now", "Now", "B", 20));
            g.queue.push(Track::from_ids("next", "Next", "C", 30));
            g.index = Some(1);
            g.paused = false;
            g.generation = 4;
            g.seek_pos = Some(3.0);
        }
        hub.clear_queue();
        {
            let g = hub.inner.lock().expect("player");
            assert!(g.queue.is_empty());
            assert!(g.index.is_none());
            assert!(g.paused);
            assert!(g.seek_pos.is_none());
            assert!(g.generation > 4);
            assert!(!track_loaded(&g));
        }
        let now = hub.now();
        assert_eq!(now["hasSignal"], false);
        assert_eq!(now["videoId"], "");
        assert_eq!(now["paused"], true);
        assert_eq!(now["position"], 0.0);
        hub.play_pause(true).expect("play");
        assert_eq!(hub.now()["videoId"], "");
        assert!(hub.is_silent());
        let raw = hub.export_queue().to_string();
        let next = Hub::new(EventBus::new());
        next.restore_queue(&raw).unwrap();
        assert!(next.queue_ids().is_empty());
        assert_eq!(next.now()["hasSignal"], false);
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
            g.seek_pos = Some(4.0);
        }
        hub.skip(1).expect("skip");
        let now = hub.now();
        assert_eq!(now["paused"], true);
        assert_eq!(now["videoId"], "a");
        assert!(hub.is_silent());
        let g = hub.inner.lock().expect("player");
        assert!(g.generation > 1);
        assert!(g.seek_pos.is_none());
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
            g.queue
                .push(Track::from_ids("same", "A", "", 1).requested_by("Ann"));
            g.queue.push(Track::from_ids("same", "B", "", 1).as_seed());
            g.queue
                .push(Track::from_ids("panel", "P", "", 1).from_panel());
            g.index = Some(1);
        }
        let items = hub.queue_items();
        assert_eq!(items[0]["kind"], "previous");
        assert_eq!(items[1]["kind"], "current");
        assert_eq!(items[2]["kind"], "next");
        assert_eq!(items[0]["role"], "request");
        assert_eq!(items[1]["role"], "seed");
        assert_eq!(items[2]["role"], "request");
        assert_eq!(items[0]["requester"], "Ann");
        assert_eq!(items[2]["requester"], "");
        assert_eq!(items[0]["panel"], false);
        assert_eq!(items[1]["panel"], false);
        assert_eq!(items[2]["panel"], true);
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
            sink_ended: false,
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
            sink_ended: false,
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

    #[test]
    fn waiting_counts_skip_current_and_seed() {
        let queue = vec![
            Track::from_ids("a", "A", "", 1).requested_by("Ann"),
            Track::from_ids("b", "B", "", 1).requested_by("Ann"),
            Track::from_ids("c", "C", "", 1).requested_by("Bob"),
            Track::from_ids("s", "S", "", 1).as_seed(),
        ];
        let (total, mine) = waiting_request_counts(&queue, Some(1), "ann");
        assert_eq!(total, 1);
        assert_eq!(mine, 0);
        let (total, bob) = waiting_request_counts(&queue, Some(1), "Bob");
        assert_eq!(total, 1);
        assert_eq!(bob, 1);
        let (all, _) = waiting_request_counts(&queue, None, "");
        assert_eq!(all, 3);
    }

    #[test]
    fn take_latest_unplayed_keeps_the_playing_row() {
        let hub = Hub::new(EventBus::new());
        hub.enqueue(
            Track::from_ids("a", "A", "AA", 10).requested_by("Ann"),
            false,
        )
        .unwrap();
        hub.enqueue(
            Track::from_ids("b", "B", "BB", 10).requested_by("Bob"),
            false,
        )
        .unwrap();
        hub.enqueue(
            Track::from_ids("c", "C", "CC", 10).requested_by("Ann"),
            false,
        )
        .unwrap();
        {
            let mut g = hub.inner.lock().expect("player");
            g.index = Some(0);
        }
        let gone = hub.take_latest_unplayed("ann").unwrap();
        assert_eq!(gone.video_id, "c");
        assert!(hub.take_latest_unplayed("ann").is_err());
        assert_eq!(hub.queue_ids(), vec!["a".to_string(), "b".to_string()]);
    }

    #[test]
    fn queue_snapshot_roundtrip_stays_paused() {
        let hub = Hub::new(EventBus::new());
        hub.enqueue(
            Track::from_ids("a", "Title", "Artist", 30).requested_by("Ann"),
            false,
        )
        .unwrap();
        hub.enqueue(Track::from_ids("b", "Seed", "S", 20).as_seed(), false)
            .unwrap();
        hub.enqueue(Track::from_ids("c", "Panel", "P", 10).from_panel(), false)
            .unwrap();
        {
            let mut g = hub.inner.lock().expect("player");
            g.index = Some(0);
        }
        let raw = hub.export_queue().to_string();
        let next = Hub::new(EventBus::new());
        next.restore_queue(&raw).unwrap();
        assert!(next.is_silent());
        assert_eq!(next.current_index(), 0);
        let items = next.queue_items();
        assert_eq!(items[0]["requester"], "Ann");
        assert_eq!(items[0]["kind"], "current");
        assert_eq!(items[0]["panel"], false);
        assert_eq!(items[1]["requester"], "");
        assert_eq!(items[1]["panel"], false);
        assert_eq!(items[2]["panel"], true);
        assert_eq!(items[2]["requester"], "");
        assert_eq!(items[2]["role"], "request");
    }

    #[test]
    fn prepared_pick_matches_video_or_resolves_again() {
        let mut ready = vec![
            Prepared {
                video_id: "AbC".into(),
                picks: Vec::new(),
                opened: None,
            },
            Prepared {
                video_id: "prev".into(),
                picks: Vec::new(),
                opened: None,
            },
        ];
        let hit = take_prepared(&mut ready, "abc").expect("match");
        assert!(hit.video_id.eq_ignore_ascii_case("abc"));
        assert_eq!(ready.len(), 1);
        assert!(ready[0].video_id.eq_ignore_ascii_case("prev"));

        let mut other = vec![Prepared {
            video_id: "next".into(),
            picks: Vec::new(),
            opened: None,
        }];
        assert!(take_prepared(&mut other, "abc").is_none());
        assert_eq!(other.len(), 1);
    }

    #[test]
    fn prepare_targets_are_neighbors_while_playing() {
        let queue = vec![
            Track::from_ids("a", "A", "", 1),
            Track::from_ids("b", "B", "", 1),
            Track::from_ids("c", "C", "", 1),
        ];
        assert_eq!(
            prepare_target_ids(&queue, Some(1), false, false, true),
            vec!["c".to_string(), "a".to_string()]
        );
        assert_eq!(
            prepare_target_ids(&queue, Some(0), false, false, true),
            vec!["b".to_string()]
        );
        assert_eq!(
            prepare_target_ids(&queue, Some(0), false, true, false),
            vec!["a".to_string()]
        );
        assert_eq!(
            prepare_target_ids(&queue, Some(0), false, true, true),
            vec!["b".to_string()]
        );
        assert!(prepare_target_ids(&queue, Some(1), true, false, true).is_empty());
        assert_eq!(
            prepare_target_ids(&queue, Some(2), false, false, true),
            vec!["b".to_string()]
        );
    }

    #[test]
    fn next_prepare_starts_next_then_previous() {
        let wanted = vec!["c".to_string(), "a".to_string()];
        let next = Prepared {
            video_id: "c".into(),
            picks: Vec::new(),
            opened: None,
        };
        let prev = Prepared {
            video_id: "a".into(),
            picks: Vec::new(),
            opened: None,
        };
        assert_eq!(
            next_prepare_id(&wanted, &[], None, &[]).as_deref(),
            Some("c")
        );
        assert_eq!(
            next_prepare_id(&wanted, &[next], None, &[]).as_deref(),
            Some("a")
        );
        assert!(next_prepare_id(&wanted, &[prev], Some("c"), &[]).is_none());
        assert_eq!(
            next_prepare_id(&wanted, &[], None, &["c".to_string()]).as_deref(),
            Some("a")
        );
        assert!(next_prepare_id(&wanted, &[], None, &["c".to_string(), "a".to_string()]).is_none());
    }

    #[test]
    fn stale_play_leaves_the_prepared_row() {
        let hub = Hub::new(EventBus::new());
        {
            let mut g = hub.inner.lock().expect("player");
            g.generation = 2;
        }
        {
            let mut slot = hub.prep.lock().expect("prep");
            slot.ready = vec![Prepared {
                video_id: "AbC".into(),
                picks: Vec::new(),
                opened: None,
            }];
        }
        assert!(hub.wait_prepared("abc", 1).is_none());
        let slot = hub.prep.lock().expect("prep");
        assert!(slot.ready[0].video_id.eq_ignore_ascii_case("abc"));
    }

    #[test]
    fn moved_generation_skips_the_cold_walk() {
        let hub = Hub::new(EventBus::new());
        {
            let mut g = hub.inner.lock().expect("player");
            g.generation = 1;
        }
        {
            let mut slot = hub.prep.lock().expect("prep");
            slot.inflight = Some((4, "abc".into()));
        }
        let bump = std::sync::Arc::clone(&hub);
        std::thread::spawn(move || {
            std::thread::sleep(std::time::Duration::from_millis(80));
            bump.inner.lock().expect("player").generation = 2;
            bump.prep_cv.notify_all();
        });
        let started = std::time::Instant::now();
        let result = hub.finish_play((Track::from_ids("abc", "A", "", 1), 1, Innertube::new()));
        assert!(result.is_ok());
        assert!(hub.inner.lock().expect("player").last_error.is_empty());
        assert!(
            started.elapsed() < std::time::Duration::from_secs(2),
            "cold walk started"
        );
    }

    #[test]
    fn current_play_takes_the_prepared_row() {
        let hub = Hub::new(EventBus::new());
        {
            let mut g = hub.inner.lock().expect("player");
            g.generation = 2;
        }
        {
            let mut slot = hub.prep.lock().expect("prep");
            slot.ready = vec![
                Prepared {
                    video_id: "abc".into(),
                    picks: Vec::new(),
                    opened: None,
                },
                Prepared {
                    video_id: "prev".into(),
                    picks: Vec::new(),
                    opened: None,
                },
            ];
        }
        let got = hub.wait_prepared("ABC", 2).expect("ready");
        assert!(got.video_id.eq_ignore_ascii_case("abc"));
        let slot = hub.prep.lock().expect("prep");
        assert_eq!(slot.ready.len(), 1);
        assert!(slot.ready[0].video_id.eq_ignore_ascii_case("prev"));
    }

    #[test]
    fn wait_prepared_holds_until_this_job_ends() {
        let hub = Hub::new(EventBus::new());
        {
            let mut g = hub.inner.lock().expect("player");
            g.generation = 2;
        }
        {
            let mut slot = hub.prep.lock().expect("prep");
            slot.gen = 4;
            slot.inflight = Some((4, "abc".into()));
        }
        let done = std::sync::Arc::clone(&hub);
        std::thread::spawn(move || {
            std::thread::sleep(std::time::Duration::from_millis(80));
            done.store_prepared(
                4,
                Some(Prepared {
                    video_id: "abc".into(),
                    picks: Vec::new(),
                    opened: None,
                }),
            );
        });
        let started = std::time::Instant::now();
        let got = hub.wait_prepared("abc", 2).expect("ready");
        assert!(got.video_id.eq_ignore_ascii_case("abc"));
        assert!(started.elapsed() >= std::time::Duration::from_millis(50));
    }

    #[test]
    fn seek_during_load_keeps_the_target() {
        let hub = Hub::new(EventBus::new());
        {
            let mut g = hub.inner.lock().expect("player");
            g.queue.push(Track::from_ids("a", "A", "", 90));
            g.index = Some(0);
            g.paused = false;
            g.loading = true;
            g.generation = 3;
        }
        hub.seek(12.0).expect("seek");
        let g = hub.inner.lock().expect("player");
        assert!(g.loading);
        assert_eq!(g.seek_pos, Some(12.0));
        drop(g);
        assert_eq!(hub.now()["position"], 12.0);
        assert!(!seek_holds_device(true, true));
        assert!(seek_holds_device(false, true));
        assert!(!seek_holds_device(false, false));
    }

    #[test]
    fn seek_for_an_old_generation_does_not_stick() {
        let hub = Hub::new(EventBus::new());
        {
            let mut g = hub.inner.lock().expect("player");
            g.generation = 4;
        }
        hub.seek_at(12.0, Some(3)).expect("old");
        assert!(hub.inner.lock().expect("player").seek_pos.is_none());
        hub.seek_at(12.0, Some(4)).expect("current");
        assert_eq!(hub.inner.lock().expect("player").seek_pos, Some(12.0));
    }

    #[test]
    fn fail_play_clears_seek_target() {
        let hub = Hub::new(EventBus::new());
        {
            let mut g = hub.inner.lock().expect("player");
            g.queue.push(Track::from_ids("a", "A", "", 90));
            g.index = Some(0);
            g.generation = 2;
            g.loading = true;
            g.paused = false;
            g.seek_pos = Some(18.0);
        }
        hub.fail_play(2, "speaker output: no device");
        let g = hub.inner.lock().expect("player");
        assert!(!g.loading);
        assert!(g.paused);
        assert!(g.seek_pos.is_none());
        assert_eq!(g.last_error, "speaker output: no device");
    }

    #[test]
    fn store_prepared_clears_inflight_when_the_job_ends() {
        let hub = Hub::new(EventBus::new());
        {
            let mut slot = hub.prep.lock().expect("prep");
            slot.gen = 3;
            slot.inflight = Some((3, "a".into()));
        }
        hub.store_prepared(3, None);
        let slot = hub.prep.lock().expect("prep");
        assert!(slot.inflight.is_none());
        assert!(slot.ready.is_empty());
        assert_eq!(slot.missed, vec!["a".to_string()]);
    }

    #[test]
    fn cipher_ready_retries_a_missed_neighbor() {
        let hub = Hub::new(EventBus::new());
        {
            let mut slot = hub.prep.lock().expect("prep");
            slot.missed = vec!["c".into(), "a".into()];
        }
        hub.retry_prepare_after_cipher();
        let slot = hub.prep.lock().expect("prep");
        assert!(slot.missed.is_empty());
        assert!(next_prepare_id(&["c".into(), "a".into()], &[], None, &slot.missed).is_some());
        assert!(!record_prepare_miss(false, true));
        assert!(record_prepare_miss(false, false));
        assert!(record_prepare_miss(true, true));
    }

    #[test]
    fn invalidate_prepare_drops_the_ready_row() {
        let hub = Hub::new(EventBus::new());
        {
            let mut slot = hub.prep.lock().expect("prep");
            slot.gen = 4;
            slot.inflight = Some((4, "a".into()));
            slot.ready = vec![Prepared {
                video_id: "a".into(),
                picks: Vec::new(),
                opened: None,
            }];
        }
        hub.invalidate_prepare();
        let slot = hub.prep.lock().expect("prep");
        assert!(slot.ready.is_empty());
        assert!(slot.inflight.is_none());
        assert_eq!(slot.gen, 5);
    }

    #[test]
    fn drop_prepare_clears_the_ready_neighbor() {
        let hub = Hub::new(EventBus::new());
        {
            let mut slot = hub.prep.lock().expect("prep");
            slot.ready = vec![Prepared {
                video_id: "a".into(),
                picks: Vec::new(),
                opened: None,
            }];
        }
        hub.drop_prepare();
        let slot = hub.prep.lock().expect("prep");
        assert!(slot.ready.is_empty());
        assert!(slot.inflight.is_none());
    }

    #[test]
    fn high_prepare_needs_itag_141() {
        assert!(high_prepare_usable(
            innertube::AudioCeiling::High,
            &[141, 140]
        ));
        assert!(!high_prepare_usable(
            innertube::AudioCeiling::High,
            &[140, 137]
        ));
        assert!(high_prepare_usable(innertube::AudioCeiling::Normal, &[140]));
        assert!(high_prepare_usable(innertube::AudioCeiling::Low, &[139]));
        assert!(high_opened_usable(innertube::AudioCeiling::High, 141));
        assert!(!high_opened_usable(innertube::AudioCeiling::High, 140));
        assert!(high_opened_usable(innertube::AudioCeiling::Normal, 140));
    }

    #[test]
    fn duplicate_next_row_keeps_its_preload() {
        assert!(discard_prepared_playback(
            Some("a"),
            Some("b"),
            None,
            "a",
            false,
            true
        ));
        assert!(!discard_prepared_playback(
            Some("a"),
            Some("a"),
            None,
            "A",
            false,
            true
        ));
        assert!(!discard_prepared_playback(
            Some("a"),
            Some("b"),
            None,
            "a",
            true,
            true
        ));
        assert!(!discard_prepared_playback(
            Some("a"),
            Some("b"),
            None,
            "b",
            false,
            true
        ));
        assert!(!discard_prepared_playback(
            Some("a"),
            None,
            None,
            "a",
            false,
            false
        ));
        assert!(!discard_prepared_playback(
            Some("b"),
            Some("c"),
            Some("a"),
            "a",
            false,
            true
        ));
        assert!(discard_prepared_playback(
            Some("b"),
            Some("c"),
            Some("a"),
            "b",
            false,
            true
        ));
    }

    #[test]
    fn loading_does_not_drop_a_ready_neighbor() {
        let hub = Hub::new(EventBus::new());
        {
            let mut g = hub.inner.lock().expect("player");
            g.queue = vec![
                Track::from_ids("a", "A", "", 1),
                Track::from_ids("b", "B", "", 1),
                Track::from_ids("c", "C", "", 1),
            ];
            g.index = Some(1);
            g.loading = true;
            g.paused = false;
        }
        {
            let mut slot = hub.prep.lock().expect("prep");
            slot.ready.push(Prepared {
                video_id: "c".into(),
                picks: Vec::new(),
                opened: None,
            });
        }
        hub.kick_prepare();
        let slot = hub.prep.lock().expect("prep");
        assert_eq!(slot.ready.len(), 1);
        assert!(slot.ready[0].video_id.eq_ignore_ascii_case("c"));
        assert!(slot.inflight.is_none());
    }

    #[test]
    fn now_includes_loading() {
        let hub = Hub::new(EventBus::new());
        {
            let mut g = hub.inner.lock().expect("player");
            g.queue.push(Track::from_ids("a", "A", "", 30));
            g.index = Some(0);
            g.paused = false;
            g.loading = true;
        }
        let now = hub.now();
        assert_eq!(now["loading"], true);
        assert_eq!(now["paused"], false);
        assert_eq!(now["videoId"], "a");
    }

    #[test]
    fn position_tick_does_not_emit_song() {
        let bus = EventBus::new();
        let rx = bus.subscribe().unwrap();
        let hub = Hub::new(bus);
        {
            let mut g = hub.inner.lock().expect("player");
            g.queue.push(Track::from_ids("a", "A", "", 30));
            g.index = Some(0);
            g.paused = false;
            g.loading = false;
            g.generation = 1;
        }
        hub.clock_wake();
        let err = rx
            .recv_timeout(std::time::Duration::from_millis(450))
            .unwrap_err();
        assert!(
            matches!(err, std::sync::mpsc::RecvTimeoutError::Timeout),
            "{err}"
        );
        assert_eq!(hub.inner.lock().expect("player").index, Some(0));
        assert!(!hub.inner.lock().expect("player").paused);
    }

    #[test]
    fn ended_wake_calls_skip() {
        let hub = Hub::new(EventBus::new());
        {
            let mut g = hub.inner.lock().expect("player");
            g.queue.push(Track::from_ids("a", "A", "", 30));
            g.index = Some(0);
            g.paused = false;
            g.loading = false;
            g.generation = 1;
            g.sink_ended = true;
        }
        hub.clock_wake();
        let g = hub.inner.lock().expect("player");
        assert!(g.paused);
        assert_eq!(g.index, Some(0));
        assert_eq!(g.queue.len(), 1);
    }
}
