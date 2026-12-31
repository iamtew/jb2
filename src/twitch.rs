use crate::config::{self, ChatVars, Config, Store};
use crate::envelope::Envelope;
use crate::events::EventBus;
use crate::server::App;
use native_tls::TlsConnector;
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::collections::hash_map::RandomState;
use std::collections::{HashMap, VecDeque};
use std::hash::BuildHasher;
use std::io::{Read, Write};
use std::net::{TcpStream, ToSocketAddrs};
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use url::Url;

const CHAT_CAP: usize = 200;
const HISTORY_CAP: usize = 50;
/// ponytail: ring of Twitch `id` tags so a duplicate PRIVMSG cannot run a command twice.
const SEEN_PRIVMSG_CAP: usize = 64;
const MAX_PRIVMSG: usize = 500;
/// 32 waiting in total. Outbound IRC uses the same 32.
const MAX_CMD_JOBS: usize = 32;
/// One viewer may have 4 commands waiting. A fifth is dropped.
const MAX_CMD_PER_VIEWER: usize = 4;
const OAUTH_SCOPES: &str = "chat:read chat:edit";
/// Public Twitch app Client ID (not a secret). Console must list localhost callback URLs.
const TWITCH_CLIENT_ID: &str = "lax4082xr34poez274g2dzmabbwlg8";
const TOKEN_SKEW_SECS: i64 = 120;
/// Wait between retries after a token or repeated IRC auth failure, so a bad login
/// cannot hammer id.twitch.tv / irc.chat.twitch.tv.
const AUTH_BACKOFF_SECS: u64 = 30;
/// Wait between retries after a network / server-closed error.
const RECONNECT_SECS: u64 = 10;
pub const LOGIN_EXPIRED: &str = "Twitch login expired; log in again";

pub struct Hub {
    inner: Mutex<Inner>,
    jobs_cv: Condvar,
    events: EventBus,
}

struct Inner {
    wanted: bool,
    connected: bool,
    /// Bumped by Remove login so a refresh already in flight cannot write the token back.
    login_epoch: u64,
    generation: u64,
    channel: String,
    nick: String,
    /// Twitch `display-name` for the bot, from USERSTATE. Empty until IRC tags arrive.
    display_nick: String,
    /// Helix `/users` login (lowercase). Independent of IRC.
    profile_login: String,
    /// Helix `display_name`. Independent of IRC.
    profile_display: String,
    /// Helix `profile_image_url` (https). Empty until fetched.
    photo: String,
    /// True after a Helix attempt so `/api/twitch` polls do not hammer.
    profile_tried: bool,
    /// Tokens exist. IRC events must not drop the session card to signed-out.
    signed_in: bool,
    last_error: String,
    next_id: u64,
    chat: VecDeque<ChatLine>,
    history: VecDeque<CmdHistory>,
    outbound: VecDeque<String>,
    /// Waiting commands, keyed by ASCII-lowercased display nick.
    jobs: HashMap<String, VecDeque<CmdJob>>,
    /// Viewers with a waiting command, in round-robin order.
    ready: VecDeque<String>,
    last_gcd: HashMap<String, Instant>,
    last_ucd: HashMap<(String, String), Instant>,
    seen_privmsg: VecDeque<String>,
    /// Last accepted chat command; used to drop Twitch delivering the same PRIVMSG twice.
    last_cmd: Option<(String, String, String, Instant)>,
    /// Last PRIVMSG that actually went out. Drops a second identical send/echo.
    last_privmsg: Option<(String, Instant)>,
    /// (state, redirect_uri, pkce verifier)
    oauth_state: Option<(String, String, String)>,
}

struct CmdJob {
    id: String,
    args: String,
    nick: String,
    staff: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum CmdEnqueue {
    Accepted,
    /// Per-viewer 4 or total 32. Chat hears `cmdBusy`.
    Busy,
    /// Commands off, duplicate, or cooldown. No chat reply.
    Ignored,
}

fn waiting_jobs(s: &Inner) -> usize {
    s.jobs.values().map(|q| q.len()).sum()
}

fn pop_next_job(s: &mut Inner) -> Option<CmdJob> {
    // None means no waiting job. A missing or empty viewer list is skipped so
    // one stale ready key cannot hide the viewers behind it.
    while let Some(key) = s.ready.pop_front() {
        let Some(queue) = s.jobs.get_mut(&key) else {
            continue;
        };
        let Some(job) = queue.pop_front() else {
            s.jobs.remove(&key);
            continue;
        };
        if queue.is_empty() {
            s.jobs.remove(&key);
        } else {
            s.ready.push_back(key);
        }
        return Some(job);
    }
    None
}

struct CmdHistory {
    id: u64,
    ts: u64,
    nick: String,
    cmd: String,
    args: String,
    reply: String,
    ok: bool,
    preview: Option<Value>,
    /// Free-text search decision. Absent for a pasted watch URL and for other commands.
    trace: Option<Value>,
}

#[derive(Clone)]
struct ChatLine {
    id: u64,
    ts: u64,
    nick: String,
    text: String,
    /// Twitch IRCv3 `color` tag (`#RRGGBB`), empty if unset or invalid.
    color: String,
}

fn stop_irc(s: &mut Inner) {
    s.wanted = false;
    s.connected = false;
    s.outbound.clear();
    s.jobs.clear();
    s.ready.clear();
    s.generation = s.generation.wrapping_add(1);
}

impl Hub {
    pub fn with_events(events: EventBus) -> Self {
        Self {
            inner: Mutex::new(Inner {
                wanted: false,
                connected: false,
                login_epoch: 0,
                generation: 0,
                channel: String::new(),
                nick: String::new(),
                display_nick: String::new(),
                profile_login: String::new(),
                profile_display: String::new(),
                photo: String::new(),
                profile_tried: false,
                signed_in: false,
                last_error: String::new(),
                next_id: 1,
                chat: VecDeque::new(),
                history: VecDeque::new(),
                outbound: VecDeque::new(),
                jobs: HashMap::new(),
                ready: VecDeque::new(),
                last_gcd: HashMap::new(),
                last_ucd: HashMap::new(),
                seen_privmsg: VecDeque::new(),
                last_cmd: None,
                last_privmsg: None,
                oauth_state: None,
            }),
            jobs_cv: Condvar::new(),
            events,
        }
    }

    pub fn connect(&self) {
        {
            let mut s = self.inner.lock().expect("twitch");
            s.wanted = true;
            s.last_error.clear();
            s.generation = s.generation.wrapping_add(1);
        }
        self.emit_twitch();
    }

    pub fn disconnect(&self) {
        {
            let mut s = self.inner.lock().expect("twitch");
            stop_irc(&mut s);
        }
        self.emit_twitch();
    }

    /// Drop IRC and invalidate in-flight token writes. Does not emit; the caller
    /// emits after the stored login is cleared.
    pub fn begin_forget(&self) {
        let mut s = self.inner.lock().expect("twitch");
        s.login_epoch = s.login_epoch.wrapping_add(1);
        stop_irc(&mut s);
        s.channel.clear();
        s.nick.clear();
        s.display_nick.clear();
        s.profile_login.clear();
        s.profile_display.clear();
        s.photo.clear();
        s.profile_tried = false;
        s.signed_in = false;
        s.last_error.clear();
    }

    pub fn login_epoch(&self) -> u64 {
        self.inner.lock().expect("twitch").login_epoch
    }

    /// Drop the live IRC socket so the worker re-reads config.
    pub fn bump_if_wanted(&self) {
        let emit = {
            let mut s = self.inner.lock().expect("twitch");
            if s.wanted {
                s.generation = s.generation.wrapping_add(1);
                true
            } else {
                false
            }
        };
        if emit {
            self.emit_twitch();
        }
    }

    pub fn set_wanted(&self, wanted: bool) {
        self.inner.lock().expect("twitch").wanted = wanted;
    }

    fn wanted(&self) -> bool {
        self.inner.lock().expect("twitch").wanted
    }

    fn generation(&self) -> u64 {
        self.inner.lock().expect("twitch").generation
    }

    fn set_session(&self, connected: bool, channel: &str, nick: &str) {
        let changed = {
            let mut s = self.inner.lock().expect("twitch");
            let clear_err = connected && !s.last_error.is_empty();
            let changed =
                s.connected != connected || s.channel != channel || s.nick != nick || clear_err;
            s.connected = connected;
            s.channel = channel.to_string();
            s.nick = nick.to_string();
            if connected {
                s.last_error.clear();
            } else {
                s.display_nick.clear();
            }
            changed
        };
        if changed {
            self.emit_twitch();
        }
    }

    fn set_display_nick(&self, name: &str) {
        let name = name.trim();
        if name.is_empty() {
            return;
        }
        let changed = {
            let mut s = self.inner.lock().expect("twitch");
            if s.display_nick == name {
                false
            } else {
                s.display_nick = name.to_string();
                true
            }
        };
        if changed {
            self.emit_twitch();
        }
    }

    fn echo_nick(&self, fallback: &str) -> String {
        let s = self.inner.lock().expect("twitch");
        if s.display_nick.is_empty() {
            fallback.to_string()
        } else {
            s.display_nick.clone()
        }
    }

    /// True if this Twitch `id` was already handled.
    fn already_saw_privmsg(&self, id: &str) -> bool {
        if id.is_empty() {
            return false;
        }
        let mut s = self.inner.lock().expect("twitch");
        if s.seen_privmsg.iter().any(|x| x == id) {
            return true;
        }
        s.seen_privmsg.push_back(id.to_string());
        while s.seen_privmsg.len() > SEEN_PRIVMSG_CAP {
            s.seen_privmsg.pop_front();
        }
        false
    }

    fn session_nick(s: &Inner) -> &str {
        if s.display_nick.is_empty() {
            &s.nick
        } else {
            &s.display_nick
        }
    }

    fn set_error(&self, err: &str) {
        let changed = {
            let mut s = self.inner.lock().expect("twitch");
            let changed = s.connected || s.last_error != err;
            s.connected = false;
            s.last_error = err.to_string();
            changed
        };
        if changed {
            self.emit_twitch();
        }
    }

    fn push_chat(&self, nick: &str, text: &str, color: &str) {
        {
            let mut s = self.inner.lock().expect("twitch");
            let id = s.next_id;
            s.next_id = s.next_id.saturating_add(1);
            s.chat.push_back(ChatLine {
                id,
                ts: now_ms(),
                nick: nick.to_string(),
                text: text.to_string(),
                color: if is_hex_color(color) {
                    color.to_string()
                } else {
                    String::new()
                },
            });
            while s.chat.len() > CHAT_CAP {
                s.chat.pop_front();
            }
        }
        self.emit_chat();
    }

    fn emit_twitch(&self) {
        let data = {
            let s = self.inner.lock().expect("twitch");
            json!({
                "connected": s.connected,
                "wanted": s.wanted,
                "channel": s.channel,
                "nick": Self::session_nick(&s),
                "lastError": s.last_error,
                "signedIn": s.signed_in || !s.profile_login.is_empty() || !s.photo.is_empty(),
                "account": Self::profile_account(&s),
                "login": s.profile_login,
                "photo": s.photo,
            })
        };
        self.events.emit("twitch", &data);
    }

    fn emit_chat(&self) {
        self.events.emit("chat", &self.chat_json());
    }

    fn pop_outbound(&self) -> Option<String> {
        let mut s = self.inner.lock().expect("twitch");
        loop {
            let text = s.outbound.pop_front()?;
            if let Some((prev, at)) = &s.last_privmsg {
                if prev == &text && at.elapsed() < Duration::from_secs(2) {
                    continue;
                }
            }
            return Some(text);
        }
    }

    fn note_sent(&self, text: &str) {
        let mut s = self.inner.lock().expect("twitch");
        s.last_privmsg = Some((text.to_string(), Instant::now()));
    }

    fn is_recent_outbound(&self, text: &str) -> bool {
        let s = self.inner.lock().expect("twitch");
        match &s.last_privmsg {
            Some((prev, at)) => prev == text && at.elapsed() < Duration::from_secs(2),
            None => false,
        }
    }

    fn prepend_outbound(&self, text: String) {
        self.inner.lock().expect("twitch").outbound.push_front(text);
    }

    pub fn enqueue_send(&self, text: &str) -> Result<(), String> {
        let text = sanitize_privmsg(text);
        if text.is_empty() {
            return Err("empty message".into());
        }
        let mut s = self.inner.lock().expect("twitch");
        if !s.connected {
            return Err("not connected".into());
        }
        // Same cap as cmd jobs: drop newest so a stuck IRC write cannot grow forever.
        if s.outbound.len() >= MAX_CMD_JOBS {
            return Err("outbound full".into());
        }
        s.outbound.push_back(text);
        Ok(())
    }

    pub fn try_enqueue_cmd(
        &self,
        cfg: &Config,
        nick: &str,
        id: &str,
        args: &str,
        staff: bool,
    ) -> CmdEnqueue {
        if !cfg.twitch_commands_enabled {
            return CmdEnqueue::Ignored;
        }
        let nick_key = nick.to_ascii_lowercase();
        let mut s = self.inner.lock().expect("twitch");
        // Caps first, so a dropped command does not start GCD or UCD.
        if waiting_jobs(&s) >= MAX_CMD_JOBS {
            return CmdEnqueue::Busy;
        }
        if s.jobs.get(&nick_key).map(|q| q.len()).unwrap_or(0) >= MAX_CMD_PER_VIEWER {
            return CmdEnqueue::Busy;
        }
        if let Some((n, cmd, args_prev, at)) = &s.last_cmd {
            if n == &nick_key
                && cmd == id
                && args_prev == args
                && at.elapsed() < Duration::from_millis(1500)
            {
                return CmdEnqueue::Ignored;
            }
        }
        if cooldown_blocked(&s, cfg, id, &nick_key) {
            return CmdEnqueue::Ignored;
        }
        stamp_use(&mut s, id, &nick_key);
        s.last_cmd = Some((
            nick_key.clone(),
            id.to_string(),
            args.to_string(),
            Instant::now(),
        ));
        let first = s
            .jobs
            .get(&nick_key)
            .map(|q| q.is_empty())
            .unwrap_or(true);
        s.jobs.entry(nick_key.clone()).or_default().push_back(CmdJob {
            id: id.to_string(),
            args: args.to_string(),
            nick: nick.to_string(),
            staff,
        });
        if first {
            s.ready.push_back(nick_key);
        }
        self.jobs_cv.notify_one();
        CmdEnqueue::Accepted
    }

    pub fn clear_jobs(&self) {
        let mut s = self.inner.lock().expect("twitch");
        s.jobs.clear();
        s.ready.clear();
    }

    fn wait_job(&self) -> CmdJob {
        let mut s = self.inner.lock().expect("twitch");
        loop {
            if let Some(job) = pop_next_job(&mut s) {
                return job;
            }
            s = self.jobs_cv.wait(s).expect("twitch");
        }
    }

    #[cfg(test)]
    fn pending_jobs(&self) -> usize {
        waiting_jobs(&self.inner.lock().expect("twitch"))
    }

    #[cfg(test)]
    fn pop_job(&self) -> Option<CmdJob> {
        pop_next_job(&mut self.inner.lock().expect("twitch"))
    }

    pub fn begin_oauth(&self, redirect_uri: &str) -> Result<String, String> {
        let state = random_state();
        let verifier = pkce_verifier();
        let challenge = pkce_challenge(&verifier);
        let mut s = self.inner.lock().expect("twitch");
        s.oauth_state = Some((state.clone(), redirect_uri.to_string(), verifier));
        authorize_url(redirect_uri, &state, &challenge)
    }

    pub fn take_oauth_redirect(&self, state: &str) -> Result<(String, String), String> {
        let mut s = self.inner.lock().expect("twitch");
        match s.oauth_state.take() {
            Some((want, redirect, verifier)) if want == state => Ok((redirect, verifier)),
            _ => Err("oauth state mismatch; click Login with Twitch again".into()),
        }
    }

    pub fn status_json(&self, cfg: &Config) -> Value {
        let s = self.inner.lock().expect("twitch");
        let signed_in =
            !cfg.twitch_oauth.trim().is_empty() || !cfg.twitch_refresh_token.trim().is_empty();
        let login = if s.profile_login.is_empty() {
            cfg.twitch_nick.trim().to_lowercase()
        } else {
            s.profile_login.clone()
        };
        let account = {
            let from_profile = Self::profile_account(&s);
            if !from_profile.is_empty() {
                from_profile
            } else {
                cfg.twitch_nick.trim().to_string()
            }
        };
        json!({
            "connected": s.connected,
            "wanted": s.wanted,
            "channel": s.channel,
            "nick": Self::session_nick(&s),
            "lastError": s.last_error,
            "oauthSet": !cfg.twitch_oauth.trim().is_empty(),
            "refreshSet": !cfg.twitch_refresh_token.trim().is_empty(),
            "signedIn": signed_in,
            "account": account,
            "login": login,
            "photo": s.photo,
        })
    }

    fn profile_account(s: &Inner) -> String {
        if !s.profile_display.is_empty() {
            s.profile_display.clone()
        } else if !s.display_nick.is_empty() {
            s.display_nick.clone()
        } else {
            s.profile_login.clone()
        }
    }

    pub fn mark_signed_in(&self, yes: bool) {
        self.inner.lock().expect("twitch").signed_in = yes;
    }

    /// Fetch Helix `/users` once per login so the admin card can show the avatar.
    pub fn refresh_profile_if_needed(&self, access: &str) {
        let access = access.trim();
        if access.is_empty() {
            return;
        }
        {
            let mut s = self.inner.lock().expect("twitch");
            s.signed_in = true;
            if !s.photo.is_empty() || s.profile_tried {
                return;
            }
            s.profile_tried = true;
        }
        match fetch_helix_user(access) {
            Ok(user) => self.apply_helix_user(user),
            Err(e) => crate::log(format!("twitch: helix users failed ({e})")),
        }
    }

    /// Allow another Helix fetch after a token refresh if the avatar is still empty.
    pub fn allow_profile_retry(&self) {
        let mut s = self.inner.lock().expect("twitch");
        if s.photo.is_empty() {
            s.profile_tried = false;
        }
    }

    fn apply_helix_user(&self, user: HelixUser) {
        {
            let mut s = self.inner.lock().expect("twitch");
            s.profile_login = user.login;
            s.profile_display = user.display;
            s.photo = user.photo;
            s.profile_tried = true;
        }
        self.emit_twitch();
    }

    pub fn chat_json(&self) -> Value {
        let s = self.inner.lock().expect("twitch");
        let messages: Vec<Value> = s
            .chat
            .iter()
            .map(|m| {
                json!({
                    "id": m.id,
                    "ts": m.ts,
                    "nick": m.nick,
                    "text": m.text,
                    "color": m.color,
                })
            })
            .collect();
        json!({ "messages": messages })
    }

    pub fn history_json(&self) -> Value {
        let s = self.inner.lock().expect("twitch");
        let entries: Vec<Value> = s
            .history
            .iter()
            .rev()
            .map(|e| {
                let mut row = json!({
                    "id": e.id,
                    "ts": e.ts,
                    "nick": e.nick,
                    "cmd": e.cmd,
                    "args": e.args,
                    "reply": e.reply,
                    "ok": e.ok,
                });
                if let Some(preview) = &e.preview {
                    row["preview"] = preview.clone();
                }
                if let Some(trace) = &e.trace {
                    row["trace"] = trace.clone();
                }
                row
            })
            .collect();
        json!({ "entries": entries })
    }

    fn push_history(
        &self,
        nick: &str,
        cmd: &str,
        args: &str,
        reply: &str,
        preview: Option<Value>,
        trace: Option<Value>,
        ok: bool,
    ) {
        {
            let mut s = self.inner.lock().expect("twitch");
            let id = s.next_id;
            s.next_id = s.next_id.saturating_add(1);
            s.history.push_back(CmdHistory {
                id,
                ts: now_ms(),
                nick: nick.to_string(),
                cmd: cmd.to_string(),
                args: args.to_string(),
                reply: reply.to_string(),
                ok,
                preview,
                trace,
            });
            while s.history.len() > HISTORY_CAP {
                s.history.pop_front();
            }
        }
        self.emit_history();
    }

    fn emit_history(&self) {
        self.events.emit("cmdHistory", &self.history_json());
    }
}

pub fn spawn(app: Arc<App>) {
    if let Ok(cfg) = app.store.get() {
        if can_auto_connect(&cfg) {
            app.twitch.set_wanted(true);
        }
    }
    std::thread::Builder::new()
        .name("twitch".into())
        .spawn({
            let app = Arc::clone(&app);
            move || worker(app)
        })
        .expect("twitch thread");
    std::thread::Builder::new()
        .name("twitch-cmd".into())
        .spawn(move || cmd_worker(app))
        .expect("twitch-cmd thread");
}

fn cmd_worker(app: Arc<App>) {
    loop {
        let job = app.twitch.wait_job();
        if !app.twitch.wanted() {
            continue;
        }
        let Ok(cfg) = app.store.get() else {
            continue;
        };
        if !cfg.twitch_commands_enabled {
            continue;
        }
        let (reply, preview, trace, ok) =
            run_chat_command(&app, &job.id, &job.args, &job.nick, job.staff);
        let reply = sanitize_privmsg(&reply);
        app.twitch
            .push_history(&job.nick, &job.id, &job.args, &reply, preview, trace, ok);
        if !reply.is_empty() {
            let _ = app.twitch.enqueue_send(&reply);
        }
    }
}

fn mention(nick: &str) -> String {
    config::chat_mention(nick)
}

fn jb_reply(cfg: &Config, nick: &str) -> String {
    cfg.fill_chat("jb", &{
        let mut vars = ChatVars::default();
        vars.user = nick.trim().to_string();
        vars.mention = mention(nick);
        vars
    })
}

fn chat_sr_text(app: &App, env: &Envelope, nick: &str, query: &str) -> String {
    let cfg = app.store.get().unwrap_or_default();
    let data = env.data.as_ref();
    if env.exit_code == 0 {
        let title = data
            .and_then(|d| d.get("title"))
            .and_then(|v| v.as_str())
            .unwrap_or("");
        let artist = data
            .and_then(|d| d.get("artist"))
            .and_then(|v| v.as_str())
            .unwrap_or("");
        let video_id = data
            .and_then(|d| d.get("videoId"))
            .and_then(|v| v.as_str())
            .unwrap_or("");
        let mut vars = ChatVars {
            user: nick.trim().to_string(),
            mention: mention(nick),
            song: config::request_song_label(artist, title, video_id),
            artist: artist.to_string(),
            title: title.to_string(),
            video_id: video_id.to_string(),
            query: query.to_string(),
            ..ChatVars::default()
        };
        if let (Some(pos), Some(wait)) = (
            data.and_then(|d| d.get("position")).and_then(|v| v.as_u64()),
            data.and_then(|d| d.get("wait")).and_then(|v| v.as_str()),
        ) {
            vars.position = pos.to_string();
            vars.wait = wait.to_string();
            return cfg.fill_chat("srAdded", &vars);
        }
        return cfg.fill_chat("srAddedNoPlace", &vars);
    }
    envelope_text(env.clone())
}

fn run_chat_command(
    app: &App,
    id: &str,
    args: &str,
    nick: &str,
    staff: bool,
) -> (String, Option<Value>, Option<Value>, bool) {
    match id {
        "jb" => {
            let cfg = app.store.get().unwrap_or_default();
            (jb_reply(&cfg, nick), None, None, true)
        }
        "sr" => {
            if args.is_empty() {
                (
                    app.fill_chat_line("srUsage", &app.chat_reply_vars(nick)),
                    None,
                    None,
                    false,
                )
            } else {
                let env = app.song_request(args, false, nick, false, true).envelope();
                let ok = env.exit_code == 0;
                let trace = env
                    .data
                    .as_ref()
                    .and_then(|d| d.get("searchTrace"))
                    .cloned();
                let preview = sr_preview(args, &env);
                let text = chat_sr_text(app, &env, nick, args);
                (text, preview, trace, ok)
            }
        }
        "q" => {
            let env = app.queue_info().envelope();
            let ok = env.exit_code == 0;
            (envelope_text(env), None, None, ok)
        }
        "si" => {
            let env = app.song_info().envelope();
            let ok = env.exit_code == 0;
            (envelope_text(env), None, None, ok)
        }
        "when" => (app.when_line(nick), None, None, true),
        "wrongsong" => match app.remove_own_request(nick) {
            Ok(track) => {
                let mut vars = app.chat_reply_vars(nick);
                vars.song = track.label();
                vars.artist = track.artist;
                vars.title = track.title;
                vars.video_id = track.video_id;
                (app.fill_chat_line("wrongsongRemoved", &vars), None, None, true)
            }
            Err(e) if e == "you have no song waiting." => (
                app.fill_chat_line("noSongWaiting", &app.chat_reply_vars(nick)),
                None,
                None,
                false,
            ),
            Err(e) => {
                let mut vars = app.chat_reply_vars(nick);
                vars.error = e;
                (app.fill_chat_line("skipError", &vars), None, None, false)
            }
        },
        "skip" => {
            if !staff {
                (
                    app.fill_chat_line("skipMods", &app.chat_reply_vars(nick)),
                    None,
                    None,
                    false,
                )
            } else {
                match app.chat_skip() {
                    Ok(()) => (
                        app.fill_chat_line("skipOk", &app.chat_reply_vars(nick)),
                        None,
                        None,
                        true,
                    ),
                    Err(e) if e == "nothing is playing." => (
                        app.fill_chat_line("skipNothing", &app.chat_reply_vars(nick)),
                        None,
                        None,
                        false,
                    ),
                    Err(e) => {
                        let mut vars = app.chat_reply_vars(nick);
                        vars.error = e;
                        (app.fill_chat_line("skipError", &vars), None, None, false)
                    }
                }
            }
        }
        _ => (String::new(), None, None, false),
    }
}

fn sr_preview(args: &str, env: &Envelope) -> Option<Value> {
    let data = env.data.as_ref();
    let title = data
        .and_then(|d| d.get("linkTitle"))
        .and_then(|v| v.as_str())
        .filter(|s| !s.is_empty())
        .or_else(|| data.and_then(|d| d.get("title")).and_then(|v| v.as_str()))
        .unwrap_or("")
        .to_string();
    let artist = data
        .and_then(|d| d.get("linkArtist"))
        .and_then(|v| v.as_str())
        .filter(|s| !s.is_empty())
        .or_else(|| data.and_then(|d| d.get("artist")).and_then(|v| v.as_str()))
        .unwrap_or("")
        .to_string();
    let mut thumb = data
        .and_then(|d| d.get("thumbnail"))
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_string();
    let mut url = String::new();
    if let Some(sp) = crate::videoid::canonical_spotify_track_url(args) {
        url = sp;
    } else {
        let (vid, url_like) = crate::videoid::classify_song_request_input(args);
        if url_like && !vid.is_empty() {
            url = args.trim().to_string();
            if thumb.is_empty() {
                thumb = format!("https://i.ytimg.com/vi/{vid}/mqdefault.jpg");
            }
        }
    }
    // Free-text and Spotify picks have no watch URL. The envelope videoId is the chosen song.
    if thumb.is_empty() {
        if let Some(id) = data
            .and_then(|d| d.get("videoId"))
            .and_then(|v| v.as_str())
            .map(str::trim)
            .filter(|id| id.len() == 11)
        {
            thumb = format!("https://i.ytimg.com/vi/{id}/mqdefault.jpg");
        }
    }
    if title.is_empty() && artist.is_empty() && thumb.is_empty() && url.is_empty() {
        return None;
    }
    Some(json!({
        "title": title,
        "artist": artist,
        "thumb": thumb,
        "url": url,
    }))
}

fn stamp_use(s: &mut Inner, id: &str, nick: &str) {
    let now = Instant::now();
    s.last_gcd.insert(id.to_string(), now);
    s.last_ucd
        .insert((id.to_string(), nick.to_ascii_lowercase()), now);
}

fn cooldown_blocked(s: &Inner, cfg: &Config, id: &str, nick: &str) -> bool {
    let Some(cd) = cfg.twitch_commands.get(id) else {
        return false;
    };
    let now = Instant::now();
    if cooldown_hit(s.last_gcd.get(id).copied(), now, cd.gcd) {
        return true;
    }
    cooldown_hit(
        s.last_ucd.get(&(id.to_string(), nick.to_string())).copied(),
        now,
        cd.ucd,
    )
}

fn cooldown_hit(last: Option<Instant>, now: Instant, secs: i32) -> bool {
    if secs <= 0 {
        return false;
    }
    last.map(|t| now.saturating_duration_since(t).as_secs() < secs as u64)
        .unwrap_or(false)
}

pub fn canonical_command(cmd: &str) -> Option<&'static str> {
    match cmd {
        "songrequest" | "sr" => Some("sr"),
        "queue" | "q" => Some("q"),
        "songinfo" | "si" | "song" => Some("si"),
        "jb" | "jukeboks" => Some("jb"),
        "when" | "w" => Some("when"),
        "wrongsong" | "ws" => Some("wrongsong"),
        "skip" | "sk" => Some("skip"),
        _ => None,
    }
}

fn worker(app: Arc<App>) {
    // Two IRC auth failures this close together mean a refresh did not help.
    let mut last_auth_fail: Option<Instant> = None;
    loop {
        if !app.twitch.wanted() {
            app.twitch.set_session(false, "", "");
            std::thread::sleep(Duration::from_millis(200));
            continue;
        }
        let gen = app.twitch.generation();
        let epoch = app.twitch.login_epoch();
        if let Err(e) = ensure_access_token(&app.store, &app.twitch, false) {
            app.twitch.set_error(&e);
            if e == LOGIN_EXPIRED {
                // Nothing to retry with; stay down until Login with Twitch + Connect.
                app.twitch.set_wanted(false);
                continue;
            }
            crate::log(format!("twitch: {e}; retry in {AUTH_BACKOFF_SECS}s"));
            wait_or_cancel(&app, gen, AUTH_BACKOFF_SECS);
            continue;
        }
        // Remove login during refresh: do not open IRC with the token we just forgot.
        if !app.twitch.wanted() {
            continue;
        }
        let Some((channel, oauth, nick)) = app.store.get().ok().and_then(|c| creds_from_config(&c))
        else {
            app.twitch
                .set_error("set join channel and log in with Twitch");
            std::thread::sleep(Duration::from_millis(500));
            continue;
        };
        match run(&app, &channel, &oauth, &nick, gen) {
            Ok(()) => {}
            Err(e) => {
                let secs = if is_auth_fail(&e) {
                    // Expire the stored token so the next pass forces a refresh.
                    let _ = app.store.update(|c| {
                        if app.twitch.login_epoch() != epoch {
                            return Ok(());
                        }
                        c.twitch_oauth_expires_at = 0;
                        Ok(())
                    });
                    let repeated = last_auth_fail
                        .map(|t| t.elapsed() < Duration::from_secs(AUTH_BACKOFF_SECS * 2))
                        .unwrap_or(false);
                    last_auth_fail = Some(Instant::now());
                    if repeated {
                        AUTH_BACKOFF_SECS
                    } else {
                        0
                    }
                } else {
                    RECONNECT_SECS
                };
                app.twitch.set_error(&e);
                crate::log(format!("twitch: {e}; retry in {secs}s"));
                wait_or_cancel(&app, gen, secs);
            }
        }
        app.twitch.set_session(false, &channel, &nick);
    }
}

/// Sleep up to `secs` in 200ms steps so Disconnect or a config change cuts the wait short.
fn wait_or_cancel(app: &App, gen: u64, secs: u64) {
    for _ in 0..secs * 5 {
        if !app.twitch.wanted() || app.twitch.generation() != gen {
            return;
        }
        std::thread::sleep(Duration::from_millis(200));
    }
}

fn run(app: &Arc<App>, channel: &str, oauth: &str, nick: &str, gen: u64) -> Result<(), String> {
    let token = if oauth.starts_with("oauth:") {
        oauth.to_string()
    } else {
        format!("oauth:{oauth}")
    };
    let mut bot = connect_irc()?;
    send_irc(
        &mut bot,
        &format!("PASS {token}\r\nNICK {nick}\r\nCAP REQ :twitch.tv/tags\r\nJOIN #{channel}\r\n"),
    )?;
    let mut joined = false;
    let mut bot_left = String::new();
    let mut guest: Option<native_tls::TlsStream<TcpStream>> = None;
    let mut guest_left = String::new();
    let mut guest_tried = false;
    let mut tmp = [0u8; 8192];
    loop {
        if !app.twitch.wanted() || app.twitch.generation() != gen {
            return Ok(());
        }
        if joined {
            while let Some(text) = app.twitch.pop_outbound() {
                if let Err(e) = send_irc(&mut bot, &format!("PRIVMSG #{channel} :{text}\r\n")) {
                    app.twitch.prepend_outbound(text);
                    return Err(e);
                }
                app.twitch.note_sent(&text);
                let echo = app.twitch.echo_nick(nick);
                app.twitch.push_chat(&echo, &text, "");
            }
            if guest.is_none() && !guest_tried {
                guest_tried = true;
                match connect_guest(channel) {
                    Ok(s) => {
                        crate::log(format!("twitch: watching #{channel} for same-account chat"));
                        guest = Some(s);
                    }
                    Err(e) => crate::log(format!("twitch: guest watch failed ({e})")),
                }
            }
        }
        let mut idle = true;
        match drain_irc(&mut bot, &mut bot_left, &mut tmp) {
            Ok(None) => {}
            Ok(Some(lines)) => {
                idle = false;
                for line in lines {
                    if !joined && is_welcome(&line) {
                        joined = true;
                        app.twitch.set_session(true, channel, nick);
                        crate::log(format!("twitch: joined #{channel} as {nick}"));
                    }
                    handle_line(app, nick, &line, true, &mut bot)?;
                }
            }
            Err(e) => return Err(e),
        }
        let mut drop_guest = None;
        if let Some(g) = guest.as_mut() {
            match drain_irc(g, &mut guest_left, &mut tmp) {
                Ok(None) => {}
                Ok(Some(lines)) => {
                    idle = false;
                    for line in lines {
                        if let Err(e) = handle_line(app, nick, &line, false, g) {
                            drop_guest = Some(e);
                            break;
                        }
                    }
                }
                Err(e) => drop_guest = Some(e),
            }
        }
        if let Some(e) = drop_guest {
            crate::log(format!("twitch: guest watch dropped ({e})"));
            guest = None;
            guest_left.clear();
        }
        if idle {
            std::thread::sleep(Duration::from_millis(200));
        }
    }
}

fn connect_guest(channel: &str) -> Result<native_tls::TlsStream<TcpStream>, String> {
    let mut stream = connect_irc()?;
    let nick = justinfan_nick();
    send_irc(
        &mut stream,
        &format!("NICK {nick}\r\nCAP REQ :twitch.tv/tags\r\nJOIN #{channel}\r\n"),
    )?;
    Ok(stream)
}

fn justinfan_nick() -> String {
    format!("justinfan{}", now_ms() % 1_000_000_000)
}

fn drain_irc(
    stream: &mut impl Read,
    leftover: &mut String,
    tmp: &mut [u8],
) -> Result<Option<Vec<String>>, String> {
    match stream.read(tmp) {
        Ok(0) => Err("server closed".into()),
        Ok(n) => {
            leftover.push_str(&String::from_utf8_lossy(&tmp[..n]));
            let mut lines = Vec::new();
            while let Some(idx) = leftover.find('\n') {
                let mut line: String = leftover.drain(..=idx).collect();
                if line.ends_with('\n') {
                    line.pop();
                }
                if line.ends_with('\r') {
                    line.pop();
                }
                lines.push(line);
            }
            Ok(Some(lines))
        }
        Err(e)
            if e.kind() == std::io::ErrorKind::WouldBlock
                || e.kind() == std::io::ErrorKind::TimedOut =>
        {
            Ok(None)
        }
        Err(e) => Err(e.to_string()),
    }
}

fn connect_irc() -> Result<native_tls::TlsStream<TcpStream>, String> {
    let addr = "irc.chat.twitch.tv:6697"
        .to_socket_addrs()
        .map_err(|e| e.to_string())?
        .next()
        .ok_or_else(|| "irc.chat.twitch.tv: no address".to_string())?;
    let tcp =
        TcpStream::connect_timeout(&addr, Duration::from_secs(15)).map_err(|e| e.to_string())?;
    let _ = tcp.set_nodelay(true);
    let tls = TlsConnector::new()
        .map_err(|e| e.to_string())?
        .connect("irc.chat.twitch.tv", tcp)
        .map_err(|e| e.to_string())?;
    tls.get_ref()
        .set_nonblocking(true)
        .map_err(|e| e.to_string())?;
    Ok(tls)
}

fn send_irc(stream: &mut impl Write, s: &str) -> Result<(), String> {
    // Socket is nonblocking for reads. write_all/flush on WouldBlock used to
    // reconnect and PRIVMSG again — the first write often already hit Twitch.
    let mut bytes = s.as_bytes();
    let deadline = Instant::now() + Duration::from_secs(5);
    while !bytes.is_empty() {
        match stream.write(bytes) {
            Ok(0) => return Err("irc write: eof".into()),
            Ok(n) => bytes = &bytes[n..],
            Err(e)
                if e.kind() == std::io::ErrorKind::WouldBlock
                    || e.kind() == std::io::ErrorKind::TimedOut =>
            {
                if Instant::now() >= deadline {
                    return Err("irc write: timeout".into());
                }
                std::thread::sleep(Duration::from_millis(10));
            }
            Err(e) => return Err(format!("irc write: {e}")),
        }
    }
    loop {
        match stream.flush() {
            Ok(()) => return Ok(()),
            Err(e)
                if e.kind() == std::io::ErrorKind::WouldBlock
                    || e.kind() == std::io::ErrorKind::TimedOut =>
            {
                if Instant::now() >= deadline {
                    return Err("irc write: timeout".into());
                }
                std::thread::sleep(Duration::from_millis(10));
            }
            Err(e) => return Err(format!("irc write: {e}")),
        }
    }
}

fn handle_line(
    app: &Arc<App>,
    bot_nick: &str,
    line: &str,
    bot_socket: bool,
    stream: &mut impl Write,
) -> Result<(), String> {
    let line = line.trim();
    if line.is_empty() {
        return Ok(());
    }
    if line.starts_with("PING") {
        return send_irc(stream, &format!("{}\r\n", line.replacen("PING", "PONG", 1)));
    }
    if is_auth_fail(line) {
        return Err(line.to_string());
    }
    if is_userstate_line(line) {
        if bot_socket {
            if let Some(name) = display_name_from_line(line) {
                app.twitch.set_display_nick(&name);
            }
        }
        return Ok(());
    }
    let Some(msg) = parse_privmsg(line) else {
        return Ok(());
    };
    // Bot socket never sees the logged-in user's twitch.tv lines. Guest socket
    // does; skip only a Control Panel send we already local-echoed.
    if bot_socket && is_own_privmsg(&msg, bot_nick, &app.twitch.echo_nick(bot_nick)) {
        return Ok(());
    }
    if app.twitch.is_recent_outbound(&msg.body) {
        return Ok(());
    }
    if is_shared_chat_copy(line) {
        return Ok(());
    }
    if let Some(id) = irc_tag_value(line, "id") {
        if app.twitch.already_saw_privmsg(id) {
            return Ok(());
        }
    }
    app.twitch
        .push_chat(&msg.display, &msg.body, &privmsg_color(line));
    let Some((cmd, rest)) = parse_command(&msg.body) else {
        return Ok(());
    };
    let Some(id) = canonical_command(&cmd) else {
        return Ok(());
    };
    let Ok(cfg) = app.store.get() else {
        return Ok(());
    };
    if app
        .twitch
        .try_enqueue_cmd(&cfg, &msg.display, id, &rest, privmsg_is_mod(line))
        == CmdEnqueue::Busy
    {
        // Outbound may already be full. Do not raise that 32.
        let _ = app
            .twitch
            .enqueue_send(&cfg.fill_chat("cmdBusy", &app.chat_reply_vars(&msg.display)));
    }
    Ok(())
}

fn envelope_text(env: Envelope) -> String {
    env.message.unwrap_or_else(|| {
        if env.exit_code == 0 {
            "ok".into()
        } else {
            "failed".into()
        }
    })
}

fn can_auto_connect(cfg: &Config) -> bool {
    let channel = cfg.twitch_channel.trim();
    !channel.is_empty()
        && (!cfg.twitch_oauth.trim().is_empty() || !cfg.twitch_refresh_token.trim().is_empty())
}

fn is_welcome(line: &str) -> bool {
    line.contains(" 001 ")
}

fn is_auth_fail(msg: &str) -> bool {
    let m = msg.to_ascii_lowercase();
    m.contains("login authentication failed")
        || m.contains("improperly formatted auth")
        || m.contains("login unsuccessful")
}

fn bare_token(oauth: &str) -> String {
    oauth
        .trim()
        .strip_prefix("oauth:")
        .unwrap_or(oauth.trim())
        .to_string()
}

fn authorize_url(redirect_uri: &str, state: &str, challenge: &str) -> Result<String, String> {
    let mut url = Url::parse("https://id.twitch.tv/oauth2/authorize").map_err(|e| e.to_string())?;
    url.query_pairs_mut()
        .append_pair("client_id", TWITCH_CLIENT_ID)
        .append_pair("redirect_uri", redirect_uri)
        .append_pair("response_type", "code")
        .append_pair("scope", OAUTH_SCOPES)
        .append_pair("state", state)
        .append_pair("force_verify", "true")
        .append_pair("code_challenge", challenge)
        .append_pair("code_challenge_method", "S256");
    Ok(url.into())
}

fn pkce_verifier() -> String {
    format!("{}{}", random_state(), random_state())
}

fn pkce_challenge(verifier: &str) -> String {
    base64url_no_pad(&Sha256::digest(verifier.as_bytes()))
}

fn base64url_no_pad(bytes: &[u8]) -> String {
    const T: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";
    let mut out = String::with_capacity((bytes.len() * 4).div_ceil(3));
    let mut i = 0;
    while i + 3 <= bytes.len() {
        let n = u32::from(bytes[i]) << 16 | u32::from(bytes[i + 1]) << 8 | u32::from(bytes[i + 2]);
        out.push(T[((n >> 18) & 63) as usize] as char);
        out.push(T[((n >> 12) & 63) as usize] as char);
        out.push(T[((n >> 6) & 63) as usize] as char);
        out.push(T[(n & 63) as usize] as char);
        i += 3;
    }
    if i < bytes.len() {
        let rem = bytes.len() - i;
        let mut n = u32::from(bytes[i]) << 16;
        if rem == 2 {
            n |= u32::from(bytes[i + 1]) << 8;
        }
        out.push(T[((n >> 18) & 63) as usize] as char);
        out.push(T[((n >> 12) & 63) as usize] as char);
        if rem == 2 {
            out.push(T[((n >> 6) & 63) as usize] as char);
        }
    }
    out
}

fn token_fields<'a>(extra: &[(&'a str, &'a str)], secret: &'a str) -> Vec<(&'a str, &'a str)> {
    let mut fields = Vec::with_capacity(extra.len() + 2);
    fields.push(("client_id", TWITCH_CLIENT_ID));
    fields.extend_from_slice(extra);
    let secret = secret.trim();
    if !secret.is_empty() {
        fields.push(("client_secret", secret));
    }
    fields
}

fn twitch_form(url: &str, fields: &[(&str, &str)]) -> Result<Value, String> {
    match ureq::post(url)
        .set("Content-Type", "application/x-www-form-urlencoded")
        .timeout(Duration::from_secs(15))
        .send_form(fields)
    {
        Ok(resp) => resp.into_json().map_err(|e| format!("twitch oauth: {e}")),
        Err(ureq::Error::Status(code, resp)) => {
            let body = resp.into_string().unwrap_or_default();
            Err(format!("twitch oauth HTTP {code}: {body}"))
        }
        Err(e) => Err(format!("twitch oauth: {e}")),
    }
}

fn apply_token_payload(cfg: &mut Config, payload: &Value) -> Result<(), String> {
    let access = payload
        .get("access_token")
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .ok_or_else(|| "twitch oauth: missing access_token".to_string())?;
    cfg.twitch_oauth = access.to_string();
    if let Some(refresh) = payload
        .get("refresh_token")
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        cfg.twitch_refresh_token = refresh.to_string();
    }
    let expires_in = payload
        .get("expires_in")
        .and_then(|v| v.as_i64())
        .unwrap_or(0);
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs() as i64;
    cfg.twitch_oauth_expires_at = if expires_in > 0 { now + expires_in } else { 0 };
    Ok(())
}

struct HelixUser {
    login: String,
    display: String,
    photo: String,
}

fn https_photo(url: &str) -> String {
    let url = url.trim();
    if url.starts_with("https://") {
        url.to_string()
    } else {
        String::new()
    }
}

fn parse_helix_user(payload: &Value) -> Option<HelixUser> {
    let user = payload.get("data")?.as_array()?.first()?;
    let login = user
        .get("login")
        .and_then(|v| v.as_str())
        .map(|s| s.trim().to_lowercase())
        .filter(|s| !s.is_empty())?;
    let display = user
        .get("display_name")
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or(login.as_str())
        .to_string();
    let photo = user
        .get("profile_image_url")
        .and_then(|v| v.as_str())
        .map(https_photo)
        .unwrap_or_default();
    Some(HelixUser {
        login,
        display,
        photo,
    })
}

fn fetch_helix_user(access: &str) -> Result<HelixUser, String> {
    let token = bare_token(access);
    let resp = ureq::get("https://api.twitch.tv/helix/users")
        .set("Authorization", &format!("Bearer {token}"))
        .set("Client-Id", TWITCH_CLIENT_ID)
        .timeout(Duration::from_secs(15))
        .call()
        .map_err(|e| format!("twitch helix users: {e}"))?;
    let payload: Value = resp
        .into_json()
        .map_err(|e| format!("twitch helix users: {e}"))?;
    parse_helix_user(&payload).ok_or_else(|| "twitch helix users: missing user".into())
}

fn validate_login(access: &str) -> Result<String, String> {
    let token = bare_token(access);
    let resp = ureq::get("https://id.twitch.tv/oauth2/validate")
        .set("Authorization", &format!("OAuth {token}"))
        .timeout(Duration::from_secs(15))
        .call()
        .map_err(|e| format!("twitch validate: {e}"))?;
    let payload: Value = resp
        .into_json()
        .map_err(|e| format!("twitch validate: {e}"))?;
    payload
        .get("login")
        .and_then(|v| v.as_str())
        .map(|s| s.trim().to_lowercase())
        .filter(|s| !s.is_empty())
        .ok_or_else(|| "twitch validate: missing login".into())
}

pub fn exchange_code(
    store: &Store,
    code: &str,
    redirect_uri: &str,
    verifier: &str,
) -> Result<String, String> {
    let cfg = store.get()?;
    let code = code.trim().to_string();
    let secret = cfg.twitch_client_secret.clone();
    let fields = token_fields(
        &[
            ("code", code.as_str()),
            ("grant_type", "authorization_code"),
            ("redirect_uri", redirect_uri),
            ("code_verifier", verifier),
        ],
        &secret,
    );
    let payload = twitch_form("https://id.twitch.tv/oauth2/token", &fields)?;
    // Validate on a scratch copy (network), then write only token fields to the live config.
    let mut scratch = cfg;
    apply_token_payload(&mut scratch, &payload)?;
    let login = validate_login(&scratch.twitch_oauth)?;
    store.update(|c| {
        apply_token_payload(c, &payload)?;
        c.twitch_nick = login.clone();
        if c.twitch_channel.trim().is_empty() {
            c.twitch_channel = login.clone();
        }
        Ok(())
    })?;
    Ok(login)
}

fn clear_twitch_account(cfg: &mut Config) {
    cfg.twitch_oauth.clear();
    cfg.twitch_refresh_token.clear();
    cfg.twitch_oauth_expires_at = 0;
    cfg.twitch_nick.clear();
}

/// Disconnect, revoke the access token, and forget the saved bot.
/// Join channel and client secret stay. Revoke failure still clears the local login.
pub fn forget_login(store: &Store, hub: &Hub) -> Result<(), String> {
    hub.begin_forget();
    let token = store
        .get()
        .map(|c| bare_token(&c.twitch_oauth))
        .unwrap_or_default();
    store.update(|c| {
        clear_twitch_account(c);
        Ok(())
    })?;
    if !token.is_empty() {
        if let Err(e) = revoke_token(&token) {
            crate::log(format!(
                "twitch: revoke failed ({e}); login cleared locally"
            ));
        }
    }
    Ok(())
}

/// Refresh the access token when it is missing or about to expire.
/// A refresh token Twitch rejects (HTTP 400/401) is wiped and `LOGIN_EXPIRED` returned,
/// so the worker stops retrying until the operator logs in again.
/// `hub`'s login epoch is sampled first; a Remove login during the HTTP call skips the write.
pub fn ensure_access_token(store: &Store, hub: &Hub, force: bool) -> Result<Config, String> {
    let epoch = hub.login_epoch();
    let cfg = store.get()?;
    if cfg.twitch_refresh_token.trim().is_empty() {
        return Ok(cfg);
    }
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs() as i64;
    let still_good = !force
        && !cfg.twitch_oauth.trim().is_empty()
        && cfg.twitch_oauth_expires_at > now + TOKEN_SKEW_SECS;
    if still_good {
        return Ok(cfg);
    }
    let refresh = cfg.twitch_refresh_token.trim().to_string();
    let secret = cfg.twitch_client_secret.clone();
    let fields = token_fields(
        &[
            ("grant_type", "refresh_token"),
            ("refresh_token", refresh.as_str()),
        ],
        &secret,
    );
    let payload = match twitch_form("https://id.twitch.tv/oauth2/token", &fields) {
        Ok(p) => p,
        Err(e)
            if e.starts_with("twitch oauth HTTP 400") || e.starts_with("twitch oauth HTTP 401") =>
        {
            if hub.login_epoch() != epoch {
                return store.get();
            }
            crate::log(format!("twitch: refresh rejected ({e}); clearing login"));
            store.update(|c| {
                if hub.login_epoch() != epoch {
                    return Ok(());
                }
                c.twitch_oauth.clear();
                c.twitch_refresh_token.clear();
                c.twitch_oauth_expires_at = 0;
                Ok(())
            })?;
            return Err(LOGIN_EXPIRED.into());
        }
        Err(e) => return Err(e),
    };
    let mut scratch = cfg;
    apply_token_payload(&mut scratch, &payload)?;
    let login = validate_login(&scratch.twitch_oauth).ok();
    store.update(|c| {
        if hub.login_epoch() != epoch {
            return Ok(());
        }
        apply_token_payload(c, &payload)?;
        if let Some(login) = &login {
            c.twitch_nick = login.clone();
        }
        Ok(())
    })?;
    let cfg = store.get()?;
    hub.allow_profile_retry();
    hub.refresh_profile_if_needed(&cfg.twitch_oauth);
    Ok(cfg)
}

fn revoke_token(token: &str) -> Result<(), String> {
    let fields = [("client_id", TWITCH_CLIENT_ID), ("token", token)];
    match ureq::post("https://id.twitch.tv/oauth2/revoke")
        .set("Content-Type", "application/x-www-form-urlencoded")
        .timeout(Duration::from_secs(15))
        .send_form(&fields)
    {
        Ok(_) => Ok(()),
        Err(ureq::Error::Status(code, resp)) => {
            let body = resp.into_string().unwrap_or_default();
            Err(format!("HTTP {code}: {body}"))
        }
        Err(e) => Err(e.to_string()),
    }
}

fn creds_from_config(cfg: &Config) -> Option<(String, String, String)> {
    let channel = cfg
        .twitch_channel
        .trim()
        .trim_start_matches('#')
        .to_lowercase();
    let oauth = cfg.twitch_oauth.trim().to_string();
    if channel.is_empty() || oauth.is_empty() {
        return None;
    }
    let nick = {
        let n = cfg.twitch_nick.trim();
        if n.is_empty() {
            channel.clone()
        } else {
            n.to_lowercase()
        }
    };
    Some((channel, oauth, nick))
}

fn sanitize_privmsg(text: &str) -> String {
    let cleaned: String = text.chars().filter(|c| *c != '\r' && *c != '\n').collect();
    cleaned.trim().chars().take(MAX_PRIVMSG).collect()
}

/// Unguessable OAuth `state` (128 bits). Each `RandomState` is seeded from OS randomness,
/// so this needs no extra crate.
fn random_state() -> String {
    let a = RandomState::new().hash_one(now_ms());
    let b = RandomState::new().hash_one(a);
    format!("{a:016x}{b:016x}")
}

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as u64
}

fn irc_tag_value<'a>(line: &'a str, key: &str) -> Option<&'a str> {
    let tags = line.strip_prefix('@')?.split_once(' ')?.0;
    for pair in tags.split(';') {
        if let Some((k, v)) = pair.split_once('=') {
            if k == key {
                return Some(v);
            }
        }
    }
    None
}

fn unescape_irc_tag(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut chars = s.chars();
    while let Some(c) = chars.next() {
        if c != '\\' {
            out.push(c);
            continue;
        }
        match chars.next() {
            Some('s') => out.push(' '),
            Some(':') => out.push(';'),
            Some('\\') => out.push('\\'),
            Some('r') => out.push('\r'),
            Some('n') => out.push('\n'),
            Some(other) => {
                out.push('\\');
                out.push(other);
            }
            None => out.push('\\'),
        }
    }
    out
}

fn display_name_from_line(line: &str) -> Option<String> {
    let raw = irc_tag_value(line, "display-name")?;
    let name = unescape_irc_tag(raw);
    if name.is_empty() {
        None
    } else {
        Some(name)
    }
}

fn irc_verb(line: &str) -> &str {
    let rest = if line.starts_with('@') {
        line.split_once(' ').map(|(_, r)| r).unwrap_or(line)
    } else {
        line
    };
    let after_prefix = if let Some(rest) = rest.strip_prefix(':') {
        rest.split_once(' ').map(|(_, c)| c).unwrap_or(rest)
    } else {
        rest
    };
    after_prefix.split_whitespace().next().unwrap_or("")
}

fn is_userstate_line(line: &str) -> bool {
    matches!(irc_verb(line), "GLOBALUSERSTATE" | "USERSTATE")
}

fn is_hex_color(s: &str) -> bool {
    let b = s.as_bytes();
    b.len() == 7 && b[0] == b'#' && b[1..].iter().all(u8::is_ascii_hexdigit)
}

/// Twitch `color` tag; empty when missing, blank, or not `#RRGGBB`.
fn privmsg_color(line: &str) -> String {
    match irc_tag_value(line, "color") {
        Some(raw) if is_hex_color(raw) => raw.to_string(),
        _ => String::new(),
    }
}

struct Privmsg {
    login: String,
    display: String,
    body: String,
}

fn is_own_privmsg(msg: &Privmsg, bot_nick: &str, display_nick: &str) -> bool {
    msg.login.eq_ignore_ascii_case(bot_nick)
        || msg.display.eq_ignore_ascii_case(bot_nick)
        || (!display_nick.is_empty() && msg.display.eq_ignore_ascii_case(display_nick))
        || (!display_nick.is_empty() && msg.login.eq_ignore_ascii_case(display_nick))
}

fn privmsg_is_mod(line: &str) -> bool {
    // Twitch also sends mod=1 when badges are missing. VIP is not staff.
    if irc_tag_value(line, "mod") == Some("1") {
        return true;
    }
    let Some(raw) = irc_tag_value(line, "badges") else {
        return false;
    };
    raw.split(',').any(|badge| {
        let name = badge.split('/').next().unwrap_or("").trim();
        name == "broadcaster" || name == "moderator"
    })
}

fn parse_privmsg(line: &str) -> Option<Privmsg> {
    let without_tags = if line.starts_with('@') {
        line.split_once(' ')?.1
    } else {
        line
    };
    let rest = without_tags.strip_prefix(':')?;
    let (prefix, after_prefix) = rest.split_once(' ')?;
    if !after_prefix.to_ascii_uppercase().starts_with("PRIVMSG ") {
        return None;
    }
    let login = prefix.split('!').next()?.to_string();
    if login.is_empty() {
        return None;
    }
    let display = display_name_from_line(line).unwrap_or_else(|| login.clone());
    let (_, body) = after_prefix.split_once(" :")?;
    Some(Privmsg {
        login,
        display,
        body: body.to_string(),
    })
}

/// Shared Chat relay of a message that did not originate in this room.
fn is_shared_chat_copy(line: &str) -> bool {
    let Some(src) = irc_tag_value(line, "source-room-id").filter(|s| !s.is_empty()) else {
        return false;
    };
    let Some(room) = irc_tag_value(line, "room-id").filter(|s| !s.is_empty()) else {
        return false;
    };
    src != room
}

fn parse_command(body: &str) -> Option<(String, String)> {
    let body = body.trim().strip_prefix('!')?;
    let mut parts = body.splitn(2, char::is_whitespace);
    let cmd = parts.next()?.to_ascii_lowercase();
    let rest = parts.next().unwrap_or("").trim().to_string();
    Some((cmd, rest))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_untagged_privmsg_nick() {
        let msg =
            parse_privmsg(":botty!botty@botty.tmi.twitch.tv PRIVMSG #streamer :hello").unwrap();
        assert_eq!(msg.login, "botty");
        assert_eq!(msg.display, "botty");
        assert_eq!(msg.body, "hello");
    }

    #[test]
    fn helix_user_parse_picks_display_and_https_photo() {
        let payload = json!({
            "data": [{
                "id": "123",
                "login": "CoolBot",
                "display_name": "Cool Bot",
                "profile_image_url": "https://static-cdn.jtvnw.net/jtv_user_pictures/bot.png"
            }]
        });
        let user = parse_helix_user(&payload).unwrap();
        assert_eq!(user.login, "coolbot");
        assert_eq!(user.display, "Cool Bot");
        assert_eq!(
            user.photo,
            "https://static-cdn.jtvnw.net/jtv_user_pictures/bot.png"
        );
        let bad = json!({
            "data": [{
                "login": "x",
                "profile_image_url": "http://insecure.example/p.png"
            }]
        });
        assert!(parse_helix_user(&bad).unwrap().photo.is_empty());
        assert!(parse_helix_user(&json!({ "data": [] })).is_none());
    }

    #[test]
    fn parse_tagged_privmsg_nick() {
        let line = "@badge-info= :alice!alice@alice.tmi.twitch.tv PRIVMSG #bob :!sr never gonna";
        let msg = parse_privmsg(line).unwrap();
        assert_eq!(msg.login, "alice");
        assert_eq!(msg.display, "alice");
        assert_eq!(msg.body, "!sr never gonna");
    }

    #[test]
    fn parse_tagged_privmsg_color() {
        let line = "@badge-info=;color=#FF69B4;display-name=Alice :alice!alice@alice.tmi.twitch.tv PRIVMSG #bob :hi";
        assert_eq!(privmsg_color(line), "#FF69B4");
        let msg = parse_privmsg(line).unwrap();
        assert_eq!(msg.login, "alice");
        assert_eq!(msg.display, "Alice");
        assert_eq!(msg.body, "hi");
    }

    #[test]
    fn display_name_unescapes_irc_tag() {
        assert_eq!(unescape_irc_tag(r"Cool\:Bot"), "Cool;Bot");
        let line = r"@display-name=Cool\sBot :coolbot!coolbot@coolbot.tmi.twitch.tv PRIVMSG #c :hi";
        let msg = parse_privmsg(line).unwrap();
        assert_eq!(msg.display, "Cool Bot");
        assert_eq!(msg.login, "coolbot");
    }

    #[test]
    fn shared_chat_copy_is_skipped() {
        let copy = "@room-id=1;source-room-id=2;id=aaa :a!a@a.tmi.twitch.tv PRIVMSG #c :!q";
        assert!(is_shared_chat_copy(copy));
        let native = "@room-id=1;source-room-id=1;id=bbb :a!a@a.tmi.twitch.tv PRIVMSG #c :!q";
        assert!(!is_shared_chat_copy(native));
        let old = "@id=ccc :a!a@a.tmi.twitch.tv PRIVMSG #c :!q";
        assert!(!is_shared_chat_copy(old));
    }

    #[test]
    fn duplicate_privmsg_id_is_remembered() {
        let hub = Hub::with_events(EventBus::new());
        assert!(!hub.already_saw_privmsg("msg-1"));
        assert!(hub.already_saw_privmsg("msg-1"));
        assert!(!hub.already_saw_privmsg("msg-2"));
    }

    #[test]
    fn history_json_newest_first_with_preview() {
        let hub = Hub::with_events(EventBus::new());
        hub.push_history(
            "Alice",
            "sr",
            "never gonna",
            "Added to queue: x.",
            None,
            Some(json!({"pass": "official", "picked": "abc"})),
            true,
        );
        hub.push_history(
            "Bob",
            "sr",
            "https://youtu.be/dQw4w9WgXcQ",
            "bad video: not playable on YouTube Music",
            Some(json!({
                "title": "Rick",
                "artist": "Astley",
                "thumb": "https://i.ytimg.com/vi/dQw4w9WgXcQ/mqdefault.jpg",
                "url": "https://youtu.be/dQw4w9WgXcQ"
            })),
            None,
            false,
        );
        let payload = hub.history_json();
        let entries = payload["entries"].as_array().unwrap();
        assert_eq!(entries.len(), 2);
        assert_eq!(entries[0]["nick"], "Bob");
        assert_eq!(entries[0]["cmd"], "sr");
        assert_eq!(entries[0]["ok"], false);
        assert_eq!(entries[0]["preview"]["title"], "Rick");
        assert_eq!(entries[1]["ok"], true);
        assert_eq!(entries[1]["nick"], "Alice");
        assert!(entries[1].get("preview").is_none());
        assert_eq!(entries[1]["trace"]["pass"], "official");
        assert!(entries[0].get("trace").is_none());
        assert!(!entries[1]["reply"]
            .as_str()
            .unwrap()
            .contains("searchTrace"));
    }

    #[test]
    fn sr_preview_youtube_url_gets_thumb() {
        let env = Envelope::ok_msg(
            "Added to queue: Song — Artist.",
            json!({"videoId": "dQw4w9WgXcQ", "title": "Song", "artist": "Artist"}),
        );
        let p = sr_preview("https://youtu.be/dQw4w9WgXcQ", &env).unwrap();
        assert_eq!(
            p["thumb"],
            "https://i.ytimg.com/vi/dQw4w9WgXcQ/mqdefault.jpg"
        );
        assert_eq!(p["title"], "Song");
    }

    #[test]
    fn sr_preview_free_text_gets_thumb_from_video_id() {
        let env = Envelope::ok_msg(
            "Added to queue: Song — Artist.",
            json!({"videoId": "dQw4w9WgXcQ", "title": "Song", "artist": "Artist"}),
        );
        let p = sr_preview("never gonna", &env).unwrap();
        assert_eq!(
            p["thumb"],
            "https://i.ytimg.com/vi/dQw4w9WgXcQ/mqdefault.jpg"
        );
        assert_eq!(p["title"], "Song");
        assert_eq!(p["url"], "");
    }

    #[test]
    fn sr_preview_youtube_fail_shows_title_and_channel() {
        let env = Envelope::fail_data(
            "bad video: not playable on YouTube Music",
            json!({
                "linkTitle": "The X-Files Opening Credits",
                "linkArtist": "Emily Hinnekens",
                "thumbnail": "https://i.ytimg.com/vi/v4-GcS1UQyg/mqdefault.jpg"
            }),
        );
        let p = sr_preview("https://www.youtube.com/watch?v=v4-GcS1UQyg", &env).unwrap();
        assert_eq!(p["title"], "The X-Files Opening Credits");
        assert_eq!(p["artist"], "Emily Hinnekens");
    }

    #[test]
    fn sr_preview_spotify_fail_still_has_url() {
        let env = Envelope::fail("sound wasn't found on YouTube Music");
        let p = sr_preview(
            "https://open.spotify.com/track/0xrRQw8nggXnf01dBqtZlN",
            &env,
        )
        .unwrap();
        assert_eq!(
            p["url"],
            "https://open.spotify.com/track/0xrRQw8nggXnf01dBqtZlN"
        );
    }

    #[test]
    fn parse_empty_and_junk_color_is_blank() {
        let empty = "@color=;display-name=Bob :bob!bob@bob.tmi.twitch.tv PRIVMSG #c :yo";
        assert_eq!(privmsg_color(empty), "");
        let junk = "@color=red :bob!bob@bob.tmi.twitch.tv PRIVMSG #c :yo";
        assert_eq!(privmsg_color(junk), "");
        let untagged = ":bob!bob@bob.tmi.twitch.tv PRIVMSG #c :yo";
        assert_eq!(privmsg_color(untagged), "");
    }

    #[test]
    fn nick_can_differ_from_join_channel() {
        let cfg = Config {
            twitch_channel: "streamer".into(),
            twitch_oauth: "oauth:secret".into(),
            twitch_nick: "MyBot".into(),
            ..Config::default()
        };
        let (channel, _, nick) = creds_from_config(&cfg).unwrap();
        assert_eq!(channel, "streamer");
        assert_eq!(nick, "mybot");
    }

    #[test]
    fn empty_nick_defaults_to_channel() {
        let cfg = Config {
            twitch_channel: "#Streamer".into(),
            twitch_oauth: "token".into(),
            twitch_nick: "  ".into(),
            ..Config::default()
        };
        let (channel, _, nick) = creds_from_config(&cfg).unwrap();
        assert_eq!(channel, "streamer");
        assert_eq!(nick, "streamer");
    }

    #[test]
    fn sanitize_strips_crlf_and_caps() {
        assert_eq!(sanitize_privmsg(" hi\r\nthere "), "hithere");
        assert_eq!(sanitize_privmsg(&"a".repeat(600)).len(), MAX_PRIVMSG);
        assert!(sanitize_privmsg("  \n").is_empty());
    }

    #[test]
    fn aliases_map_to_canonical_ids() {
        assert_eq!(canonical_command("sr"), Some("sr"));
        assert_eq!(canonical_command("songrequest"), Some("sr"));
        assert_eq!(canonical_command("q"), Some("q"));
        assert_eq!(canonical_command("queue"), Some("q"));
        assert_eq!(canonical_command("si"), Some("si"));
        assert_eq!(canonical_command("songinfo"), Some("si"));
        assert_eq!(canonical_command("song"), Some("si"));
        assert_eq!(canonical_command("jb"), Some("jb"));
        assert_eq!(canonical_command("jukeboks"), Some("jb"));
        assert_eq!(canonical_command("when"), Some("when"));
        assert_eq!(canonical_command("w"), Some("when"));
        assert_eq!(canonical_command("wrongsong"), Some("wrongsong"));
        assert_eq!(canonical_command("ws"), Some("wrongsong"));
        assert_eq!(canonical_command("skip"), Some("skip"));
        assert_eq!(canonical_command("sk"), Some("skip"));
        assert_eq!(canonical_command("help"), None);
        assert!(privmsg_is_mod(
            "@badges=moderator/1,subscriber/0 :m!m@m.tmi.twitch.tv PRIVMSG #c :!skip"
        ));
        assert!(privmsg_is_mod(
            "@badges=broadcaster/1 :s!s@s.tmi.twitch.tv PRIVMSG #c :!skip"
        ));
        assert!(!privmsg_is_mod(
            "@badges=vip/1 :v!v@v.tmi.twitch.tv PRIVMSG #c :!skip"
        ));
        assert!(privmsg_is_mod(
            "@mod=1 :m!m@m.tmi.twitch.tv PRIVMSG #c :!skip"
        ));
        assert!(!privmsg_is_mod(
            "@mod=0;badges=vip/1 :v!v@v.tmi.twitch.tv PRIVMSG #c :!skip"
        ));
        assert!(!privmsg_is_mod(":a!a@a.tmi.twitch.tv PRIVMSG #c :!skip"));
        assert_eq!(
            jb_reply(&Config::default(), "tew020"),
            "@tew020 Jukeboks, request a song! !sr / !songrequest <song>, !q / !queue, !si / !song / !songinfo, !w / !when, !ws / !wrongsong, !jb / !jukeboks. Mods: !sk / !skip"
        );
        let vars = ChatVars {
            song: "Artist - Title".into(),
            position: "3".into(),
            wait: "4:20".into(),
            mention: mention("user"),
            user: "user".into(),
            ..ChatVars::default()
        };
        assert_eq!(
            Config::default().fill_chat("srAdded", &vars),
            "@user Added to queue: Artist - Title. #3 in queue ~4:20 until play."
        );
    }

    #[test]
    fn disconnect_drops_unstarted_jobs() {
        let hub = Hub::with_events(EventBus::new());
        let cfg = Config::default();
        assert_eq!(
            hub.try_enqueue_cmd(&cfg, "alice", "sr", "a", false),
            CmdEnqueue::Accepted
        );
        hub.disconnect();
        assert_eq!(hub.pending_jobs(), 0);
        assert!(!hub.wanted());
    }

    #[test]
    fn enqueue_skips_when_commands_off() {
        let hub = Hub::with_events(EventBus::new());
        let mut cfg = Config::default();
        cfg.twitch_commands_enabled = false;
        assert_eq!(
            hub.try_enqueue_cmd(&cfg, "alice", "sr", "song", false),
            CmdEnqueue::Ignored
        );
        assert_eq!(hub.pending_jobs(), 0);
    }

    #[test]
    fn gcd_blocks_everyone_ucd_blocks_user() {
        let hub = Hub::with_events(EventBus::new());
        let mut cfg = Config::default();
        cfg.twitch_commands.get_mut("sr").unwrap().gcd = 30;
        assert_eq!(
            hub.try_enqueue_cmd(&cfg, "alice", "sr", "a", false),
            CmdEnqueue::Accepted
        );
        assert_eq!(
            hub.try_enqueue_cmd(&cfg, "bob", "sr", "b", false),
            CmdEnqueue::Ignored
        );
        hub.clear_jobs();
        cfg.twitch_commands.get_mut("sr").unwrap().gcd = 0;
        cfg.twitch_commands.get_mut("sr").unwrap().ucd = 30;
        assert_eq!(
            hub.try_enqueue_cmd(&cfg, "alice", "sr", "c", false),
            CmdEnqueue::Ignored
        );
        assert_eq!(
            hub.try_enqueue_cmd(&cfg, "bob", "sr", "d", false),
            CmdEnqueue::Accepted
        );
    }

    #[test]
    fn cmd_jobs_are_fifo() {
        let hub = Hub::with_events(EventBus::new());
        let cfg = Config::default();
        assert_eq!(
            hub.try_enqueue_cmd(&cfg, "alice", "sr", "a", false),
            CmdEnqueue::Accepted
        );
        assert_eq!(
            hub.try_enqueue_cmd(&cfg, "alice", "q", "", false),
            CmdEnqueue::Accepted
        );
        assert_eq!(
            hub.try_enqueue_cmd(&cfg, "alice", "si", "", false),
            CmdEnqueue::Accepted
        );
        let first = hub.pop_job().unwrap();
        assert_eq!(first.id, "sr");
        assert_eq!(first.nick, "alice");
        assert_eq!(hub.pop_job().unwrap().id, "q");
        assert_eq!(hub.pop_job().unwrap().id, "si");
        assert!(hub.pop_job().is_none());
    }

    #[test]
    fn cmd_queue_caps_per_viewer_and_total() {
        let hub = Hub::with_events(EventBus::new());
        let cfg = Config::default();
        for i in 0..MAX_CMD_PER_VIEWER {
            assert_eq!(
                hub.try_enqueue_cmd(&cfg, "alice", "sr", &i.to_string(), false),
                CmdEnqueue::Accepted
            );
        }
        assert_eq!(hub.pending_jobs(), MAX_CMD_PER_VIEWER);
        assert_eq!(
            hub.try_enqueue_cmd(&cfg, "Alice", "sr", "fifth", false),
            CmdEnqueue::Busy
        );
        assert_eq!(
            hub.try_enqueue_cmd(&cfg, "bob", "sr", "still-ok", false),
            CmdEnqueue::Accepted
        );
        assert_eq!(hub.pending_jobs(), MAX_CMD_PER_VIEWER + 1);
        hub.clear_jobs();
        for viewer in 0..(MAX_CMD_JOBS / MAX_CMD_PER_VIEWER) {
            let nick = format!("v{viewer}");
            for i in 0..MAX_CMD_PER_VIEWER {
                assert_eq!(
                    hub.try_enqueue_cmd(&cfg, &nick, "sr", &i.to_string(), false),
                    CmdEnqueue::Accepted
                );
            }
        }
        assert_eq!(hub.pending_jobs(), MAX_CMD_JOBS);
        assert_eq!(
            hub.try_enqueue_cmd(&cfg, "late", "sr", "too-many", false),
            CmdEnqueue::Busy
        );
        assert_eq!(hub.pending_jobs(), MAX_CMD_JOBS);
        let first = hub.pop_job().unwrap();
        assert_eq!(first.nick, "v0");
        assert_eq!(first.args, "0");
        assert_eq!(hub.pop_job().unwrap().nick, "v1");
    }

    #[test]
    fn cmd_jobs_round_robin_across_viewers() {
        let hub = Hub::with_events(EventBus::new());
        let cfg = Config::default();
        assert_eq!(
            hub.try_enqueue_cmd(&cfg, "alice", "sr", "a", false),
            CmdEnqueue::Accepted
        );
        assert_eq!(
            hub.try_enqueue_cmd(&cfg, "alice", "q", "", false),
            CmdEnqueue::Accepted
        );
        assert_eq!(
            hub.try_enqueue_cmd(&cfg, "bob", "si", "", false),
            CmdEnqueue::Accepted
        );
        let first = hub.pop_job().unwrap();
        assert_eq!(first.nick, "alice");
        assert_eq!(first.id, "sr");
        let second = hub.pop_job().unwrap();
        assert_eq!(second.nick, "bob");
        assert_eq!(second.id, "si");
        let third = hub.pop_job().unwrap();
        assert_eq!(third.nick, "alice");
        assert_eq!(third.id, "q");
        assert!(hub.pop_job().is_none());
    }

    #[test]
    fn stale_ready_key_does_not_hide_the_next_job() {
        let hub = Hub::with_events(EventBus::new());
        let cfg = Config::default();
        assert_eq!(
            hub.try_enqueue_cmd(&cfg, "bob", "q", "", false),
            CmdEnqueue::Accepted
        );
        {
            let mut s = hub.inner.lock().unwrap();
            s.ready.push_front("ghost".into());
        }
        let job = hub.pop_job().expect("bob still waiting");
        assert_eq!(job.nick, "bob");
        assert_eq!(job.id, "q");
        assert!(hub.pop_job().is_none());
    }

    #[test]
    fn gcd_stamps_on_accept() {
        let hub = Hub::with_events(EventBus::new());
        let mut cfg = Config::default();
        cfg.twitch_commands.get_mut("sr").unwrap().gcd = 30;
        assert_eq!(
            hub.try_enqueue_cmd(&cfg, "alice", "sr", "a", false),
            CmdEnqueue::Accepted
        );
        assert_eq!(
            hub.try_enqueue_cmd(&cfg, "bob", "sr", "b", false),
            CmdEnqueue::Ignored
        );
        assert_eq!(hub.pending_jobs(), 1);
    }

    #[test]
    fn duplicate_command_from_same_user_is_dropped() {
        let hub = Hub::with_events(EventBus::new());
        let cfg = Config::default();
        assert_eq!(
            hub.try_enqueue_cmd(&cfg, "Alice", "q", "", false),
            CmdEnqueue::Accepted
        );
        assert_eq!(
            hub.try_enqueue_cmd(&cfg, "alice", "q", "", false),
            CmdEnqueue::Ignored
        );
        assert_eq!(hub.pending_jobs(), 1);
        assert_eq!(
            hub.try_enqueue_cmd(&cfg, "bob", "q", "", false),
            CmdEnqueue::Accepted
        );
        assert_eq!(hub.pending_jobs(), 2);
    }

    #[test]
    fn identical_outbound_is_dropped_after_a_successful_send() {
        let hub = Hub::with_events(EventBus::new());
        {
            let mut s = hub.inner.lock().unwrap();
            s.connected = true;
        }
        hub.enqueue_send("Added to queue: x.").unwrap();
        hub.enqueue_send("Added to queue: x.").unwrap();
        let first = hub.pop_outbound().unwrap();
        hub.note_sent(&first);
        assert!(hub.pop_outbound().is_none());
        assert!(hub.is_recent_outbound("Added to queue: x."));
    }

    #[test]
    fn own_privmsg_matches_display_name() {
        let msg = Privmsg {
            login: "tmi.twitch.tv".into(),
            display: "MyBot".into(),
            body: "ok".into(),
        };
        assert!(is_own_privmsg(&msg, "mybot", "MyBot"));
        let other = Privmsg {
            login: "alice".into(),
            display: "Alice".into(),
            body: "!q".into(),
        };
        assert!(!is_own_privmsg(&other, "mybot", "MyBot"));
        // Guest socket keeps this so twitch.tv lines from the same account run.
        assert!(is_own_privmsg(&msg, "mybot", "MyBot"));
    }

    #[test]
    fn justinfan_nick_is_prefix_plus_digits() {
        let n = justinfan_nick();
        let rest = n.strip_prefix("justinfan").expect("prefix");
        assert!(!rest.is_empty());
        assert!(rest.bytes().all(|b| b.is_ascii_digit()));
    }

    #[test]
    fn cooldown_zero_never_blocks() {
        assert!(!cooldown_hit(Some(Instant::now()), Instant::now(), 0));
        assert!(!cooldown_hit(None, Instant::now(), 10));
    }

    #[test]
    fn authorize_url_includes_scopes_state_and_pkce() {
        let url = authorize_url(
            "http://localhost:42420/api/twitch/callback",
            "st-1",
            "challenge-abc",
        )
        .unwrap();
        assert!(url.contains(&format!("client_id={TWITCH_CLIENT_ID}")));
        assert!(url.contains("response_type=code"));
        assert!(url.contains("chat%3Aread"));
        assert!(url.contains("force_verify=true"));
        assert!(url.contains("state=st-1"));
        assert!(url.contains("code_challenge=challenge-abc"));
        assert!(url.contains("code_challenge_method=S256"));
    }

    #[test]
    fn pkce_challenge_matches_rfc7636() {
        assert_eq!(
            pkce_challenge("dBjftJeZ4CVP-mB92K27uhbUJU1p1r_wW1gFWFOEjXk"),
            "E9Melhoa2OwvFrEMTJguCHaoeK1t8URWbuGJSstw-cM"
        );
    }

    #[test]
    fn oauth_start_roundtrip_keeps_verifier() {
        let hub = Hub::with_events(EventBus::new());
        let redirect = "http://localhost:42420/api/twitch/callback";
        let url = hub.begin_oauth(redirect).unwrap();
        let parsed = Url::parse(&url).unwrap();
        let state = parsed
            .query_pairs()
            .find(|(k, _)| k == "state")
            .map(|(_, v)| v.into_owned())
            .unwrap();
        let challenge = parsed
            .query_pairs()
            .find(|(k, _)| k == "code_challenge")
            .map(|(_, v)| v.into_owned())
            .unwrap();
        let (got_redirect, verifier) = hub.take_oauth_redirect(&state).unwrap();
        assert_eq!(got_redirect, redirect);
        assert_eq!(pkce_challenge(&verifier), challenge);
    }

    #[test]
    fn apply_token_payload_sets_access_and_refresh() {
        let mut cfg = Config::default();
        apply_token_payload(
            &mut cfg,
            &json!({
                "access_token": "acc",
                "refresh_token": "ref",
                "expires_in": 14400
            }),
        )
        .unwrap();
        assert_eq!(cfg.twitch_oauth, "acc");
        assert_eq!(cfg.twitch_refresh_token, "ref");
        assert!(cfg.twitch_oauth_expires_at > 0);
    }

    #[test]
    fn oauth_state_is_not_repeated() {
        let a = random_state();
        assert_eq!(a.len(), 32);
        assert_ne!(a, random_state());
    }

    #[test]
    fn bare_token_strips_prefix() {
        assert_eq!(bare_token("oauth:abc"), "abc");
        assert_eq!(bare_token("abc"), "abc");
    }

    #[test]
    fn auto_connect_needs_channel_and_token_or_refresh() {
        let mut cfg = Config::default();
        cfg.twitch_channel = "streamer".into();
        assert!(!can_auto_connect(&cfg));
        cfg.twitch_refresh_token = "r".into();
        assert!(can_auto_connect(&cfg));
    }

    #[test]
    fn clear_twitch_account_stops_auto_connect() {
        let mut cfg = Config::default();
        cfg.twitch_channel = "streamer".into();
        cfg.twitch_oauth = "acc".into();
        cfg.twitch_refresh_token = "ref".into();
        cfg.twitch_oauth_expires_at = 99;
        cfg.twitch_nick = "bot".into();
        cfg.twitch_client_secret = "sec".into();
        assert!(can_auto_connect(&cfg));
        clear_twitch_account(&mut cfg);
        assert!(!can_auto_connect(&cfg));
        assert!(cfg.twitch_oauth.is_empty());
        assert!(cfg.twitch_refresh_token.is_empty());
        assert_eq!(cfg.twitch_oauth_expires_at, 0);
        assert!(cfg.twitch_nick.is_empty());
        assert_eq!(cfg.twitch_channel, "streamer");
        assert_eq!(cfg.twitch_client_secret, "sec");
    }

    #[test]
    fn token_fields_omit_empty_secret() {
        let fields = token_fields(&[("grant_type", "refresh_token")], "  ");
        assert!(fields
            .iter()
            .any(|(k, v)| *k == "client_id" && *v == TWITCH_CLIENT_ID));
        assert!(fields
            .iter()
            .any(|(k, v)| *k == "grant_type" && *v == "refresh_token"));
        assert!(!fields.iter().any(|(k, _)| *k == "client_secret"));
    }

    #[test]
    fn token_fields_include_secret_when_set() {
        let fields = token_fields(&[("code", "abc")], "s3cret");
        assert_eq!(
            fields
                .iter()
                .find(|(k, _)| *k == "client_secret")
                .map(|(_, v)| *v),
            Some("s3cret")
        );
        assert_eq!(fields[0], ("client_id", TWITCH_CLIENT_ID));
    }

    #[test]
    fn welcome_line_is_numeric_001() {
        assert!(is_welcome(":tmi.twitch.tv 001 botty :Welcome, GLHF!"));
        assert!(!is_welcome(":tmi.twitch.tv 002 botty :your host"));
        assert!(!is_welcome("PING :tmi.twitch.tv"));
    }

    #[test]
    fn userstate_is_not_a_privmsg() {
        assert!(is_userstate_line(
            "@display-name=MyBot :tmi.twitch.tv GLOBALUSERSTATE"
        ));
        assert!(is_userstate_line(
            "@display-name=MyBot :tmi.twitch.tv USERSTATE #streamer"
        ));
        assert!(!is_userstate_line(
            "@display-name=Alice :alice!alice@alice.tmi.twitch.tv PRIVMSG #c :look at USERSTATE"
        ));
    }

    #[test]
    fn chat_sr_success_fills_query() {
        use crate::config::Store;
        use crate::server::App;

        let dir = std::env::temp_dir().join(format!(
            "jb2-sr-query-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .expect("clock")
                .as_nanos()
        ));
        std::fs::create_dir_all(&dir).expect("dir");
        let store = Store::new(dir.join("jb2.sqlite")).expect("store");
        store
            .update(|cfg| {
                cfg.chat_messages.insert(
                    "srAdded".into(),
                    "{mention}{query} {song} #{position} ~{wait}".into(),
                );
                Ok(())
            })
            .expect("save");
        let app = App::new(store, std::path::PathBuf::from("webroot"));
        let env = Envelope::ok_msg(
            "ignored",
            json!({
                "title": "Title",
                "artist": "Artist",
                "videoId": "vid",
                "position": 3,
                "wait": "4:20"
            }),
        );
        assert_eq!(
            chat_sr_text(&app, &env, "Alice", "artist title"),
            "@Alice artist title Artist - Title #3 ~4:20"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }
}
