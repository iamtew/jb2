use crate::audio;
use crate::config::{self, ChatVars, Config, OverlayLayout, SeedPlaylist, Store};
use crate::envelope::Envelope;
use crate::events::{self, EventBus};
use crate::jsonutil::{mime_for, parse_query, percent_decode, query_get, split_url};
use crate::policy;
use crate::seed::State;
use crate::twitch;
use crate::videoid::{self, MAX_SONG_REQUEST_INPUT_LEN};
use crate::ytm::{self, SongLookup};
use crate::ytplay;
use serde_json::{json, Value};
use std::collections::hash_map::RandomState;
use std::collections::HashSet;
use std::fs;
use std::hash::BuildHasher;
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::RecvTimeoutError;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use tiny_http::{Header, Method, Request, Response, StatusCode};

/// Largest request body read; config imports and chat posts are a few KB.
const MAX_BODY_BYTES: u64 = 1 << 20;
#[cfg(test)]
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
    /// Upcoming seed slots of this playlist that Shuffle rewrote. 0 on Add.
    shuffled: usize,
    queue: Value,
    current_video_id: String,
    err: Option<String>,
}

pub struct App {
    pub store: Store,
    pub webroot: PathBuf,
    pub seed: State,
    pub twitch: twitch::Hub,
    pub events: EventBus,
    pub audio: audio::Hub,
    pub player: Arc<ytplay::Hub>,
    /// Live overlay position. SQLite is updated only when Stage saves (pointer up).
    overlay_live: Mutex<OverlayLayout>,
    overlay_seq: AtomicU64,
    /// ponytail: one lock for every queue write. Split if a long purge blocks admin drags.
    queue_lock: Mutex<()>,
    /// GitHub /releases/latest tag. Shared so home and About do not double-fetch.
    update_cache: Mutex<Option<(Instant, Value)>>,
    queue_feed: Mutex<QueueFeed>,
}

impl App {
    pub fn new(store: Store, webroot: PathBuf) -> Arc<Self> {
        let events = EventBus::new();
        let player = ytplay::Hub::new(events.clone());
        {
            // Session tests share this slot. Hold their gate only for the bind.
            #[cfg(test)]
            let _session_gate = ytplay::session::test_gate();
            let refresh_account =
                ytplay::session::bind_cookies(ytplay::session::cookie_path_for(store.path()));
            // Cookies are in memory. Overlap the script download with the account refresh.
            #[cfg(not(test))]
            player.prime_player_js();
            if refresh_account {
                ytplay::session::refresh_account();
            }
        }
        let loaded = store.get().ok();
        let overlay_live = loaded
            .as_ref()
            .map(|c| c.overlay_layout.clone())
            .unwrap_or_default();
        let volume = loaded.as_ref().map(|c| c.internal_volume).unwrap_or(100);
        let audio_quality = loaded
            .as_ref()
            .map(|c| c.audio_quality.clone())
            .unwrap_or_default();
        let speaker_device = loaded
            .as_ref()
            .map(|c| c.speaker_device.clone())
            .unwrap_or_default();
        let audio = audio::Hub::start(loaded.map(|c| c.audio_visualizer).unwrap_or_default());
        player.set_viz_tap(audio.tap());
        player.set_volume(volume);
        player.set_audio_quality(&audio_quality);
        player.set_speaker_device(&speaker_device);
        let app = Arc::new(Self {
            store,
            webroot,
            seed: State::new(),
            twitch: twitch::Hub::with_events(events.clone()),
            events,
            audio,
            player,
            overlay_live: Mutex::new(overlay_live),
            overlay_seq: AtomicU64::new(0),
            queue_lock: Mutex::new(()),
            update_cache: Mutex::new(None),
            queue_feed: Mutex::new(QueueFeed { rev: 0, body: None }),
        });
        crate::log("internal player: on");
        if let Ok(Some(raw)) = app.store.load_queue_snapshot() {
            if !raw.trim().is_empty() {
                if let Err(e) = app.player.restore_queue(&raw) {
                    crate::log(format!("queue restore skipped: {e}"));
                }
            }
        }
        // ponytail: listener holds App and App holds the player. The cycle lasts until exit.
        let saved = Arc::clone(&app);
        app.player.set_queue_listener(Arc::new(move || {
            let raw = saved.player.export_queue().to_string();
            if let Err(e) = saved.store.save_queue_snapshot(&raw) {
                crate::log(format!("queue save failed: {e}"));
            }
            saved.emit_queue();
        }));
        let announced = Arc::clone(&app);
        app.player
            .set_track_listener(Arc::new(move |track| announce_track(&announced, &track)));
        app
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
        // GET aliases that skip, pause, or queue count as writes. img/prefetch often send
        // no Origin, so a mutating GET with Sec-Fetch-Site: cross-site is 403 too.
        let mutating_get = matches!(method, Method::Get) && get_mutates(&path, &query);
        if !matches!(method, Method::Get | Method::Head) || mutating_get {
            let origin = header_value(&request, "Origin");
            let blocked_origin = origin
                .as_deref()
                .is_some_and(|value| !origin_allowed(value, &host));
            let blocked_fetch = mutating_get
                && header_value(&request, "Sec-Fetch-Site")
                    .as_deref()
                    .is_some_and(|site| site.eq_ignore_ascii_case("cross-site"));
            if blocked_origin || blocked_fetch {
                let from = origin.unwrap_or_else(|| "cross-site".into());
                respond_json(
                    request,
                    403,
                    &Envelope::fail("cross-origin request blocked"),
                    &method_s,
                    &path,
                    &format!("blocked cross-origin from {from}"),
                );
                return;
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
            self.proxy_ytmd(request, &method_s, &path, &query, &body);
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
        let overlay = self.overlay_json();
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

    /// Publish `{rev, items, status}` when the hub list changed.
    /// Callers that already hold `queue_lock` must not lock it again.
    ///
    /// The playhead thread still publishes without that lock. It can copy the
    /// rows, then a clear publishes empty, then it publishes the copy with a
    /// newer rev. Re-read after the publish and send the list that is there now.
    fn read_queue_view(&self) -> Result<Value, String> {
        // ponytail: loops while edits keep landing in the gap. A person cannot
        // click that fast; the playhead skip is one extra pass.
        loop {
            let items = self.player.queue_items();
            let status = if items.is_empty() { "idle" } else { "ok" };
            let body = json!({"items": &items, "status": status});
            let published = self.publish_queue_body(&body);
            if self.player.queue_items() == items {
                return Ok(published);
            }
        }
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
                self.player.drop_prepare();
                self.player.set_last_error("");
                Dispatch::Json(200, Envelope::ok_data(self.internal_status()))
            }
            ("GET", "/api/overlay") => self.overlay_get(),
            ("GET", "/api/audio") => Dispatch::Json(200, Envelope::ok_data(self.audio.snapshot())),
            ("GET", "/api/audio/devices") => {
                let devices: Vec<Value> = ytplay::list_output_devices()
                    .into_iter()
                    .map(|(name, default)| json!({ "name": name, "default": default }))
                    .collect();
                Dispatch::Json(200, Envelope::ok_data(json!({ "devices": devices })))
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
                query_get(query, "by").unwrap_or(""),
                song_request_from_panel(query),
                false,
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
                // Runtime miss is the YouTube tab sentence, not Play: lastError.
                if e != ytplay::sig::MISSING_RUNTIME {
                    self.player.set_last_error(&e);
                }
                Dispatch::Json(500, Envelope::fail(e))
            }
        }
    }

    fn lookup_internal_music_id(&self, video_id: &str) -> Option<SongLookup> {
        // One mixed search of the bare id. A transport miss gets one more try of that same id.
        let payload = self
            .player
            .search(video_id)
            .or_else(|_| self.player.search(video_id))
            .ok()?;
        ytm::lookup_song_in_search_payload(&payload, video_id)
    }

    fn internal_status(&self) -> Value {
        let session = ytplay::session::snapshot();
        let (audio_itag, audio_bitrate, audio_stream) = self.player.audio_stream();
        let cfg = self.store.get().ok();
        let music_only = cfg.as_ref().map(|c| c.internal_music_only).unwrap_or(true);
        let allow_official_video = cfg
            .as_ref()
            .map(|c| c.allow_official_video)
            .unwrap_or(false);
        let allow_user_video = cfg.as_ref().map(|c| c.allow_user_video).unwrap_or(false);
        let stored = cfg
            .as_ref()
            .map(|c| c.audio_quality.clone())
            .unwrap_or_default();
        json!({
            "internalPlayer": true,
            "applied": true,
            "internalMusicOnly": music_only,
            "allowOfficialVideo": allow_official_video,
            "allowUserVideo": allow_user_video,
            "audioQuality": config::effective_audio_quality(&stored, session.premium),
            "signedIn": session.signed_in,
            "account": session.account,
            "handle": session.handle,
            "email": session.email,
            "photo": session.photo,
            "premium": session.premium,
            "lastError": self.player.last_error(),
            "webviewRuntime": ytplay::sig::webview_runtime_note(),
            "audioItag": audio_itag,
            "audioBitrate": audio_bitrate,
            "audioStream": audio_stream,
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
        self.internal_song_info()
    }

    fn internal_song_info(&self) -> Dispatch {
        let now = self.player.now();
        let title = now.get("title").and_then(|v| v.as_str()).unwrap_or("");
        let artist = now.get("artist").and_then(|v| v.as_str()).unwrap_or("");
        let cfg = self.store.get().unwrap_or_default();
        if title.is_empty() && artist.is_empty() {
            return Dispatch::Json(
                200,
                chat_fail(
                    &cfg,
                    "siUnavailable",
                    ChatVars::default(),
                    json!({"reason": "no_song"}),
                ),
            );
        }
        let video_id = now.get("videoId").and_then(|v| v.as_str()).unwrap_or("");
        let mut vars = song_vars(artist, title, video_id);
        vars.state = if now.get("paused").and_then(|v| v.as_bool()).unwrap_or(true) {
            "paused".into()
        } else {
            "playing".into()
        };
        Dispatch::Json(
            200,
            Envelope::ok_msg(
                cfg.fill_chat("siOk", &vars),
                json!({
                    "title": title,
                    "artist": artist,
                    "videoId": video_id,
                    "state": if now.get("paused").and_then(|v| v.as_bool()).unwrap_or(true) {
                        "paused"
                    } else {
                        "playing"
                    }
                }),
            ),
        )
    }

    pub fn queue_info(&self) -> Dispatch {
        self.internal_queue_info()
    }

    fn internal_queue_info(&self) -> Dispatch {
        let items = self.player.queue_items();
        let cfg = self.store.get().unwrap_or_default();
        if items.is_empty() {
            return Dispatch::Json(
                200,
                chat_fail(
                    &cfg,
                    "qEmpty",
                    ChatVars::default(),
                    json!({"reason": "empty_queue"}),
                ),
            );
        }
        let vars = ChatVars {
            count: items.len().to_string(),
            ..ChatVars::default()
        };
        Dispatch::Json(
            200,
            Envelope::ok_msg(
                cfg.fill_chat("qCount", &vars),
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
            return match ytm::search_browse(browse) {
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
        match self.player.search(input) {
            Ok(payload) => {
                let items = ytm::list_search_results(&payload, search_limit(query));
                Dispatch::Json(
                    200,
                    Envelope::ok_msg(
                        format!("{} search results", items.len()),
                        json!({"items": items}),
                    ),
                )
            }
            Err(e) => Dispatch::Json(200, Envelope::fail(format!("failed to search: {e}"))),
        }
    }

    /// Mixed-page search. One continuation page when that page has no song, or the
    /// artist name is only in the title. No token keeps the first page.
    pub(crate) fn typed_search(
        &self,
        query: &str,
        allow_official_video: bool,
        allow_user_video: bool,
    ) -> Result<(Option<(String, SongLookup)>, Value), String> {
        let page = self.player.search(query)?;
        let second = if ytm::needs_another_page(query, &page) {
            ytm::continuation_token(&page)
        } else {
            None
        };
        let Some(token) = second else {
            return Ok(ytm::search_decision(
                &page,
                query,
                allow_official_video,
                allow_user_video,
            ));
        };
        let next = self
            .player
            .search_continuation(&token)
            .map_err(|err| format!("next page failed: {err}"))?;
        Ok(ytm::search_decision_pages(
            &[&page, &next],
            query,
            allow_official_video,
            allow_user_video,
        ))
    }

    /// A user upload is queued only when YouTube Music can play that id.
    fn upload_is_playable(&self, hit: &Option<(String, SongLookup)>, trace: &Value) -> bool {
        let Some((video_id, _)) = hit else {
            return true;
        };
        trace["pass"] != "ugc" || self.lookup_internal_music_id(video_id).is_some()
    }

    pub fn song_request(
        &self,
        input: &str,
        play_now: bool,
        requester: &str,
        panel: bool,
        ping: bool,
    ) -> Dispatch {
        let input = input.trim();
        let cfg = match self.store.get() {
            Ok(c) => c,
            Err(e) => {
                let mut vars = request_vars(requester, input, ping);
                vars.error = format!("failed to load config: {e}");
                return Dispatch::Json(200, chat_fail(&Config::default(), "srError", vars, json!({})));
            }
        };
        if input.is_empty() {
            let mut vars = request_vars(requester, input, ping);
            vars.error = "missing input parameter".into();
            return Dispatch::Json(200, chat_fail(&cfg, "srError", vars, json!({})));
        }
        if input.len() > MAX_SONG_REQUEST_INPUT_LEN {
            let vars = request_vars(requester, input, ping);
            return Dispatch::Json(200, chat_fail(&cfg, "srInputLong", vars, json!({})));
        }
        let mut link_thumb = String::new();
        let mut link_title = String::new();
        let mut link_artist = String::new();
        let mut youtube_url = false;
        // Free-text and Spotify search only. A pasted watch URL never sets this.
        let mut search_trace: Option<Value> = None;
        let (video_id, lookup) = if let Some(track_url) =
            videoid::canonical_spotify_track_url(input)
        {
            match ytm::lookup_spotify_track_query(&track_url) {
                Ok(sp) => {
                    link_thumb = sp.thumbnail;
                    link_title = sp.title;
                    link_artist = sp.artist;
                    match self.typed_search(
                        &sp.query,
                        cfg.allow_official_video,
                        cfg.allow_user_video,
                    ) {
                        Ok((hit, trace)) => {
                            if !self.upload_is_playable(&hit, &trace) {
                                return finish_request(
                                    fail_link(
                                        &cfg.fill_chat(
                                            "srBadVideo",
                                            &request_vars(requester, input, ping),
                                        ),
                                        &link_thumb,
                                        &link_title,
                                        &link_artist,
                                    ),
                                    Some(trace),
                                );
                            }
                            search_trace = Some(trace);
                            match hit {
                                Some(v) => v,
                                None => {
                                    let mut vars = request_vars(requester, input, ping);
                                    vars.title = link_title.clone();
                                    vars.artist = link_artist.clone();
                                    vars.song = config::request_song_label(
                                        &link_artist,
                                        &link_title,
                                        "",
                                    );
                                    let key = if link_title.is_empty() {
                                        "srSpotifyMiss"
                                    } else if link_artist.is_empty() {
                                        "srSpotifyMissTitle"
                                    } else {
                                        "srSpotifyMissSong"
                                    };
                                    return finish_request(
                                        fail_link(
                                            &cfg.fill_chat(key, &vars),
                                            &link_thumb,
                                            &link_title,
                                            &link_artist,
                                        ),
                                        search_trace,
                                    );
                                }
                            }
                        }
                        Err(err) => {
                            return fail_link(
                                &spotify_search_failure(&cfg, &err, requester, input, ping),
                                &link_thumb,
                                &link_title,
                                &link_artist,
                            )
                        }
                    }
                }
                Err(e) => {
                    let mut vars = request_vars(requester, input, ping);
                    vars.error = e;
                    return fail_link(&cfg.fill_chat("srSpotifyResolve", &vars), "", "", "");
                }
            }
        } else {
            let (video_id, url_like) = videoid::classify_song_request_input(input);
            if !video_id.is_empty() {
                youtube_url = true;
                if let Some((title, channel, thumb)) = ytm::lookup_youtube_oembed(&video_id) {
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
                                &cfg.fill_chat(
                                    "srBadVideo",
                                    &request_vars(requester, input, ping),
                                ),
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
                return Dispatch::Json(
                    200,
                    chat_fail(
                        &cfg,
                        "srBadUrl",
                        request_vars(requester, input, ping),
                        json!({}),
                    ),
                );
            } else {
                match self.typed_search(input, cfg.allow_official_video, cfg.allow_user_video) {
                    Ok((hit, trace)) => {
                        if !self.upload_is_playable(&hit, &trace) {
                            return finish_request(
                                fail_link(
                                    &cfg.fill_chat(
                                        "srBadVideo",
                                        &request_vars(requester, input, ping),
                                    ),
                                    &link_thumb,
                                    &link_title,
                                    &link_artist,
                                ),
                                Some(trace),
                            );
                        }
                        search_trace = Some(trace);
                        match hit {
                            Some(v) => v,
                            None => {
                                let vars = request_vars(requester, input, ping);
                                return finish_request(
                                    Dispatch::Json(
                                        200,
                                        chat_fail(&cfg, "srNoMatch", vars, json!({})),
                                    ),
                                    search_trace,
                                );
                            }
                        }
                    }
                    Err(e) => {
                        return Dispatch::Json(
                            200,
                            search_fail_envelope(&cfg, &e, requester, input, ping),
                        );
                    }
                }
            }
        };
        // Typed search and Spotify need a length so maxDuration can run.
        // A pasted watch URL still queues when the length is missing.
        let require_duration = song_request_requires_duration(youtube_url);
        if let Some(block) = policy::content_block(
            &cfg,
            lookup.duration,
            require_duration,
            &[input, &lookup.title, &lookup.artist],
        ) {
            let (key, mut vars) = content_block_reply(&block, lookup.duration, cfg.max_duration);
            let base = request_vars(requester, input, ping);
            vars.user = base.user;
            vars.mention = base.mention;
            vars.query = base.query;
            return finish_request(
                fail_link(&cfg.fill_chat(key, &vars), &link_thumb, &link_title, &link_artist),
                search_trace,
            );
        }
        if policy::video_banned(&cfg, &video_id) {
            return finish_request(
                fail_link(
                    &cfg.fill_chat("srBannedId", &request_vars(requester, input, ping)),
                    &link_thumb,
                    &link_title,
                    &link_artist,
                ),
                search_trace,
            );
        }
        let mut track =
            ytplay::Track::from_ids(&video_id, &lookup.title, &lookup.artist, lookup.duration)
                .requested_by(requester);
        if panel {
            track = track.from_panel();
        }
        let start = play_now || (cfg.play_when_silent && self.player.is_silent());
        let env = {
            let _queue_edit = self.queue_lock.lock().expect("queue");
            if self.player.contains(&video_id) && !play_now {
                return finish_request(
                    Dispatch::Json(
                        200,
                        attach_link_preview(
                            duplicate_song(&cfg, &video_id, &lookup, requester, input, ping),
                            &link_thumb,
                            &link_title,
                            &link_artist,
                        ),
                    ),
                    search_trace,
                );
            }
            if let Some(msg) =
                queue_cap_message(
                    &cfg,
                    requester,
                    input,
                    self.player.waiting_counts(requester),
                    ping,
                )
            {
                return finish_request(Dispatch::Json(200, Envelope::fail(msg)), search_trace);
            }
            match self
                .player
                .enqueue_request(track, start, cfg.clear_queue_on_request)
            {
                Ok(_) => {
                    self.seed.append_request(&video_id);
                    self.emit_queue();
                    let items = self.player.queue_items();
                    let now = self.player.now();
                    self.seed.sync_from_queue(
                        &json!({"items": items.clone()}),
                        &self.player.current_video_id(),
                    );
                    song_request_ok(
                        &cfg, &video_id, &lookup, &items, &now, requester, input, ping,
                    )
                }
                Err(e) => {
                    let mut vars = request_vars(requester, input, ping);
                    vars.error = e;
                    return finish_request(
                        Dispatch::Json(200, chat_fail(&cfg, "srError", vars, json!({}))),
                        search_trace,
                    );
                }
            }
        };
        finish_request(
            Dispatch::Json(
                200,
                attach_link_preview(env, &link_thumb, &link_title, &link_artist),
            ),
            search_trace,
        )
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

    fn overlay_json(&self) -> Value {
        overlay_json_with_seq(
            &self.overlay_live(),
            self.overlay_seq.load(Ordering::SeqCst),
        )
    }

    fn commit_overlay(&self, layout: OverlayLayout) -> (OverlayLayout, Value) {
        let mut live = self.overlay_live.lock().expect("overlay");
        *live = layout.clone();
        let seq = self.overlay_seq.fetch_add(1, Ordering::SeqCst) + 1;
        (layout, overlay_json_with_seq(&live, seq))
    }

    fn publish_overlay(&self, layout: OverlayLayout, save: bool) -> Result<OverlayLayout, String> {
        let layout = config::normalize_overlay_layout(layout);
        let (layout, payload) = self.commit_overlay(layout);
        self.finish_overlay(layout, save, payload)
    }

    fn finish_overlay(
        &self,
        layout: OverlayLayout,
        save: bool,
        payload: Value,
    ) -> Result<OverlayLayout, String> {
        if save {
            match self.store.update(|cfg| {
                cfg.overlay_layout = layout.clone();
                cfg.audio_visualizer.enabled = config::any_viz_visible(&layout);
                Ok(())
            }) {
                Ok(saved) => self.sync_audio(&saved, &json!({ "audioVisualizer": {} })),
                Err(e) => {
                    self.emit("overlay", payload);
                    return Err(e);
                }
            }
        }
        self.emit("overlay", payload);
        Ok(layout)
    }

    fn ytmd_token(&self) -> Dispatch {
        Dispatch::Json(
            200,
            Envelope::ok_data(json!({
                "accessToken": "",
                "internalPlayer": true
            })),
        )
    }

    fn overlay_get(&self) -> Dispatch {
        Dispatch::Json(200, Envelope::ok_data(self.overlay_json()))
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
        let (layout, payload) = {
            let mut live = self.overlay_live.lock().expect("overlay");
            let layout = config::normalize_overlay_layout(config::overlay_layout_from_value(
                live.clone(),
                &parsed,
            ));
            *live = layout.clone();
            let seq = self.overlay_seq.fetch_add(1, Ordering::SeqCst) + 1;
            (layout, overlay_json_with_seq(&live, seq))
        };
        match self.finish_overlay(layout, save, payload.clone()) {
            Ok(_) => Dispatch::Json(200, Envelope::ok_data(payload)),
            Err(e) => Dispatch::Json(200, Envelope::fail(format!("failed to save overlay: {e}"))),
        }
    }

    fn config_save(&self, body: &[u8]) -> Dispatch {
        let mut parsed: Value = match serde_json::from_slice(body) {
            Ok(v) => v,
            Err(e) => {
                return Dispatch::Json(200, Envelope::fail(format!("failed to decode config: {e}")))
            }
        };
        clamp_high_quality(&mut parsed);
        // Speaker before sqlite. A config patch that includes the level must
        // not wait on the write for the sound to move.
        let patch_volume = parsed.get("internalVolume").and_then(|v| v.as_i64());
        if let Some(n) = patch_volume {
            self.player.set_volume(n.clamp(0, 100) as i32);
        }
        let saved = match self.store.update(|cfg| {
            config::apply_patch(cfg, &parsed);
            Ok(())
        }) {
            Ok(c) => c,
            Err(e) => {
                if patch_volume.is_some() {
                    let stored = self.store.get().map(|c| c.internal_volume).unwrap_or(100);
                    self.player.set_volume(stored);
                }
                return Dispatch::Json(200, Envelope::fail(format!("failed to save config: {e}")));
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
        self.apply_saved_player(&saved, &parsed);
        Dispatch::Json(
            200,
            Envelope::ok_msg("config saved", config::public_json(&saved)),
        )
    }

    fn apply_saved_player(&self, saved: &Config, parsed: &Value) {
        if parsed.get("audioQuality").is_some() {
            self.player.set_audio_quality(&saved.audio_quality);
        }
        if parsed.get("speakerDevice").is_some() {
            self.player.set_speaker_device(&saved.speaker_device);
        }
    }

    fn config_import(&self, body: &[u8]) -> Dispatch {
        let mut parsed: Value = match serde_json::from_slice(body) {
            Ok(v) => v,
            Err(e) => {
                return Dispatch::Json(200, Envelope::fail(format!("failed to decode import: {e}")))
            }
        };
        clamp_high_quality(&mut parsed);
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
        self.apply_saved_player(&saved, &parsed);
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
        let playing = {
            let id = self.player.current_video_id();
            if id.is_empty() {
                "none"
            } else {
                self.seed.classify_video_id(&id)
            }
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
        match ytm::lookup_playlist_by_id(&playlist_id) {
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
        let lookup = match ytm::lookup_playlist_by_id(&playlist_id) {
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
        let lookup = match ytm::lookup_playlist_by_id(playlist_id) {
            Ok(v) => v,
            Err(e) => {
                return Dispatch::Json(
                    200,
                    Envelope::fail(format!("failed to look up playlist: {e}")),
                )
            }
        };
        let shuffle = seed_enqueue_shuffle(query);
        let _queue_edit = self.queue_lock.lock().expect("queue");
        let add = match self.enqueue_seed_tracks(&cfg, &lookup, shuffle) {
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
        if add.landed.is_empty() && add.shuffled == 0 {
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
        let message = if shuffle && add.landed.is_empty() {
            format!("Shuffled {} tracks from {}", add.shuffled, lookup.name)
        } else {
            format!("Added {added} tracks from {} to queue", lookup.name)
        };
        Dispatch::Json(
            200,
            Envelope::ok_msg(
                message,
                json!({
                    "playlistId": lookup.id,
                    "name": lookup.name,
                    "added": added,
                    "skipped": skipped,
                    "shuffled": add.shuffled,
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
        match ytm::lookup_playlist_by_id(playlist_id) {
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
        self.seed_remove_internal(&target)
    }

    fn seed_remove_internal(&self, target: &HashSet<String>) -> Dispatch {
        let _queue_edit = self.queue_lock.lock().expect("queue");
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

    fn alias_ytmd(&self, _method: &str, endpoint: &str) -> Dispatch {
        let play = endpoint.contains("/play") && !endpoint.contains("/pause");
        let pause = endpoint.contains("/pause");
        let r = if play {
            self.player.play_pause(true)
        } else if pause {
            self.player.play_pause(false)
        } else {
            Ok(())
        };
        match r {
            Ok(()) => Dispatch::Json(200, Envelope::ok_only("ok")),
            Err(e) => Dispatch::Json(200, Envelope::fail(e)),
        }
    }

    fn resolve_queue_index(&self, shown: i32, video_id: &str) -> Result<usize, String> {
        let ids = self.player.queue_ids();
        let current = self.player.current_index();
        resolve_shown_index(&ids, current, shown, video_id).map(|n| n as usize)
    }

    /// Next and previous change which row is current. Hold the queue lock, then
    /// mark requests the playhead has passed so a later reconcile does not lift them.
    pub fn chat_skip(&self) -> Result<(), String> {
        let _guard = self.queue_lock.lock().expect("queue");
        if self.player.current_index() < 0 {
            return Err("nothing is playing.".into());
        }
        self.player.skip(1)?;
        self.emit_queue();
        Ok(())
    }

    pub fn remove_own_request(&self, nick: &str) -> Result<ytplay::Track, String> {
        let _guard = self.queue_lock.lock().expect("queue");
        let track = self.player.take_latest_unplayed(nick)?;
        self.emit_queue();
        Ok(track)
    }

    pub fn when_line(&self, nick: &str) -> String {
        let cfg = self.store.get().unwrap_or_default();
        when_filled(
            &cfg,
            nick,
            &self.player.queue_items(),
            &self.player.now(),
            true,
        )
    }

    pub fn chat_reply_vars(&self, nick: &str) -> ChatVars {
        ChatVars {
            user: nick.trim().to_string(),
            mention: config::chat_mention(nick),
            ..ChatVars::default()
        }
    }

    pub fn fill_chat_line(&self, key: &str, vars: &ChatVars) -> String {
        self.store
            .get()
            .unwrap_or_default()
            .fill_chat(key, vars)
    }

    fn skip_player(&self, endpoint: &str) -> Dispatch {
        let _guard = self.queue_lock.lock().expect("queue");
        let delta = if endpoint.contains("previous") { -1 } else { 1 };
        return match self.player.skip(delta) {
            Ok(()) => {
                self.emit_queue();
                Dispatch::Json(200, Envelope::ok_only("ok"))
            }
            Err(e) => Dispatch::Json(200, Envelope::fail(e)),
        };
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
            let _guard = self.queue_lock.lock().expect("queue");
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
        if m == "POST" && upstream == "/api/v1/toggle-mute" {
            let pct = self.player.toggle_mute();
            if let Err(e) = self.store.update(|cfg| {
                cfg.internal_volume = pct;
                Ok(())
            }) {
                let stored = self.store.get().map(|c| c.internal_volume).unwrap_or(100);
                self.player.set_volume(stored);
                return Envelope::fail(format!("failed to save volume: {e}"));
            }
            return Envelope::ok_data(json!({"volume": pct, "state": pct, "muted": pct == 0}));
        }
        if upstream == "/api/v1/volume" {
            if let Some(n) = query_or_body_number(query, body, &["volume", "state"]) {
                let pct = n.round().clamp(0.0, 100.0) as i32;
                self.player.set_volume(pct);
                // save=0 is a drag. The settled level is a later call that writes.
                if !volume_save_skipped(query) {
                    if let Err(e) = self.store.update(|cfg| {
                        cfg.internal_volume = pct;
                        Ok(())
                    }) {
                        // Speaker already moved. Match sqlite again, which did not change.
                        let stored = self.store.get().map(|c| c.internal_volume).unwrap_or(100);
                        self.player.set_volume(stored);
                        return Envelope::fail(format!("failed to save volume: {e}"));
                    }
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
            // Same lock as GET /api/queue. A read that already copied the old
            // rows must finish before this empty snapshot, or it publishes
            // them again with a newer rev and the panel paints the old list.
            let _guard = self.queue_lock.lock().expect("queue");
            self.player.clear_queue();
            // The listener already emitted this body. Hand it to the click.
            let view = self
                .read_queue_view()
                .unwrap_or_else(|_| json!({"items": [], "status": "idle"}));
            return Envelope::ok_data(view);
        }
        if m == "DELETE" && upstream.starts_with("/api/v1/queue/") {
            if let Ok(shown) = upstream
                .trim_start_matches("/api/v1/queue/")
                .parse::<usize>()
            {
                let video_id = patch_queue_play_id(body).unwrap_or_default();
                let _guard = self.queue_lock.lock().expect("queue");
                return match self.resolve_queue_index(shown as i32, &video_id) {
                    Ok(i) => match self.player.remove_at(i) {
                        Ok(()) => {
                            self.emit_queue();
                            Envelope::ok_only("ok")
                        }
                        Err(e) => Envelope::fail(e),
                    },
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
                .map(|n| n as i32);
            let video_id = patch_queue_play_id(body).unwrap_or_default();
            let _guard = self.queue_lock.lock().expect("queue");
            let play = if let Some(shown) = index {
                match self.resolve_queue_index(shown, &video_id) {
                    Ok(i) => self.player.play_at(i),
                    Err(e) => return Envelope::fail(e),
                }
            } else if !video_id.is_empty() {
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
            let shown_from = upstream
                .trim_start_matches("/api/v1/queue/")
                .parse::<i32>()
                .unwrap_or(0);
            let parsed = serde_json::from_slice::<Value>(body).ok();
            let shown_to = parsed
                .as_ref()
                .and_then(|v| {
                    v.get("toIndex")
                        .or_else(|| v.get("index"))
                        .and_then(|x| x.as_u64())
                })
                .unwrap_or(0) as i32;
            let from_id = parsed
                .as_ref()
                .and_then(|v| v.get("videoId").and_then(|x| x.as_str()))
                .unwrap_or("")
                .trim();
            let to_id = parsed
                .as_ref()
                .and_then(|v| v.get("toVideoId").and_then(|x| x.as_str()))
                .unwrap_or("")
                .trim();
            let _guard = self.queue_lock.lock().expect("queue");
            let from = match self.resolve_queue_index(shown_from, from_id) {
                Ok(i) => i,
                Err(e) => return Envelope::fail(e),
            };
            let to = match self.resolve_queue_index(shown_to, to_id) {
                Ok(i) => i,
                Err(e) => return Envelope::fail(e),
            };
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
        let mut method_u = ytm::resolve_upstream_method(method, path);
        if method_u.eq_ignore_ascii_case("GET") {
            if let Some(m) = query_get(query, "_method") {
                if !m.is_empty() {
                    method_u = m.to_ascii_uppercase();
                }
            }
        }
        let upstream = ytm::route_for_path(path);
        let envelope = self.handle_internal_cmd(&method_u, &upstream, query, body);
        respond_json(request, 200, &envelope, method, path, "");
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
                // The Control Panel keeps a cached app.js otherwise, so a refresh
                // still shows the old command names.
                if let Ok(h) = Header::from_bytes(&b"Cache-Control"[..], &b"no-cache"[..]) {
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

    fn enqueue_seed_tracks(
        &self,
        cfg: &Config,
        lookup: &ytm::PlaylistLookup,
        shuffle: bool,
    ) -> Result<SeedAdd, String> {
        let mut skipped = 0;
        let mut landed = Vec::new();
        let idle = self.player.current_video_id().is_empty();
        // Collect first so Shuffle can draw the idle start from a random landable
        // track, not the playlist's first YouTube row.
        let mut to_land: Vec<&ytm::TrackLookup> = Vec::new();
        for track in lookup.tracks.iter() {
            let id = track.video_id.trim();
            if id.is_empty() {
                skipped += 1;
                continue;
            }
            if policy::video_banned(cfg, id) {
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
            if self.player.contains(id)
                || to_land
                    .iter()
                    .any(|seen| seen.video_id.trim().eq_ignore_ascii_case(id))
            {
                skipped += 1;
                continue;
            }
            to_land.push(track);
        }
        if shuffle {
            shuffle_in_place(&mut to_land);
        }
        // One listener run for the whole playlist. A single enqueue still notifies itself.
        let _batch = self.player.queue_batch();
        for track in to_land {
            let id = track.video_id.trim();
            let row =
                ytplay::Track::from_ids(id, &track.title, &track.artist, track.duration).as_seed();
            // First row that actually lands starts playback when nothing is current.
            // A banned or blocked first row must not leave the idle player silent.
            let now = idle && landed.is_empty();
            if self.player.enqueue(row, now).is_err() {
                skipped += 1;
                continue;
            }
            landed.push(id.to_lowercase());
        }
        let shuffled = if shuffle {
            self.shuffle_playlist_upcoming_seed(lookup, &landed)
        } else {
            0
        };
        Ok(SeedAdd {
            skipped,
            landed,
            shuffled,
            queue: json!({"items": self.player.queue_items()}),
            current_video_id: self.player.current_video_id(),
            err: None,
        })
    }

    /// Shuffle this playlist's upcoming seed rows among the slots they already
    /// occupy. Current, Previous, requests, and another playlist stay put.
    /// The seed book is empty after a restart, so the lookup is the membership.
    fn shuffle_playlist_upcoming_seed(&self, lookup: &ytm::PlaylistLookup, landed: &[String]) -> usize {
        let mut ids = self.seed.video_ids_for_playlist(&lookup.id);
        for id in landed {
            ids.insert(id.clone());
        }
        for track in &lookup.tracks {
            let id = track.video_id.trim().to_lowercase();
            if !id.is_empty() {
                ids.insert(id);
            }
        }
        self.player.shuffle_upcoming_seed(&ids, shuffle_in_place)
    }

    /// Book the rows that actually appeared, then put requests back in front of them.
    /// A reshuffle with nothing new still syncs the book to the rewritten order.
    fn finish_seed_add(&self, playlist_id: &str, add: &SeedAdd) -> Option<String> {
        if add.landed.is_empty() {
            if add.shuffled > 0 {
                self.seed.sync_from_queue(&add.queue, &add.current_video_id);
            }
            return add.err.clone();
        }
        self.seed.register_enqueue(playlist_id, &add.landed);
        self.seed.sync_from_queue(&add.queue, &add.current_video_id);
        add.err.clone()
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
            if let Ok(lookup) = ytm::lookup_playlist_by_id(&playlist.id) {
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

/// High is a Premium stream. A free or signed-out save or import stores Normal.
fn clamp_high_quality(parsed: &mut Value) {
    if ytplay::session::snapshot().premium != Some(true) {
        if let Some(obj) = parsed.as_object_mut() {
            if obj
                .get("audioQuality")
                .and_then(|v| v.as_str())
                .is_some_and(|s| s.eq_ignore_ascii_case("high"))
            {
                obj.insert("audioQuality".into(), json!("normal"));
            }
        }
    }
}

/// Control Panel Add / Play now. Chat and Streamer.bot omit it.
fn song_request_from_panel(query: &[(String, String)]) -> bool {
    let panel = query_get(query, "panel").unwrap_or("").trim();
    panel == "1" || panel.eq_ignore_ascii_case("true")
}

/// Seed Shuffle. Same `1` / `true` flag as `panel=` / `now=` on songrequest.
fn seed_enqueue_shuffle(query: &[(String, String)]) -> bool {
    let shuffle = query_get(query, "shuffle").unwrap_or("").trim();
    shuffle == "1" || shuffle.eq_ignore_ascii_case("true")
}

/// Fisher-Yates. `RandomState` is seeded from the OS, same as Twitch OAuth state.
fn shuffle_in_place<T>(items: &mut [T]) {
    if items.len() < 2 {
        return;
    }
    let hasher = RandomState::new();
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos();
    let mut n = hasher.hash_one(now);
    for i in (1..items.len()).rev() {
        n = hasher.hash_one(n);
        let j = (n as usize) % (i + 1);
        items.swap(i, j);
    }
}

/// Pasted watch URLs skip the unknown-duration line. Typed and Spotify hits do not.
fn song_request_requires_duration(youtube_url: bool) -> bool {
    !youtube_url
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

fn finish_request(dispatch: Dispatch, trace: Option<Value>) -> Dispatch {
    let Some(trace) = trace else {
        return dispatch;
    };
    match dispatch {
        Dispatch::Json(code, mut env) => {
            let mut data = env.data.take().unwrap_or_else(|| json!({}));
            if let Some(obj) = data.as_object_mut() {
                obj.insert("searchTrace".to_string(), trace);
            }
            env.data = Some(data);
            Dispatch::Json(code, env)
        }
        other => other,
    }
}

fn request_vars(requester: &str, query: &str, ping: bool) -> ChatVars {
    let mut vars = ChatVars {
        user: requester.trim().to_string(),
        query: query.to_string(),
        ..ChatVars::default()
    };
    if ping {
        vars.mention = config::chat_mention(requester);
    }
    vars
}

/// A failed continuation stays `next page failed: …`. Any other Spotify search
/// error is still the not-found line.
fn spotify_search_failure(
    cfg: &Config,
    err: &str,
    requester: &str,
    query: &str,
    ping: bool,
) -> String {
    if let Some(rest) = err.strip_prefix("next page failed:") {
        let mut vars = request_vars(requester, query, ping);
        vars.error = rest.trim().to_string();
        cfg.fill_chat("srNextPage", &vars)
    } else {
        cfg.fill_chat("srSpotifyMiss", &request_vars(requester, query, ping))
    }
}

fn search_fail_envelope(
    cfg: &Config,
    err: &str,
    requester: &str,
    query: &str,
    ping: bool,
) -> Envelope {
    if let Some(rest) = err.strip_prefix("next page failed:") {
        let mut vars = request_vars(requester, query, ping);
        vars.error = rest.trim().to_string();
        chat_fail(cfg, "srNextPage", vars, json!({}))
    } else {
        let mut vars = request_vars(requester, query, ping);
        vars.error = err.to_string();
        chat_fail(cfg, "srError", vars, json!({}))
    }
}

fn content_block_reply(
    block: &policy::ContentBlock,
    duration: i32,
    max_duration: i32,
) -> (&'static str, ChatVars) {
    match block {
        policy::ContentBlock::Blacklist(entry) => (
            "srBlacklist",
            ChatVars {
                entry: entry.clone(),
                duration: duration.to_string(),
                max_duration: max_duration.to_string(),
                ..ChatVars::default()
            },
        ),
        policy::ContentBlock::DurationUnknown => (
            "srDurationUnknown",
            ChatVars {
                duration: duration.to_string(),
                max_duration: max_duration.to_string(),
                ..ChatVars::default()
            },
        ),
        policy::ContentBlock::DurationTooLong {
            duration,
            max_duration,
        } => (
            "srDurationMax",
            ChatVars {
                duration: duration.to_string(),
                max_duration: max_duration.to_string(),
                ..ChatVars::default()
            },
        ),
    }
}

fn song_vars(artist: &str, title: &str, video_id: &str) -> ChatVars {
    ChatVars {
        song: config::request_song_label(artist, title, video_id),
        artist: artist.trim().to_string(),
        title: title.trim().to_string(),
        video_id: video_id.trim().to_string(),
        ..ChatVars::default()
    }
}

fn chat_fail(cfg: &Config, key: &str, vars: ChatVars, mut data: Value) -> Envelope {
    if !data.is_object() {
        data = json!({});
    }
    if let Some(obj) = data.as_object_mut() {
        obj.insert("chatKey".into(), json!(key));
    }
    Envelope::fail_data(cfg.fill_chat(key, &vars), data)
}

fn song_request_ok(
    cfg: &Config,
    video_id: &str,
    lookup: &SongLookup,
    items: &[Value],
    now: &Value,
    requester: &str,
    input: &str,
    ping: bool,
) -> Envelope {
    let mut env = ytm::build_song_request_response(video_id, &json!({}), lookup, None);
    let title = env
        .data
        .as_ref()
        .and_then(|d| d.get("title"))
        .and_then(|v| v.as_str())
        .unwrap_or(lookup.title.as_str());
    let artist = env
        .data
        .as_ref()
        .and_then(|d| d.get("artist"))
        .and_then(|v| v.as_str())
        .unwrap_or(lookup.artist.as_str());
    let mut vars = song_vars(artist, title, video_id);
    let base = request_vars(requester, input, ping);
    vars.user = base.user;
    vars.mention = base.mention;
    vars.query = base.query;
    let key = if let Some((pos, wait)) = request_place_parts(items, now, video_id) {
        vars.position = pos.to_string();
        vars.wait = config::format_chat_wait(wait);
        if let Some(data) = env.data.as_mut() {
            data["position"] = json!(pos);
            data["wait"] = json!(vars.wait.clone());
        }
        "srAdded"
    } else {
        "srAddedNoPlace"
    };
    env.message = Some(cfg.fill_chat(key, &vars));
    if let Some(data) = env.data.as_mut() {
        data["chatKey"] = json!(key);
    }
    env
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

fn overlay_json_with_seq(layout: &OverlayLayout, seq: u64) -> Value {
    let mut v = layout.to_json();
    v["seq"] = json!(seq);
    v
}

fn queue_cap_message(
    cfg: &Config,
    requester: &str,
    query: &str,
    counts: (usize, usize),
    ping: bool,
) -> Option<String> {
    if requester.trim().is_empty() {
        return None;
    }
    let (waiting, mine) = counts;
    if cfg.max_queue > 0 && waiting >= cfg.max_queue as usize {
        return Some(cfg.fill_chat("srQueueFull", &request_vars(requester, query, ping)));
    }
    if cfg.max_per_user > 0 && mine >= cfg.max_per_user as usize {
        let mut vars = request_vars(requester, query, ping);
        vars.max = cfg.max_per_user.to_string();
        return Some(cfg.fill_chat("srUserCap", &vars));
    }
    None
}

#[cfg(test)]
fn when_sentence(nick: &str, items: &[Value], now: &Value) -> String {
    when_filled(&Config::default(), nick, items, now, false)
}

fn when_filled(cfg: &Config, nick: &str, items: &[Value], now: &Value, ping: bool) -> String {
    let nick = nick.trim();
    let is_mine = |row: &Value| {
        row.get("requester")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .eq_ignore_ascii_case(nick)
    };
    let row_vars = |row: &Value| {
        let artist = row.get("artist").and_then(|v| v.as_str()).unwrap_or("");
        let title = row.get("title").and_then(|v| v.as_str()).unwrap_or("");
        let video_id = row.get("videoId").and_then(|v| v.as_str()).unwrap_or("");
        let mut vars = song_vars(artist, title, video_id);
        // when/wrongsong used song_label, which falls back to "that song".
        vars.song = ytplay::song_label(artist, title);
        vars.user = nick.to_string();
        if ping {
            vars.mention = config::chat_mention(nick);
        }
        vars
    };
    let cur = items
        .iter()
        .position(|row| row.get("kind").and_then(|k| k.as_str()) == Some("current"));
    let later = items
        .iter()
        .enumerate()
        .find(|(i, row)| cur.map(|c| *i > c).unwrap_or(true) && is_mine(row));
    if let Some((_, row)) = later {
        let id = row.get("videoId").and_then(|v| v.as_str()).unwrap_or("");
        let mut vars = row_vars(row);
        if let Some((pos, wait)) = request_place_parts(items, now, id) {
            vars.position = pos.to_string();
            vars.wait = config::format_chat_wait(wait);
            return cfg.fill_chat("whenWaiting", &vars);
        }
        return cfg.fill_chat("whenStill", &vars);
    }
    if let Some(c) = cur {
        if is_mine(&items[c]) {
            return cfg.fill_chat("whenPlaying", &row_vars(&items[c]));
        }
    }
    let mut vars = ChatVars {
        user: nick.to_string(),
        ..ChatVars::default()
    };
    if ping {
        vars.mention = config::chat_mention(nick);
    }
    cfg.fill_chat("noSongWaiting", &vars)
}

fn announce_track(app: &App, track: &ytplay::Track) {
    let Ok(cfg) = app.store.get() else {
        return;
    };
    if !cfg.announce_now_playing {
        return;
    }
    let mut vars = song_vars(&track.artist, &track.title, &track.video_id);
    vars.user = track.requester.trim().to_string();
    let key = if vars.user.is_empty() {
        "announce"
    } else {
        "announceRequested"
    };
    let _ = app.twitch.enqueue_send(&cfg.fill_chat(key, &vars));
}

fn request_place_parts(items: &[Value], now: &Value, video_id: &str) -> Option<(usize, i32)> {
    let want = video_id.trim();
    if want.is_empty() {
        return None;
    }
    let cur = items
        .iter()
        .position(|row| row.get("kind").and_then(|k| k.as_str()) == Some("current"))
        .unwrap_or(0);
    let tgt = items.iter().position(|row| {
        row.get("videoId")
            .and_then(|v| v.as_str())
            .is_some_and(|id| id.eq_ignore_ascii_case(want))
    })?;
    let pos = tgt.saturating_sub(cur) + 1;
    // First matching id can sit before current when the same song is already in the list.
    if tgt <= cur {
        return Some((1, 0));
    }
    let item_dur = |row: &Value| row.get("duration").and_then(|d| d.as_i64()).unwrap_or(0) as i32;
    let heard = now.get("position").and_then(|p| p.as_f64()).unwrap_or(0.0) as i32;
    let mut wait = (item_dur(&items[cur]) - heard).max(0);
    for row in &items[cur + 1..tgt] {
        wait += item_dur(row);
    }
    Some((pos, wait))
}

#[cfg(test)]
fn request_place_sentence(items: &[Value], now: &Value, video_id: &str) -> Option<String> {
    let (pos, wait) = request_place_parts(items, now, video_id)?;
    Some(format!(
        " #{pos} in queue ~{} until play.",
        config::format_chat_wait(wait)
    ))
}

fn duplicate_song(
    cfg: &Config,
    video_id: &str,
    lookup: &SongLookup,
    requester: &str,
    query: &str,
    ping: bool,
) -> Envelope {
    let mut vars = song_vars(&lookup.artist, &lookup.title, video_id);
    let base = request_vars(requester, query, ping);
    vars.user = base.user;
    vars.mention = base.mention;
    vars.query = base.query;
    let key = if !lookup.title.is_empty() && !lookup.artist.is_empty() {
        "srAlready"
    } else if !lookup.title.is_empty() {
        "srAlreadyTitle"
    } else {
        "srAlreadyBare"
    };
    let mut data = json!({"reason": "duplicate", "videoId": video_id, "chatKey": key});
    if !lookup.title.is_empty() {
        data["title"] = json!(lookup.title);
    }
    if !lookup.artist.is_empty() {
        data["artist"] = json!(lookup.artist);
    }
    Envelope::fail_data(cfg.fill_chat(key, &vars), data)
}

fn sse_chunk(writer: &mut dyn Write, data: &[u8]) -> io::Result<()> {
    write!(writer, "{:x}\r\n", data.len())?;
    writer.write_all(data)?;
    writer.write_all(b"\r\n")?;
    writer.flush()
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

/// `save=0` applies the speaker and leaves sqlite alone. Omitted still persists.
fn volume_save_skipped(query: &[(String, String)]) -> bool {
    query_get(query, "save").is_some_and(|s| s == "0")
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
        let n = v
            .get(*k)
            .and_then(|x| x.as_f64().or_else(|| x.as_i64().map(|i| i as f64)));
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

/// GET routes that change the stream. Streamer.bot keeps these with no Origin.
fn get_mutates(path: &str, query: &[(String, String)]) -> bool {
    let p = path.trim_end_matches('/');
    if matches!(
        p,
        "/cmd/jb/play"
            | "/cmd/jb/pause"
            | "/cmd/jb/next"
            | "/cmd/jb/previous"
            | "/cmd/jb/songrequest"
            | "/cmd/jb/commands/on"
            | "/cmd/jb/commands/off"
    ) {
        return true;
    }
    if !p.starts_with("/cmd/ytmd") {
        return false;
    }
    let mut method_u = ytm::resolve_upstream_method("GET", p);
    if method_u.eq_ignore_ascii_case("GET") {
        if let Some(m) = query_get(query, "_method") {
            if !m.is_empty() {
                method_u = m.to_ascii_uppercase();
            }
        }
    }
    !method_u.eq_ignore_ascii_case("GET")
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
        dir_slash_location, get_mutates, is_quiet_poll_get, note_queue_snapshot, oauth_html,
        origin_allowed, song_request_requires_duration,
        patch_queue_play_id, query_or_body_number, relative_seek_target, request_place_sentence,
        resolve_shown_index, search_limit, tag_from_location, version_newer, version_tag,
        volume_save_skipped, when_sentence, QueueFeed,
    };
    use serde_json::json;

    #[test]
    fn next_page_failure_reaches_spotify() {
        let cfg = crate::config::Config::default();
        assert_eq!(
            super::spotify_search_failure(
                &cfg,
                "next page failed: innertube player 500: no",
                "",
                "",
                false,
            ),
            "next page failed: innertube player 500: no"
        );
        assert_eq!(
            super::spotify_search_failure(&cfg, "innertube player 500: no", "", "", false),
            "sound wasn't found on YouTube Music"
        );
    }

    #[test]
    fn bad_video_keeps_the_link_preview() {
        let dispatch = super::finish_request(
            super::fail_link(
                super::BAD_VIDEO_MSG,
                "https://i.scdn.co/image/x",
                "Closer",
                "The Chainsmokers",
            ),
            Some(json!({"pass": "ugc"})),
        );
        let env = dispatch.envelope();
        assert_eq!(env.exit_code, 1);
        assert_eq!(env.message.as_deref(), Some(super::BAD_VIDEO_MSG));
        let data = env.data.expect("data");
        assert_eq!(data["linkTitle"], "Closer");
        assert_eq!(data["linkArtist"], "The Chainsmokers");
        assert_eq!(data["thumbnail"], "https://i.scdn.co/image/x");
        assert_eq!(data["searchTrace"]["pass"], "ugc");
    }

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
    fn volume_save_skipped_only_for_zero() {
        let skip = vec![("save".into(), "0".into())];
        let keep = vec![("volume".into(), "40".into())];
        let other = vec![("save".into(), "1".into())];
        assert!(volume_save_skipped(&skip));
        assert!(!volume_save_skipped(&keep));
        assert!(!volume_save_skipped(&other));
    }

    #[test]
    fn volume_drag_skips_sqlite_until_settle() {
        use crate::config::Store;
        use crate::server::App;

        let dir = std::env::temp_dir().join(format!(
            "jb2-vol-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .expect("clock")
                .as_nanos()
        ));
        std::fs::create_dir_all(&dir).expect("dir");
        let store = Store::new(dir.join("jb2.sqlite")).expect("store");
        let app = App::new(store, std::path::PathBuf::from("webroot"));
        let skip = vec![
            ("volume".to_string(), "37".to_string()),
            ("save".to_string(), "0".to_string()),
        ];
        let preview = app.handle_internal_cmd("POST", "/api/v1/volume", &skip, b"");
        assert_eq!(preview.exit_code, 0);
        assert_eq!(
            preview
                .data
                .as_ref()
                .and_then(|d| d.get("volume"))
                .and_then(|v| v.as_i64()),
            Some(37)
        );
        assert_eq!(app.store.get().expect("cfg").internal_volume, 100);
        let settle = vec![("volume".to_string(), "37".to_string())];
        let saved = app.handle_internal_cmd("POST", "/api/v1/volume", &settle, b"");
        assert_eq!(saved.exit_code, 0);
        assert_eq!(app.store.get().expect("cfg").internal_volume, 37);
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
    fn clear_queue_publishes_an_empty_list() {
        use crate::config::Store;
        use crate::server::App;
        use crate::ytplay::Track;
        use std::path::PathBuf;
        use std::time::{Duration, Instant};

        let dir = std::env::temp_dir().join(format!(
            "jb2-clear-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .expect("clock")
                .as_nanos()
        ));
        std::fs::create_dir_all(&dir).expect("dir");
        let store = Store::new(dir.join("jb2.sqlite")).expect("store");
        let app = App::new(store, PathBuf::from("webroot"));
        // now=false leaves the index unset, so prepare does not open YouTube.
        app.player
            .enqueue(Track::from_ids("aa", "A", "AA", 30), false)
            .expect("enqueue");
        assert_eq!(app.queue_feed.lock().expect("feed").rev, 1);
        let rx = app.events.subscribe().expect("events");
        let env = app.handle_internal_cmd("DELETE", "/api/v1/queue", &[], b"");
        assert_eq!(env.exit_code, 0);
        let data = env.data.expect("snapshot");
        assert_eq!(data["rev"], 2);
        assert_eq!(data["status"], "idle");
        assert_eq!(data["items"].as_array().expect("items").len(), 0);
        {
            let feed = app.queue_feed.lock().expect("feed");
            assert_eq!(feed.rev, 2);
            assert!(feed.body.as_ref().unwrap()["items"]
                .as_array()
                .unwrap()
                .is_empty());
        }
        assert!(app.player.queue_ids().is_empty());
        let mut saw_empty = false;
        let deadline = Instant::now() + Duration::from_secs(1);
        while Instant::now() < deadline {
            match rx.recv_timeout(Duration::from_millis(50)) {
                Ok(frame) => {
                    if frame.contains("event: queue") && frame.contains("\"items\":[]") {
                        saw_empty = true;
                        break;
                    }
                }
                Err(_) => break,
            }
        }
        assert!(saw_empty, "empty queue event");
    }

    #[test]
    fn queue_read_keeps_the_list_after_skip_delete_move() {
        use crate::config::Store;
        use crate::server::App;
        use std::path::PathBuf;
        use std::thread;

        let dir = std::env::temp_dir().join(format!(
            "jb2-queue-lock-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .expect("clock")
                .as_nanos()
        ));
        std::fs::create_dir_all(&dir).expect("dir");
        let store = Store::new(dir.join("jb2.sqlite")).expect("store");
        let app = App::new(store, PathBuf::from("webroot"));
        app.player
            .restore_queue(
                r#"{"index":0,"paused":true,"items":[{"videoId":"aa","title":"A","artist":"AA","duration":30,"kind":"seed","requester":""},{"videoId":"bb","title":"B","artist":"BB","duration":40,"kind":"seed","requester":""},{"videoId":"cc","title":"C","artist":"CC","duration":50,"kind":"seed","requester":""}]}"#,
            )
            .expect("restore");
        let reader = app.clone();
        let reads = thread::spawn(move || {
            for _ in 0..40 {
                let _ = reader.admin_queue();
            }
        });
        let moved = app.handle_internal_cmd(
            "PATCH",
            "/api/v1/queue/1",
            &[],
            br#"{"toIndex":2,"videoId":"bb","toVideoId":"cc"}"#,
        );
        assert_eq!(moved.exit_code, 0);
        let deleted = app.handle_internal_cmd(
            "DELETE",
            "/api/v1/queue/2",
            &[],
            br#"{"videoId":"cc"}"#,
        );
        assert_eq!(deleted.exit_code, 0);
        // Drop the leftover upcoming row so Next pauses instead of opening YouTube.
        let leftover = app.player.queue_ids();
        if leftover.len() > 1 {
            let id = leftover.last().cloned().unwrap_or_default();
            let body = format!(r#"{{"videoId":"{id}"}}"#);
            let gone = app.handle_internal_cmd(
                "DELETE",
                &format!("/api/v1/queue/{}", leftover.len() - 1),
                &[],
                body.as_bytes(),
            );
            assert_eq!(gone.exit_code, 0);
        }
        assert_eq!(app.skip_player("/api/v1/next").envelope().exit_code, 0);
        reads.join().expect("reads");
        let _ = app.admin_queue();
        let live: Vec<String> = app.player.queue_ids();
        let feed = app.queue_feed.lock().expect("feed");
        let published: Vec<String> = feed.body.as_ref().unwrap()["items"]
            .as_array()
            .unwrap()
            .iter()
            .filter_map(|row| row.get("videoId").and_then(|v| v.as_str()).map(str::to_string))
            .collect();
        assert_eq!(published, live);
    }

    #[test]
    fn seed_add_bumps_queue_rev_once() {
        use crate::config::Store;
        use crate::server::App;
        use crate::ytm::{PlaylistLookup, TrackLookup};
        use crate::ytplay::Track;
        use std::path::PathBuf;

        let dir = std::env::temp_dir().join(format!(
            "jb2-queue-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .expect("clock")
                .as_nanos()
        ));
        std::fs::create_dir_all(&dir).expect("dir");
        let store = Store::new(dir.join("jb2.sqlite")).expect("store");
        let app = App::new(store, PathBuf::from("webroot"));
        // A current row keeps this add from starting playback, which would open YouTube.
        app.player
            .restore_queue(
                r#"{"index":0,"items":[{"videoId":"have","title":"Have","artist":"H","duration":30,"kind":"seed","requester":""}]}"#,
            )
            .expect("restore");
        let lookup = PlaylistLookup {
            id: "PL".into(),
            name: "Seed".into(),
            tracks: vec![
                TrackLookup {
                    video_id: "aa".into(),
                    title: "A".into(),
                    artist: "AA".into(),
                    duration: 30,
                },
                TrackLookup {
                    video_id: "bb".into(),
                    title: "B".into(),
                    artist: "BB".into(),
                    duration: 40,
                },
                TrackLookup {
                    video_id: "cc".into(),
                    title: "C".into(),
                    artist: "CC".into(),
                    duration: 50,
                },
            ],
        };
        let cfg = app.store.get().expect("cfg");
        let add = app.enqueue_seed_tracks(&cfg, &lookup, false).expect("seed");
        assert_eq!(
            add.landed,
            ["aa".to_string(), "bb".to_string(), "cc".to_string()]
        );
        {
            let feed = app.queue_feed.lock().expect("feed");
            assert_eq!(feed.rev, 1);
            let ids: Vec<&str> = feed.body.as_ref().unwrap()["items"]
                .as_array()
                .unwrap()
                .iter()
                .filter_map(|row| row.get("videoId").and_then(|v| v.as_str()))
                .collect();
            assert_eq!(ids, ["have", "aa", "bb", "cc"]);
        }
        app.player
            .enqueue(Track::from_ids("dd", "D", "DD", 20), false)
            .expect("one");
        assert_eq!(app.queue_feed.lock().expect("feed").rev, 2);
    }

    #[test]
    fn seed_shuffle_reorders_upcoming_seed() {
        use crate::config::Store;
        use crate::server::App;
        use crate::ytm::{PlaylistLookup, TrackLookup};
        use std::collections::HashSet;
        use std::path::PathBuf;

        let dir = std::env::temp_dir().join(format!(
            "jb2-seed-shuffle-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .expect("clock")
                .as_nanos()
        ));
        std::fs::create_dir_all(&dir).expect("dir");
        let store = Store::new(dir.join("jb2.sqlite")).expect("store");
        let app = App::new(store, PathBuf::from("webroot"));
        // Current seed plus a request. Shuffle must leave both where they are.
        app.player
            .restore_queue(
                r#"{"index":0,"items":[{"videoId":"have","title":"Have","artist":"H","duration":30,"kind":"seed","requester":""},{"videoId":"req","title":"Req","artist":"R","duration":30,"kind":"request","requester":"Ann"}]}"#,
            )
            .expect("restore");
        let lookup = PlaylistLookup {
            id: "PL".into(),
            name: "Seed".into(),
            tracks: vec![
                TrackLookup {
                    video_id: "aa".into(),
                    title: "A".into(),
                    artist: "AA".into(),
                    duration: 30,
                },
                TrackLookup {
                    video_id: "bb".into(),
                    title: "B".into(),
                    artist: "BB".into(),
                    duration: 40,
                },
                TrackLookup {
                    video_id: "cc".into(),
                    title: "C".into(),
                    artist: "CC".into(),
                    duration: 50,
                },
                TrackLookup {
                    video_id: "dd".into(),
                    title: "D".into(),
                    artist: "DD".into(),
                    duration: 60,
                },
                TrackLookup {
                    video_id: "ee".into(),
                    title: "E".into(),
                    artist: "EE".into(),
                    duration: 70,
                },
            ],
        };
        let cfg = app.store.get().expect("cfg");
        let add = app
            .enqueue_seed_tracks(&cfg, &lookup, true)
            .expect("shuffle");
        app.finish_seed_add(&lookup.id, &add);
        let mut landed = add.landed.clone();
        landed.sort();
        assert_eq!(landed, ["aa", "bb", "cc", "dd", "ee"]);
        assert_eq!(add.shuffled, 5);
        let ids = |app: &App| -> Vec<String> {
            app.player
                .queue_items()
                .iter()
                .filter_map(|row| row.get("videoId").and_then(|v| v.as_str()).map(str::to_string))
                .collect()
        };
        let first = ids(&app);
        assert_eq!(&first[..2], ["have", "req"]);
        let mut first_seed: Vec<String> = first[2..].to_vec();
        first_seed.sort();
        assert_eq!(first_seed, ["aa", "bb", "cc", "dd", "ee"]);
        assert_eq!(app.queue_feed.lock().expect("feed").rev, 1);

        let mut changed = false;
        for _ in 0..12 {
            let again = app
                .enqueue_seed_tracks(&cfg, &lookup, true)
                .expect("reshuffle");
            app.finish_seed_add(&lookup.id, &again);
            assert!(again.landed.is_empty());
            assert_eq!(again.shuffled, 5);
            let next = ids(&app);
            assert_eq!(&next[..2], ["have", "req"]);
            let next_set: HashSet<_> = next[2..].iter().cloned().collect();
            assert_eq!(
                next_set,
                ["aa", "bb", "cc", "dd", "ee"]
                    .into_iter()
                    .map(str::to_string)
                    .collect()
            );
            if next[2..] != first[2..] {
                changed = true;
                break;
            }
        }
        assert!(changed, "a second Shuffle should be able to change order");
        let rev_after = app.queue_feed.lock().expect("feed").rev;
        let again = app
            .enqueue_seed_tracks(&cfg, &lookup, true)
            .expect("reshuffle rev");
        app.finish_seed_add(&lookup.id, &again);
        assert!(again.landed.is_empty());
        assert_eq!(app.queue_feed.lock().expect("feed").rev, rev_after + 1);

        // Later Add fills only what is missing and leaves the shuffled rows.
        let before_add = ids(&app);
        let mut more = lookup.clone();
        more.tracks.push(TrackLookup {
            video_id: "ff".into(),
            title: "F".into(),
            artist: "FF".into(),
            duration: 80,
        });
        let filled = app
            .enqueue_seed_tracks(&cfg, &more, false)
            .expect("add missing");
        assert_eq!(filled.landed, ["ff".to_string()]);
        let after_add = ids(&app);
        assert_eq!(&after_add[..before_add.len()], before_add.as_slice());
        assert_eq!(after_add.last().map(String::as_str), Some("ff"));
    }

    #[test]
    fn seed_shuffle_after_restart_uses_the_lookup() {
        use crate::config::Store;
        use crate::server::App;
        use crate::ytm::{PlaylistLookup, TrackLookup};
        use std::path::PathBuf;

        let dir = std::env::temp_dir().join(format!(
            "jb2-seed-restart-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .expect("clock")
                .as_nanos()
        ));
        std::fs::create_dir_all(&dir).expect("dir");
        let store = Store::new(dir.join("jb2.sqlite")).expect("store");
        let app = App::new(store, PathBuf::from("webroot"));
        // Queue restored, seed book empty. `bb` is a request of a playlist track.
        app.player
            .restore_queue(
                r#"{"index":0,"items":[{"videoId":"have","title":"Have","artist":"H","duration":30,"kind":"seed","requester":""},{"videoId":"bb","title":"B","artist":"BB","duration":40,"kind":"request","requester":"Ann"},{"videoId":"aa","title":"A","artist":"AA","duration":30,"kind":"seed","requester":""},{"videoId":"cc","title":"C","artist":"CC","duration":50,"kind":"seed","requester":""},{"videoId":"dd","title":"D","artist":"DD","duration":60,"kind":"seed","requester":""}]}"#,
            )
            .expect("restore");
        let lookup = PlaylistLookup {
            id: "PL".into(),
            name: "Seed".into(),
            tracks: ["aa", "bb", "cc", "dd"]
                .into_iter()
                .map(|id| TrackLookup {
                    video_id: id.into(),
                    title: id.into(),
                    artist: id.into(),
                    duration: 30,
                })
                .collect(),
        };
        let cfg = app.store.get().expect("cfg");
        let add = app
            .enqueue_seed_tracks(&cfg, &lookup, true)
            .expect("shuffle");
        assert!(add.landed.is_empty());
        assert_eq!(add.shuffled, 3);
        let ids: Vec<String> = app
            .player
            .queue_items()
            .iter()
            .filter_map(|row| row.get("videoId").and_then(|v| v.as_str()).map(str::to_string))
            .collect();
        assert_eq!(&ids[..2], ["have", "bb"]);
        let mut seed = ids[2..].to_vec();
        seed.sort();
        assert_eq!(seed, ["aa", "cc", "dd"]);
    }

    #[test]
    fn seed_skips_a_banned_video_id() {
        use crate::config::Store;
        use crate::server::App;
        use crate::ytm::{PlaylistLookup, TrackLookup};
        use std::path::PathBuf;

        let dir = std::env::temp_dir().join(format!(
            "jb2-seed-ban-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .expect("clock")
                .as_nanos()
        ));
        std::fs::create_dir_all(&dir).expect("dir");
        let store = Store::new(dir.join("jb2.sqlite")).expect("store");
        let app = App::new(store, PathBuf::from("webroot"));
        app.player
            .restore_queue(
                r#"{"index":0,"items":[{"videoId":"have","title":"Have","artist":"H","duration":30,"kind":"seed","requester":""}]}"#,
            )
            .expect("restore");
        let lookup = PlaylistLookup {
            id: "PL".into(),
            name: "Seed".into(),
            tracks: vec![
                TrackLookup {
                    video_id: "banned1".into(),
                    title: "Nope".into(),
                    artist: "X".into(),
                    duration: 30,
                },
                TrackLookup {
                    video_id: "keep2".into(),
                    title: "Yes".into(),
                    artist: "Y".into(),
                    duration: 40,
                },
            ],
        };
        let mut cfg = app.store.get().expect("cfg");
        cfg.banned_video_ids = vec!["banned1".into()];
        let add = app.enqueue_seed_tracks(&cfg, &lookup, false).expect("seed");
        assert_eq!(add.landed, ["keep2".to_string()]);
        assert_eq!(add.skipped, 1);
        let ids: Vec<String> = app
            .player
            .queue_items()
            .iter()
            .filter_map(|row| row.get("videoId").and_then(|v| v.as_str()).map(str::to_string))
            .collect();
        assert_eq!(ids, ["have".to_string(), "keep2".to_string()]);
    }

    #[test]
    fn patched_sr_added_template_is_the_request_reply() {
        let mut cfg = crate::config::Config::default();
        cfg.chat_messages.insert(
            "srAdded".into(),
            "queued {song} #{position} ~{wait}".into(),
        );
        let lookup = crate::ytm::SongLookup {
            title: "Title".into(),
            artist: "Artist".into(),
            duration: 213,
        };
        let items = vec![
            json!({"videoId": "cur", "kind": "current", "duration": 180}),
            json!({"videoId": "mid", "kind": "next", "duration": 120}),
            json!({"videoId": "new", "kind": "next", "duration": 213}),
        ];
        let now = json!({"position": 40.0});
        let env = super::song_request_ok(
            &cfg, "new", &lookup, &items, &now, "Ann", "artist title", false,
        );
        assert_eq!(
            env.message.as_deref(),
            Some("queued Artist - Title #3 ~4:20")
        );
        assert_eq!(env.data.as_ref().unwrap()["chatKey"], "srAdded");
        cfg.chat_messages
            .insert("srAdded".into(), "{mention}{query}".into());
        let pinged = super::song_request_ok(
            &cfg, "new", &lookup, &items, &now, "Ann", "artist title", true,
        );
        assert_eq!(pinged.message.as_deref(), Some("@Ann artist title"));
        let quiet = super::song_request_ok(
            &cfg, "new", &lookup, &items, &now, "Ann", "artist title", false,
        );
        assert_eq!(quiet.message.as_deref(), Some("artist title"));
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
    fn request_place_uses_integer_duration() {
        let items = vec![
            json!({"videoId": "cur", "kind": "current", "duration": 180}),
            json!({"videoId": "mid", "kind": "next", "duration": 120}),
            json!({"videoId": "new", "kind": "next", "duration": 213}),
        ];
        let now = json!({"position": 40.0});
        assert_eq!(
            request_place_sentence(&items, &now, "new").as_deref(),
            Some(" #3 in queue ~4:20 until play.")
        );
        let mine = vec![
            json!({"videoId": "cur", "kind": "current", "title": "Now", "artist": "A", "requester": "Ann", "duration": 180}),
            json!({"videoId": "mid", "kind": "next", "title": "Mid", "artist": "B", "requester": "Bob", "duration": 120}),
            json!({"videoId": "new", "kind": "next", "title": "Later", "artist": "C", "requester": "Ann", "duration": 213}),
        ];
        assert_eq!(
            when_sentence("Ann", &mine, &now),
            "#3 in queue ~4:20 until play. C - Later"
        );
        assert_eq!(
            when_sentence("Bob", &mine, &now),
            "#2 in queue ~2:20 until play. B - Mid"
        );
        let playing = vec![
            json!({"videoId": "cur", "kind": "current", "title": "Now", "artist": "A", "requester": "Ann", "duration": 180}),
        ];
        assert_eq!(
            when_sentence("Ann", &playing, &now),
            "your song is playing now: A - Now."
        );
        assert_eq!(
            when_sentence("Bob", &playing, &now),
            "you have no song waiting."
        );
        let replay = vec![
            json!({"videoId": "old", "kind": "played", "duration": 90}),
            json!({"videoId": "cur", "kind": "current", "duration": 180}),
        ];
        assert_eq!(
            request_place_sentence(&replay, &now, "old").as_deref(),
            Some(" #1 in queue ~0:00 until play.")
        );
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
    fn import_applies_audio_quality_like_save() {
        use crate::config::Store;
        use crate::server::App;
        use std::path::PathBuf;

        let dir = std::env::temp_dir().join(format!(
            "jb2-import-quality-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .expect("clock")
                .as_nanos()
        ));
        std::fs::create_dir_all(&dir).expect("dir");
        let store = Store::new(dir.join("jb2.sqlite")).expect("store");
        let app = App::new(store, PathBuf::from("webroot"));
        app.player.set_audio_quality("low");
        let body = br#"{"blacklist":["Rick Astley"],"audioQuality":"high","speakerDevice":""}"#;
        let env = match app.config_import(body) {
            crate::server::Dispatch::Json(_, env) => env,
            _ => panic!("import json"),
        };
        assert_eq!(env.exit_code, 0, "{:?}", env.message);
        let saved = app.store.get().expect("saved");
        assert_eq!(saved.audio_quality, "normal");
        assert_eq!(app.player.stored_audio_quality(), "normal");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn typed_search_requires_a_duration() {
        assert!(song_request_requires_duration(false));
        assert!(!song_request_requires_duration(true));
        let cfg = crate::config::Config {
            max_duration: 600,
            ..crate::config::Config::default()
        };
        assert!(matches!(
            crate::policy::content_block(&cfg, 0, true, &["Safe Title"]),
            Some(crate::policy::ContentBlock::DurationUnknown)
        ));
        assert!(crate::policy::content_block(&cfg, 0, false, &["Safe Title"]).is_none());
    }

    #[test]
    fn mutating_gets_are_the_stream_writes() {
        let none: [(String, String); 0] = [];
        assert!(get_mutates("/cmd/jb/next", &none));
        assert!(get_mutates("/cmd/jb/songrequest", &none));
        assert!(get_mutates("/cmd/jb/commands/on", &none));
        assert!(get_mutates("/cmd/ytmd/play", &none));
        assert!(get_mutates("/cmd/ytmd/volume", &none));
        assert!(get_mutates("/cmd/ytmd/play/post", &none));
        assert!(!get_mutates("/health", &none));
        assert!(!get_mutates("/cmd/jb/songinfo", &none));
        assert!(!get_mutates("/cmd/jb/search", &none));
        assert!(!get_mutates("/cmd/ytmd/song/get", &none));
        assert!(!get_mutates("/cmd/ytmd/queue", &none));
        assert!(!get_mutates("/api/queue", &none));
        let post = [("_method".to_string(), "POST".to_string())];
        assert!(get_mutates("/cmd/ytmd/song", &post));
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
        use std::io::{Read, Write};
        use std::net::{TcpListener, TcpStream};
        use std::path::PathBuf;
        use std::thread;
        use std::time::Duration;
        use tiny_http::Server;

        let dir = std::env::temp_dir().join(format!("jb2-sse-{}", std::process::id()));
        let _ = std::fs::create_dir_all(&dir);
        let store = Store::new(dir.join("jb2.sqlite")).expect("store");
        let app = App::new(store, PathBuf::from("webroot"));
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

    #[test]
    fn mutating_get_blocks_cross_site() {
        use crate::config::Store;
        use crate::server::App;
        use std::io::{Read, Write};
        use std::net::{TcpListener, TcpStream};
        use std::path::PathBuf;
        use std::thread;
        use std::time::Duration;
        use tiny_http::Server;

        fn status(addr: std::net::SocketAddr, req: &str) -> (u16, String) {
            let mut stream = TcpStream::connect(addr).expect("connect");
            stream
                .set_read_timeout(Some(Duration::from_secs(2)))
                .unwrap();
            stream.write_all(req.as_bytes()).unwrap();
            let mut body = Vec::new();
            stream.read_to_end(&mut body).expect("body");
            let text = String::from_utf8_lossy(&body).into_owned();
            let code = text
                .split_whitespace()
                .nth(1)
                .and_then(|s| s.parse().ok())
                .unwrap_or(0);
            (code, text)
        }

        let dir = std::env::temp_dir().join(format!("jb2-origin-{}", std::process::id()));
        let _ = std::fs::create_dir_all(&dir);
        let store = Store::new(dir.join("jb2.sqlite")).expect("store");
        let app = App::new(store, PathBuf::from("webroot"));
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

        let host = format!("{addr}");
        let (ok, _) = status(
            addr,
            &format!(
                "GET /cmd/jb/commands/on HTTP/1.1\r\nHost: {host}\r\nConnection: close\r\n\r\n"
            ),
        );
        assert_eq!(ok, 200, "Streamer.bot GET with no Origin still runs");

        let (foreign, body) = status(
            addr,
            &format!(
                "GET /cmd/jb/commands/on HTTP/1.1\r\nHost: {host}\r\nOrigin: https://evil.example\r\nConnection: close\r\n\r\n"
            ),
        );
        assert_eq!(foreign, 403, "{body}");

        let (fetch, body) = status(
            addr,
            &format!(
                "GET /cmd/jb/next HTTP/1.1\r\nHost: {host}\r\nSec-Fetch-Site: cross-site\r\nConnection: close\r\n\r\n"
            ),
        );
        assert_eq!(fetch, 403, "{body}");

        let (read, _) = status(
            addr,
            &format!(
                "GET /health HTTP/1.1\r\nHost: {host}\r\nOrigin: https://evil.example\r\nConnection: close\r\n\r\n"
            ),
        );
        assert_eq!(read, 200, "read-only GET stays open");
    }
}
