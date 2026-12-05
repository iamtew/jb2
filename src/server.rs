use crate::audio;
use crate::config::{self, Config, OverlayLayout, SeedPlaylist, Store};
use crate::envelope::Envelope;
use crate::events::{self, EventBus};
use crate::jsonutil::{mime_for, parse_query, percent_decode, query_get, split_url};
use crate::policy;
use crate::seed::State;
use crate::twitch;
use crate::videoid::{self, MAX_SONG_REQUEST_INPUT_LEN};
use crate::ytmd::{self, Client, SongLookup};
use crate::ytplay;
use serde_json::{json, Value};
use std::collections::HashSet;
use std::fs;
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::mpsc::RecvTimeoutError;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tiny_http::{Header, Method, Request, Response, StatusCode};

/// Largest request body read; config imports and chat posts are a few KB.
const MAX_BODY_BYTES: u64 = 1 << 20;
const BAD_VIDEO_MSG: &str = "bad video: not playable on YouTube Music";
const LATEST_RELEASE_URL: &str = "https://github.com/iamtew/jb2/releases/latest";
const UPDATE_CACHE_TTL: Duration = Duration::from_secs(10 * 60);

/// Last Control Panel queue the process published.
///
/// `rev` bumps only when `items`/`status` change. A repeat of the same list
/// does not emit. `unavailable` is not stored, so a failed read cannot wipe
/// the last good rows.
struct QueueFeed {
    rev: u64,
    body: Option<Value>,
}

fn stamped_queue(rev: u64, body: &Value) -> Value {
    json!({
        "rev": rev,
        "items": body.get("items").cloned().unwrap_or_else(|| json!([])),
        "status": body.get("status").cloned().unwrap_or_else(|| json!("error")),
    })
}

fn queue_snapshot_bad(body: &Value) -> bool {
    matches!(
        body.get("status").and_then(|v| v.as_str()),
        Some("unavailable" | "error")
    )
}

/// `Some` is the event to emit. `None` means unchanged or not a good read.
/// A bad read must not bump `rev`: the client treats a higher rev as the truth.
fn note_queue_snapshot(feed: &mut QueueFeed, body: &Value) -> Option<Value> {
    if queue_snapshot_bad(body) || feed.body.as_ref() == Some(body) {
        return None;
    }
    feed.rev = feed.rev.saturating_add(1);
    feed.body = Some(body.clone());
    Some(stamped_queue(feed.rev, body))
}

struct SeedAdd {
    skipped: i32,
    landed: Vec<String>,
    queue: Value,
    current_video_id: String,
    err: Option<String>,
}

pub struct App {
    pub store: Store,
    pub ytmd: Client,
    pub webroot: PathBuf,
    pub seed: State,
    pub twitch: twitch::Hub,
    pub events: EventBus,
    pub audio: audio::Hub,
    pub player: Arc<ytplay::Hub>,
    /// Speaker chosen at process start. sqlite `internalPlayer` can differ until restart.
    applied_internal: bool,
    /// Live overlay position. SQLite is updated only when Stage saves (pointer up).
    overlay_live: Mutex<OverlayLayout>,
    /// ponytail: one lock for every queue write. Split if a long purge blocks admin drags.
    queue_lock: Mutex<()>,
    /// GitHub /releases/latest tag. Shared so home and About do not double-fetch.
    update_cache: Mutex<Option<(Instant, Value)>>,
    queue_feed: Mutex<QueueFeed>,
}

impl App {
    pub fn new(store: Store, ytmd: Client, webroot: PathBuf) -> Arc<Self> {
        let events = EventBus::new();
        let player = ytplay::Hub::new(events.clone());
        ytplay::session::bind(ytplay::session::cookie_path_for(store.path()));
        let loaded = store.get().ok();
        let overlay_live = loaded
            .as_ref()
            .map(|c| c.overlay_layout.clone())
            .unwrap_or_default();
        let applied_internal = loaded.as_ref().map(|c| c.internal_player).unwrap_or(false);
        let volume = loaded.as_ref().map(|c| c.internal_volume).unwrap_or(100);
        let audio = audio::Hub::start(loaded.map(|c| c.audio_visualizer).unwrap_or_default());
        player.set_volume(volume);
        let app = Arc::new(Self {
            store,
            ytmd,
            webroot,
            seed: State::new(),
            twitch: twitch::Hub::with_events(events.clone()),
            events,
            audio,
            player,
            applied_internal,
            overlay_live: Mutex::new(overlay_live),
            queue_lock: Mutex::new(()),
            update_cache: Mutex::new(None),
            queue_feed: Mutex::new(QueueFeed { rev: 0, body: None }),
        });
        if app.speaker_internal() {
            crate::log("internal player: on (pear-desktop skipped)");
        }
        app
    }

    /// sqlite `internalPlayer`. Speaker routing uses `speaker_internal` until restart.
    pub fn internal_player(&self) -> bool {
        self.store.get().map(|c| c.internal_player).unwrap_or(false)
    }

    fn speaker_internal(&self) -> bool {
        self.applied_internal
    }

    pub fn handle(&self, mut request: Request) {
        let method = request.method().clone();
        let url = request.url().to_string();
        let (path_raw, query_raw) = split_url(&url);
        let path = percent_decode(path_raw);
        let query = parse_query(query_raw);
        let host = header_host(&request);
        let method_s = method_str(&method);

        // No auth on purpose (LAN use from OBS / Streamer.bot), so block the one thing a
        // random web page can do: fire a cross-site write. Non-browser clients send no Origin.
        if !matches!(method, Method::Get | Method::Head) {
            if let Some(origin) = header_value(&request, "Origin") {
                if !origin_allowed(&origin, &host) {
                    respond_json(
                        request,
                        403,
                        &Envelope::fail("cross-origin request blocked"),
                        &method_s,
                        &path,
                        &format!("blocked cross-origin from {origin}"),
                    );
                    return;
                }
            }
        }
        if request
            .body_length()
            .is_some_and(|n| n as u64 > MAX_BODY_BYTES)
        {
            respond_json(
                request,
                413,
                &Envelope::fail("request body too large"),
                &method_s,
                &path,
                "",
            );
            return;
        }
        // SSE holds the socket. Do not wait on a body, and do not keep-alive:
        // tiny_http would queue the next request (a refresh) behind this stream.
        if method_s == "GET" && path.trim_end_matches('/') == "/api/events" {
            self.serve_events(request, &method_s, &path);
            return;
        }
        if method_s == "GET" && path.trim_end_matches('/') == "/sse/audio" {
            self.serve_audio(request, &method_s, &path);
            return;
        }

        let mut body = Vec::new();
        let _ = request
            .as_reader()
            .take(MAX_BODY_BYTES)
            .read_to_end(&mut body);

        if path.starts_with("/cmd/ytmd") {
            self.proxy_ytmd(request, &method_s, &path, query_raw, &query, &body);
            return;
        }

        let env = self.dispatch(&method_s, &path, &query, &body, &host);
        match env {
            Dispatch::Json(status, envelope) => {
                respond_json(request, status, &envelope, &method_s, &path, "")
            }
            Dispatch::Html(status, body) => respond_html(request, status, &body, &method_s, &path),
            Dispatch::Static => self.serve_static(request, &method_s, &path, query_raw),
        }
    }

    fn serve_events(&self, request: Request, method: &str, path: &str) {
        let Some(rx) = self.events.subscribe() else {
            respond_json(
                request,
                503,
                &Envelope::fail("too many event listeners"),
                method,
                path,
                "",
            );
            return;
        };
        let mut writer = request.into_writer();
        let overlay = self.overlay_live().to_json();
        let snapshot = events::pad_sse_frame(&format!("event: overlay\ndata: {overlay}\n\n"));
        let ok = writer
            .write_all(
                b"HTTP/1.1 200 OK\r\n\
Content-Type: text/event-stream\r\n\
Cache-Control: no-cache\r\n\
Connection: close\r\n\
Transfer-Encoding: chunked\r\n\
\r\n",
            )
            .and_then(|_| {
                sse_chunk(
                    &mut writer,
                    events::pad_sse_frame(": connected\n\n").as_bytes(),
                )
            })
            .and_then(|_| sse_chunk(&mut writer, snapshot.as_bytes()));
        if ok.is_err() {
            return;
        }
        log_http(method, path, 200, "");
        loop {
            match rx.recv_timeout(Duration::from_secs(15)) {
                Ok(frame) => {
                    if sse_chunk(&mut writer, events::pad_sse_frame(&frame).as_bytes()).is_err() {
                        break;
                    }
                }
                Err(RecvTimeoutError::Timeout) => {
                    if sse_chunk(&mut writer, events::pad_sse_frame(": ping\n\n").as_bytes())
                        .is_err()
                    {
                        break;
                    }
                }
                Err(RecvTimeoutError::Disconnected) => break,
            }
        }
    }

    fn serve_audio(&self, request: Request, method: &str, path: &str) {
        let Some(_guard) = self.audio.try_listen() else {
            respond_json(
                request,
                503,
                &Envelope::fail("too many audio listeners"),
                method,
                path,
                "",
            );
            return;
        };
        let mut writer = request.into_writer();
        log_http(method, path, 200, "");
        let _ = audio::write_sse(&self.audio, &mut writer);
    }

    fn sync_audio(&self, cfg: &Config, parsed: &Value) {
        if parsed.get("audioVisualizer").is_none() {
            return;
        }
        self.audio.apply(cfg.audio_visualizer.clone());
        let viz = &cfg.audio_visualizer;
        self.emit(
            "audioVisualizer",
            json!({
                "enabled": viz.enabled,
                "style": viz.style,
                "color": viz.color,
                "colorDir": viz.color_dir,
                "spectrumBands": viz.spectrum_bands,
                "smoothing": viz.smoothing,
                "mirror": viz.mirror,
                "peakFall": viz.peak_fall,
            }),
        );
    }

    fn emit(&self, kind: &str, data: Value) {
        self.events.emit(kind, &data);
    }

    fn emit_queue(&self) {
        // The write already landed. If the read-back fails, still wake listeners
        // or the panel keeps the previous rows until a full reload.
        if self.read_queue_view().is_err() {
            let rev = self.queue_feed.lock().expect("queue feed").rev;
            self.emit("queue", json!({"rev": rev, "refresh": true}));
        }
    }

    /// Read pear-desktop and publish `{rev, items, status}` when the list changed.
    /// Callers that already hold `queue_lock` must not lock it again.
    fn read_queue_view(&self) -> Result<Value, String> {
        if self.speaker_internal() {
            let items = self.player.queue_items();
            let status = if items.is_empty() { "idle" } else { "ok" };
            let body = json!({"items": items, "status": status});
            return Ok(self.publish_queue_body(&body));
        }
        let song = self
            .ytmd
            .fetch_json_retry("/api/v1/song", 2, Duration::from_millis(100))
            .unwrap_or(Value::Null);
        let queue = self
            .ytmd
            .fetch_json_retry("/api/v1/queue", 2, Duration::from_millis(100))?;
        let (items, status) = ytmd::normalize_admin_queue(&song, &queue);
        let body = json!({"items": items, "status": status});
        if queue_snapshot_bad(&body) {
            return Err("queue payload was not readable".into());
        }
        Ok(self.publish_queue_body(&body))
    }

    fn publish_queue_body(&self, body: &Value) -> Value {
        let mut feed = self.queue_feed.lock().expect("queue feed");
        if let Some(event) = note_queue_snapshot(&mut feed, body) {
            drop(feed);
            self.emit("queue", event.clone());
            return event;
        }
        // Same list, or a bad body a caller should not have passed. Keep last good.
        if let Some(prev) = feed.body.clone() {
            return stamped_queue(feed.rev, &prev);
        }
        stamped_queue(feed.rev, body)
    }

    fn emit_seed(&self) {
        self.emit("seed", json!({}));
    }

    fn emit_commands_enabled(&self, enabled: bool) {
        self.emit("commands", json!({"enabled": enabled}));
    }

    fn emit_twitch_status(&self, cfg: &Config) {
        self.emit("twitch", self.twitch.status_json(cfg));
    }

    fn dispatch(
        &self,
        method: &str,
        path: &str,
        query: &[(String, String)],
        body: &[u8],
        _host: &str,
    ) -> Dispatch {
        let p = path.trim_end_matches('/');
        match (method, p) {
            ("GET", "/health") => Dispatch::Json(
                200,
                Envelope::ok_msg(
                    "ok",
                    json!({"features": ["seed"], "version": crate::version()}),
                ),
            ),
            ("GET", "/api/update") => self.update_check(),
            ("GET", "/api/config") => self.config_get(),
            ("POST" | "PUT", "/api/config") => self.config_save(body),
            ("POST", "/api/config/import") => self.config_import(body),
            ("GET", "/api/ytmd") => self.ytmd_token(),
            ("GET", "/api/internal/player-script") => self.player_script(),
            ("GET", "/api/internal/now") => {
                Dispatch::Json(200, Envelope::ok_data(self.player.now()))
            }
            ("GET", "/api/internal/status") => {
                Dispatch::Json(200, Envelope::ok_data(self.internal_status()))
            }
            ("POST", "/api/internal/login") => self.internal_login(),
            ("POST", "/api/internal/logout") => {
                ytplay::session::logout();
                self.player.set_last_error("");
                Dispatch::Json(200, Envelope::ok_data(self.internal_status()))
            }
            ("GET", "/api/overlay") => self.overlay_get(),
            ("GET", "/api/audio") => Dispatch::Json(200, Envelope::ok_data(self.audio.snapshot())),
            ("GET", "/api/audio/devices") => {
                Dispatch::Json(200, Envelope::ok_data(audio::list_output_devices()))
            }
            ("PUT", "/api/overlay") => self.overlay_put(body),
            ("GET", "/api/twitch") => self.twitch_status(),
            ("POST", "/api/twitch/connect") => self.twitch_connect(),
            ("POST", "/api/twitch/disconnect") => self.twitch_disconnect(),
            ("POST", "/api/twitch/logout") => self.twitch_logout(),
            ("GET", "/api/twitch/chat") => self.twitch_chat_get(),
            ("GET", "/api/twitch/history") => self.twitch_history_get(),
            ("POST", "/api/twitch/chat") => self.twitch_chat_send(body),
            ("POST", "/api/twitch/oauth/start") => self.twitch_oauth_start(),
            ("GET", "/api/twitch/callback") => self.twitch_oauth_callback(query),
            ("GET", "/api/queue") => self.admin_queue(),
            ("GET", "/api/seed/status") => self.seed_status(),
            ("POST", "/api/seed/resolve") => self.seed_resolve(query, body),
            ("POST", "/api/seed/playlists") => self.seed_add_playlist(query, body),
            ("POST", "/api/seed/settings") => self.seed_settings(body),
            ("GET", "/cmd/jb/commands") => self.chat_commands_status(),
            ("GET" | "POST", "/cmd/jb/commands/on") => self.chat_commands_set(true),
            ("GET" | "POST", "/cmd/jb/commands/off") => self.chat_commands_set(false),
            ("GET", "/cmd/jb/songinfo") => self.song_info(),
            ("GET", "/cmd/jb/queueinfo") => self.queue_info(),
            ("GET", "/cmd/jb/search") => self.search(query),
            ("GET", "/cmd/jb/songrequest") => self.song_request(
                query_get(query, "input").unwrap_or(""),
                song_request_play_now(query),
            ),
            ("GET" | "POST", "/cmd/jb/play") => self.alias_ytmd("POST", "/api/v1/play"),
            ("GET" | "POST", "/cmd/jb/pause") => self.alias_ytmd("POST", "/api/v1/pause"),
            ("GET" | "POST", "/cmd/jb/next") => self.skip_player("/api/v1/next"),
            ("GET" | "POST", "/cmd/jb/previous") => self.skip_player("/api/v1/previous"),
            ("POST", "/cmd/jb/seed/enqueue") => self.seed_enqueue(query),
            ("DELETE", "/cmd/jb/seed/queue") => self.seed_remove_from_queue(query),
            (_, p) if p.starts_with("/cmd/jb/") => Dispatch::Json(
                404,
                Envelope::fail(format!("unknown jukeboks command: {method} {path}")),
            ),
            ("DELETE", p) if p.starts_with("/api/seed/playlists/") => {
                let id = p.trim_start_matches("/api/seed/playlists/");
                self.seed_delete_playlist(id)
            }
            (_, p) if p.starts_with("/api/") => Dispatch::Json(
                404,
                Envelope::fail(format!(
                    "unknown API route: {path} (restart jb2 if this endpoint should exist)"
                )),
            ),
            _ => Dispatch::Static,
        }
    }

    fn internal_login(&self) -> Dispatch {
        match ytplay::login::start() {
            Ok(msg) => {
                self.player.set_last_error("");
                Dispatch::Json(200, Envelope::ok_msg(&msg, self.internal_status()))
            }
            Err(e) => {
                self.player.set_last_error(&e);
                Dispatch::Json(500, Envelope::fail(e))
            }
        }
    }

    fn lookup_internal_music_id(&self, video_id: &str) -> Option<SongLookup> {
        let queries = [
            format!("https://www.youtube.com/watch?v={video_id}"),
            video_id.to_string(),
        ];
        for query in queries {
            if let Ok(payload) = self.player.search(&query) {
                if let Some(lookup) = ytmd::lookup_song_in_search_payload(&payload, video_id) {
                    return Some(lookup);
                }
            }
        }
        None
    }

    fn internal_status(&self) -> Value {
        let session = ytplay::session::snapshot();
        json!({
            "internalPlayer": self.internal_player(),
            "applied": self.applied_internal,
            "internalMusicOnly": self
                .store
                .get()
                .map(|c| c.internal_music_only)
                .unwrap_or(true),
            "signedIn": session.signed_in,
            "account": session.account,
            "handle": session.handle,
            "email": session.email,
            "photo": session.photo,
            "lastError": self.player.last_error(),
        })
    }

    fn player_script(&self) -> Dispatch {
        match self.player.player_script() {
            Some(js) if js.len() > 1000 => {
                Dispatch::Json(200, Envelope::ok_data(json!({ "script": js })))
            }
            _ => Dispatch::Json(204, Envelope::ok_only("warming")),
        }
    }

    pub fn song_info(&self) -> Dispatch {
        if self.speaker_internal() {
            return self.internal_song_info();
        }
        match self
            .ytmd
            .fetch_json_retry("/api/v1/song", 3, Duration::from_millis(250))
        {
            Ok(payload) => Dispatch::Json(200, ytmd::build_song_info_response(&payload)),
            Err(e) => Dispatch::Json(
                200,
                Envelope::fail(format!("failed to reach song endpoint: {e}")),
            ),
        }
    }

    fn internal_song_info(&self) -> Dispatch {
        let now = self.player.now();
        let title = now.get("title").and_then(|v| v.as_str()).unwrap_or("");
        let artist = now.get("artist").and_then(|v| v.as_str()).unwrap_or("");
        if title.is_empty() && artist.is_empty() {
            return Dispatch::Json(
                200,
                Envelope::fail_data(
                    "Song unavailable. No current track information was returned by the player.",
                    json!({"reason": "no_song"}),
                ),
            );
        }
        Dispatch::Json(
            200,
            Envelope::ok_data(json!({
                "title": title,
                "artist": artist,
                "state": if now.get("paused").and_then(|v| v.as_bool()).unwrap_or(true) {
                    "paused"
                } else {
                    "playing"
                }
            })),
        )
    }

    pub fn queue_info(&self) -> Dispatch {
        if self.speaker_internal() {
            return self.internal_queue_info();
        }
        let song = match self
            .ytmd
            .fetch_json_retry("/api/v1/song", 3, Duration::from_millis(250))
        {
            Ok(v) => v,
            Err(e) => {
                return Dispatch::Json(
                    200,
                    Envelope::fail(format!("failed to reach song endpoint: {e}")),
                )
            }
        };
        let queue = match self
            .ytmd
            .fetch_json_retry("/api/v1/queue", 3, Duration::from_millis(250))
        {
            Ok(v) => v,
            Err(e) => {
                return Dispatch::Json(
                    200,
                    Envelope::fail(format!("failed to reach queue endpoint: {e}")),
                )
            }
        };
        Dispatch::Json(200, ytmd::build_queue_info_response(&song, &queue))
    }

    fn internal_queue_info(&self) -> Dispatch {
        let items = self.player.queue_items();
        if items.is_empty() {
            return Dispatch::Json(
                200,
                Envelope::fail_data(
                    "Queue unavailable. No queue items were returned by the player.",
                    json!({"reason": "empty_queue"}),
                ),
            );
        }
        Dispatch::Json(
            200,
            Envelope::ok_msg(
                format!("{} in queue", items.len()),
                json!({"items": items, "count": items.len()}),
            ),
        )
    }

    fn search(&self, query: &[(String, String)]) -> Dispatch {
        if let Some(browse) = query_get(query, "browse") {
            let browse = browse.trim();
            if browse.is_empty() {
                return Dispatch::Json(200, Envelope::fail("missing browse parameter"));
            }
            return match ytmd::search_browse(browse) {
                Ok((title, items)) => Dispatch::Json(
                    200,
                    Envelope::ok_msg(
                        format!("{} songs", items.len()),
                        json!({"title": title, "items": items}),
                    ),
                ),
                Err(e) => Dispatch::Json(200, Envelope::fail(e)),
            };
        }
        let input = query_get(query, "input").unwrap_or("").trim();
        if input.is_empty() {
            return Dispatch::Json(200, Envelope::fail("missing input parameter"));
        }
        if input.len() > MAX_SONG_REQUEST_INPUT_LEN {
            return Dispatch::Json(200, Envelope::fail("input too long"));
        }
        if self.speaker_internal() {
            return match self.player.search(input) {
                Ok(payload) => {
                    let items = ytmd::list_search_results(&payload, search_limit(query));
                    Dispatch::Json(
                        200,
                        Envelope::ok_msg(
                            format!("{} search results", items.len()),
                            json!({"items": items}),
                        ),
                    )
                }
                Err(e) => Dispatch::Json(200, Envelope::fail(format!("failed to search: {e}"))),
            };
        }
        match ytmd::search_songs(&self.ytmd, input, search_limit(query)) {
            Ok(items) => Dispatch::Json(
                200,
                Envelope::ok_msg(
                    format!("{} search results", items.len()),
                    json!({"items": items}),
                ),
            ),
            Err(e) => Dispatch::Json(200, Envelope::fail(format!("failed to search: {e}"))),
        }
    }

    fn song_request_internal(&self, input: &str, play_now: bool) -> Dispatch {
        let input = input.trim();
        if input.is_empty() {
            return Dispatch::Json(200, Envelope::fail("missing input parameter"));
        }
        if input.len() > MAX_SONG_REQUEST_INPUT_LEN {
            return Dispatch::Json(200, Envelope::fail("input too long"));
        }
        let cfg = match self.store.get() {
            Ok(c) => c,
            Err(e) => {
                return Dispatch::Json(200, Envelope::fail(format!("failed to load config: {e}")))
            }
        };
        let mut link_thumb = String::new();
        let mut link_title = String::new();
        let mut link_artist = String::new();
        let mut youtube_url = false;
        let (video_id, lookup) = if let Some(track_url) =
            videoid::canonical_spotify_track_url(input)
        {
            match ytmd::lookup_spotify_track_query(&track_url) {
                Ok(sp) => {
                    link_thumb = sp.thumbnail;
                    link_title = sp.title;
                    link_artist = sp.artist;
                    match self.player.search(&sp.query) {
                        Ok(payload) => {
                            match ytmd::lookup_from_search_payload(&payload, &sp.query) {
                                Ok(v) => v,
                                Err(_) => {
                                    let msg = if link_title.is_empty() {
                                        "sound wasn't found on YouTube Music".to_string()
                                    } else if link_artist.is_empty() {
                                        format!("sound wasn't found on YouTube Music: {link_title}")
                                    } else {
                                        format!(
                                        "sound wasn't found on YouTube Music: {link_title} — {link_artist}"
                                    )
                                    };
                                    return fail_link(&msg, &link_thumb, &link_title, &link_artist);
                                }
                            }
                        }
                        Err(_) => {
                            return fail_link(
                                "sound wasn't found on YouTube Music",
                                &link_thumb,
                                &link_title,
                                &link_artist,
                            )
                        }
                    }
                }
                Err(e) => {
                    return fail_link(&format!("failed to resolve Spotify track: {e}"), "", "", "")
                }
            }
        } else {
            let (video_id, url_like) = videoid::classify_song_request_input(input);
            if !video_id.is_empty() {
                youtube_url = true;
                if let Some((title, channel, thumb)) = ytmd::lookup_youtube_oembed(&video_id) {
                    link_title = title;
                    link_artist = channel;
                    if !thumb.is_empty() {
                        link_thumb = thumb;
                    }
                }
                if cfg.internal_music_only {
                    match self.lookup_internal_music_id(&video_id) {
                        Some(lookup) => (video_id, lookup),
                        None => {
                            return fail_link(
                                BAD_VIDEO_MSG,
                                &link_thumb,
                                &link_title,
                                &link_artist,
                            );
                        }
                    }
                } else {
                    let hit = self.lookup_internal_music_id(&video_id);
                    (
                        video_id.clone(),
                        SongLookup {
                            title: if !link_title.is_empty() {
                                link_title.clone()
                            } else if let Some(hit) = &hit {
                                hit.title.clone()
                            } else {
                                video_id.clone()
                            },
                            artist: if !link_artist.is_empty() {
                                link_artist.clone()
                            } else {
                                hit.as_ref().map(|h| h.artist.clone()).unwrap_or_default()
                            },
                            duration: hit.map(|h| h.duration).unwrap_or(0),
                        },
                    )
                }
            } else if url_like {
                return Dispatch::Json(200, Envelope::fail("unsupported or invalid YouTube URL"));
            } else {
                match self.player.search(input) {
                    Ok(payload) => match ytmd::lookup_from_search_payload(&payload, input) {
                        Ok(v) => v,
                        Err(e) => return Dispatch::Json(200, Envelope::fail(e)),
                    },
                    Err(e) => return Dispatch::Json(200, Envelope::fail(e)),
                }
            }
        };
        let require_duration = lookup.duration > 0 && !youtube_url;
        if let Err(e) = policy::check_content(
            &cfg,
            lookup.duration,
            require_duration,
            &[input, &lookup.title, &lookup.artist],
        ) {
            return fail_link(&e, &link_thumb, &link_title, &link_artist);
        }
        if self.player.contains(&video_id) && !play_now {
            return Dispatch::Json(
                200,
                attach_link_preview(
                    duplicate_song(&video_id, &lookup),
                    &link_thumb,
                    &link_title,
                    &link_artist,
                ),
            );
        }
        let track =
            ytplay::Track::from_ids(&video_id, &lookup.title, &lookup.artist, lookup.duration);
        let start = play_now || (cfg.play_when_silent && self.player.is_silent());
        match self.player.enqueue(track, start) {
            Ok(_) => {
                self.emit_queue();
                let env = ytmd::build_song_request_response(&video_id, &json!({}), &lookup, None);
                Dispatch::Json(
                    200,
                    attach_link_preview(env, &link_thumb, &link_title, &link_artist),
                )
            }
            Err(e) => Dispatch::Json(200, Envelope::fail(e)),
        }
    }

    pub fn song_request(&self, input: &str, play_now: bool) -> Dispatch {
        if self.speaker_internal() {
            return self.song_request_internal(input, play_now);
        }
        let input = input.trim();
        if input.is_empty() {
            return Dispatch::Json(200, Envelope::fail("missing input parameter"));
        }
        if input.len() > MAX_SONG_REQUEST_INPUT_LEN {
            return Dispatch::Json(200, Envelope::fail("input too long"));
        }

        let mut link_thumb = String::new();
        let mut link_title = String::new();
        let mut link_artist = String::new();
        let mut youtube_url = false;
        let (video_id, lookup) = if let Some(track_url) =
            videoid::canonical_spotify_track_url(input)
        {
            match ytmd::lookup_spotify_track_query(&track_url) {
                Ok(sp) => {
                    link_thumb = sp.thumbnail;
                    link_title = sp.title;
                    link_artist = sp.artist;
                    match ytmd::lookup_song_by_query(&self.ytmd, &sp.query) {
                        Ok(v) => v,
                        Err(_) => {
                            let msg = if link_title.is_empty() {
                                "sound wasn't found on YouTube Music".to_string()
                            } else if link_artist.is_empty() {
                                format!("sound wasn't found on YouTube Music: {link_title}")
                            } else {
                                format!(
                                    "sound wasn't found on YouTube Music: {link_title} — {link_artist}"
                                )
                            };
                            return fail_link(&msg, &link_thumb, &link_title, &link_artist);
                        }
                    }
                }
                Err(e) => {
                    return fail_link(&format!("failed to resolve Spotify track: {e}"), "", "", "")
                }
            }
        } else {
            let (video_id, url_like) = videoid::classify_song_request_input(input);
            if !video_id.is_empty() {
                youtube_url = url_like;
                if url_like {
                    link_thumb = format!("https://i.ytimg.com/vi/{video_id}/mqdefault.jpg");
                }
                if let Some((title, channel, thumb)) = ytmd::lookup_youtube_oembed(&video_id) {
                    link_title = title;
                    link_artist = channel;
                    if !thumb.is_empty() {
                        link_thumb = thumb;
                    }
                }
                match ytmd::lookup_song_by_video_id(&self.ytmd, &video_id) {
                    Ok(Some(lookup)) => (video_id, lookup),
                    // Eleven letters is only an id when a search payload came back without it.
                    Ok(None) if !url_like => match ytmd::lookup_song_by_query(&self.ytmd, input) {
                        Ok(v) => v,
                        Err(e) => return Dispatch::Json(200, Envelope::fail(e)),
                    },
                    Ok(None) => {
                        return fail_link(BAD_VIDEO_MSG, &link_thumb, &link_title, &link_artist);
                    }
                    Err(e) => {
                        return fail_link(&e, &link_thumb, &link_title, &link_artist);
                    }
                }
            } else if url_like {
                return Dispatch::Json(200, Envelope::fail("unsupported or invalid YouTube URL"));
            } else {
                match ytmd::lookup_song_by_query(&self.ytmd, input) {
                    Ok(v) => v,
                    Err(e) => return Dispatch::Json(200, Envelope::fail(e)),
                }
            }
        };

        let cfg = match self.store.get() {
            Ok(c) => c,
            Err(e) => {
                return Dispatch::Json(200, Envelope::fail(format!("failed to load config: {e}")))
            }
        };
        // ponytail: YouTube URL with no YTMD search hit has no duration; YTMD accept/refuse is the check.
        let require_duration = lookup.duration > 0 || !youtube_url;
        if let Err(e) = policy::check_content(
            &cfg,
            lookup.duration,
            require_duration,
            &[input, &lookup.title, &lookup.artist],
        ) {
            return fail_link(&e, &link_thumb, &link_title, &link_artist);
        }

        let _queue_edit = self.queue_lock.lock().expect("queue");
        let mut queue_payload =
            match self
                .ytmd
                .fetch_json_retry("/api/v1/queue", 3, Duration::from_millis(250))
            {
                Ok(v) => v,
                Err(e) => {
                    return Dispatch::Json(
                        200,
                        Envelope::fail(format!("failed to reach queue endpoint: {e}")),
                    )
                }
            };
        let mut song_payload = self
            .ytmd
            .fetch_json_retry("/api/v1/song", 3, Duration::from_millis(250))
            .unwrap_or(Value::Null);
        // YT leftover queue sits selected at elapsed 0 with isPaused false. Clock moves
        // by ~2s when actually playing; stall that long only in that pose.
        if !play_now
            && !ytmd::playback_idle(&song_payload, &queue_payload)
            && ytmd::song_clock_at_zero(&song_payload)
        {
            std::thread::sleep(Duration::from_millis(2200));
            if let Ok(fresh) =
                self.ytmd
                    .fetch_json_retry("/api/v1/song", 3, Duration::from_millis(250))
            {
                song_payload = fresh;
            }
        }
        let current_video_id = ytmd::current_song_video_id(&song_payload);
        let idle = ytmd::playback_idle(&song_payload, &queue_payload)
            || ytmd::song_clock_at_zero(&song_payload);

        if play_now || (cfg.play_when_silent && idle) {
            return match self.play_song_now(&video_id, &current_video_id, queue_payload, &lookup) {
                Ok(env) => {
                    self.emit_queue();
                    self.emit_seed();
                    Dispatch::Json(
                        200,
                        attach_link_preview(env, &link_thumb, &link_title, &link_artist),
                    )
                }
                Err(e) => {
                    if youtube_url {
                        fail_link(BAD_VIDEO_MSG, &link_thumb, &link_title, &link_artist)
                    } else {
                        Dispatch::Json(200, Envelope::fail(e))
                    }
                }
            };
        }

        if ytmd::queue_contains_video_id(&queue_payload, &video_id)
            || current_video_id.eq_ignore_ascii_case(&video_id)
        {
            return Dispatch::Json(
                200,
                attach_link_preview(
                    duplicate_song(&video_id, &lookup),
                    &link_thumb,
                    &link_title,
                    &link_artist,
                ),
            );
        }

        if self.seed.is_active() && cfg.clear_queue_on_request {
            if let Err(e) = self.remove_upcoming_seed_tracks(&self.seed.video_id_set()) {
                return Dispatch::Json(
                    200,
                    Envelope::fail(format!("failed to clear seed queue: {e}")),
                );
            }
            // Reachability check only. insert_request fetches the queue itself.
            if let Err(e) =
                self.ytmd
                    .fetch_json_retry("/api/v1/queue", 3, Duration::from_millis(250))
            {
                return Dispatch::Json(
                    200,
                    Envelope::fail(format!("failed to reach queue endpoint: {e}")),
                );
            }
        }
        // pear's insert index is not the queue. Book the request, then move until it matches.
        match self.insert_request(&song_payload, &video_id) {
            Ok(q) => queue_payload = q,
            Err(e) => {
                if youtube_url {
                    return fail_link(BAD_VIDEO_MSG, &link_thumb, &link_title, &link_artist);
                }
                return Dispatch::Json(
                    200,
                    Envelope::fail(format!("failed to reach queue endpoint: {e}")),
                );
            }
        }

        match self.wait_for_queue_video(&video_id, 12, Duration::from_millis(150)) {
            Ok((q, _)) => queue_payload = q,
            Err(_) if youtube_url => {
                return fail_link(BAD_VIDEO_MSG, &link_thumb, &link_title, &link_artist);
            }
            Err(_) => {
                if let Ok(fresh) =
                    self.ytmd
                        .fetch_json_retry("/api/v1/queue", 3, Duration::from_millis(250))
                {
                    queue_payload = fresh;
                }
            }
        }
        self.seed.sync_from_queue(&queue_payload, &current_video_id);
        let env = ytmd::build_song_request_response(
            &video_id,
            &queue_payload,
            &lookup,
            Some(&song_payload),
        );
        self.emit_queue();
        self.emit_seed();
        Dispatch::Json(
            200,
            attach_link_preview(env, &link_thumb, &link_title, &link_artist),
        )
    }

    fn play_song_now(
        &self,
        video_id: &str,
        current_video_id: &str,
        mut queue_payload: Value,
        lookup: &SongLookup,
    ) -> Result<Envelope, String> {
        self.seed.append_request(video_id);
        let empty = current_video_id.trim().is_empty()
            || ytmd::queue_item_video_ids(&queue_payload).is_empty();
        if !empty && current_video_id.eq_ignore_ascii_case(video_id) {
            self.ytmd.post_json("/api/v1/play", json!({}))?;
            self.seed.sync_from_queue(&queue_payload, video_id);
            return Ok(playing_now(ytmd::build_song_request_response(
                video_id,
                &queue_payload,
                lookup,
                None,
            )));
        }
        let idx = ytmd::queue_index_for_video_id(&queue_payload, video_id, true);
        if idx >= 0 {
            self.patch_queue_index(idx)?;
            if let Ok(fresh) =
                self.ytmd
                    .fetch_json_retry("/api/v1/queue", 3, Duration::from_millis(250))
            {
                queue_payload = fresh;
            }
            self.ytmd.post_json("/api/v1/play", json!({}))?;
            self.seed.sync_from_queue(&queue_payload, video_id);
            return Ok(playing_now(ytmd::build_song_request_response(
                video_id,
                &queue_payload,
                lookup,
                None,
            )));
        }
        let position = if empty {
            "INSERT_AT_END"
        } else {
            "INSERT_AFTER_CURRENT_VIDEO"
        };
        self.ytmd.post_json(
            "/api/v1/queue",
            json!({"videoId": video_id, "insertPosition": position}),
        )?;
        let (mut fresh, index) =
            self.wait_for_queue_video(video_id, 12, Duration::from_millis(150))?;
        if !empty {
            self.patch_queue_index(index)?;
            if let Ok(q) =
                self.ytmd
                    .fetch_json_retry("/api/v1/queue", 3, Duration::from_millis(250))
            {
                fresh = q;
            }
        }
        self.ytmd.post_json("/api/v1/play", json!({}))?;
        self.seed.sync_from_queue(&fresh, video_id);
        Ok(playing_now(ytmd::build_song_request_response(
            video_id, &fresh, lookup, None,
        )))
    }

    fn update_check(&self) -> Dispatch {
        if let Ok(cache) = self.update_cache.lock() {
            if let Some((at, data)) = cache.as_ref() {
                if at.elapsed() < UPDATE_CACHE_TTL {
                    return Dispatch::Json(200, Envelope::ok_data(data.clone()));
                }
            }
        }
        let installed = crate::version();
        let data = match fetch_latest_tag() {
            Ok(latest) => json!({
                "installed": installed,
                "latest": latest,
                "updateAvailable": version_newer(installed, &latest),
                "url": LATEST_RELEASE_URL,
            }),
            Err(msg) => {
                return Dispatch::Json(
                    200,
                    Envelope::fail_data(
                        msg,
                        json!({
                            "installed": installed,
                            "updateAvailable": false,
                            "url": LATEST_RELEASE_URL,
                        }),
                    ),
                );
            }
        };
        if let Ok(mut cache) = self.update_cache.lock() {
            *cache = Some((Instant::now(), data.clone()));
        }
        Dispatch::Json(200, Envelope::ok_data(data))
    }

    fn config_get(&self) -> Dispatch {
        match self.store.get() {
            Ok(cfg) => Dispatch::Json(200, Envelope::ok_data(config::public_json(&cfg))),
            Err(e) => Dispatch::Json(200, Envelope::fail(format!("failed to load config: {e}"))),
        }
    }

    fn overlay_live(&self) -> OverlayLayout {
        self.overlay_live.lock().expect("overlay").clone()
    }

    fn publish_overlay(&self, layout: OverlayLayout, save: bool) -> Result<OverlayLayout, String> {
        let layout = {
            let mut live = self.overlay_live.lock().expect("overlay");
            let layout = config::normalize_overlay_layout(layout);
            *live = layout.clone();
            layout
        };
        self.finish_overlay(layout, save)
    }

    fn finish_overlay(&self, layout: OverlayLayout, save: bool) -> Result<OverlayLayout, String> {
        if save {
            let saved = self.store.update(|cfg| {
                cfg.overlay_layout = layout.clone();
                cfg.audio_visualizer.enabled = config::any_viz_visible(&layout);
                Ok(())
            })?;
            self.sync_audio(&saved, &json!({ "audioVisualizer": {} }));
        }
        self.emit("overlay", layout.to_json());
        Ok(layout)
    }

    fn ytmd_token(&self) -> Dispatch {
        if self.speaker_internal() {
            return Dispatch::Json(
                200,
                Envelope::ok_data(json!({
                    "accessToken": "",
                    "internalPlayer": true
                })),
            );
        }
        match self.ytmd.ensure_token() {
            Ok(token) => Dispatch::Json(200, Envelope::ok_data(json!({"accessToken": token}))),
            Err(e) => Dispatch::Json(200, Envelope::fail(e)),
        }
    }

    fn overlay_get(&self) -> Dispatch {
        Dispatch::Json(200, Envelope::ok_data(self.overlay_live().to_json()))
    }

    fn overlay_put(&self, body: &[u8]) -> Dispatch {
        let parsed: Value = match serde_json::from_slice(body) {
            Ok(v) => v,
            Err(e) => {
                return Dispatch::Json(
                    200,
                    Envelope::fail(format!("failed to decode overlay: {e}")),
                )
            }
        };
        let save = parsed
            .get("save")
            .and_then(|v| v.as_bool())
            .unwrap_or(false);
        // Merge and store under one lock so a slower put cannot publish a stale layout.
        let layout = {
            let mut live = self.overlay_live.lock().expect("overlay");
            let layout = config::normalize_overlay_layout(config::overlay_layout_from_value(
                live.clone(),
                &parsed,
            ));
            *live = layout.clone();
            layout
        };
        match self.finish_overlay(layout, save) {
            Ok(layout) => Dispatch::Json(200, Envelope::ok_data(layout.to_json())),
            Err(e) => Dispatch::Json(200, Envelope::fail(format!("failed to save overlay: {e}"))),
        }
    }

    fn config_save(&self, body: &[u8]) -> Dispatch {
        let parsed: Value = match serde_json::from_slice(body) {
            Ok(v) => v,
            Err(e) => {
                return Dispatch::Json(200, Envelope::fail(format!("failed to decode config: {e}")))
            }
        };
        if let Some(n) = parsed.get("internalVolume").and_then(|v| v.as_i64()) {
            self.player.set_volume(n.clamp(0, 100) as i32);
        }
        let saved = match self.store.update(|cfg| {
            config::apply_patch(cfg, &parsed);
            Ok(())
        }) {
            Ok(c) => c,
            Err(e) => {
                return Dispatch::Json(200, Envelope::fail(format!("failed to save config: {e}")))
            }
        };
        if config::touches_twitch(&parsed) {
            self.twitch.bump_if_wanted();
            self.emit_twitch_status(&saved);
        }
        if !saved.twitch_commands_enabled {
            self.twitch.clear_jobs();
        }
        self.emit_commands_enabled(saved.twitch_commands_enabled);
        if parsed.get("clearQueueOnRequest").is_some() || parsed.get("seedPlaylists").is_some() {
            self.emit_seed();
        }
        if parsed.get("overlayLayout").is_some() {
            let _ = self.publish_overlay(saved.overlay_layout.clone(), false);
        }
        self.sync_audio(&saved, &parsed);
        if parsed.get("internalVolume").is_some() {
            if !self.speaker_internal() {
                let _ = self.ytmd.post_json(
                    "/api/v1/volume",
                    json!({ "volume": saved.internal_volume }),
                );
            }
        }
        Dispatch::Json(
            200,
            Envelope::ok_msg("config saved", config::public_json(&saved)),
        )
    }

    fn config_import(&self, body: &[u8]) -> Dispatch {
        let parsed: Value = match serde_json::from_slice(body) {
            Ok(v) => v,
            Err(e) => {
                return Dispatch::Json(200, Envelope::fail(format!("failed to decode import: {e}")))
            }
        };
        let source = match config::detect_import(&parsed) {
            Ok(s) => s,
            Err(e) => return Dispatch::Json(200, Envelope::fail(e)),
        };
        let saved = match self.store.update(|cfg| {
            config::apply_patch(cfg, &parsed);
            Ok(())
        }) {
            Ok(c) => c,
            Err(e) => {
                return Dispatch::Json(200, Envelope::fail(format!("failed to save import: {e}")))
            }
        };
        if config::touches_twitch(&parsed) {
            self.twitch.bump_if_wanted();
            self.emit_twitch_status(&saved);
        }
        if !saved.twitch_commands_enabled {
            self.twitch.clear_jobs();
        }
        self.emit_commands_enabled(saved.twitch_commands_enabled);
        self.emit_seed();
        if parsed.get("overlayLayout").is_some() {
            let _ = self.publish_overlay(saved.overlay_layout.clone(), false);
        }
        self.sync_audio(&saved, &parsed);
        let mut data = config::public_json(&saved);
        if let Some(obj) = data.as_object_mut() {
            obj.insert("source".into(), json!(source.as_str()));
        }
        Dispatch::Json(
            200,
            Envelope::ok_msg(format!("imported {}", source.as_str()), data),
        )
    }

    fn chat_commands_status(&self) -> Dispatch {
        match self.store.get() {
            Ok(cfg) => Dispatch::Json(
                200,
                Envelope::ok_data(json!({"enabled": cfg.twitch_commands_enabled})),
            ),
            Err(e) => Dispatch::Json(200, Envelope::fail(format!("failed to load config: {e}"))),
        }
    }

    fn chat_commands_set(&self, enabled: bool) -> Dispatch {
        match self.store.update(|c| {
            c.twitch_commands_enabled = enabled;
            Ok(())
        }) {
            Ok(cfg) => {
                if !cfg.twitch_commands_enabled {
                    self.twitch.clear_jobs();
                }
                self.emit_commands_enabled(cfg.twitch_commands_enabled);
                Dispatch::Json(
                    200,
                    Envelope::ok_data(json!({"enabled": cfg.twitch_commands_enabled})),
                )
            }
            Err(e) => Dispatch::Json(200, Envelope::fail(format!("failed to save config: {e}"))),
        }
    }

    fn twitch_status(&self) -> Dispatch {
        match self.store.get() {
            Ok(cfg) => {
                let signed = !cfg.twitch_oauth.trim().is_empty()
                    || !cfg.twitch_refresh_token.trim().is_empty();
                self.twitch.mark_signed_in(signed);
                if signed {
                    self.twitch.refresh_profile_if_needed(&cfg.twitch_oauth);
                }
                Dispatch::Json(200, Envelope::ok_data(self.twitch.status_json(&cfg)))
            }
            Err(e) => Dispatch::Json(200, Envelope::fail(format!("failed to load config: {e}"))),
        }
    }

    fn twitch_connect(&self) -> Dispatch {
        if let Err(e) = twitch::ensure_access_token(&self.store, &self.twitch, false) {
            return Dispatch::Json(200, Envelope::fail(e));
        }
        match self.store.get() {
            Ok(cfg) if cfg.twitch_channel.trim().is_empty() => {
                Dispatch::Json(200, Envelope::fail("save a join channel before connecting"))
            }
            Ok(cfg) if cfg.twitch_oauth.trim().is_empty() => {
                Dispatch::Json(200, Envelope::fail("log in with Twitch before connecting"))
            }
            Err(e) => Dispatch::Json(200, Envelope::fail(format!("failed to load config: {e}"))),
            Ok(_) => {
                self.twitch.connect();
                self.twitch_status()
            }
        }
    }

    fn twitch_oauth_start(&self) -> Dispatch {
        let redirect = twitch_redirect_uri();
        match self.twitch.begin_oauth(&redirect) {
            Ok(url) => Dispatch::Json(
                200,
                Envelope::ok_msg("authorize", json!({"url": url, "redirectUri": redirect})),
            ),
            Err(e) => Dispatch::Json(200, Envelope::fail(e)),
        }
    }

    fn twitch_oauth_callback(&self, query: &[(String, String)]) -> Dispatch {
        if let Some(err) = query_get(query, "error") {
            let desc = query_get(query, "error_description").unwrap_or(err);
            return Dispatch::Html(200, oauth_html(&format!("Twitch login failed: {desc}")));
        }
        let Some(code) = query_get(query, "code").filter(|s| !s.trim().is_empty()) else {
            return Dispatch::Html(400, oauth_html("Twitch login missing code."));
        };
        let Some(state) = query_get(query, "state") else {
            return Dispatch::Html(400, oauth_html("Twitch login missing state."));
        };
        let (redirect, verifier) = match self.twitch.take_oauth_redirect(state) {
            Ok(pair) => pair,
            Err(e) => return Dispatch::Html(400, oauth_html(&e)),
        };
        match twitch::exchange_code(&self.store, code, &redirect, &verifier) {
            Ok(login) => {
                if let Ok(cfg) = self.store.get() {
                    self.twitch.refresh_profile_if_needed(&cfg.twitch_oauth);
                }
                self.twitch.connect();
                Dispatch::Html(200, oauth_html(&format!("Logged in as {login}.")))
            }
            Err(e) => Dispatch::Html(200, oauth_html(&format!("Twitch login failed: {e}"))),
        }
    }

    fn twitch_disconnect(&self) -> Dispatch {
        self.twitch.disconnect();
        self.twitch_status()
    }

    fn twitch_logout(&self) -> Dispatch {
        if let Err(e) = twitch::forget_login(&self.store, &self.twitch) {
            return Dispatch::Json(
                200,
                Envelope::fail(format!("failed to remove Twitch login: {e}")),
            );
        }
        match self.store.get() {
            Ok(cfg) => {
                self.emit_twitch_status(&cfg);
                Dispatch::Json(200, Envelope::ok_data(self.twitch.status_json(&cfg)))
            }
            Err(e) => Dispatch::Json(200, Envelope::fail(format!("failed to load config: {e}"))),
        }
    }

    fn twitch_chat_get(&self) -> Dispatch {
        Dispatch::Json(200, Envelope::ok_data(self.twitch.chat_json()))
    }

    fn twitch_history_get(&self) -> Dispatch {
        Dispatch::Json(200, Envelope::ok_data(self.twitch.history_json()))
    }

    fn twitch_chat_send(&self, body: &[u8]) -> Dispatch {
        let parsed: Value = match serde_json::from_slice(body) {
            Ok(v) => v,
            Err(e) => {
                return Dispatch::Json(200, Envelope::fail(format!("failed to decode chat: {e}")))
            }
        };
        let Some(message) = parsed.get("message").and_then(|v| v.as_str()) else {
            return Dispatch::Json(200, Envelope::fail("missing message"));
        };
        match self.twitch.enqueue_send(message) {
            Ok(()) => Dispatch::Json(200, Envelope::ok_only("queued")),
            Err(e) => Dispatch::Json(200, Envelope::fail(e)),
        }
    }

    fn admin_queue(&self) -> Dispatch {
        // Same lock as a queue write, so this read cannot publish a half-edit.
        let _queue_edit = self.queue_lock.lock().expect("queue");
        match self.read_queue_view() {
            Ok(data) => {
                let exit = if data.get("status").and_then(|v| v.as_str()) == Some("error") {
                    1
                } else {
                    0
                };
                Dispatch::Json(
                    200,
                    Envelope {
                        exit_code: exit,
                        message: None,
                        data: Some(data),
                    },
                )
            }
            Err(e) => Dispatch::Json(
                200,
                Envelope::fail_data(
                    format!("failed to reach queue endpoint: {e}"),
                    json!({"status": "unavailable"}),
                ),
            ),
        }
    }

    fn seed_status(&self) -> Dispatch {
        let mut cfg = match self.store.get() {
            Ok(c) => c,
            Err(e) => {
                return Dispatch::Json(200, Envelope::fail(format!("failed to load config: {e}")))
            }
        };
        let fresh = self.refresh_seed_playlist_names(&cfg);
        if !fresh.is_empty() {
            // Replace only; a playlist deleted during the YTMD lookups stays deleted.
            let saved = self.store.update(|c| {
                for p in &fresh {
                    if let Some(existing) = c
                        .seed_playlists
                        .iter_mut()
                        .find(|e| e.id.eq_ignore_ascii_case(&p.id))
                    {
                        *existing = p.clone();
                    }
                }
                Ok(())
            });
            if let Ok(saved) = saved {
                cfg = saved;
            }
        }
        let (active, video_count, playlist_count) = self.seed.snapshot();
        let playing = if self.speaker_internal() {
            let id = self.player.current_video_id();
            if id.is_empty() {
                "none"
            } else {
                self.seed.classify_video_id(&id)
            }
        } else {
            self.ytmd
                .fetch_json_retry("/api/v1/song", 2, Duration::from_millis(100))
                .map(|p| {
                    self.seed
                        .classify_video_id(&ytmd::current_song_video_id(&p))
                })
                .unwrap_or("none")
        };
        Dispatch::Json(
            200,
            Envelope::ok_data(json!({
                "seedModeActive": active,
                "activeSeedVideoCount": video_count,
                "activeSeedPlaylistCount": playlist_count,
                "activeRequestCount": self.seed.request_count(),
                "playingKind": playing,
                "clearQueueOnRequest": cfg.clear_queue_on_request,
                "seedPlaylists": cfg.seed_playlists,
            })),
        )
    }

    fn seed_resolve(&self, query: &[(String, String)], body: &[u8]) -> Dispatch {
        let input = match seed_input(query, body) {
            Ok(v) => v,
            Err(e) => return Dispatch::Json(200, Envelope::fail(e)),
        };
        let playlist_id = match videoid::extract_playlist_id(&input) {
            Ok(v) => v,
            Err(e) => return Dispatch::Json(200, Envelope::fail(e)),
        };
        match ytmd::lookup_playlist_by_id(&self.ytmd, &playlist_id) {
            Ok(lookup) => Dispatch::Json(
                200,
                Envelope::ok_msg(
                    format!("Resolved playlist: {}", lookup.name),
                    json!({"id": lookup.id, "name": lookup.name, "trackCount": lookup.tracks.len()}),
                ),
            ),
            Err(e) => Dispatch::Json(
                200,
                Envelope::fail(format!("failed to resolve playlist: {e}")),
            ),
        }
    }

    fn seed_add_playlist(&self, query: &[(String, String)], body: &[u8]) -> Dispatch {
        let input = match seed_input(query, body) {
            Ok(v) => v,
            Err(e) => return Dispatch::Json(200, Envelope::fail(e)),
        };
        let playlist_id = match videoid::extract_playlist_id(&input) {
            Ok(v) => v,
            Err(e) => return Dispatch::Json(200, Envelope::fail(e)),
        };
        let lookup = match ytmd::lookup_playlist_by_id(&self.ytmd, &playlist_id) {
            Ok(v) => v,
            Err(e) => {
                return Dispatch::Json(
                    200,
                    Envelope::fail(format!("failed to resolve playlist: {e}")),
                )
            }
        };
        let playlist = SeedPlaylist {
            id: lookup.id.clone(),
            name: lookup.name.clone(),
            track_count: lookup.tracks.len() as i32,
        };
        if let Err(e) = self.update_seed_playlist(&playlist) {
            return Dispatch::Json(200, Envelope::fail(format!("failed to save playlist: {e}")));
        }
        self.emit_seed();
        Dispatch::Json(
            200,
            Envelope::ok_msg(
                format!("Saved seed playlist: {}", lookup.name),
                serde_json::to_value(&playlist).unwrap_or(json!({})),
            ),
        )
    }

    fn seed_delete_playlist(&self, playlist_id: &str) -> Dispatch {
        let playlist_id = playlist_id.trim();
        if playlist_id.is_empty() {
            return Dispatch::Json(200, Envelope::fail("missing playlist id"));
        }
        if let Err(e) = self.remove_seed_playlist(playlist_id) {
            return Dispatch::Json(
                200,
                Envelope::fail(format!("failed to remove playlist: {e}")),
            );
        }
        self.emit_seed();
        Dispatch::Json(200, Envelope::ok_only("Seed playlist removed"))
    }

    fn seed_settings(&self, body: &[u8]) -> Dispatch {
        let parsed: Value = match serde_json::from_slice(body) {
            Ok(v) => v,
            Err(e) => {
                return Dispatch::Json(
                    200,
                    Envelope::fail(format!("failed to decode settings: {e}")),
                )
            }
        };
        let Some(flag) = parsed.get("clearQueueOnRequest").and_then(|v| v.as_bool()) else {
            return Dispatch::Json(200, Envelope::fail("missing clearQueueOnRequest"));
        };
        let cfg = match self.store.update(|c| {
            c.clear_queue_on_request = flag;
            Ok(())
        }) {
            Ok(c) => c,
            Err(e) => {
                return Dispatch::Json(200, Envelope::fail(format!("failed to save settings: {e}")))
            }
        };
        self.emit_seed();
        Dispatch::Json(
            200,
            Envelope::ok_msg(
                "Seed settings saved",
                json!({"clearQueueOnRequest": cfg.clear_queue_on_request}),
            ),
        )
    }

    fn seed_enqueue(&self, query: &[(String, String)]) -> Dispatch {
        let playlist_id = query_get(query, "playlistId").unwrap_or("").trim();
        if playlist_id.is_empty() {
            return Dispatch::Json(200, Envelope::fail("missing playlistId parameter"));
        }
        if self.find_saved_seed(playlist_id).is_none() {
            return Dispatch::Json(
                200,
                Envelope::fail("playlist is not in saved seed playlists"),
            );
        }
        let cfg = match self.store.get() {
            Ok(c) => c,
            Err(e) => {
                return Dispatch::Json(200, Envelope::fail(format!("failed to load config: {e}")))
            }
        };
        let lookup = match ytmd::lookup_playlist_by_id(&self.ytmd, playlist_id) {
            Ok(v) => v,
            Err(e) => {
                return Dispatch::Json(
                    200,
                    Envelope::fail(format!("failed to look up playlist: {e}")),
                )
            }
        };
        let _queue_edit = self.queue_lock.lock().expect("queue");
        let add = match self.enqueue_seed_tracks(&cfg, &lookup) {
            Ok(v) => v,
            Err(e) => {
                return Dispatch::Json(
                    200,
                    Envelope::fail(format!("failed to enqueue seed playlist: {e}")),
                )
            }
        };
        if let Some(e) = self.finish_seed_add(&lookup.id, &add) {
            self.emit_queue();
            self.emit_seed();
            return Dispatch::Json(
                200,
                Envelope::fail(format!("failed to enqueue seed playlist: {e}")),
            );
        }
        if add.landed.is_empty() {
            return Dispatch::Json(200, Envelope::fail("no tracks were added to the queue"));
        }
        let added = add.landed.len() as i32;
        let skipped = add.skipped;
        let _ = self.update_seed_playlist(&SeedPlaylist {
            id: lookup.id.clone(),
            name: lookup.name.clone(),
            track_count: lookup.tracks.len() as i32,
        });
        self.emit_queue();
        self.emit_seed();
        Dispatch::Json(
            200,
            Envelope::ok_msg(
                format!("Added {added} tracks from {} to queue", lookup.name),
                json!({
                    "playlistId": lookup.id,
                    "name": lookup.name,
                    "added": added,
                    "skipped": skipped,
                    "trackCount": lookup.tracks.len(),
                    "seedModeActive": true
                }),
            ),
        )
    }

    fn seed_remove_from_queue(&self, query: &[(String, String)]) -> Dispatch {
        let playlist_id = query_get(query, "playlistId").unwrap_or("").trim();
        if playlist_id.is_empty() {
            return Dispatch::Json(200, Envelope::fail("missing playlistId parameter"));
        }
        let mut target = self.seed.video_ids_for_playlist(playlist_id);
        match ytmd::lookup_playlist_by_id(&self.ytmd, playlist_id) {
            Ok(lookup) => {
                for track in &lookup.tracks {
                    let id = track.video_id.trim().to_lowercase();
                    if !id.is_empty() {
                        target.insert(id);
                    }
                }
            }
            Err(e) if target.is_empty() => {
                return Dispatch::Json(
                    200,
                    Envelope::fail(format!("failed to look up playlist: {e}")),
                );
            }
            Err(_) => {}
        }
        if target.is_empty() {
            return Dispatch::Json(
                200,
                Envelope::fail("no seed tracks remembered for this playlist"),
            );
        }
        if self.speaker_internal() {
            return self.seed_remove_internal(&target);
        }
        let _queue_edit = self.queue_lock.lock().expect("queue");
        let mut removed = 0i32;
        let mut refused: HashSet<String> = HashSet::new();
        let mut saw = false;
        let attempts = target.len().saturating_mul(2).max(1);
        for _ in 0..attempts {
            let queue =
                match self
                    .ytmd
                    .fetch_json_retry("/api/v1/queue", 3, Duration::from_millis(150))
                {
                    Ok(v) => v,
                    Err(e) => {
                        return Dispatch::Json(
                            200,
                            Envelope::fail(format!("failed to reach queue endpoint: {e}")),
                        );
                    }
                };
            let ids = crate::seed::ordered_queue_ids(&queue);
            let Some((index, video_id)) =
                crate::seed::highest_matching_index(&ids, &target, &refused)
            else {
                break;
            };
            saw = true;
            let before = ids.iter().filter(|id| target.contains(*id)).count();
            if self.delete_queue_index(index).is_err() {
                refused.insert(video_id);
                continue;
            }
            std::thread::sleep(Duration::from_millis(150));
            let after_queue =
                match self
                    .ytmd
                    .fetch_json_retry("/api/v1/queue", 3, Duration::from_millis(150))
                {
                    Ok(v) => v,
                    Err(e) => {
                        return Dispatch::Json(
                            200,
                            Envelope::fail(format!("failed to reach queue endpoint: {e}")),
                        );
                    }
                };
            let after = crate::seed::ordered_queue_ids(&after_queue)
                .iter()
                .filter(|id| target.contains(*id))
                .count();
            if after < before {
                removed += (before - after) as i32;
            } else {
                refused.insert(video_id);
            }
        }
        let queue = self
            .ytmd
            .fetch_json_retry("/api/v1/queue", 2, Duration::from_millis(250))
            .unwrap_or(Value::Null);
        let song = self
            .ytmd
            .fetch_json_retry("/api/v1/song", 2, Duration::from_millis(250))
            .unwrap_or(Value::Null);
        self.seed
            .sync_from_queue(&queue, &ytmd::current_song_video_id(&song));
        self.emit_queue();
        self.emit_seed();
        let still = crate::seed::ordered_queue_ids(&queue)
            .iter()
            .filter(|id| target.contains(*id))
            .count();
        if removed == 0 || still > 0 {
            let message = if still > 0 && removed > 0 {
                format!("removed {removed}; {still} seed tracks are still in the queue")
            } else if saw {
                "failed to remove seed tracks from queue".into()
            } else {
                "no matching seed tracks in the queue".into()
            };
            return Dispatch::Json(200, Envelope::fail(message));
        }
        Dispatch::Json(
            200,
            Envelope::ok_msg(
                format!("Removed {removed} seed tracks from queue"),
                json!({"removed": removed, "seedModeActive": self.seed.is_active()}),
            ),
        )
    }

    fn seed_remove_internal(&self, target: &HashSet<String>) -> Dispatch {
        let current = self.player.current_video_id().to_lowercase();
        let mut idxs: Vec<usize> = self
            .player
            .queue_items()
            .iter()
            .enumerate()
            .filter_map(|(i, row)| {
                let id = row.get("videoId")?.as_str()?.to_lowercase();
                if target.contains(&id) && id != current {
                    Some(i)
                } else {
                    None
                }
            })
            .collect();
        idxs.reverse();
        let mut removed = 0i32;
        for i in idxs {
            if self.player.remove_at(i).is_ok() {
                removed += 1;
            }
        }
        let queue = json!({"items": self.player.queue_items()});
        self.seed
            .sync_from_queue(&queue, &self.player.current_video_id());
        self.emit_queue();
        self.emit_seed();
        if removed == 0 {
            return Dispatch::Json(200, Envelope::fail("no matching seed tracks in the queue"));
        }
        Dispatch::Json(
            200,
            Envelope::ok_msg(
                format!("Removed {removed} seed tracks from queue"),
                json!({"removed": removed, "seedModeActive": self.seed.is_active()}),
            ),
        )
    }

    fn alias_ytmd(&self, method: &str, endpoint: &str) -> Dispatch {
        if self.speaker_internal() {
            let play = endpoint.contains("/play") && !endpoint.contains("/pause");
            let pause = endpoint.contains("/pause");
            let r = if play {
                self.player.play_pause(true)
            } else if pause {
                self.player.play_pause(false)
            } else {
                Ok(())
            };
            return match r {
                Ok(()) => Dispatch::Json(200, Envelope::ok_only("ok")),
                Err(e) => Dispatch::Json(200, Envelope::fail(e)),
            };
        }
        match self.ytmd.request_json(method, endpoint, None) {
            Ok(data) => Dispatch::Json(200, Envelope::ok_data(data)),
            Err(e) => Dispatch::Json(
                502,
                Envelope::fail(format!("failed to reach pear-desktop: {e}")),
            ),
        }
    }

    /// Next and previous change which row is current. Hold the queue lock, then
    /// mark requests the playhead has passed so a later reconcile does not lift them.
    fn skip_player(&self, endpoint: &str) -> Dispatch {
        if self.speaker_internal() {
            let delta = if endpoint.contains("previous") { -1 } else { 1 };
            return match self.player.skip(delta) {
                Ok(()) => {
                    self.emit_queue();
                    Dispatch::Json(200, Envelope::ok_only("ok"))
                }
                Err(e) => Dispatch::Json(200, Envelope::fail(e)),
            };
        }
        let _queue_edit = self.queue_lock.lock().expect("queue");
        let before = self
            .ytmd
            .fetch_json_retry("/api/v1/song", 1, Duration::from_millis(0))
            .map(|song| ytmd::current_song_video_id(&song))
            .unwrap_or_default();
        match self.ytmd.request_json("POST", endpoint, None) {
            Ok(data) => {
                self.note_passed_player(&before);
                Dispatch::Json(200, Envelope::ok_data(data))
            }
            Err(e) => Dispatch::Json(
                502,
                Envelope::fail(format!("failed to reach pear-desktop: {e}")),
            ),
        }
    }

    fn note_passed_player(&self, before_video_id: &str) {
        let mut seen: Option<(Value, String)> = None;
        // No before-id means we cannot tell a skip from a stale read. Sync once.
        let rounds = if before_video_id.trim().is_empty() {
            1
        } else {
            4
        };
        for attempt in 0..rounds {
            let Ok(queue) =
                self.ytmd
                    .fetch_json_retry("/api/v1/queue", 2, Duration::from_millis(150))
            else {
                break;
            };
            let song = self
                .ytmd
                .fetch_json_retry("/api/v1/song", 2, Duration::from_millis(150))
                .unwrap_or(Value::Null);
            let current = ytmd::current_song_video_id(&song);
            let moved = crate::seed::State::playhead_moved(before_video_id, &current);
            seen = Some((queue, current));
            if moved || attempt + 1 == rounds {
                break;
            }
            std::thread::sleep(Duration::from_millis(150));
        }
        let Some((queue, current)) = seen else {
            return;
        };
        if crate::seed::State::playhead_moved(before_video_id, &current) {
            self.seed.note_passed(&queue, &current);
        }
        self.seed.sync_from_queue(&queue, &current);
        self.emit_queue();
        self.emit_seed();
    }

    fn handle_internal_cmd(
        &self,
        method: &str,
        upstream: &str,
        query: &[(String, String)],
        body: &[u8],
    ) -> Envelope {
        let m = method.to_ascii_uppercase();
        if m == "POST" && upstream == "/api/v1/play" {
            return match self.player.play_pause(true) {
                Ok(()) => Envelope::ok_only("ok"),
                Err(e) => Envelope::fail(e),
            };
        }
        if m == "POST" && upstream == "/api/v1/pause" {
            return match self.player.play_pause(false) {
                Ok(()) => Envelope::ok_only("ok"),
                Err(e) => Envelope::fail(e),
            };
        }
        if m == "POST" && upstream == "/api/v1/toggle-play" {
            let paused = self
                .player
                .now()
                .get("paused")
                .and_then(|v| v.as_bool())
                .unwrap_or(true);
            return match self.player.play_pause(paused) {
                Ok(()) => Envelope::ok_only("ok"),
                Err(e) => Envelope::fail(e),
            };
        }
        if m == "POST" && (upstream == "/api/v1/next" || upstream == "/api/v1/previous") {
            let d = if upstream.ends_with("previous") {
                -1
            } else {
                1
            };
            return match self.player.skip(d) {
                Ok(()) => {
                    self.emit_queue();
                    Envelope::ok_only("ok")
                }
                Err(e) => Envelope::fail(e),
            };
        }
        if m == "POST" && upstream == "/api/v1/seek-to" {
            let seconds = query_get(query, "seconds")
                .and_then(|s| s.parse::<f64>().ok())
                .or_else(|| {
                    serde_json::from_slice::<Value>(body)
                        .ok()
                        .and_then(|v| v.get("seconds").and_then(|x| x.as_f64()))
                })
                .unwrap_or(0.0);
            return match self.player.seek(seconds) {
                Ok(()) => Envelope::ok_only("ok"),
                Err(e) => Envelope::fail(e),
            };
        }
        if m == "POST" && (upstream == "/api/v1/go-back" || upstream == "/api/v1/go-forward") {
            let step = query_or_body_number(query, body, &["seconds"]).unwrap_or(10.0);
            let delta = if upstream.ends_with("go-back") {
                -step
            } else {
                step
            };
            let now = self.player.now();
            let pos = now.get("position").and_then(|v| v.as_f64()).unwrap_or(0.0);
            let dur = now.get("duration").and_then(|v| v.as_f64()).unwrap_or(0.0);
            return match self.player.seek(relative_seek_target(pos, dur, delta)) {
                Ok(()) => Envelope::ok_only("ok"),
                Err(e) => Envelope::fail(e),
            };
        }
        if upstream == "/api/v1/volume" {
            if let Some(n) = query_or_body_number(query, body, &["volume", "state"]) {
                let pct = n.round().clamp(0.0, 100.0) as i32;
                self.player.set_volume(pct);
                if let Err(e) = self.store.update(|cfg| {
                    cfg.internal_volume = pct;
                    Ok(())
                }) {
                    return Envelope::fail(format!("failed to save volume: {e}"));
                }
                return Envelope::ok_data(json!({"volume": pct, "state": pct}));
            }
            let pct = self.store.get().map(|c| c.internal_volume).unwrap_or(100);
            return Envelope::ok_data(json!({"volume": pct, "state": pct}));
        }
        if m == "GET" && upstream == "/api/v1/song" {
            return Envelope::ok_data(self.player.now());
        }
        if m == "GET" && upstream == "/api/v1/queue" {
            return Envelope::ok_data(json!({"items": self.player.queue_items()}));
        }
        if m == "DELETE" && upstream == "/api/v1/queue" {
            self.player.clear_upcoming();
            self.emit_queue();
            return Envelope::ok_only("ok");
        }
        if m == "DELETE" && upstream.starts_with("/api/v1/queue/") {
            if let Ok(i) = upstream
                .trim_start_matches("/api/v1/queue/")
                .parse::<usize>()
            {
                return match self.player.remove_at(i) {
                    Ok(()) => {
                        self.emit_queue();
                        Envelope::ok_only("ok")
                    }
                    Err(e) => Envelope::fail(e),
                };
            }
        }
        if m == "PATCH" && upstream == "/api/v1/queue" {
            let parsed = serde_json::from_slice::<Value>(body).ok();
            let index = parsed
                .as_ref()
                .and_then(|v| v.get("index").or_else(|| v.get("queueIndex")))
                .and_then(|x| x.as_u64())
                .map(|n| n as usize);
            let play = if let Some(i) = index {
                self.player.play_at(i)
            } else if let Some(video_id) = patch_queue_play_id(body) {
                self.player.play_index_of(&video_id)
            } else {
                return Envelope::fail("missing queue index");
            };
            return match play {
                Ok(()) => {
                    self.emit_queue();
                    Envelope::ok_only("ok")
                }
                Err(e) => Envelope::fail(e),
            };
        }
        if m == "PATCH" && upstream.starts_with("/api/v1/queue/") {
            let from = upstream
                .trim_start_matches("/api/v1/queue/")
                .parse::<usize>()
                .unwrap_or(0);
            let to = serde_json::from_slice::<Value>(body)
                .ok()
                .and_then(|v| {
                    v.get("toIndex")
                        .or_else(|| v.get("index"))
                        .and_then(|x| x.as_u64())
                })
                .unwrap_or(0) as usize;
            return match self.player.move_item(from, to) {
                Ok(()) => {
                    self.emit_queue();
                    Envelope::ok_only("ok")
                }
                Err(e) => Envelope::fail(e),
            };
        }
        Envelope::fail("internal player: command not used")
    }

    fn proxy_ytmd(
        &self,
        request: Request,
        method: &str,
        path: &str,
        query_raw: &str,
        query: &[(String, String)],
        body: &[u8],
    ) {
        let cfg = match self.store.get() {
            Ok(c) => c,
            Err(e) => {
                respond_json(
                    request,
                    200,
                    &Envelope::fail(format!("failed to load config: {e}")),
                    method,
                    path,
                    "",
                );
                return;
            }
        };
        if let Err(e) = policy::enforce(&cfg, query, body) {
            respond_json(request, 200, &Envelope::fail(e), method, path, "");
            return;
        }
        if self.speaker_internal() {
            let mut method_u = ytmd::resolve_upstream_method(method, path);
            if method_u.eq_ignore_ascii_case("GET") {
                if let Some(m) = query_get(query, "_method") {
                    if !m.is_empty() {
                        method_u = m.to_ascii_uppercase();
                    }
                }
            }
            let upstream = ytmd::route_for_path(path);
            let envelope = self.handle_internal_cmd(&method_u, &upstream, query, body);
            respond_json(request, 200, &envelope, method, path, "");
            return;
        }
        let req_method = method;
        let mut method = ytmd::resolve_upstream_method(method, path);
        if method.eq_ignore_ascii_case("GET") {
            if let Some(m) = query_get(query, "_method") {
                if !m.is_empty() {
                    method = m.to_ascii_uppercase();
                }
            }
        }
        let upstream_path = ytmd::route_for_path(path);
        let body_bytes = ytmd::build_upstream_body(&method, query, body);
        if method.eq_ignore_ascii_case("POST")
            && matches!(upstream_path.as_str(), "/api/v1/next" | "/api/v1/previous")
        {
            if let Dispatch::Json(status, envelope) = self.skip_player(&upstream_path) {
                respond_json(request, status, &envelope, req_method, path, "");
            }
            return;
        }
        let _queue_edit = if queue_mutating(&method, &upstream_path) {
            Some(self.queue_lock.lock().expect("queue"))
        } else {
            None
        };
        if queue_mutating(&method, &upstream_path) {
            if let Some(result) =
                self.edit_owned_queue(&method, &upstream_path, body_bytes.as_deref())
            {
                let envelope = match result {
                    Ok(()) => Envelope::ok_only("ok"),
                    Err(e) => Envelope::fail(e),
                };
                respond_json(request, 200, &envelope, req_method, path, "");
                return;
            }
        }
        match self
            .ytmd
            .proxy(&method, &upstream_path, query_raw, body_bytes)
        {
            Ok((status, bytes)) if status < 400 => {
                let decoded = if bytes.iter().all(|b| b.is_ascii_whitespace()) {
                    Envelope {
                        exit_code: 0,
                        message: Some("ok".into()),
                        data: None,
                    }
                } else if let Ok(v) = serde_json::from_slice::<Value>(&bytes) {
                    Envelope::ok_data(v)
                } else {
                    Envelope::ok_data(Value::String(String::from_utf8_lossy(&bytes).into_owned()))
                };
                if queue_mutating(&method, &upstream_path) {
                    self.sync_player_queue();
                    self.emit_queue();
                    self.emit_seed();
                }
                respond_json(request, 200, &decoded, req_method, path, "");
            }
            Ok((status, bytes)) => {
                respond_json(
                    request,
                    502,
                    &Envelope::fail(format!(
                        "pear-desktop returned {status}: {}",
                        String::from_utf8_lossy(&bytes).trim()
                    )),
                    req_method,
                    path,
                    "",
                );
            }
            Err(e) => {
                respond_json(
                    request,
                    502,
                    &Envelope::fail(format!(
                        "failed to reach pear-desktop at {}: {e}",
                        self.ytmd.base
                    )),
                    req_method,
                    path,
                    "",
                );
            }
        }
    }

    fn serve_static(&self, request: Request, method: &str, path: &str, query_raw: &str) {
        let rel = path.trim_start_matches('/');
        let mut candidate = if rel.is_empty() {
            self.webroot.join("index.html")
        } else {
            self.webroot.join(rel)
        };
        // /overlay without a slash resolves relative CSS/JS against `/`, not `/overlay/`.
        if candidate.is_dir() {
            if let Some(loc) = dir_slash_location(path, query_raw) {
                respond_redirect(request, 301, &loc, method, path);
                return;
            }
            candidate = candidate.join("index.html");
        }
        if path == "/favicon.ico" {
            let ico = self.webroot.join("img/jukeboks.ico");
            let png = self.webroot.join("img/jukeboks.png");
            candidate = if ico.exists() { ico } else { png };
        }
        if !is_inside(&self.webroot, &candidate) {
            log_http(method, path, 404, "");
            let _ = request
                .respond(Response::from_string("not found").with_status_code(StatusCode(404)));
            return;
        }
        match fs::read(&candidate) {
            Ok(bytes) => {
                let mime = mime_for(candidate.to_str().unwrap_or(""));
                let mut resp = Response::from_data(bytes);
                if let Ok(h) = Header::from_bytes(&b"Content-Type"[..], mime.as_bytes()) {
                    resp = resp.with_header(h);
                }
                log_http(method, path, 200, "");
                let _ = request.respond(resp);
            }
            Err(_) => {
                log_http(method, path, 404, "");
                let _ = request
                    .respond(Response::from_string("not found").with_status_code(StatusCode(404)));
            }
        }
    }

    fn patch_queue_index(&self, index: i32) -> Result<(), String> {
        self.ytmd
            .request_json("PATCH", "/api/v1/queue", Some(json!({"index": index})))
            .map(|_| ())
    }

    fn delete_queue_index(&self, index: i32) -> Result<(), String> {
        self.ytmd
            .request_json("DELETE", &format!("/api/v1/queue/{index}"), None)
            .map(|_| ())
            .map_err(|e| format!("failed to delete queue item {index}: {e}"))
    }

    /// Clear, delete, drag, and play-from-row. The painted index is used only
    /// when that row is still the video id the panel showed.
    fn edit_owned_queue(
        &self,
        method: &str,
        path: &str,
        body: Option<&[u8]>,
    ) -> Option<Result<(), String>> {
        if method.eq_ignore_ascii_case("DELETE") && path == "/api/v1/queue" {
            return Some(self.clear_owned_queue());
        }
        if method.eq_ignore_ascii_case("PATCH") && path == "/api/v1/queue" {
            let index = json_i32(body, "index")?;
            return Some(self.play_owned_queue_index(index, &json_str(body, "videoId")));
        }
        let index = queue_item_index(path)?;
        if method.eq_ignore_ascii_case("DELETE") {
            return Some(self.delete_owned_queue_index(index, &json_str(body, "videoId")));
        }
        if method.eq_ignore_ascii_case("PATCH") {
            let to = json_i32(body, "toIndex")?;
            return Some(self.move_owned_queue_index(
                index,
                to,
                &json_str(body, "videoId"),
                &json_str(body, "toVideoId"),
            ));
        }
        None
    }

    fn clear_failed(&self, message: String) -> Result<(), String> {
        self.sync_player_queue();
        self.emit_queue();
        self.emit_seed();
        Err(message)
    }

    fn clear_owned_queue(&self) -> Result<(), String> {
        self.ytmd
            .request_json("DELETE", "/api/v1/queue", None)
            .map_err(|e| format!("failed to clear queue: {e}"))?;
        // History and the current row stay. The book is cleared only after upcoming is gone.
        let mut last_len: Option<i32> = None;
        for _ in 0..256 {
            let queue =
                match self
                    .ytmd
                    .fetch_json_retry("/api/v1/queue", 2, Duration::from_millis(150))
                {
                    Ok(queue) => queue,
                    Err(e) => {
                        return self.clear_failed(format!("failed to read queue after clear: {e}"));
                    }
                };
            let song = self
                .ytmd
                .fetch_json_retry("/api/v1/song", 2, Duration::from_millis(150))
                .unwrap_or(Value::Null);
            let current =
                ytmd::resolve_current_queue_index(&queue, &ytmd::current_song_video_id(&song));
            let len = crate::seed::ordered_queue_ids(&queue).len() as i32;
            let start = if current >= 0 { current + 1 } else { 0 };
            if len <= start {
                self.seed.clear_upcoming();
                self.emit_queue();
                self.emit_seed();
                return Ok(());
            }
            if last_len == Some(len) {
                return self.clear_failed(format!(
                    "{} upcoming tracks are still in the queue",
                    len - start
                ));
            }
            last_len = Some(len);
            if let Err(e) = self.delete_queue_index(len - 1) {
                return self.clear_failed(e);
            }
            std::thread::sleep(Duration::from_millis(150));
        }
        self.clear_failed("upcoming tracks are still in the queue".into())
    }

    fn shown_queue_index(&self, shown: i32, video_id: &str) -> Result<i32, String> {
        let queue = self
            .ytmd
            .fetch_json_retry("/api/v1/queue", 3, Duration::from_millis(150))?;
        let song = self
            .ytmd
            .fetch_json_retry("/api/v1/song", 2, Duration::from_millis(150))
            .unwrap_or(Value::Null);
        let current =
            ytmd::resolve_current_queue_index(&queue, &ytmd::current_song_video_id(&song));
        resolve_shown_index(
            &crate::seed::ordered_queue_ids(&queue),
            current,
            shown,
            video_id,
        )
    }

    fn delete_owned_queue_index(&self, index: i32, video_id: &str) -> Result<(), String> {
        let index = self.shown_queue_index(index, video_id)?;
        self.delete_queue_index(index)?;
        self.correct_owned_queue()
    }

    fn play_owned_queue_index(&self, index: i32, video_id: &str) -> Result<(), String> {
        let before = self
            .ytmd
            .fetch_json_retry("/api/v1/song", 2, Duration::from_millis(150))
            .map(|song| ytmd::current_song_video_id(&song))
            .unwrap_or_default();
        let index = self.shown_queue_index(index, video_id)?;
        self.patch_queue_index(index)?;
        self.note_passed_player(&before);
        Ok(())
    }

    fn move_owned_queue_index(
        &self,
        from: i32,
        to: i32,
        from_id: &str,
        to_id: &str,
    ) -> Result<(), String> {
        let queue = self
            .ytmd
            .fetch_json_retry("/api/v1/queue", 3, Duration::from_millis(150))?;
        let song = self
            .ytmd
            .fetch_json_retry("/api/v1/song", 2, Duration::from_millis(150))
            .unwrap_or(Value::Null);
        let current_id = ytmd::current_song_video_id(&song);
        let current = ytmd::resolve_current_queue_index(&queue, &current_id);
        let ids = crate::seed::ordered_queue_ids(&queue);
        let from = resolve_shown_index(&ids, current, from, from_id)?;
        let to = resolve_shown_index(&ids, current, to, to_id)?;
        if from == to {
            return Ok(());
        }
        let Some(expected) = crate::seed::splice_queue_ids(&ids, from, to) else {
            return Err("queue move is out of range".into());
        };
        if expected == ids {
            return Ok(());
        }
        if current < 0 {
            return Err("queue move is out of range".into());
        }
        // Book updates only after the player list matches, so a failed move leaves it alone.
        self.apply_queue_order(&expected)?;
        if !self.seed.reorder(&queue, &current_id, from, to) {
            return Err("queue move is out of range".into());
        }
        self.correct_owned_queue()
    }

    /// Move until the player list matches `expected`, then the caller reconciles the book.
    fn apply_queue_order(&self, expected: &[String]) -> Result<(), String> {
        let mut stuck: Option<(i32, i32)> = None;
        for _ in 0..32 {
            let queue =
                self.ytmd
                    .fetch_json_retry("/api/v1/queue", 3, Duration::from_millis(150))?;
            let ids = crate::seed::ordered_queue_ids(&queue);
            if ids == expected {
                return Ok(());
            }
            let Some((from, to)) = crate::seed::first_order_move(&ids, expected) else {
                return Err("queue order not applied".into());
            };
            if stuck == Some((from, to)) {
                return Err("queue order not applied: move did not stick".into());
            }
            stuck = Some((from, to));
            self.move_queue_item(from, to)?;
            std::thread::sleep(Duration::from_millis(150));
        }
        Err("queue order not applied".into())
    }

    fn correct_owned_queue(&self) -> Result<(), String> {
        let queue = self
            .ytmd
            .fetch_json_retry("/api/v1/queue", 3, Duration::from_millis(150))?;
        let song = self
            .ytmd
            .fetch_json_retry("/api/v1/song", 2, Duration::from_millis(150))
            .unwrap_or(Value::Null);
        let current = ytmd::current_song_video_id(&song);
        self.seed.sync_from_queue(&queue, &current);
        if ytmd::resolve_current_queue_index(&queue, &current) < 0 {
            self.emit_queue();
            self.emit_seed();
            return Ok(());
        }
        self.reconcile_upcoming(queue, &current)?;
        self.emit_queue();
        self.emit_seed();
        Ok(())
    }

    fn sync_player_queue(&self) {
        let Ok(queue) = self
            .ytmd
            .fetch_json_retry("/api/v1/queue", 2, Duration::from_millis(150))
        else {
            return;
        };
        let song = self
            .ytmd
            .fetch_json_retry("/api/v1/song", 2, Duration::from_millis(150))
            .unwrap_or(Value::Null);
        self.seed
            .sync_from_queue(&queue, &ytmd::current_song_video_id(&song));
    }

    fn move_queue_item(&self, from_index: i32, to_index: i32) -> Result<(), String> {
        if from_index == to_index {
            return Ok(());
        }
        self.ytmd
            .request_json(
                "PATCH",
                &format!("/api/v1/queue/{from_index}"),
                Some(json!({"toIndex": to_index})),
            )
            .map(|_| ())
            .map_err(|e| format!("failed to move queue item {from_index} to {to_index}: {e}"))
    }

    fn wait_for_queue_video(
        &self,
        video_id: &str,
        attempts: usize,
        delay: Duration,
    ) -> Result<(Value, i32), String> {
        for attempt in 0..attempts {
            let queue = self.ytmd.fetch_json_retry("/api/v1/queue", 2, delay)?;
            let index = ytmd::queue_index_for_video_id(&queue, video_id, true);
            if index >= 0 {
                return Ok((queue, index));
            }
            if attempt + 1 < attempts {
                std::thread::sleep(delay);
            }
        }
        Err(format!(
            "queued video \"{video_id}\" not visible in the pear-desktop queue yet"
        ))
    }

    /// Delete upcoming seed rows one at a time, re-reading so a stuck delete cannot shift later indexes.
    fn remove_upcoming_seed_tracks(&self, seed_video_ids: &HashSet<String>) -> Result<(), String> {
        let mut refused: HashSet<String> = HashSet::new();
        let attempts = seed_video_ids.len().saturating_mul(2).max(1);
        for _ in 0..attempts {
            let queue =
                self.ytmd
                    .fetch_json_retry("/api/v1/queue", 3, Duration::from_millis(150))?;
            let song = self
                .ytmd
                .fetch_json_retry("/api/v1/song", 2, Duration::from_millis(150))
                .unwrap_or(Value::Null);
            let current =
                ytmd::resolve_current_queue_index(&queue, &ytmd::current_song_video_id(&song));
            let ids = crate::seed::ordered_queue_ids(&queue);
            let Some((index, video_id)) =
                crate::seed::highest_matching_index(&ids, seed_video_ids, &refused)
            else {
                break;
            };
            if current >= 0 && index <= current {
                refused.insert(video_id);
                continue;
            }
            let before = ids.iter().filter(|id| seed_video_ids.contains(*id)).count();
            if self.delete_queue_index(index).is_err() {
                refused.insert(video_id);
                continue;
            }
            std::thread::sleep(Duration::from_millis(150));
            let after_queue =
                self.ytmd
                    .fetch_json_retry("/api/v1/queue", 3, Duration::from_millis(150))?;
            let after = crate::seed::ordered_queue_ids(&after_queue)
                .iter()
                .filter(|id| seed_video_ids.contains(*id))
                .count();
            if after >= before {
                refused.insert(video_id);
            }
        }
        let queue = self
            .ytmd
            .fetch_json_retry("/api/v1/queue", 2, Duration::from_millis(150))?;
        let song = self
            .ytmd
            .fetch_json_retry("/api/v1/song", 2, Duration::from_millis(150))
            .unwrap_or(Value::Null);
        let current =
            ytmd::resolve_current_queue_index(&queue, &ytmd::current_song_video_id(&song));
        let left = crate::seed::ordered_queue_ids(&queue)
            .iter()
            .enumerate()
            .filter(|(index, id)| {
                seed_video_ids.contains(*id) && (current < 0 || *index as i32 > current)
            })
            .count();
        if left > 0 {
            self.sync_player_queue();
            self.emit_queue();
            self.emit_seed();
            return Err(format!("{left} seed tracks are still in the queue"));
        }
        Ok(())
    }

    /// Read YTMD and move until the upcoming prefix matches the request book.
    fn reconcile_upcoming(
        &self,
        mut queue_payload: Value,
        current_video_id: &str,
    ) -> Result<Value, String> {
        let mut stuck: Option<(i32, i32)> = None;
        for _ in 0..32 {
            if ytmd::resolve_current_queue_index(&queue_payload, current_video_id) < 0 {
                return Err("queue order not applied: current track not found".into());
            }
            self.seed.sync_from_queue(&queue_payload, current_video_id);
            let Some((from, to)) = self.seed.first_move(&queue_payload, current_video_id) else {
                return Ok(queue_payload);
            };
            if stuck == Some((from, to)) {
                return Err("queue order not applied: move did not stick".into());
            }
            stuck = Some((from, to));
            self.move_queue_item(from, to)?;
            std::thread::sleep(Duration::from_millis(150));
            queue_payload =
                self.ytmd
                    .fetch_json_retry("/api/v1/queue", 3, Duration::from_millis(150))?;
        }
        Err("queue order not applied".into())
    }

    fn insert_request(
        &self,
        song_payload: &Value,
        request_video_id: &str,
    ) -> Result<Value, String> {
        let current_video_id = ytmd::current_song_video_id(song_payload);
        // End is fine. pear's insert-after-current often lands on the filler tail, or in history.
        self.ytmd.post_json(
            "/api/v1/queue",
            json!({"videoId": request_video_id, "insertPosition": "INSERT_AT_END"}),
        )?;
        let (queue, _) =
            self.wait_for_queue_video(request_video_id, 12, Duration::from_millis(150))?;
        self.seed.append_request(request_video_id);
        let queue = self.reconcile_upcoming(queue, &current_video_id)?;
        self.seed.sync_from_queue(&queue, &current_video_id);
        Ok(queue)
    }

    fn enqueue_seed_internal(
        &self,
        cfg: &Config,
        lookup: &ytmd::PlaylistLookup,
    ) -> Result<SeedAdd, String> {
        let mut skipped = 0;
        let mut landed = Vec::new();
        let idle = self.player.current_video_id().is_empty();
        for (i, track) in lookup.tracks.iter().enumerate() {
            let id = track.video_id.trim();
            if id.is_empty() {
                skipped += 1;
                continue;
            }
            if policy::check_content(
                cfg,
                track.duration,
                track.duration > 0,
                &[track.title.as_str(), track.artist.as_str(), id],
            )
            .is_err()
            {
                skipped += 1;
                continue;
            }
            if self.player.contains(id) {
                skipped += 1;
                continue;
            }
            let row =
                ytplay::Track::from_ids(id, &track.title, &track.artist, track.duration).as_seed();
            let now = idle && i == 0;
            if self.player.enqueue(row, now).is_err() {
                skipped += 1;
                continue;
            }
            landed.push(id.to_lowercase());
        }
        self.emit_queue();
        Ok(SeedAdd {
            skipped,
            landed,
            queue: json!({"items": self.player.queue_items()}),
            current_video_id: self.player.current_video_id(),
            err: None,
        })
    }

    fn enqueue_seed_tracks(
        &self,
        cfg: &Config,
        lookup: &ytmd::PlaylistLookup,
    ) -> Result<SeedAdd, String> {
        if self.speaker_internal() {
            return self.enqueue_seed_internal(cfg, lookup);
        }
        let queue_payload = self
            .ytmd
            .fetch_json_retry("/api/v1/queue", 2, Duration::from_millis(250))
            .map_err(|e| format!("failed to read queue: {e}"))?;
        let before: HashSet<String> = crate::seed::ordered_queue_ids(&queue_payload)
            .into_iter()
            .filter(|id| !id.is_empty())
            .collect();
        let queue_was_empty = before.is_empty();
        let mut skipped = 0;
        let mut wanted: Vec<String> = Vec::new();
        let mut err: Option<String> = None;
        for track in &lookup.tracks {
            let mut candidates = vec![
                track.video_id.as_str(),
                track.title.as_str(),
                track.artist.as_str(),
            ];
            let combo;
            if !track.title.is_empty() && !track.artist.is_empty() {
                combo = format!("{} {}", track.title, track.artist);
                candidates.push(combo.as_str());
            }
            if policy::check_content(cfg, track.duration, track.duration > 0, &candidates).is_err()
            {
                skipped += 1;
                continue;
            }
            let id = track.video_id.trim().to_lowercase();
            if id.is_empty() || before.contains(&id) || wanted.iter().any(|seen| seen == &id) {
                skipped += 1;
                continue;
            }
            if let Err(e) = self.ytmd.post_json(
                "/api/v1/queue",
                json!({"videoId": track.video_id, "insertPosition": "INSERT_AT_END"}),
            ) {
                err = Some(e);
                break;
            }
            wanted.push(id);
        }
        let mut queue = queue_payload;
        let mut landed = Vec::new();
        if !wanted.is_empty() {
            let rounds = wanted.len().saturating_mul(2).clamp(8, 40);
            for attempt in 0..rounds {
                match self
                    .ytmd
                    .fetch_json_retry("/api/v1/queue", 2, Duration::from_millis(150))
                {
                    Ok(fresh) => {
                        landed = crate::seed::ids_landed(
                            &before,
                            &wanted,
                            &crate::seed::ordered_queue_ids(&fresh),
                        );
                        queue = fresh;
                        if landed.len() == wanted.len() {
                            break;
                        }
                    }
                    Err(e) if attempt + 1 == rounds => {
                        err.get_or_insert(format!("failed to read queue: {e}"));
                    }
                    Err(_) => {}
                }
                if attempt + 1 < rounds {
                    std::thread::sleep(Duration::from_millis(150));
                }
            }
        }
        if queue_was_empty && !landed.is_empty() {
            if let Err(e) = self.ytmd.post_json("/api/v1/play", json!({})) {
                err.get_or_insert(format!("failed to start playback: {e}"));
            }
        }
        let song = self
            .ytmd
            .fetch_json_retry("/api/v1/song", 2, Duration::from_millis(150))
            .unwrap_or(Value::Null);
        if let Ok(fresh) =
            self.ytmd
                .fetch_json_retry("/api/v1/queue", 2, Duration::from_millis(150))
        {
            let again =
                crate::seed::ids_landed(&before, &wanted, &crate::seed::ordered_queue_ids(&fresh));
            if again.len() >= landed.len() {
                landed = again;
                queue = fresh;
            }
        }
        if err.is_none() && !wanted.is_empty() && landed.len() < wanted.len() {
            err = Some(format!(
                "{} of {} seed tracks did not appear in the queue",
                wanted.len() - landed.len(),
                wanted.len()
            ));
        }
        Ok(SeedAdd {
            skipped,
            landed,
            queue,
            current_video_id: ytmd::current_song_video_id(&song),
            err,
        })
    }

    /// Book the rows that actually appeared, then put requests back in front of them.
    fn finish_seed_add(&self, playlist_id: &str, add: &SeedAdd) -> Option<String> {
        if add.landed.is_empty() {
            return add.err.clone();
        }
        self.seed.register_enqueue(playlist_id, &add.landed);
        if self.speaker_internal() {
            self.seed.sync_from_queue(&add.queue, &add.current_video_id);
            return add.err.clone();
        }
        let order_err = if ytmd::resolve_current_queue_index(&add.queue, &add.current_video_id) >= 0
        {
            self.reconcile_upcoming(add.queue.clone(), &add.current_video_id)
                .err()
        } else {
            self.seed.sync_from_queue(&add.queue, &add.current_video_id);
            None
        };
        add.err.clone().or(order_err)
    }

    fn update_seed_playlist(&self, playlist: &SeedPlaylist) -> Result<(), String> {
        self.store
            .update(|cfg| {
                if let Some(existing) = cfg
                    .seed_playlists
                    .iter_mut()
                    .find(|p| p.id.eq_ignore_ascii_case(&playlist.id))
                {
                    *existing = playlist.clone();
                } else {
                    cfg.seed_playlists.push(playlist.clone());
                }
                Ok(())
            })
            .map(|_| ())
    }

    fn remove_seed_playlist(&self, playlist_id: &str) -> Result<(), String> {
        self.store
            .update(|cfg| {
                cfg.seed_playlists
                    .retain(|p| !p.id.eq_ignore_ascii_case(playlist_id));
                Ok(())
            })
            .map(|_| ())
    }

    fn find_saved_seed(&self, playlist_id: &str) -> Option<SeedPlaylist> {
        self.store
            .get()
            .ok()?
            .seed_playlists
            .into_iter()
            .find(|p| p.id.eq_ignore_ascii_case(playlist_id))
    }

    /// Look up real names for placeholder-named playlists. Network only; returns the
    /// refreshed entries for the caller to merge via `Store::update`.
    fn refresh_seed_playlist_names(&self, cfg: &Config) -> Vec<SeedPlaylist> {
        let mut fresh = Vec::new();
        for playlist in &cfg.seed_playlists {
            let name = playlist.name.trim();
            let id = playlist.id.trim();
            if !(name.is_empty() || name.eq_ignore_ascii_case(id) || name.starts_with("map[")) {
                continue;
            }
            if let Ok(lookup) = ytmd::lookup_playlist_by_id(&self.ytmd, &playlist.id) {
                if lookup.name.trim().is_empty()
                    || lookup.name.trim().eq_ignore_ascii_case(&playlist.id)
                {
                    continue;
                }
                let mut p = playlist.clone();
                p.name = lookup.name;
                if !lookup.tracks.is_empty() {
                    p.track_count = lookup.tracks.len() as i32;
                }
                fresh.push(p);
            }
        }
        fresh
    }
}

pub enum Dispatch {
    Json(u16, Envelope),
    Html(u16, String),
    Static,
}

impl Dispatch {
    pub fn envelope(self) -> Envelope {
        match self {
            Dispatch::Json(_, e) => e,
            Dispatch::Html(_, msg) => Envelope::ok_only(msg),
            Dispatch::Static => Envelope::fail("not a json route"),
        }
    }
}

/// Dock typeahead omits `limit` (8). Control Panel Search sends up to 32. Cap 40.
fn search_limit(query: &[(String, String)]) -> usize {
    match query_get(query, "limit")
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        None => 8,
        Some(raw) => raw.parse::<usize>().unwrap_or(8).clamp(1, 40),
    }
}

fn song_request_play_now(query: &[(String, String)]) -> bool {
    let now = query_get(query, "now").unwrap_or("").trim();
    if now == "1" || now.eq_ignore_ascii_case("true") {
        return true;
    }
    query_get(query, "play")
        .unwrap_or("")
        .trim()
        .eq_ignore_ascii_case("now")
}

fn seed_input(query: &[(String, String)], body: &[u8]) -> Result<String, String> {
    if let Some(v) = query_get(query, "input") {
        if !v.trim().is_empty() {
            return Ok(v.trim().to_string());
        }
    }
    if let Ok(v) = serde_json::from_slice::<Value>(body) {
        if let Some(s) = v.get("input").and_then(|x| x.as_str()) {
            if !s.trim().is_empty() {
                return Ok(s.trim().to_string());
            }
        }
    }
    Err("missing input".into())
}

fn fail_link(message: &str, thumb: &str, link_title: &str, link_artist: &str) -> Dispatch {
    Dispatch::Json(
        200,
        attach_link_preview(
            Envelope::fail_data(message, json!({})),
            thumb,
            link_title,
            link_artist,
        ),
    )
}

fn attach_link_preview(
    mut env: Envelope,
    thumb: &str,
    link_title: &str,
    link_artist: &str,
) -> Envelope {
    if thumb.is_empty() && link_title.is_empty() && link_artist.is_empty() {
        return env;
    }
    let mut data = env.data.take().unwrap_or(json!({}));
    if let Some(obj) = data.as_object_mut() {
        if !thumb.is_empty() {
            obj.insert("thumbnail".into(), json!(thumb));
        }
        if !link_title.is_empty() {
            obj.insert("linkTitle".into(), json!(link_title));
        }
        if !link_artist.is_empty() {
            obj.insert("linkArtist".into(), json!(link_artist));
        }
    }
    env.data = Some(data);
    env
}

fn duplicate_song(video_id: &str, lookup: &SongLookup) -> Envelope {
    let message = if !lookup.title.is_empty() && !lookup.artist.is_empty() {
        format!(
            "Song already in queue: {} — {}.",
            lookup.title, lookup.artist
        )
    } else if !lookup.title.is_empty() {
        format!("Song already in queue: {}.", lookup.title)
    } else {
        "Song already in queue.".into()
    };
    let mut data = json!({"reason": "duplicate", "videoId": video_id});
    if !lookup.title.is_empty() {
        data["title"] = json!(lookup.title);
    }
    if !lookup.artist.is_empty() {
        data["artist"] = json!(lookup.artist);
    }
    Envelope::fail_data(message, data)
}

fn playing_now(mut env: Envelope) -> Envelope {
    if let Some(msg) = env.message.as_mut() {
        *msg = msg.replacen("Added to queue:", "Playing now:", 1);
    }
    env
}

fn sse_chunk(writer: &mut dyn Write, data: &[u8]) -> io::Result<()> {
    write!(writer, "{:x}\r\n", data.len())?;
    writer.write_all(data)?;
    writer.write_all(b"\r\n")?;
    writer.flush()
}

fn queue_mutating(method: &str, path: &str) -> bool {
    !method.eq_ignore_ascii_case("GET") && path.contains("queue")
}

fn queue_item_index(path: &str) -> Option<i32> {
    let rest = path.strip_prefix("/api/v1/queue/")?;
    if rest.is_empty() || !rest.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    rest.parse().ok()
}

fn json_i32(body: Option<&[u8]>, key: &str) -> Option<i32> {
    let value: Value = serde_json::from_slice(body?).ok()?;
    value.get(key)?.as_i64().and_then(|n| i32::try_from(n).ok())
}

fn json_str(body: Option<&[u8]>, key: &str) -> String {
    let Ok(value) = serde_json::from_slice::<Value>(body.unwrap_or(b"")) else {
        return String::new();
    };
    value
        .get(key)
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .trim()
        .to_string()
}

/// Painted index when that row is still `video_id`. Otherwise the copy after
/// current, then any copy. An empty id keeps the painted index.
fn resolve_shown_index(
    ids: &[String],
    current: i32,
    shown: i32,
    video_id: &str,
) -> Result<i32, String> {
    let video_id = video_id.trim().to_lowercase();
    if video_id.is_empty() {
        // `shown == len` is the empty upcoming slot: append after the current song.
        if shown >= 0 && (shown as usize) <= ids.len() {
            return Ok(shown);
        }
        return Err(format!("queue index {shown} is not in the queue"));
    }
    if shown >= 0 && ids.get(shown as usize).is_some_and(|id| id == &video_id) {
        return Ok(shown);
    }
    let start = if current >= 0 {
        (current as usize).saturating_add(1)
    } else {
        0
    };
    if let Some(index) = ids
        .iter()
        .enumerate()
        .skip(start)
        .find(|(_, id)| *id == &video_id)
        .map(|(index, _)| index as i32)
    {
        return Ok(index);
    }
    if let Some(index) = ids.iter().rposition(|id| id == &video_id) {
        return Ok(index as i32);
    }
    Err(format!(
        "queue item \"{video_id}\" is no longer in the queue"
    ))
}

fn query_or_body_number(query: &[(String, String)], body: &[u8], keys: &[&str]) -> Option<f64> {
    for k in keys {
        if let Some(s) = query_get(query, k) {
            if let Ok(n) = s.parse::<f64>() {
                return Some(n);
            }
        }
    }
    let v = serde_json::from_slice::<Value>(body).ok()?;
    for k in keys {
        let n = v.get(*k).and_then(|x| x.as_f64().or_else(|| x.as_i64().map(|i| i as f64)));
        if let Some(n) = n {
            return Some(n);
        }
    }
    None
}

fn relative_seek_target(pos: f64, duration: f64, delta: f64) -> f64 {
    let t = pos + delta;
    if duration > 0.0 {
        t.clamp(0.0, duration)
    } else {
        t.max(0.0)
    }
}

fn patch_queue_play_id(body: &[u8]) -> Option<String> {
    serde_json::from_slice::<Value>(body)
        .ok()
        .and_then(|v| {
            v.get("videoId")
                .and_then(|x| x.as_str())
                .map(|s| s.trim().to_string())
        })
        .filter(|s| !s.is_empty())
}

fn version_tag(version: &str) -> &str {
    let tag = version.split('-').next().unwrap_or(version);
    tag.strip_prefix('v').unwrap_or(tag)
}

fn tag_from_location(loc: &str) -> Option<String> {
    let path = loc
        .split(['?', '#'])
        .next()
        .unwrap_or(loc)
        .trim_end_matches('/');
    let tag = path.rsplit('/').next().unwrap_or("").trim();
    if tag.is_empty() || tag == "tag" || tag == "latest" {
        return None;
    }
    Some(version_tag(tag).to_string())
}

fn parse_dotted(v: &str) -> Option<Vec<u64>> {
    let parts: Result<Vec<u64>, _> = v.split('.').map(|p| p.parse()).collect();
    parts.ok().filter(|p| !p.is_empty())
}

fn version_newer(installed: &str, latest: &str) -> bool {
    match (
        parse_dotted(version_tag(installed)),
        parse_dotted(version_tag(latest)),
    ) {
        (Some(mut a), Some(mut b)) => {
            let n = a.len().max(b.len());
            a.resize(n, 0);
            b.resize(n, 0);
            b > a
        }
        _ => false,
    }
}

fn fetch_latest_tag() -> Result<String, String> {
    let agent = ureq::AgentBuilder::new()
        .redirects(0)
        .timeout(Duration::from_secs(8))
        .build();
    let result = agent
        .get(LATEST_RELEASE_URL)
        .set("User-Agent", "jb2")
        .call();
    let resp = match result {
        Ok(r) => r,
        Err(ureq::Error::Status(_, r)) => r,
        Err(e) => return Err(e.to_string()),
    };
    let loc = resp
        .header("location")
        .ok_or_else(|| "no Location from GitHub latest".to_string())?;
    tag_from_location(loc).ok_or_else(|| format!("bad Location: {loc}"))
}

fn is_quiet_poll_get(method: &str, path: &str) -> bool {
    if path == "/api/overlay" && matches!(method, "GET" | "PUT") {
        return true;
    }
    method == "GET"
        && matches!(
            path,
            "/api/queue"
                | "/api/ytmd"
                | "/api/internal/status"
                | "/api/twitch"
                | "/api/twitch/chat"
                | "/api/twitch/history"
                | "/api/seed/status"
                | "/cmd/jb/commands"
                | "/cmd/ytmd/song"
                | "/cmd/ytmd/song/get"
                | "/cmd/ytmd/shuffle"
                | "/cmd/ytmd/shuffle/get"
        )
}

fn method_str(m: &Method) -> String {
    match m {
        Method::Get => "GET".into(),
        Method::Post => "POST".into(),
        Method::Put => "PUT".into(),
        Method::Delete => "DELETE".into(),
        Method::Patch => "PATCH".into(),
        Method::Head => "HEAD".into(),
        Method::Options => "OPTIONS".into(),
        other => format!("{other:?}"),
    }
}

fn header_value(request: &Request, name: &'static str) -> Option<String> {
    request
        .headers()
        .iter()
        .find(|h| h.field.equiv(name))
        .map(|h| h.value.as_str().trim().to_string())
        .filter(|s| !s.is_empty())
}

fn header_host(request: &Request) -> String {
    header_value(request, "Host").unwrap_or_else(|| "localhost:42420".into())
}

/// Same-origin check: `Origin: http://pc:42420` must name the `Host` the request was sent to.
/// `Origin: null` (file://, sandboxed frames) never matches.
fn origin_allowed(origin: &str, host: &str) -> bool {
    let origin_host = origin
        .split_once("://")
        .map(|(_, rest)| rest)
        .unwrap_or("")
        .trim_end_matches('/');
    !origin_host.is_empty() && origin_host.eq_ignore_ascii_case(host.trim())
}

fn twitch_redirect_uri() -> String {
    format!(
        "http://localhost:{}/api/twitch/callback",
        crate::httpctl::listen_port()
    )
}

fn oauth_return(message: &str) -> String {
    let q: String = url::form_urlencoded::byte_serialize(message.as_bytes()).collect();
    format!("/admin/?twitchLogin={q}#twitch")
}

fn oauth_html(message: &str) -> String {
    let safe = message
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;");
    let back = oauth_return(message);
    format!(
        "<!DOCTYPE html><html><head><meta charset=\"utf-8\"><title>JB2 Twitch</title></head><body><p>{safe}</p><script>location.replace(\"{back}\")</script></body></html>"
    )
}

fn dir_slash_location(path: &str, query_raw: &str) -> Option<String> {
    if path.is_empty() || path.ends_with('/') {
        return None;
    }
    if query_raw.is_empty() {
        Some(format!("{path}/"))
    } else {
        Some(format!("{path}/?{query_raw}"))
    }
}

fn log_http(method: &str, path: &str, status: u16, note: &str) {
    if is_quiet_poll_get(method, path) {
        return;
    }
    if note.is_empty() {
        crate::log(format!("{method} {path} {status}"));
    } else {
        crate::log(format!("{method} {path} {status} {note}"));
    }
}

fn respond_redirect(request: Request, status: u16, location: &str, method: &str, path: &str) {
    log_http(method, path, status, "");
    let mut resp = Response::empty(StatusCode(status));
    if let Ok(h) = Header::from_bytes(&b"Location"[..], location.as_bytes()) {
        resp = resp.with_header(h);
    }
    let _ = request.respond(resp);
}

fn respond_html(request: Request, status: u16, body: &str, method: &str, path: &str) {
    log_http(method, path, status, "");
    let mut resp = Response::from_string(body.to_string()).with_status_code(StatusCode(status));
    if let Ok(h) = Header::from_bytes(&b"Content-Type"[..], &b"text/html; charset=utf-8"[..]) {
        resp = resp.with_header(h);
    }
    let _ = request.respond(resp);
}

fn respond_json(
    request: Request,
    status: u16,
    envelope: &Envelope,
    method: &str,
    path: &str,
    note: &str,
) {
    log_http(method, path, status, note);
    let body = serde_json::to_vec(envelope).unwrap_or_else(|_| b"{}".to_vec());
    let mut resp = Response::from_data(body).with_status_code(StatusCode(status));
    if let Ok(h) = Header::from_bytes(&b"Content-Type"[..], &b"application/json"[..]) {
        resp = resp.with_header(h);
    }
    let _ = request.respond(resp);
}

fn is_inside(root: &Path, path: &Path) -> bool {
    let Ok(root) = fs::canonicalize(root) else {
        return false;
    };
    let Ok(path) = fs::canonicalize(path) else {
        return false;
    };
    path.starts_with(root)
}

#[cfg(test)]
mod tests {
    use super::{
        dir_slash_location, is_quiet_poll_get, note_queue_snapshot, oauth_html, origin_allowed,
        patch_queue_play_id, query_or_body_number, relative_seek_target, resolve_shown_index,
        search_limit, tag_from_location, version_newer, version_tag, QueueFeed,
    };
    use serde_json::json;

    #[test]
    fn relative_seek_clamps_to_the_track() {
        assert_eq!(relative_seek_target(5.0, 100.0, -10.0), 0.0);
        assert_eq!(relative_seek_target(95.0, 100.0, 10.0), 100.0);
        assert_eq!(relative_seek_target(40.0, 100.0, 10.0), 50.0);
        assert_eq!(relative_seek_target(3.0, 0.0, -10.0), 0.0);
    }

    #[test]
    fn query_or_body_number_reads_seconds_and_volume() {
        let q = vec![("seconds".into(), "10".into())];
        assert_eq!(query_or_body_number(&q, b"", &["seconds"]), Some(10.0));
        assert_eq!(
            query_or_body_number(&[], br#"{"volume":40}"#, &["volume", "state"]),
            Some(40.0)
        );
        assert_eq!(
            query_or_body_number(&[], br#"{"state":7}"#, &["volume", "state"]),
            Some(7.0)
        );
        assert!(query_or_body_number(&[], b"", &["volume"]).is_none());
    }

    #[test]
    fn patch_queue_play_reads_video_id() {
        assert_eq!(
            patch_queue_play_id(br#"{"index":2,"videoId":"abc"}"#).as_deref(),
            Some("abc")
        );
        assert!(patch_queue_play_id(br#"{"index":2}"#).is_none());
        assert!(patch_queue_play_id(br#"{"videoId":"  "}"#).is_none());
    }

    #[test]
    fn oauth_html_returns_to_twitch_tab() {
        let html = oauth_html("Logged in as bot.");
        assert!(html.contains("/admin/"));
        assert!(html.contains("#twitch"));
        assert!(html.contains("twitchLogin=Logged+in+as+bot."));
        assert!(!html.contains("window.close"));
    }

    #[test]
    fn queue_snapshot_rev_bumps_only_when_the_list_changes() {
        let mut feed = QueueFeed { rev: 0, body: None };
        let first = json!({"items": [{"title": "A", "videoId": "a"}], "status": "ok"});
        let again = first.clone();
        let next = json!({"items": [{"title": "B", "videoId": "b"}], "status": "ok"});
        let ev1 = note_queue_snapshot(&mut feed, &first).expect("first list emits");
        assert_eq!(ev1["rev"], 1);
        assert_eq!(ev1["status"], "ok");
        assert!(note_queue_snapshot(&mut feed, &again).is_none());
        assert_eq!(feed.rev, 1);
        let ev2 = note_queue_snapshot(&mut feed, &next).expect("new list emits");
        assert_eq!(ev2["rev"], 2);
        assert_eq!(ev2["items"][0]["videoId"], "b");
        assert!(
            note_queue_snapshot(&mut feed, &json!({"items": [], "status": "unavailable"}))
                .is_none()
        );
        assert!(note_queue_snapshot(&mut feed, &json!({"items": [], "status": "error"})).is_none());
        assert_eq!(feed.rev, 2);
        assert_eq!(feed.body.as_ref().unwrap()["status"], "ok");
        assert_eq!(feed.body.as_ref().unwrap()["items"][0]["videoId"], "b");
    }

    #[test]
    fn shown_index_follows_the_video_id() {
        let ids = ["a", "b", "c", "b"]
            .into_iter()
            .map(str::to_string)
            .collect::<Vec<_>>();
        assert_eq!(resolve_shown_index(&ids, 0, 1, "b").unwrap(), 1);
        // Painted slot now holds something else. Prefer the copy after current.
        assert_eq!(resolve_shown_index(&ids, 0, 1, "c").unwrap(), 2);
        assert_eq!(resolve_shown_index(&ids, 0, 9, "b").unwrap(), 1);
        assert!(resolve_shown_index(&ids, 0, 1, "missing").is_err());
        assert_eq!(resolve_shown_index(&ids, 0, 4, "").unwrap(), 4);
        assert!(resolve_shown_index(&ids, 0, 9, "").is_err());
    }

    #[test]
    fn admin_poll_gets_are_quiet() {
        assert!(is_quiet_poll_get("GET", "/api/queue"));
        assert!(is_quiet_poll_get("GET", "/api/ytmd"));
        assert!(is_quiet_poll_get("GET", "/api/internal/status"));
        assert!(is_quiet_poll_get("GET", "/api/twitch"));
        assert!(is_quiet_poll_get("GET", "/api/twitch/chat"));
        assert!(is_quiet_poll_get("GET", "/api/twitch/history"));
        assert!(is_quiet_poll_get("GET", "/api/seed/status"));
        assert!(is_quiet_poll_get("GET", "/cmd/jb/commands"));
        assert!(!is_quiet_poll_get("GET", "/cmd/jb/commands/on"));
        assert!(is_quiet_poll_get("GET", "/cmd/ytmd/song/get"));
        assert!(is_quiet_poll_get("GET", "/cmd/ytmd/shuffle/get"));
        assert!(!is_quiet_poll_get("POST", "/api/twitch/chat"));
        assert!(!is_quiet_poll_get("GET", "/cmd/jb/songrequest"));
        assert!(is_quiet_poll_get("GET", "/api/overlay"));
        assert!(is_quiet_poll_get("PUT", "/api/overlay"));
        assert!(!is_quiet_poll_get("POST", "/api/overlay"));
    }

    #[test]
    fn origin_must_match_host() {
        assert!(origin_allowed("http://localhost:42420", "localhost:42420"));
        assert!(origin_allowed("http://STREAM-PC:42420", "stream-pc:42420"));
        assert!(!origin_allowed("https://evil.example", "localhost:42420"));
        assert!(!origin_allowed("http://localhost:42421", "localhost:42420"));
        assert!(!origin_allowed("null", "localhost:42420"));
    }

    #[test]
    fn search_limit_defaults_and_clamps() {
        assert_eq!(search_limit(&[]), 8);
        assert_eq!(search_limit(&[("limit".into(), "".into())]), 8);
        assert_eq!(search_limit(&[("limit".into(), "32".into())]), 32);
        assert_eq!(search_limit(&[("limit".into(), "0".into())]), 1);
        assert_eq!(search_limit(&[("limit".into(), "999".into())]), 40);
        assert_eq!(search_limit(&[("limit".into(), "nope".into())]), 8);
    }

    #[test]
    fn dir_urls_gain_a_slash() {
        assert_eq!(dir_slash_location("/overlay", ""), Some("/overlay/".into()));
        assert_eq!(
            dir_slash_location("/overlay", "dev=true"),
            Some("/overlay/?dev=true".into())
        );
        assert_eq!(dir_slash_location("/overlay/", ""), None);
        assert_eq!(dir_slash_location("/overlay/", "dev=true"), None);
        assert_eq!(dir_slash_location("/admin", ""), Some("/admin/".into()));
    }

    #[test]
    fn version_tag_strips_hash_and_v() {
        assert_eq!(version_tag("0.1.2-abc1234-dirty"), "0.1.2");
        assert_eq!(version_tag("v0.1.2-abc"), "0.1.2");
        assert_eq!(version_tag("0.1.2"), "0.1.2");
    }

    #[test]
    fn tag_from_github_latest_location() {
        assert_eq!(
            tag_from_location("https://github.com/iamtew/jb2/releases/tag/0.1.3"),
            Some("0.1.3".into())
        );
        assert_eq!(
            tag_from_location("/iamtew/jb2/releases/tag/v0.1.3?foo=1"),
            Some("0.1.3".into())
        );
        assert_eq!(
            tag_from_location("https://github.com/iamtew/jb2/releases/latest"),
            None
        );
    }

    #[test]
    fn latest_is_newer_than_installed() {
        assert!(version_newer("0.1.2-abc-dirty", "0.1.3"));
        assert!(version_newer("0.1.2", "0.2.0"));
        assert!(!version_newer("0.1.3-abc", "0.1.3"));
        assert!(!version_newer("0.2.0-abc", "0.1.9"));
        assert!(!version_newer("nope", "0.1.0"));
    }

    #[test]
    fn overlay_get_works_while_events_sse_is_open() {
        use crate::config::Store;
        use crate::server::App;
        use crate::ytmd::Client;
        use std::io::{Read, Write};
        use std::net::{TcpListener, TcpStream};
        use std::path::PathBuf;
        use std::thread;
        use std::time::Duration;
        use tiny_http::Server;

        let dir = std::env::temp_dir().join(format!("jb2-sse-{}", std::process::id()));
        let _ = std::fs::create_dir_all(&dir);
        let store = Store::new(dir.join("jb2.sqlite")).expect("store");
        let app = App::new(
            store,
            Client::new("127.0.0.1", "9"),
            PathBuf::from("webroot"),
        );
        let listener = TcpListener::bind("127.0.0.1:0").expect("bind");
        let addr = listener.local_addr().expect("addr");
        let server = Server::from_listener(listener, None).expect("server");
        let worker = app.clone();
        thread::spawn(move || {
            for request in server.incoming_requests() {
                let app = worker.clone();
                thread::spawn(move || app.handle(request));
            }
        });

        let mut events = TcpStream::connect(addr).expect("events");
        events
            .set_read_timeout(Some(Duration::from_secs(2)))
            .unwrap();
        events
            .write_all(b"GET /api/events HTTP/1.1\r\nHost: 127.0.0.1\r\n\r\n")
            .unwrap();
        let mut head = Vec::new();
        let mut buf = [0u8; 512];
        while !head.windows(4).any(|w| w == b"\r\n\r\n") {
            let n = events.read(&mut buf).expect("sse bytes");
            assert!(n > 0, "sse closed before headers");
            head.extend_from_slice(&buf[..n]);
            if head.len() > 4096 {
                break;
            }
        }
        let text = String::from_utf8_lossy(&head);
        assert!(text.contains("event-stream"), "{text}");
        assert!(text.contains("Connection: close"), "{text}");

        let mut page = TcpStream::connect(addr).expect("overlay");
        page.set_read_timeout(Some(Duration::from_secs(2))).unwrap();
        page.write_all(b"GET /overlay/ HTTP/1.1\r\nHost: 127.0.0.1\r\nConnection: close\r\n\r\n")
            .unwrap();
        let mut body = Vec::new();
        page.read_to_end(&mut body).expect("overlay body");
        let html = String::from_utf8_lossy(&body);
        assert!(html.contains("Now Playing Overlay"), "{html}");
    }
}
