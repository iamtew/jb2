//! InnerTube player + stream pick. AAC in MP4 only (rodio/symphonia).

use serde_json::{json, Value};
use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use super::sig;

const SEARCH_URL: &str = "https://music.youtube.com/youtubei/v1/search?prettyPrint=false";
const SUGGEST_URL: &str =
    "https://music.youtube.com/youtubei/v1/music/get_search_suggestions?prettyPrint=false";
const PLAYER_URL: &str = "https://music.youtube.com/youtubei/v1/player?prettyPrint=false";
const PLAYER_URL_WWW: &str = "https://www.youtube.com/youtubei/v1/player?prettyPrint=false";
const ORIGIN: &str = "https://music.youtube.com";
const CLIENT_VER: &str = "1.20250409.01.00";
/// ponytail: the wait starts on the second miss. Shorter if a bad page should be retried per open.
const JS_RETRY_AFTER: Duration = Duration::from_secs(5);
/// Cipher page patches this export. A body without it is not the player script.
const PLAYER_JS_EXPORT: &str = "})(_yt_player)";
/// Homepage `client` and `user` for browse. Search keeps its own copy on Innertube.
static BROWSE_CTX: Mutex<Option<(Value, Value)>> = Mutex::new(None);

/// Stored homepage client and user. None until the Music page parse succeeds.
pub(crate) fn homepage_browse_context() -> Option<(Value, Value)> {
    BROWSE_CTX.lock().ok().and_then(|slot| slot.clone())
}

fn store_browse_context(ctx: &Value) {
    let Some(client) = ctx.get("client").cloned() else {
        return;
    };
    let user = ctx.get("user").cloned().unwrap_or_else(|| json!({}));
    if let Ok(mut slot) = BROWSE_CTX.lock() {
        *slot = Some((client, user));
    }
}
pub const UA_WEB: &str = crate::ytm::INNERTUBE_UA;
const UA_ANDROID_YT: &str = "com.google.android.youtube/21.26.364 (Linux; U; Android 11) gzip";
const UA_ANDROID_VR: &str = "com.google.android.apps.youtube.vr.oculus/1.65.10 (Linux; U; Android 12L; eureka-user Build/SQ3A.220605.009.A1) gzip";
const UA_IOS_PROD: &str =
    "com.google.ios.youtubeproducer/0.147.945 (iPhone16,2; U; CPU iOS 18_3_2 like Mac OS X;)";
const UA_VISION: &str = "Mozilla/5.0 (Macintosh; Intel Mac OS X 15_7_3) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/26.0 Safari/605.1.15";
const UA_TV: &str = "Mozilla/5.0 (ChromiumStylePlatform) Cobalt/Version";
const WWW_ORIGIN: &str = "https://www.youtube.com";

#[derive(Clone, Copy)]
enum SessionHdr {
    None,
    Music,
    Www,
}

#[derive(Clone)]
pub struct Innertube {
    version: Arc<Mutex<Option<String>>>,
    /// `hl` and `gl` from the Music homepage. Fallback when the page context
    /// did not parse. The player does not use this.
    locale: Arc<Mutex<Option<(String, String)>>>,
    /// Homepage `client`, `user`, and `request`. Search posts this.
    page_ctx: Arc<Mutex<Option<Value>>>,
    /// `coldConfigData`, `coldHashData`, and `hotHashData` from that same HTML.
    /// Merged onto `client.configInfo` at send. Not logged.
    gcf: Arc<Mutex<Option<GcfHashes>>>,
    /// `INNERTUBE_API_KEY` from that same page. Search URL only. Not the pot key.
    search_key: Arc<Mutex<Option<String>>>,
    sts: Arc<Mutex<Option<u64>>>,
    player_js: Arc<Mutex<Option<String>>>,
    /// Held across the Music-page download so boot, play, and the cipher poll share one fetch.
    js_gate: Arc<Mutex<()>>,
    /// Misses since the last stored script. The wait starts on the second miss.
    js_retry: Arc<Mutex<JsMiss>>,
    /// Client tag that last returned this ceiling's itag. Tried first next open.
    last_client: Arc<Mutex<Option<&'static str>>>,
}

fn usable_player_js(js: &str) -> bool {
    js.len() > 1000 && js.contains(PLAYER_JS_EXPORT)
}

struct JsMiss {
    n: u8,
    at: Option<Instant>,
}

fn reject_waits(misses: u8, since: Option<Duration>) -> bool {
    misses >= 2 && since.is_some_and(|d| d < JS_RETRY_AFTER)
}

/// Marks `js_retry` unless the download stored a script.
struct JsRetry<'a> {
    tube: &'a Innertube,
    keep: bool,
}

impl Drop for JsRetry<'_> {
    fn drop(&mut self) {
        if self.keep {
            return;
        }
        if let Ok(mut slot) = self.tube.js_retry.lock() {
            slot.n = slot.n.saturating_add(1);
            if slot.n >= 2 {
                slot.at = Some(Instant::now());
            }
        }
    }
}

impl Innertube {
    pub fn new() -> Self {
        Self {
            version: Arc::new(Mutex::new(None)),
            locale: Arc::new(Mutex::new(None)),
            page_ctx: Arc::new(Mutex::new(None)),
            gcf: Arc::new(Mutex::new(None)),
            search_key: Arc::new(Mutex::new(None)),
            sts: Arc::new(Mutex::new(None)),
            player_js: Arc::new(Mutex::new(None)),
            js_gate: Arc::new(Mutex::new(())),
            js_retry: Arc::new(Mutex::new(JsMiss { n: 0, at: None })),
            last_client: Arc::new(Mutex::new(None)),
        }
    }

    pub fn player_js(&self) -> Option<String> {
        self.player_js.lock().ok().and_then(|s| s.clone())
    }

    pub fn audio_urls(
        &self,
        video_id: &str,
        ceiling: AudioCeiling,
    ) -> Result<Vec<PickedAudio>, String> {
        self.ensure_player_js();
        // WEB googlevideo wants a GVS poToken. Mobile plaintext is 140.
        // Signed-in: TVHTML5 + cookies, then WEB_REMIX.
        let signed_in = signed_in_now();
        let mut attempts: Vec<(&str, Value, Option<&str>, SessionHdr)> = vec![
            (
                PLAYER_URL_WWW,
                self.ios_producer(),
                Some(UA_IOS_PROD),
                SessionHdr::None,
            ),
            (
                PLAYER_URL_WWW,
                self.android_vr(),
                Some(UA_ANDROID_VR),
                SessionHdr::None,
            ),
            (
                PLAYER_URL_WWW,
                self.android(),
                Some(UA_ANDROID_YT),
                SessionHdr::None,
            ),
            (
                PLAYER_URL_WWW,
                self.visionos(),
                Some(UA_VISION),
                SessionHdr::None,
            ),
        ];
        if signed_in {
            attempts.push((PLAYER_URL_WWW, self.tvhtml5(), Some(UA_TV), SessionHdr::Www));
        }
        attempts.push((
            PLAYER_URL,
            self.web_remix(),
            Some(UA_WEB),
            SessionHdr::Music,
        ));
        // One player call when the last winner still works. A miss keeps the same list.
        // WEB/TV need a session. Signed out, leave them in place so mobile stays first.
        if let Some(tag) = self.last_client.lock().ok().and_then(|slot| *slot) {
            if let Some(i) = attempts
                .iter()
                .position(|(_, _, ua, _)| client_tag(ua.unwrap_or(UA_WEB)) == tag)
            {
                let needs_session = attempts[i].2.is_some_and(session_cdn);
                if i > 0 && (signed_in || !needs_session) {
                    let first = attempts.remove(i);
                    attempts.insert(0, first);
                }
            }
        }
        let mut last = "no playable audio URL from Innertube".to_string();
        let mut login = None;
        let mut reason = None;
        let mut ranked: Vec<(PickedStream, &'static str)> = Vec::new();
        let mut resolved: HashMap<String, Result<String, String>> = HashMap::new();
        let mut hit: Option<&'static str> = None;
        let sts = self
            .sts
            .lock()
            .ok()
            .and_then(|slot| *slot)
            .unwrap_or_else(signature_timestamp);
        for (url, context, ua, session) in attempts {
            let body = json!({
                "context": context,
                "videoId": video_id,
                "contentCheckOk": true,
                "racyCheckOk": true,
                "playbackContext": {
                    "contentPlaybackContext": {
                        "html5Preference": "HTML5_PREF_WANTS",
                        "signatureTimestamp": sts
                    }
                }
            });
            match fetch_player(url, body, ua, session) {
                Ok(v) => {
                    let ua_s = ua.unwrap_or(UA_WEB);
                    let itags: Vec<i64> = ranked_audio_streams(&v).iter().map(|s| s.itag).collect();
                    crate::log(format!(
                        "player itags {} {itags:?} poToken={} playability={:?}",
                        client_tag(ua_s),
                        v.to_string().contains("poToken"),
                        playability_reason(&v)
                    ));
                    for stream in ranked_audio_streams(&v) {
                        if ranked.iter().any(|(s, _)| s.url == stream.url) {
                            continue;
                        }
                        ranked.push((stream, ua_s));
                    }
                    // Low keeps looking for plaintext 139. Signed-in stops on a ceiling
                    // itag that resolves (high = 141, so plaintext 140 does not end the
                    // walk). A failed cipher unwrap keeps the walk going. Unsigned
                    // non-low still stops on the first plaintext 140.
                    if ready_to_stop(&ranked, ceiling, signed_in, &mut resolved) {
                        hit = Some(client_tag(ua_s));
                        break;
                    }
                    if let Some(why) = playability_reason(&v) {
                        if why.starts_with("LOGIN_REQUIRED") {
                            login = Some(why);
                        } else if reason.is_none() {
                            reason = Some(why);
                        }
                    }
                }
                Err(err) => {
                    crate::log(format!(
                        "player {} err {}",
                        client_tag(ua.unwrap_or(UA_WEB)),
                        err.chars().take(160).collect::<String>()
                    ));
                    if reason.is_none() && login.is_none() {
                        last = err;
                    }
                }
            }
        }
        apply_ceiling(&mut ranked, ceiling);
        // One mint per open. Bind to the video id: datasyncId 403s the CDN.
        // Unsigned and Normal can land on WEB if the mobile clients miss.
        let pot = if ranked.iter().any(|(s, ua)| s.audio && web_cdn(ua)) {
            match mint_gvs_pot(video_id, video_id) {
                Ok(p) => Some(p),
                Err(e) => {
                    crate::log(format!("gvs pot: {e}"));
                    None
                }
            }
        } else {
            None
        };
        let mut out = Vec::new();
        for (stream, ua) in ranked {
            // WEB used to keep only itag 141. Audio itags stay so Normal/Low
            // can fall through to WEB. Skip video before unwrap: a High WEB
            // reply still ranks muxed itags, and each unwrap can take the page.
            if web_cdn(ua) && !stream.audio {
                continue;
            }
            match resolve_cached(&mut resolved, &stream) {
                Ok(url) => {
                    let label = format_audio_stream(stream.itag, stream.bitrate, &stream.quality);
                    if web_cdn(ua) {
                        // Open with pot= first. Bare URL stays as the fallback
                        // if that token is rejected.
                        let bare = drop_query(&drop_query(&url, "pot"), "potc");
                        if stream.itag == 141 {
                            crate::log(format!(
                                "web 141 keys {}",
                                query_pairs(bare.split_once('?').map(|(_, q)| q).unwrap_or(""))
                                    .into_iter()
                                    .map(|(k, _)| k)
                                    .collect::<Vec<_>>()
                                    .join(",")
                            ));
                        }
                        if let Some(p) = pot.as_deref() {
                            out.push(picked(
                                set_query(&set_query(&bare, "pot", p), "potc", "1"),
                                ua,
                                &stream,
                                label.clone(),
                            ));
                        }
                        out.push(picked(bare, ua, &stream, label));
                    } else {
                        out.push(picked(url, ua, &stream, label));
                    }
                }
                Err(err) => last = err,
            }
        }
        crate::log(format!(
            "audio pick {video_id}: {}",
            out.iter()
                .map(|p| format!("{}k itag {}", (p.bitrate + 500) / 1000, p.itag))
                .collect::<Vec<_>>()
                .join(", ")
        ));
        if !out.is_empty() {
            let tag = hit.unwrap_or_else(|| client_tag(out[0].ua));
            self.remember_client(tag);
            return Ok(out);
        }
        if let Some(why) = login {
            return Err(format!(
                "{why}; this video needs a signed-in YouTube session"
            ));
        }
        Err(reason.unwrap_or(last))
    }

    pub fn prime(&self) {
        self.ensure_player_js();
    }

    /// Mixed page: query only, no Songs chip. Posts the homepage context, the
    /// cold and hot hashes from that page, and the fields the Music page adds
    /// when it sends. No page yet: `hl=en` and no `gl`. The player still sends `gl=US`.
    pub fn search(&self, query: &str) -> Result<Value, String> {
        self.search_body(json!({ "query": query }))
    }

    /// Next page of a mixed search. Same POST as [`search`], continuation instead of `query`.
    pub fn search_continuation(&self, continuation: &str) -> Result<Value, String> {
        self.search_body(json!({ "continuation": continuation }))
    }

    fn search_body(&self, extra: Value) -> Result<Value, String> {
        // The homepage fetch also stores the search context. A primed player skips the GET.
        self.ensure_player_js();
        let page = self.page_ctx.lock().ok().and_then(|slot| slot.clone());
        let locale = self.locale.lock().ok().and_then(|slot| slot.clone());
        let key = self.search_key.lock().ok().and_then(|slot| slot.clone());
        let hashes = self.gcf.lock().ok().and_then(|slot| slot.clone());
        let locale_pair = locale.as_ref().map(|(hl, gl)| (hl.as_str(), gl.as_str()));
        let query = extra
            .get("query")
            .and_then(|q| q.as_str())
            .map(str::to_string);
        // The open list is whatever the search box already fetched. `!sr` has no
        // box, so this is that call. A miss keeps the list empty and search still runs.
        let suggestions = if let Some(query) = query.as_deref() {
            let ctx = fill_context(
                page.clone()
                    .unwrap_or_else(|| search_context(&self.client_version(), locale_pair)),
                hashes.as_ref(),
            );
            open_suggestions(query, &ctx, key.as_deref())
        } else {
            Vec::new()
        };
        let (url, body) = search_post(
            page,
            &self.client_version(),
            locale_pair,
            key.as_deref(),
            hashes.as_ref(),
            &suggestions,
            extra,
        );
        post_json(&url, body, Some(UA_WEB), SessionHdr::Music)
            .map_err(|err| hide_api_key(err, key.as_deref()))
    }

    fn remember_client(&self, tag: &'static str) {
        if let Ok(mut slot) = self.last_client.lock() {
            *slot = Some(tag);
        }
    }

    fn ensure_player_js(&self) {
        #[cfg(test)]
        if player_script_on() {
            return;
        }
        // ponytail: play waits out an in-flight GET. Drop the wait on the cipher poll if that stall shows up.
        let _gate = self.js_gate.lock().unwrap_or_else(|e| e.into_inner());
        let cached = self
            .player_js
            .lock()
            .ok()
            .is_some_and(|slot| slot.is_some());
        if cached {
            return;
        }
        let waiting = self
            .js_retry
            .lock()
            .ok()
            .is_some_and(|slot| reject_waits(slot.n, slot.at.map(|at| at.elapsed())));
        if waiting {
            return;
        }
        // Drop marks a reject at the moment of failure, including every early return.
        let mut retry = JsRetry {
            tube: self,
            keep: false,
        };
        crate::log("player js: fetch");
        let Ok(resp) = attach_cookie(
            ureq::get("https://music.youtube.com/")
                .set("User-Agent", UA_WEB)
                .set("Accept-Language", "en")
                .timeout(Duration::from_secs(15)),
        )
        .call() else {
            return;
        };
        let Ok(text) = resp.into_string() else {
            return;
        };
        // Search uses this even when the script GET fails. sts stays with the script.
        if let Some(ver) = extract_client_version(&text) {
            if let Ok(mut slot) = self.version.lock() {
                *slot = Some(ver);
            }
        }
        if let Some(pair) = music_page_locale(&text) {
            if let Ok(mut slot) = self.locale.lock() {
                *slot = Some(pair);
            }
        }
        // Search posts this even when the script GET fails. Do not log the token or the key.
        if let Some(ctx) = homepage_search_context(&text) {
            store_browse_context(&ctx);
            if let Ok(mut slot) = self.page_ctx.lock() {
                *slot = Some(ctx);
                crate::log("search: homepage context");
            }
        }
        if let Some(key) = innertube_api_key(&text) {
            if let Ok(mut slot) = self.search_key.lock() {
                *slot = Some(key);
            }
        }
        // Same HTML as the context. A later search does not GET again. Do not log these.
        if let Some(hashes) = gcf_hashes(&text) {
            if let Ok(mut slot) = self.gcf.lock() {
                *slot = Some(hashes);
            }
        }
        if let Some(js_url) = extract_player_js_url(&text) {
            if let Ok(js) = attach_cookie(
                ureq::get(&js_url)
                    .set("User-Agent", UA_WEB)
                    .timeout(Duration::from_secs(20)),
            )
            .call()
            {
                if let Ok(js) = js.into_string() {
                    // Same bar as the cipher page. A short body or a page with no export must not stick.
                    if !usable_player_js(&js) {
                        return;
                    }
                    let sts = extract_player_sts(&js);
                    if let Ok(mut slot) = self.player_js.lock() {
                        *slot = Some(js);
                    } else {
                        return;
                    }
                    if let Some(sts) = sts {
                        if let Ok(mut slot) = self.sts.lock() {
                            *slot = Some(sts);
                        }
                    }
                    retry.keep = true;
                    if let Ok(mut slot) = self.js_retry.lock() {
                        *slot = JsMiss { n: 0, at: None };
                    }
                    crate::log("player js: ready");
                }
            }
        }
    }

    fn client_version(&self) -> String {
        self.version
            .lock()
            .ok()
            .and_then(|ver| ver.clone())
            .filter(|ver| !ver.is_empty())
            .unwrap_or_else(|| CLIENT_VER.to_string())
    }

    fn web_remix(&self) -> Value {
        json!({
            "client": {
                "clientName": "WEB_REMIX",
                "clientVersion": self.client_version(),
                "hl": "en",
                "gl": "US"
            }
        })
    }

    fn android(&self) -> Value {
        json!({
            "client": {
                "clientName": "ANDROID",
                "clientVersion": "21.26.364",
                "androidSdkVersion": 30,
                "osName": "Android",
                "osVersion": "11",
                "hl": "en",
                "gl": "US"
            }
        })
    }

    fn android_vr(&self) -> Value {
        json!({
            "client": {
                "clientName": "ANDROID_VR",
                "clientVersion": "1.65.10",
                "deviceMake": "Oculus",
                "deviceModel": "Quest 3",
                "androidSdkVersion": 32,
                "osName": "Android",
                "osVersion": "12L",
                "hl": "en",
                "gl": "US"
            }
        })
    }

    fn ios_producer(&self) -> Value {
        json!({
            "client": {
                "clientName": "IOS_PRODUCER",
                "clientVersion": "0.147.945",
                "deviceMake": "Apple",
                "deviceModel": "iPhone16,2",
                "osName": "iPhone",
                "osVersion": "18.3.2.22D82",
                "hl": "en",
                "gl": "US"
            }
        })
    }

    fn tvhtml5(&self) -> Value {
        json!({
            "client": {
                "clientName": "TVHTML5",
                "clientVersion": "7.20250722.16.00",
                "hl": "en",
                "gl": "US"
            }
        })
    }

    fn visionos(&self) -> Value {
        json!({
            "client": {
                "clientName": "VISIONOS",
                "clientVersion": "1.02",
                "deviceMake": "Apple",
                "deviceModel": "RealityDevice17,1",
                "osName": "visionOS",
                "osVersion": "26.5.23O471",
                "hl": "en",
                "gl": "US"
            }
        })
    }
}

fn client_tag(ua: &str) -> &'static str {
    if ua == UA_WEB {
        "WEB_REMIX"
    } else if ua == UA_TV {
        "TVHTML5"
    } else if ua == UA_ANDROID_YT {
        "ANDROID"
    } else if ua == UA_ANDROID_VR {
        "ANDROID_VR"
    } else if ua == UA_IOS_PROD {
        "IOS_PRODUCER"
    } else if ua == UA_VISION {
        "VISIONOS"
    } else {
        "other"
    }
}

#[cfg(test)]
fn datasync_id(v: &Value) -> Option<String> {
    v.pointer("/responseContext/mainAppWebResponseContext/datasyncId")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
}

fn web_cdn(ua: &str) -> bool {
    ua == UA_WEB
}

fn session_cdn(ua: &str) -> bool {
    ua == UA_WEB || ua == UA_TV
}

pub fn audio_get(
    url: &str,
    ua: &str,
    start: u64,
    cookie: Option<&str>,
) -> Result<(Box<dyn std::io::Read + Send>, Option<u64>, Option<f64>), String> {
    let web = ua == UA_WEB;
    let mut req = ureq::get(url)
        .set("User-Agent", ua)
        .timeout(Duration::from_secs(30));
    if session_cdn(ua) {
        if let Some(c) = cookie.filter(|c| !c.is_empty()) {
            req = req.set("Cookie", c);
        }
    }
    if web {
        req = req
            .set("Origin", ORIGIN)
            .set("Referer", "https://music.youtube.com/");
    }
    req = req.set("Range", &format!("bytes={start}-"));
    let resp = req.call().map_err(|e| match e {
        ureq::Error::Status(code, resp) => {
            let body = resp.into_string().unwrap_or_default();
            let body: String = body.chars().take(160).collect();
            format!(
                "stream HTTP {code} {} {body}",
                if url.contains("pot=") { "pot" } else { "nopot" }
            )
        }
        other => format!("stream: {other}"),
    })?;
    let status = resp.status();
    if !(status == 200 || status == 206) {
        return Err(format!("stream HTTP {status}"));
    }
    let byte_len = parse_byte_len(
        resp.header("Content-Range"),
        resp.header("Content-Length"),
        start,
    );
    let duration = resp
        .header("content-duration")
        .or_else(|| resp.header("x-content-duration"))
        .and_then(|s| s.parse::<f64>().ok())
        .filter(|d| *d > 0.0);
    Ok((Box::new(resp.into_reader()), byte_len, duration))
}

fn parse_byte_len(
    content_range: Option<&str>,
    content_length: Option<&str>,
    start: u64,
) -> Option<u64> {
    if let Some(range) = content_range {
        if let Some(total) = range.split('/').nth(1) {
            if total != "*" {
                return total.parse().ok();
            }
        }
    }
    content_length
        .and_then(|s| s.parse::<u64>().ok())
        .map(|n| start.saturating_add(n))
}

fn attach_cookie(req: ureq::Request) -> ureq::Request {
    super::session::attach_innertube(req)
}

const POT_API_KEY: &str = "AIzaSyDyT5W0Jh49F30Pqqtyfdf7pDLFKLJoAnw";
const POT_REQUEST_KEY: &str = "O43z0dpjhgX20SCx4KAo";
const POT_UA: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36";

fn mint_gvs_pot(video_id: &str, binding: &str) -> Result<String, String> {
    #[cfg(test)]
    if player_script_on() {
        // Walk tests must not open YouTube or BotGuard.
        return Ok("test-pot".into());
    }
    // Take the page before Create. A waiter that already holds a challenge
    // can sit through the other mint and then load a stale VM.
    let _page = sig::page_guard();
    let create = jnn_post(
        "https://www.youtube.com/api/jnn/v1/Create",
        &format!("[ \"{POT_REQUEST_KEY}\" ]"),
    )?;
    let challenge = parse_challenge_data(&create)?;
    crate::log(format!(
        "gvs challenge global={} script={} program={}",
        challenge
            .get("globalName")
            .and_then(Value::as_str)
            .unwrap_or(""),
        challenge
            .pointer("/interpreterJavascript/privateDoNotAccessOrElseSafeScriptWrappedValue")
            .and_then(Value::as_str)
            .map(|s| s.len())
            .unwrap_or(0),
        challenge
            .get("program")
            .and_then(Value::as_str)
            .map(|s| s.len())
            .unwrap_or(0)
    ));
    crate::log(format!(
        "gvs bind len={} datasync={}",
        binding.len(),
        binding.contains("||")
    ));
    let botguard = sig::botguard_run(&challenge, video_id, binding)?;
    let gen = jnn_post(
        "https://www.youtube.com/api/jnn/v1/GenerateIT",
        &serde_json::to_string(&json!([POT_REQUEST_KEY, botguard])).map_err(|e| e.to_string())?,
    )?;
    let integrity = parse_integrity_bytes(&gen).map_err(|e| {
        crate::log(format!(
            "gvs generate raw {}",
            gen.chars().take(180).collect::<String>()
        ));
        e
    })?;
    crate::log(format!(
        "gvs generate fallback={} integrity={}",
        generate_has_fallback(&gen),
        integrity.len()
    ));
    sig::obtain_po_token(binding, &integrity)
}

fn jnn_post(url: &str, body: &str) -> Result<String, String> {
    let mut req = ureq::post(url)
        .set("User-Agent", POT_UA)
        .set("Accept", "application/json")
        .set("Content-Type", "application/json+protobuf")
        .set("x-goog-api-key", POT_API_KEY)
        .set("x-user-agent", "grpc-web-javascript/0.1")
        .set("Origin", ORIGIN)
        .set("Referer", "https://music.youtube.com/")
        .timeout(Duration::from_secs(15));
    if let Some(c) = super::session::cookie_header() {
        req = req.set("Cookie", &c);
    }
    let resp = req.send_string(body).map_err(|e| format!("pot: {e}"))?;
    if resp.status() >= 400 {
        return Err(format!("pot HTTP {}", resp.status()));
    }
    let text = resp.into_string().map_err(|e| format!("pot body: {e}"))?;
    Ok(strip_xssi(&text).to_string())
}

fn strip_xssi(raw: &str) -> &str {
    let raw = raw.trim();
    raw.strip_prefix(")]}'").map(str::trim_start).unwrap_or(raw)
}

fn parse_challenge_data(raw: &str) -> Result<Value, String> {
    let raw = strip_xssi(raw);
    let scrambled: Value = serde_json::from_str(raw).map_err(|e| {
        format!(
            "pot create: {e} ({})",
            raw.chars().take(160).collect::<String>()
        )
    })?;
    let arr = scrambled.as_array().ok_or("pot create: not array")?;
    let challenge = if let Some(scr) = arr.get(1).and_then(Value::as_str) {
        let text = descramble_challenge(scr)?;
        serde_json::from_str::<Value>(&text).map_err(|e| format!("pot descramble: {e}"))?
    } else {
        arr.first()
            .cloned()
            .ok_or_else(|| "pot create: empty".to_string())?
    };
    let c = challenge.as_array().ok_or("pot challenge: not array")?;
    let script = c
        .get(1)
        .and_then(Value::as_array)
        .and_then(|a| a.iter().find_map(Value::as_str))
        .unwrap_or("");
    if script.is_empty() {
        return Err("pot create: empty VM script".into());
    }
    Ok(json!({
        "messageId": c.first().and_then(Value::as_str).unwrap_or(""),
        "interpreterJavascript": {
            "privateDoNotAccessOrElseSafeScriptWrappedValue": script
        },
        "interpreterHash": c.get(3).and_then(Value::as_str).unwrap_or(""),
        "program": c.get(4).and_then(Value::as_str).unwrap_or(""),
        "globalName": c.get(5).and_then(Value::as_str).unwrap_or(""),
        "clientExperimentsStateBlob": c.get(7).and_then(Value::as_str).unwrap_or("")
    }))
}

fn generate_has_fallback(raw: &str) -> bool {
    serde_json::from_str::<Value>(strip_xssi(raw))
        .ok()
        .and_then(|v| v.as_array().cloned())
        .and_then(|a| a.get(3).cloned())
        .and_then(|v| match v {
            Value::String(s) => Some(!s.is_empty()),
            _ => Some(false),
        })
        .unwrap_or(false)
}

fn parse_integrity_bytes(raw: &str) -> Result<Vec<u8>, String> {
    let raw = strip_xssi(raw);
    let v: Value = serde_json::from_str(raw).map_err(|e| format!("pot generate: {e}"))?;
    let b64 = v
        .as_array()
        .and_then(|a| a.first())
        .and_then(Value::as_str)
        .ok_or("pot generate: no token")?;
    yt_b64(b64)
}

fn descramble_challenge(scrambled: &str) -> Result<String, String> {
    let bytes = yt_b64(scrambled)?;
    let out: Vec<u8> = bytes.iter().map(|b| b.wrapping_add(97)).collect();
    String::from_utf8(out).map_err(|_| "pot descramble: utf8".to_string())
}

fn yt_b64(s: &str) -> Result<Vec<u8>, String> {
    let s = s.replace('-', "+").replace('_', "/").replace('.', "=");
    let mut clean = String::with_capacity(s.len());
    for c in s.chars() {
        if !c.is_whitespace() {
            clean.push(c);
        }
    }
    while clean.len() % 4 != 0 {
        clean.push('=');
    }
    let table = |c: u8| -> Option<u8> {
        match c {
            b'A'..=b'Z' => Some(c - b'A'),
            b'a'..=b'z' => Some(c - b'a' + 26),
            b'0'..=b'9' => Some(c - b'0' + 52),
            b'+' => Some(62),
            b'/' => Some(63),
            _ => None,
        }
    };
    let bytes = clean.as_bytes();
    let mut out = Vec::new();
    let mut i = 0;
    while i + 3 < bytes.len() {
        if bytes[i] == b'=' {
            break;
        }
        let a = table(bytes[i]).ok_or("pot b64")?;
        let b = table(bytes[i + 1]).ok_or("pot b64")?;
        out.push((a << 2) | (b >> 4));
        if bytes[i + 2] != b'=' {
            let c = table(bytes[i + 2]).ok_or("pot b64")?;
            out.push((b << 4) | (c >> 2));
            if bytes[i + 3] != b'=' {
                let d = table(bytes[i + 3]).ok_or("pot b64")?;
                out.push((c << 6) | d);
            }
        }
        i += 4;
    }
    Ok(out)
}

fn attach_www(req: ureq::Request) -> ureq::Request {
    let mut req = req
        .set("Origin", WWW_ORIGIN)
        .set("Referer", "https://www.youtube.com/");
    let Some(c) = super::session::cookie_header() else {
        return req;
    };
    req = req.set("Cookie", &c);
    let ts = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0);
    if let Some(h) = super::session::sapisidhash(&c, WWW_ORIGIN, ts) {
        req = req.set("Authorization", &h);
    }
    req
}

fn fetch_player(
    url: &str,
    body: Value,
    ua: Option<&str>,
    session: SessionHdr,
) -> Result<Value, String> {
    #[cfg(test)]
    if let Some(res) = scripted_player(client_tag(ua.unwrap_or(UA_WEB))) {
        return res;
    }
    post_json(url, body, ua, session)
}

fn post_json(
    url: &str,
    body: Value,
    ua: Option<&str>,
    session: SessionHdr,
) -> Result<Value, String> {
    post_json_timeout(url, body, ua, session, Duration::from_secs(15))
}

fn post_json_timeout(
    url: &str,
    body: Value,
    ua: Option<&str>,
    session: SessionHdr,
    timeout: Duration,
) -> Result<Value, String> {
    let mut req = ureq::post(url)
        .set("Content-Type", "application/json")
        .set("User-Agent", ua.unwrap_or(UA_WEB))
        .set("X-Goog-Api-Format-Version", "2")
        .timeout(timeout);
    req = match session {
        SessionHdr::Music => attach_cookie(req),
        SessionHdr::Www => attach_www(req),
        SessionHdr::None => req.set("Origin", WWW_ORIGIN),
    };
    let resp = req.send_json(body).map_err(|e| e.to_string())?;
    if resp.status() >= 400 {
        let status = resp.status();
        let text = resp.into_string().unwrap_or_default();
        return Err(format!("innertube player {status}: {text}"));
    }
    resp.into_json()
        .map_err(|e| format!("failed to decode innertube response: {e}"))
}

fn resolve_cached(
    cache: &mut HashMap<String, Result<String, String>>,
    stream: &PickedStream,
) -> Result<String, String> {
    cache
        .entry(stream.url.clone())
        .or_insert_with(|| resolve_stream(stream))
        .clone()
}

fn resolve_stream(stream: &PickedStream) -> Result<String, String> {
    let Some(need) = &stream.sig else {
        return Ok(stream.url.clone());
    };
    let s = if need.s.is_empty() {
        None
    } else {
        Some(need.s.as_str())
    };
    let n = need.n.as_deref().filter(|v| !v.is_empty());
    if s.is_none() && n.is_none() {
        return Ok(stream.url.clone());
    }
    #[cfg(test)]
    if player_script_on() {
        // Walk tests must not open the sig WebView. A failed unwrap keeps walking.
        return Err("unwrap failed".into());
    }
    let (sig, n) = sig::unwrap(s, n)?;
    Ok(stitch_url(
        &stream.url,
        &need.sp,
        sig.as_deref(),
        n.as_deref(),
    ))
}

fn signature_timestamp() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() / 86_400)
        .unwrap_or(20_000)
}

fn format_url(fmt: &Value) -> Option<String> {
    fmt.get("url")
        .and_then(Value::as_str)
        .filter(|url| !url.is_empty())
        .map(str::to_string)
}

#[derive(Clone)]
struct SigNeed {
    s: String,
    sp: String,
    n: Option<String>,
}

struct ParsedCipher {
    url: String,
    s: String,
    sp: String,
}

/// AAC preset the next track may open. High is itag 141, then 140.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AudioCeiling {
    Low,
    Normal,
    High,
}

impl AudioCeiling {
    pub fn from_effective(quality: &str) -> Self {
        match quality {
            "low" => Self::Low,
            "high" => Self::High,
            _ => Self::Normal,
        }
    }
}

#[derive(Clone)]
pub struct PickedAudio {
    pub url: String,
    pub ua: &'static str,
    pub itag: i64,
    pub bitrate: i64,
    pub label: String,
}

#[derive(Clone)]
struct PickedStream {
    itag: i64,
    bitrate: i64,
    url: String,
    audio: bool,
    sig: Option<SigNeed>,
    quality: String,
}

fn parse_cipher(raw: &str) -> Option<ParsedCipher> {
    let mut url = None;
    let mut s = String::new();
    let mut sp = "signature".to_string();
    for (key, val) in query_pairs(raw) {
        match key.as_str() {
            "url" => url = Some(val),
            "s" => s = val,
            "sp" if !val.is_empty() => sp = val,
            _ => {}
        }
    }
    Some(ParsedCipher {
        url: url.filter(|u| !u.is_empty())?,
        s,
        sp,
    })
}

fn query_param(url: &str, key: &str) -> Option<String> {
    let q = url.split_once('?')?.1;
    query_pairs(q)
        .into_iter()
        .find(|(k, _)| k == key)
        .map(|(_, v)| v)
        .filter(|s| !s.is_empty())
}

fn drop_query(url: &str, key: &str) -> String {
    let (base, query) = url.split_once('?').unwrap_or((url, ""));
    let pairs: Vec<(String, String)> = query_pairs(query)
        .into_iter()
        .filter(|(k, _)| k != key)
        .collect();
    if pairs.is_empty() {
        return base.to_string();
    }
    let mut out = String::from(base);
    out.push('?');
    for (i, (k, v)) in pairs.iter().enumerate() {
        if i > 0 {
            out.push('&');
        }
        out.push_str(&percent_encode(k));
        out.push('=');
        out.push_str(&percent_encode(v));
    }
    out
}

fn picked(url: String, ua: &'static str, stream: &PickedStream, label: String) -> PickedAudio {
    PickedAudio {
        url,
        ua,
        itag: stream.itag,
        bitrate: stream.bitrate,
        label,
    }
}

fn set_query(url: &str, key: &str, val: &str) -> String {
    let (base, query) = url.split_once('?').unwrap_or((url, ""));
    let mut pairs: Vec<(String, String)> = query_pairs(query)
        .into_iter()
        .filter(|(k, _)| k != key)
        .collect();
    pairs.push((key.to_string(), val.to_string()));
    let mut out = String::from(base);
    out.push('?');
    for (i, (k, v)) in pairs.iter().enumerate() {
        if i > 0 {
            out.push('&');
        }
        out.push_str(&percent_encode(k));
        out.push('=');
        out.push_str(&percent_encode(v));
    }
    out
}

fn query_pairs(raw: &str) -> Vec<(String, String)> {
    raw.split('&')
        .filter(|p| !p.is_empty())
        .map(|p| match p.split_once('=') {
            Some((k, v)) => (percent_decode(k), percent_decode(v)),
            None => (percent_decode(p), String::new()),
        })
        .collect()
}

fn percent_decode(s: &str) -> String {
    let bytes = s.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            if let (Some(h), Some(l)) = (from_hex(bytes[i + 1]), from_hex(bytes[i + 2])) {
                out.push((h << 4) | l);
                i += 3;
                continue;
            }
        }
        if bytes[i] == b'+' {
            out.push(b' ');
        } else {
            out.push(bytes[i]);
        }
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn from_hex(b: u8) -> Option<u8> {
    match b {
        b'0'..=b'9' => Some(b - b'0'),
        b'a'..=b'f' => Some(b - b'a' + 10),
        b'A'..=b'F' => Some(b - b'A' + 10),
        _ => None,
    }
}

fn percent_encode(s: &str) -> String {
    let mut out = String::new();
    for b in s.as_bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(*b as char);
            }
            _ => out.push_str(&format!("%{b:02X}")),
        }
    }
    out
}

fn stitch_url(url: &str, sp: &str, sig: Option<&str>, n: Option<&str>) -> String {
    let mut out = url.to_string();
    if let Some(sig) = sig.filter(|s| !s.is_empty()) {
        out = set_query(&out, sp, sig);
    }
    if let Some(n) = n.filter(|s| !s.is_empty() && !s.starts_with("enhanced_except_")) {
        out = set_query(&out, "n", n);
    }
    out
}

fn stream_from_fmt(fmt: &Value) -> Option<PickedStream> {
    let mime = fmt.get("mimeType").and_then(Value::as_str).unwrap_or("");
    let audio = mime.starts_with("audio/mp4") || mime.starts_with("audio/aac");
    let muxed = mime.starts_with("video/mp4");
    if !audio && !muxed {
        return None;
    }
    let itag = fmt.get("itag").and_then(Value::as_i64).unwrap_or(0);
    let bitrate = fmt
        .get("bitrate")
        .or_else(|| fmt.get("averageBitrate"))
        .and_then(Value::as_i64)
        .unwrap_or(0);
    let quality = fmt
        .get("audioQuality")
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_string();
    let cipher_raw = fmt
        .get("signatureCipher")
        .or_else(|| fmt.get("cipher"))
        .and_then(Value::as_str);
    let (url, s, sp) = if let Some(raw) = cipher_raw {
        let parsed = parse_cipher(raw)?;
        (
            parsed.url,
            Some(parsed.s).filter(|s| !s.is_empty()),
            parsed.sp,
        )
    } else {
        (format_url(fmt)?, None, "signature".to_string())
    };
    let n = query_param(&url, "n");
    let sig = if s.is_some() || n.as_ref().is_some_and(|v| !v.is_empty()) {
        Some(SigNeed {
            s: s.unwrap_or_default(),
            sp,
            n,
        })
    } else {
        None
    };
    Some(PickedStream {
        itag,
        bitrate,
        url,
        audio,
        sig,
        quality,
    })
}

fn unsigned_plaintext_ok(s: &PickedStream) -> bool {
    s.audio && s.sig.is_none() && s.itag != 139 && (s.itag == 140 || s.bitrate >= 128_000)
}

fn stop_walk(
    ranked: &[(PickedStream, &'static str)],
    ceiling: AudioCeiling,
    signed_in: bool,
) -> bool {
    if ceiling == AudioCeiling::Low {
        return ranked.iter().any(|(s, _)| s.itag == 139 && s.sig.is_none());
    }
    if signed_in {
        let want = match ceiling {
            AudioCeiling::High => 141,
            _ => 140,
        };
        return ranked.iter().any(|(s, _)| s.itag == want);
    }
    ranked.iter().any(|(s, _)| unsigned_plaintext_ok(s))
}

fn ready_to_stop(
    ranked: &[(PickedStream, &'static str)],
    ceiling: AudioCeiling,
    signed_in: bool,
    cache: &mut HashMap<String, Result<String, String>>,
) -> bool {
    if !stop_walk(ranked, ceiling, signed_in) {
        return false;
    }
    // Unsigned and low already required a plaintext URL. Signed-in may be
    // holding a ciphered itag whose unwrap fails; keep walking if so.
    if !signed_in || ceiling == AudioCeiling::Low {
        return true;
    }
    let want = match ceiling {
        AudioCeiling::High => 141,
        _ => 140,
    };
    ranked
        .iter()
        .any(|(s, _)| s.itag == want && resolve_cached(cache, s).is_ok())
}

fn signed_in_now() -> bool {
    #[cfg(test)]
    if let Some(v) = scripted_signed_in() {
        return v;
    }
    super::session::snapshot().signed_in
}

pub fn format_audio_stream(itag: i64, bitrate: i64, audio_quality: &str) -> String {
    let kbps = if bitrate > 0 {
        (bitrate + 500) / 1000
    } else {
        match itag {
            139 => 48,
            140 => 128,
            141 => 256,
            _ => 0,
        }
    };
    let codec = if itag == 139 { "AAC HE" } else { "AAC" };
    let quality = quality_word(itag, audio_quality);
    let mut out = format!("itag {itag} · {codec}");
    if kbps > 0 {
        out.push_str(&format!(" {kbps} kbps"));
    }
    if !quality.is_empty() {
        out.push_str(" · ");
        out.push_str(quality);
    }
    if itag == 141 {
        out.push_str(" (Premium)");
    }
    out
}

fn quality_word(itag: i64, raw: &str) -> &'static str {
    let upper = raw.to_ascii_uppercase();
    if upper.ends_with("HIGH") || upper == "HIGH" {
        return "high";
    }
    if upper.ends_with("MEDIUM") || upper == "MEDIUM" {
        return "medium";
    }
    if upper.ends_with("LOW") || upper == "LOW" {
        return "low";
    }
    match itag {
        139 => "low",
        140 => "medium",
        141 => "high",
        _ => "",
    }
}

fn extract_player_js_url(html: &str) -> Option<String> {
    for key in ["\"jsUrl\":\"", "PLAYER_JS_URL\":\""] {
        if let Some(i) = html.find(key) {
            let rest = &html[i + key.len()..];
            let end = rest.find('"')?;
            let path = rest[..end].replace("\\/", "/");
            if path.contains("player") {
                return Some(abs_yt_url(&path));
            }
        }
    }
    let i = html.find("/s/player/")?;
    let rest = &html[i..];
    let end = rest.find('"').or_else(|| rest.find('\''))?;
    Some(abs_yt_url(&rest[..end].replace("\\/", "/")))
}

fn abs_yt_url(path: &str) -> String {
    let path = path.replace("player_es6.vflset", "player_ias.vflset");
    let mut url = if path.starts_with("http") {
        path
    } else if let Some(rest) = path.strip_prefix("//") {
        format!("https://{rest}")
    } else {
        format!("https://www.youtube.com{path}")
    };
    if let Some(i) = url.find(".vflset/") {
        let rest = &url[i + ".vflset/".len()..];
        if let Some(slash) = rest.find('/') {
            let loc = &rest[..slash];
            if loc.len() == 5 && loc.as_bytes().get(2) == Some(&b'_') && loc != "en_US" {
                url = url.replacen(&format!(".vflset/{loc}/"), ".vflset/en_US/", 1);
            }
        }
    }
    url
}

fn extract_player_sts(js: &str) -> Option<u64> {
    let key = "signatureTimestamp";
    let i = js.find(key)?;
    let rest = js[i + key.len()..].trim_start_matches([' ', ':', '=', '\t']);
    let n: String = rest.chars().take_while(|c| c.is_ascii_digit()).collect();
    n.parse().ok()
}

/// Language and country from the Music homepage client. Fallback when the
/// homepage context did not parse. Absent on a login wall: the search then
/// omits `gl` instead of inventing US.
fn music_page_locale(html: &str) -> Option<(String, String)> {
    let marker = "\"INNERTUBE_CONTEXT\":";
    let start = html.find(marker)? + marker.len();
    let window = html.get(start..start + 180).or_else(|| html.get(start..))?;
    let hl = quoted_field(window, "hl")?;
    let gl = quoted_field(window, "gl")?;
    if !locale_code(&hl) || !locale_code(&gl) {
        return None;
    }
    Some((hl, gl))
}

fn quoted_field(text: &str, key: &str) -> Option<String> {
    let pat = format!("\"{key}\":\"");
    let i = text.find(&pat)?;
    let rest = &text[i + pat.len()..];
    let end = rest.find('"')?;
    Some(rest[..end].to_string())
}

fn locale_code(s: &str) -> bool {
    let n = s.len();
    (2..=8).contains(&n) && s.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
}

/// Fallback search client when the homepage context did not parse.
/// The page's language and country when we have them.
/// No page: `hl=en` and no `gl`, so a missing homepage does not pretend to be US.
fn search_context(version: &str, locale: Option<(&str, &str)>) -> Value {
    let mut client = serde_json::Map::new();
    client.insert("clientName".into(), json!("WEB_REMIX"));
    client.insert("clientVersion".into(), json!(version));
    client.insert("hl".into(), json!(locale.map(|(hl, _)| hl).unwrap_or("en")));
    if let Some((_, gl)) = locale {
        client.insert("gl".into(), json!(gl));
    }
    json!({ "client": client })
}

/// Cold and hot hashes the Music page copies onto `client.configInfo` at send.
/// Text from the homepage HTML. They rotate, so they are not a captured constant.
#[derive(Clone)]
struct GcfHashes {
    cold_config: Option<String>,
    cold_hash: Option<String>,
    hot_hash: Option<String>,
}

/// Search body and URL. `page` is the homepage context when that parse worked.
/// The Music page then fills screen, clock, `musicAppInfo`, and `adSignalsInfo`,
/// copies the cold and hot hashes onto `client.configInfo`, and a query also
/// sends `suggestStats` and `inlineSettingStatus`.
fn search_post(
    page: Option<Value>,
    version: &str,
    locale: Option<(&str, &str)>,
    api_key: Option<&str>,
    hashes: Option<&GcfHashes>,
    suggestions: &[Value],
    extra: Value,
) -> (String, Value) {
    let ctx = fill_context(
        page.unwrap_or_else(|| search_context(version, locale)),
        hashes,
    );
    (
        with_key(SEARCH_URL, api_key),
        search_envelope(ctx, suggestions, extra),
    )
}

/// Homepage context, then the fields the web client adds in the send path
/// (`aK`, `processContext`, `yg`). `clickTracking` is removed there.
/// `originalUrl` stays the page the search started on. A fresh Enter from
/// the homepage sends `https://music.youtube.com/`, not the search URL.
fn fill_context(mut ctx: Value, hashes: Option<&GcfHashes>) -> Value {
    let desk = desktop();
    if let Some(obj) = ctx.as_object_mut() {
        obj.remove("clickTracking");
        if let Some(client) = obj.get_mut("client").and_then(|c| c.as_object_mut()) {
            client.insert("screenWidthPoints".into(), json!(desk.width));
            client.insert("screenHeightPoints".into(), json!(desk.height));
            client.insert("screenPixelDensity".into(), json!(1));
            client.insert("screenDensityFloat".into(), json!(1));
            client.insert("utcOffsetMinutes".into(), json!(desk.offset_min));
            // `vSa()` on the Music page. Dark unless a theme param overrides it.
            client.insert(
                "userInterfaceTheme".into(),
                json!("USER_INTERFACE_THEME_DARK"),
            );
            client.insert("applicationState".into(), json!("ACTIVE"));
            client.insert("musicAppInfo".into(), music_app_info());
            client
                .entry("originalUrl")
                .or_insert_with(|| json!("https://music.youtube.com/"));
            if let Some(hashes) = hashes {
                let info = client.entry("configInfo").or_insert_with(|| json!({}));
                if let Some(map) = info.as_object_mut() {
                    if let Some(value) = &hashes.cold_config {
                        map.insert("coldConfigData".into(), json!(value));
                    }
                    if let Some(value) = &hashes.cold_hash {
                        map.insert("coldHashData".into(), json!(value));
                    }
                    if let Some(value) = &hashes.hot_hash {
                        map.insert("hotHashData".into(), json!(value));
                    }
                }
            }
        }
        if let Some(request) = obj.get_mut("request").and_then(|r| r.as_object_mut()) {
            request
                .entry("internalExperimentFlags")
                .or_insert_with(|| json!([]));
            request
                .entry("consistencyTokenJars")
                .or_insert_with(|| json!([]));
        }
        obj.insert("adSignalsInfo".into(), ad_signals(&desk));
    }
    ctx
}

fn search_envelope(ctx: Value, suggestions: &[Value], extra: Value) -> Value {
    let mut body = json!({ "context": ctx });
    if let (Some(map), Some(extra)) = (body.as_object_mut(), extra.as_object()) {
        for (k, v) in extra {
            map.insert(k.clone(), v.clone());
        }
        if let Some(query) = map
            .get("query")
            .and_then(|q| q.as_str())
            .map(str::to_string)
        {
            map.insert("suggestStats".into(), suggest_stats(&query, suggestions));
            map.insert(
                "inlineSettingStatus".into(),
                json!("INLINE_SETTING_STATUS_ON"),
            );
        }
    }
    body
}

/// `processContext` on WEB_REMIX. The signed-in page reported the app can be installed.
fn music_app_info() -> Value {
    json!({
        "pwaInstallabilityStatus": "PWA_INSTALLABILITY_STATUS_CAN_BE_INSTALLED",
        "webDisplayMode": "WEB_DISPLAY_MODE_BROWSER",
        "storeDigitalGoodsApiSupportStatus": {
            "playStoreDigitalGoodsApiSupportStatus": "DIGITAL_GOODS_API_SUPPORT_STATUS_UNSUPPORTED"
        }
    })
}

/// `getSearchboxStats("ENTER_KEY")`. Rows are `{index, type}` only.
/// Edit times are `performance.now()`: milliseconds since this process started, not 0.
fn suggest_stats(query: &str, suggestions: &[Value]) -> Value {
    let edit = page_millis();
    json!({
        "validationStatus": "VALID",
        "parameterValidationStatus": "VALID_PARAMETERS",
        "clientName": "youtube-music",
        "searchMethod": "ENTER_KEY",
        "inputMethods": ["KEYBOARD"],
        "originalQuery": query,
        "availableSuggestions": suggestions,
        "zeroPrefixEnabled": true,
        "firstEditTimeMsec": edit,
        "lastEditTimeMsec": edit
    })
}

/// Milliseconds since process start. Same clock shape as `performance.now()`.
fn page_millis() -> u64 {
    static START: std::sync::OnceLock<Instant> = std::sync::OnceLock::new();
    let start = START.get_or_init(Instant::now);
    start.elapsed().as_millis().max(1) as u64
}

/// Suggestion dropdown for this query. The Enter search attaches `{index, type}`
/// and no suggestion text. No homepage key: the page has nothing to copy, so
/// the list stays empty and search is not asked to wait. A failed or slow call
/// also leaves the list empty. The song request is blocked on this, so the
/// wait is shorter than the player post.
fn open_suggestions(query: &str, ctx: &Value, api_key: Option<&str>) -> Vec<Value> {
    let Some(api_key) = api_key.filter(|key| !key.is_empty()) else {
        return Vec::new();
    };
    let body = json!({ "context": ctx, "input": query });
    match post_json_timeout(
        &with_key(SUGGEST_URL, Some(api_key)),
        body,
        Some(UA_WEB),
        SessionHdr::Music,
        Duration::from_secs(5),
    ) {
        Ok(resp) => suggestion_entries(&resp),
        Err(_) => Vec::new(),
    }
}

/// `initializeSuggestionTypes`. History is 25, a shelf row is 46, a text suggestion is 0.
fn suggestion_entries(resp: &Value) -> Vec<Value> {
    let mut out = Vec::new();
    let Some(contents) = resp.get("contents").and_then(Value::as_array) else {
        return out;
    };
    for section in contents {
        if let Some(items) = section
            .pointer("/searchSuggestionsSectionRenderer/contents")
            .and_then(Value::as_array)
        {
            for item in items {
                push_suggestion(&mut out, item);
            }
        }
        if let Some(shelves) = section
            .pointer("/sectionListRenderer/contents")
            .and_then(Value::as_array)
        {
            for shelf in shelves {
                if let Some(items) = shelf
                    .pointer("/musicShelfRenderer/contents")
                    .and_then(Value::as_array)
                {
                    for item in items {
                        push_suggestion(&mut out, item);
                    }
                }
            }
        }
    }
    out
}

fn push_suggestion(out: &mut Vec<Value>, item: &Value) {
    let kind = if item.get("historySuggestionRenderer").is_some() {
        25
    } else if item.get("musicResponsiveListItemRenderer").is_some() {
        46
    } else if item.get("searchSuggestionRenderer").is_some() {
        0
    } else {
        return;
    };
    out.push(json!({ "index": out.len(), "type": kind }));
}

/// `yg()` ad signals, `bid` omitted when the page has none. Values are strings,
/// which is how the page pushes them. `dt` is the time of this send.
/// `bc` 31 is the five capability bits all set (SVG, both iframe sandbox flags,
/// `crypto.subtle`, TextEncoder). The signed-in page sent 31.
fn ad_signals(desk: &Desk) -> Value {
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis())
        .unwrap_or(0);
    // screenLeft, screenTop, screenX, screenY, availWidth, availTop,
    // outerWidth, outerHeight, innerWidth, innerHeight.
    // JB2 has no browser window: origin, the screen as the outer size,
    // and the work area as the viewport.
    let brdim = format!(
        "0,0,0,0,{},{},{},{},{},{}",
        desk.avail_width,
        desk.avail_top,
        desk.width,
        desk.height,
        desk.avail_width,
        desk.avail_height
    );
    let pairs = [
        ("dt", now.to_string()),
        ("flash", "0".to_string()),
        ("frm", "0".to_string()),
        ("u_tz", desk.offset_min.to_string()),
        // `history.length` on a first Music document. A long-lived tab is higher.
        ("u_his", "1".to_string()),
        ("u_h", desk.height.to_string()),
        ("u_w", desk.width.to_string()),
        ("u_ah", desk.avail_height.to_string()),
        ("u_aw", desk.avail_width.to_string()),
        ("u_cd", desk.color_depth.to_string()),
        ("bc", "31".to_string()),
        ("bih", desk.avail_height.to_string()),
        ("biw", desk.avail_width.to_string()),
        ("brdim", brdim),
        ("vis", "1".to_string()),
        ("wgl", "true".to_string()),
        ("ca_type", "image".to_string()),
    ];
    json!({
        "params": pairs
            .into_iter()
            .map(|(key, value)| json!({ "key": key, "value": value }))
            .collect::<Vec<_>>()
    })
}

struct Desk {
    width: i32,
    height: i32,
    avail_width: i32,
    avail_height: i32,
    avail_top: i32,
    color_depth: i32,
    offset_min: i32,
}

fn desktop() -> Desk {
    #[cfg(windows)]
    {
        desktop_windows()
    }
    #[cfg(not(windows))]
    {
        Desk {
            width: 1920,
            height: 1080,
            avail_width: 1920,
            avail_height: 1040,
            avail_top: 0,
            color_depth: 24,
            offset_min: 0,
        }
    }
}

#[cfg(windows)]
fn desktop_windows() -> Desk {
    use windows::Win32::Foundation::RECT;
    use windows::Win32::System::Time::GetTimeZoneInformation;
    use windows::Win32::UI::WindowsAndMessaging::{
        GetSystemMetrics, SystemParametersInfoW, SM_CXSCREEN, SM_CYSCREEN, SPI_GETWORKAREA,
        SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS,
    };

    let width = unsafe { GetSystemMetrics(SM_CXSCREEN) }.max(1);
    let height = unsafe { GetSystemMetrics(SM_CYSCREEN) }.max(1);
    let mut work = RECT::default();
    let have_work = unsafe {
        SystemParametersInfoW(
            SPI_GETWORKAREA,
            0,
            Some(&mut work as *mut RECT as *mut core::ffi::c_void),
            SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0),
        )
    }
    .is_ok();
    let (avail_width, avail_height, avail_top) =
        if have_work && work.right > work.left && work.bottom > work.top {
            (work.right - work.left, work.bottom - work.top, work.top)
        } else {
            (width, height, 0)
        };
    let offset_min = unsafe {
        let mut tz = windows::Win32::System::Time::TIME_ZONE_INFORMATION::default();
        let kind = GetTimeZoneInformation(&mut tz);
        // 2 is TIME_ZONE_ID_DAYLIGHT. Standard bias otherwise.
        let extra = if kind == 2 {
            tz.DaylightBias
        } else {
            tz.StandardBias
        };
        -(tz.Bias + extra)
    };
    Desk {
        width,
        height,
        avail_width,
        avail_height,
        avail_top,
        color_depth: screen_color_depth(),
        offset_min,
    }
}

#[cfg(windows)]
fn screen_color_depth() -> i32 {
    use windows::Win32::Graphics::Gdi::{GetDC, GetDeviceCaps, ReleaseDC, BITSPIXEL};
    unsafe {
        let dc = GetDC(None);
        if dc.is_invalid() {
            return 24;
        }
        let depth = GetDeviceCaps(dc, BITSPIXEL);
        let _ = ReleaseDC(None, dc);
        if depth > 0 {
            depth
        } else {
            24
        }
    }
}

fn with_key(base: &str, api_key: Option<&str>) -> String {
    match api_key {
        Some(key) if !key.is_empty() => format!("{base}&key={key}"),
        _ => base.to_string(),
    }
}

/// ureq's error text includes the request URL. The homepage key must not reach chat.
fn hide_api_key(err: String, api_key: Option<&str>) -> String {
    let Some(api_key) = api_key.filter(|key| !key.is_empty()) else {
        return err;
    };
    err.replace(&format!("key={api_key}"), "key=")
}

/// First `"INNERTUBE_CONTEXT":` object. Keeps `client`, `user`, and `request`.
/// A wider copy of the 180-character locale window is not this object.
fn homepage_search_context(html: &str) -> Option<Value> {
    let raw = json_object_after(html, "\"INNERTUBE_CONTEXT\":")?;
    let parsed: Value = serde_json::from_str(raw).ok()?;
    let obj = parsed.as_object()?;
    let mut kept = serde_json::Map::new();
    for key in ["client", "user", "request"] {
        if let Some(value) = obj.get(key) {
            kept.insert(key.to_string(), value.clone());
        }
    }
    // No client: the four-field fallback still has one. An empty context does not.
    if !kept.contains_key("client") {
        return None;
    }
    Some(Value::Object(kept))
}

/// Quoted `INNERTUBE_API_KEY` on the Music homepage. Not a field of the context.
/// `yt.gcf.config` strings the page copies onto `client.configInfo`.
/// `coldConfigData` is `RAW_COLD_CONFIG_GROUP.configData`. The two hash fields
/// are the serialized strings beside it. A missing field is left off.
fn gcf_hashes(html: &str) -> Option<GcfHashes> {
    let cold_config = raw_cold_config_data(html).filter(|s| !s.is_empty());
    // JSON strings, not a raw slice. A `\/` or `\uXXXX` in a rotated hash must
    // be the character the page sends, and the colon may have a space.
    let cold_hash = json_string_field(html, "SERIALIZED_COLD_HASH_DATA").filter(|s| !s.is_empty());
    let hot_hash = json_string_field(html, "SERIALIZED_HOT_HASH_DATA").filter(|s| !s.is_empty());
    if cold_config.is_none() && cold_hash.is_none() && hot_hash.is_none() {
        return None;
    }
    Some(GcfHashes {
        cold_config,
        cold_hash,
        hot_hash,
    })
}

fn raw_cold_config_data(html: &str) -> Option<String> {
    let raw = json_object_after(html, "\"RAW_COLD_CONFIG_GROUP\":")?;
    let parsed: Value = serde_json::from_str(raw).ok()?;
    parsed.get("configData")?.as_str().map(str::to_string)
}

/// One JSON string value of `key`. Decodes escapes. Whitespace around `:` is skipped.
/// A mention that is not `key: "..."` is skipped, so a script call before the
/// ytcfg value does not hide the hash.
fn json_string_field(html: &str, key: &str) -> Option<String> {
    let marker = format!("\"{key}\"");
    let mut from = 0;
    while let Some(rel) = html.get(from..)?.find(&marker) {
        let at = from + rel + marker.len();
        from = at;
        let Some(rest) = html.get(at..) else {
            break;
        };
        let Some(rest) = rest.trim_start().strip_prefix(':') else {
            continue;
        };
        let Some(literal) = json_string_literal(rest.trim_start()) else {
            continue;
        };
        if let Ok(value) = serde_json::from_str::<String>(literal) {
            if !value.is_empty() {
                return Some(value);
            }
        }
    }
    None
}

/// `text` starts at the opening quote. Returns that quoted literal, including quotes.
fn json_string_literal(text: &str) -> Option<&str> {
    if !text.starts_with('"') {
        return None;
    }
    let bytes = text.as_bytes();
    let mut escape = false;
    for (i, &b) in bytes.iter().enumerate().skip(1) {
        if escape {
            escape = false;
            continue;
        }
        if b == b'\\' {
            escape = true;
            continue;
        }
        if b == b'"' {
            return Some(&text[..=i]);
        }
    }
    None
}

fn innertube_api_key(html: &str) -> Option<String> {
    let marker = "\"INNERTUBE_API_KEY\"";
    let at = html.find(marker)? + marker.len();
    let rest = html.get(at..)?.trim_start();
    let rest = rest.strip_prefix(':')?.trim_start().strip_prefix('"')?;
    let end = rest.find('"')?;
    let key = &rest[..end];
    if key.is_empty() {
        None
    } else {
        Some(key.to_string())
    }
}

/// Object that is the value of `marker`. A later `{` is not this value.
/// Skips braces inside JSON strings.
fn json_object_after<'a>(html: &'a str, marker: &str) -> Option<&'a str> {
    let at = html.find(marker)? + marker.len();
    let rest = html.get(at..)?;
    let open = rest.find('{')?;
    if !rest[..open].trim().is_empty() {
        return None;
    }
    let bytes = rest.as_bytes();
    let mut depth = 0i32;
    let mut in_str = false;
    let mut escape = false;
    for (i, &b) in bytes.iter().enumerate().skip(open) {
        if in_str {
            if escape {
                escape = false;
            } else if b == b'\\' {
                escape = true;
            } else if b == b'"' {
                in_str = false;
            }
            continue;
        }
        match b {
            b'"' => in_str = true,
            b'{' => depth += 1,
            b'}' => {
                depth -= 1;
                if depth == 0 {
                    return Some(&rest[open..=i]);
                }
            }
            _ => {}
        }
    }
    None
}

fn extract_client_version(text: &str) -> Option<String> {
    for key in ["INNERTUBE_CLIENT_VERSION\":\"", "\"clientVersion\":\""] {
        let Some(start) = text.find(key) else {
            continue;
        };
        let rest = &text[start + key.len()..];
        let end = rest.find('"')?;
        let ver = &rest[..end];
        if ver.starts_with('1') && ver.len() > 8 {
            return Some(ver.to_string());
        }
    }
    None
}

fn ceiling_keeps(ceiling: AudioCeiling, itag: i64) -> bool {
    match ceiling {
        AudioCeiling::Low => itag != 141,
        AudioCeiling::Normal => itag != 139 && itag != 141,
        AudioCeiling::High => itag != 139,
    }
}

fn ceiling_rank(ceiling: AudioCeiling, itag: i64) -> u8 {
    match (ceiling, itag) {
        (AudioCeiling::Low, 139) => 0,
        (AudioCeiling::Low, 140) => 1,
        (AudioCeiling::Normal, 140) => 0,
        (AudioCeiling::High, 141) => 0,
        (AudioCeiling::High, 140) => 1,
        _ => 2,
    }
}

fn apply_ceiling(ranked: &mut Vec<(PickedStream, &'static str)>, ceiling: AudioCeiling) {
    ranked.retain(|(s, _)| ceiling_keeps(ceiling, s.itag));
    ranked.sort_by(|a, b| {
        ceiling_rank(ceiling, a.0.itag)
            .cmp(&ceiling_rank(ceiling, b.0.itag))
            .then_with(|| stream_order(&a.0, &b.0))
    });
}

fn ranked_audio_streams(v: &Value) -> Vec<PickedStream> {
    let mut audio = Vec::new();
    let mut muxed = Vec::new();
    let formats = v
        .pointer("/streamingData/adaptiveFormats")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .chain(
            v.pointer("/streamingData/formats")
                .and_then(Value::as_array)
                .into_iter()
                .flatten(),
        );
    for fmt in formats {
        let Some(stream) = stream_from_fmt(fmt) else {
            continue;
        };
        if stream.audio {
            audio.push(stream);
        } else {
            muxed.push(stream);
        }
    }
    audio.extend(muxed);
    audio.sort_by(stream_order);
    audio
}

fn stream_order(a: &PickedStream, b: &PickedStream) -> std::cmp::Ordering {
    fn kind(s: &PickedStream) -> u8 {
        if !s.audio {
            2
        } else if s.itag == 139 {
            1
        } else {
            0
        }
    }
    match kind(a).cmp(&kind(b)) {
        std::cmp::Ordering::Equal => match b.bitrate.cmp(&a.bitrate) {
            std::cmp::Ordering::Equal => a.sig.is_some().cmp(&b.sig.is_some()),
            other => other,
        },
        other => other,
    }
}

fn playability_reason(v: &Value) -> Option<String> {
    let status = v.pointer("/playabilityStatus/status")?.as_str()?;
    if status == "OK" {
        return None;
    }
    let reason = v
        .pointer("/playabilityStatus/reason")
        .and_then(Value::as_str)
        .unwrap_or(status);
    Some(format!("{status}: {reason}"))
}

#[cfg(test)]
struct PlayerReply {
    tag: &'static str,
    body: Result<Value, String>,
}

#[cfg(test)]
struct PlayerScript {
    signed_in: bool,
    replies: Vec<PlayerReply>,
    calls: Vec<&'static str>,
}

#[cfg(test)]
thread_local! {
    static PLAYER_SCRIPT: std::cell::RefCell<Option<PlayerScript>> = const { std::cell::RefCell::new(None) };
}

#[cfg(test)]
fn player_script_on() -> bool {
    PLAYER_SCRIPT.with(|slot| slot.borrow().is_some())
}

#[cfg(test)]
fn scripted_signed_in() -> Option<bool> {
    PLAYER_SCRIPT.with(|slot| slot.borrow().as_ref().map(|script| script.signed_in))
}

#[cfg(test)]
fn scripted_player(tag: &'static str) -> Option<Result<Value, String>> {
    PLAYER_SCRIPT.with(|slot| {
        let mut guard = slot.borrow_mut();
        let script = guard.as_mut()?;
        script.calls.push(tag);
        let body = script
            .replies
            .iter()
            .find(|reply| reply.tag == tag)
            .map(|reply| reply.body.clone());
        Some(body.unwrap_or_else(|| Err(format!("unstubbed {tag}"))))
    })
}

#[cfg(test)]
fn set_player_script(signed_in: bool, replies: Vec<(&'static str, Result<Value, String>)>) {
    PLAYER_SCRIPT.with(|slot| {
        *slot.borrow_mut() = Some(PlayerScript {
            signed_in,
            replies: replies
                .into_iter()
                .map(|(tag, body)| PlayerReply { tag, body })
                .collect(),
            calls: Vec::new(),
        });
    });
}

#[cfg(test)]
fn take_player_calls() -> Vec<&'static str> {
    PLAYER_SCRIPT.with(|slot| {
        slot.borrow_mut()
            .as_mut()
            .map(|script| std::mem::take(&mut script.calls))
            .unwrap_or_default()
    })
}

#[cfg(test)]
fn clear_player_script() {
    PLAYER_SCRIPT.with(|slot| *slot.borrow_mut() = None);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn music_page_locale_is_the_search_country() {
        let html = r#"ytcfg.set({"INNERTUBE_CONTEXT":{"client":{"hl":"en","gl":"NL","clientVersion":"1.2"}}})"#;
        assert_eq!(music_page_locale(html), Some(("en".into(), "NL".into())));
        assert!(music_page_locale("<html>login</html>").is_none());
        let ctx = search_context("1.2", Some(("en", "NL")));
        assert_eq!(ctx["client"]["hl"], "en");
        assert_eq!(ctx["client"]["gl"], "NL");
        assert_eq!(ctx["client"]["clientName"], "WEB_REMIX");
        let bare = search_context("1.2", None);
        assert_eq!(bare["client"]["hl"], "en");
        assert!(bare["client"].get("gl").is_none());
    }

    #[test]
    fn homepage_context_is_the_search_body() {
        // `}` inside a string. A brace count that does not skip strings ends early.
        let html = r#"<html><script>ytcfg.set({"INNERTUBE_CONTEXT":{"client":{"hl":"en","gl":"NL","clientName":"WEB_REMIX","clientVersion":"1.20261213.16.00","visitorData":"CgtFAKEVISITOR","originalUrl":"https://music.youtube.com/}"},"user":{"lockedSafetyMode":false},"request":{"useSsl":true},"clickTracking":{"clickTrackingParams":"drop-me"}},"INNERTUBE_API_KEY":"AIzaFAKEKEY000"});</script></html>"#;
        let page = homepage_search_context(html);
        let key = innertube_api_key(html);
        let (url, body) = search_post(
            page,
            "1.2",
            None,
            key.as_deref(),
            None,
            &[],
            json!({ "query": "Ed Sheeran Barcelona" }),
        );
        assert_eq!(url, format!("{SEARCH_URL}&key=AIzaFAKEKEY000"));
        let ctx = body["context"].as_object().expect("context");
        assert!(ctx.contains_key("client"));
        assert!(ctx.contains_key("user"));
        assert!(ctx.contains_key("request"));
        assert!(ctx.contains_key("adSignalsInfo"));
        assert!(ctx.get("clickTracking").is_none());
        assert_eq!(ctx["client"]["visitorData"], "CgtFAKEVISITOR");
        assert_eq!(ctx["client"]["gl"], "NL");
        assert_eq!(ctx["client"]["originalUrl"], "https://music.youtube.com/}");
        assert!(ctx["client"]
            .get("configInfo")
            .and_then(|c| c.get("coldConfigData"))
            .is_none());
        assert!(ctx["client"]
            .get("configInfo")
            .and_then(|c| c.get("coldHashData"))
            .is_none());
        assert!(ctx["client"]
            .get("configInfo")
            .and_then(|c| c.get("hotHashData"))
            .is_none());
        assert_eq!(
            ctx["client"]["musicAppInfo"]["webDisplayMode"],
            "WEB_DISPLAY_MODE_BROWSER"
        );
        assert_eq!(
            ctx["client"]["musicAppInfo"]["pwaInstallabilityStatus"],
            "PWA_INSTALLABILITY_STATUS_CAN_BE_INSTALLED"
        );
        assert_eq!(ctx["client"]["applicationState"], "ACTIVE");
        assert_eq!(ctx["user"]["lockedSafetyMode"].as_bool(), Some(false));
        assert_eq!(ctx["request"]["useSsl"].as_bool(), Some(true));
        assert!(ctx["request"]["internalExperimentFlags"]
            .as_array()
            .unwrap()
            .is_empty());
        let params = ctx["adSignalsInfo"]["params"]
            .as_array()
            .expect("ad params");
        assert!(params
            .iter()
            .any(|p| p["key"] == "flash" && p["value"] == "0"));
        assert!(params
            .iter()
            .any(|p| p["key"] == "ca_type" && p["value"] == "image"));
        assert_eq!(body["query"], "Ed Sheeran Barcelona");
        assert_eq!(body["suggestStats"]["searchMethod"], "ENTER_KEY");
        assert_eq!(body["suggestStats"]["clientName"], "youtube-music");
        assert_eq!(
            body["suggestStats"]["originalQuery"],
            "Ed Sheeran Barcelona"
        );
        assert!(body["suggestStats"]["availableSuggestions"]
            .as_array()
            .unwrap()
            .is_empty());
        assert!(body["suggestStats"]["firstEditTimeMsec"].as_u64().unwrap() >= 1);
        assert_eq!(body["inlineSettingStatus"], "INLINE_SETTING_STATUS_ON");
        let hash_html = r#"g.Zt("SERIALIZED_COLD_HASH_DATA");"SERIALIZED_COLD_HASH_DATA":"","SERIALIZED_HOT_HASH_DATA":"";{"RAW_COLD_CONFIG_GROUP":{"configData":"cold-config"},"SERIALIZED_COLD_HASH_DATA": "cold\/hash","SERIALIZED_HOT_HASH_DATA":"hot\u002dhash"}"#;
        let hashes = gcf_hashes(hash_html).expect("hashes");
        assert_eq!(hashes.cold_hash.as_deref(), Some("cold/hash"));
        assert_eq!(hashes.hot_hash.as_deref(), Some("hot-hash"));
        assert!(gcf_hashes("<html></html>").is_none());
        assert!(open_suggestions("q", &json!({}), None).is_empty());
        assert!(open_suggestions("q", &json!({}), Some("")).is_empty());
        let mut with_app = homepage_search_context(html).unwrap();
        with_app["client"]["configInfo"] = json!({ "appInstallData": "app-data" });
        let sug = vec![json!({ "index": 0, "type": 25 })];
        let (_, hashed) = search_post(
            Some(with_app),
            "1.2",
            None,
            None,
            Some(&hashes),
            &sug,
            json!({ "query": "q" }),
        );
        let info = &hashed["context"]["client"]["configInfo"];
        assert_eq!(info["appInstallData"], "app-data");
        assert_eq!(info["coldConfigData"], "cold-config");
        assert_eq!(info["coldHashData"], "cold/hash");
        assert_eq!(info["hotHashData"], "hot-hash");
        assert_eq!(
            hashed["suggestStats"]["availableSuggestions"][0]["type"],
            25
        );
        let listed = suggestion_entries(&json!({
            "contents": [
                {"searchSuggestionsSectionRenderer": {"contents": [
                    {"historySuggestionRenderer": {"suggestion": {"runs": [{"text": "hidden"}]}}},
                    {"searchSuggestionRenderer": {}},
                    {"unknownRenderer": {}}
                ]}},
                {"sectionListRenderer": {"contents": [
                    {"musicShelfRenderer": {"contents": [
                        {"musicResponsiveListItemRenderer": {}}
                    ]}}
                ]}}
            ]
        }));
        assert_eq!(listed[0]["type"], 25);
        assert_eq!(listed[1]["index"], 1);
        assert_eq!(listed[1]["type"], 0);
        assert_eq!(listed[2]["type"], 46);
        assert_eq!(listed.len(), 3);
        let (_, cont) = search_post(
            homepage_search_context(html),
            "1.2",
            None,
            None,
            None,
            &[],
            json!({ "continuation": "tok" }),
        );
        assert_eq!(cont["continuation"], "tok");
        assert!(cont.get("suggestStats").is_none());
        assert!(cont.get("inlineSettingStatus").is_none());
        assert!(cont["context"].get("adSignalsInfo").is_some());

        let blank = "<html>login</html>";
        assert!(homepage_search_context(blank).is_none());
        let later = r#""INNERTUBE_CONTEXT":null,{"client":{"visitorData":"CgtNOTTHIS"},"user":{},"request":{}}"#;
        assert!(homepage_search_context(later).is_none());
        assert!(innertube_api_key(blank).is_none());
        let (url, body) = search_post(None, "1.2", None, None, None, &[], json!({ "query": "x" }));
        assert_eq!(url.as_str(), SEARCH_URL);
        assert_eq!(body["context"]["client"]["hl"], "en");
        assert!(body["context"]["client"].get("gl").is_none());
        assert_eq!(
            body["context"]["client"]["originalUrl"],
            "https://music.youtube.com/"
        );
        assert!(body["context"]["client"].get("configInfo").is_none());
        assert_eq!(with_key(SEARCH_URL, None).as_str(), SEARCH_URL);
        assert_eq!(with_key(SEARCH_URL, Some("")).as_str(), SEARCH_URL);
        let leaked = format!("{SEARCH_URL}&key=AIzaFAKEKEY000: status code 403");
        assert_eq!(
            hide_api_key(leaked, Some("AIzaFAKEKEY000")),
            format!("{SEARCH_URL}&key=: status code 403")
        );
        assert_eq!(hide_api_key("plain miss".into(), None), "plain miss");
    }

    #[test]
    fn datasync_from_player() {
        let v = json!({
            "responseContext": {
                "mainAppWebResponseContext": { "datasyncId": "abc||def" }
            }
        });
        assert_eq!(datasync_id(&v).as_deref(), Some("abc||def"));
    }

    #[test]
    fn pick_audio_url_prefers_audio_bitrate() {
        let v = json!({
            "streamingData": {
                "adaptiveFormats": [
                    {"mimeType": "video/mp4", "bitrate": 9_000_000, "url": "http://video"},
                    {"mimeType": "audio/mp4; codecs=\"mp4a.40.2\"", "bitrate": 128_000, "url": "http://aac"},
                    {"mimeType": "audio/webm; codecs=\"opus\"", "bitrate": 160_000, "url": "http://opus"}
                ]
            }
        });
        assert_eq!(
            ranked_audio_streams(&v)
                .into_iter()
                .next()
                .map(|s| s.url)
                .as_deref(),
            Some("http://aac")
        );
    }

    #[test]
    fn ciphered_256k_beats_plaintext_128k() {
        let v = json!({
            "streamingData": {
                "adaptiveFormats": [
                    {"itag": 140, "mimeType": "audio/mp4", "bitrate": 128_000, "url": "http://aac"},
                    {"itag": 141, "mimeType": "audio/mp4", "bitrate": 256_000,
                     "signatureCipher": "s=abc%3D&sp=sig&url=http://googlevideo.com/videoplayback?n=xyz"}
                ]
            }
        });
        let picked = ranked_audio_streams(&v).into_iter().next().expect("stream");
        assert_eq!(picked.itag, 141);
        assert!(picked.sig.is_some());
    }

    #[test]
    fn itag_139_loses_to_140() {
        let v = json!({
            "streamingData": {
                "adaptiveFormats": [
                    {"itag": 139, "mimeType": "audio/mp4", "bitrate": 48_000, "url": "http://he"},
                    {"itag": 140, "mimeType": "audio/mp4", "bitrate": 128_000,
                     "signatureCipher": "s=abc%3D&sp=sig&url=http://googlevideo.com/videoplayback?n=xyz"}
                ]
            }
        });
        let picked = ranked_audio_streams(&v).into_iter().next().expect("stream");
        assert_eq!(picked.itag, 140);
    }

    #[test]
    fn plaintext_tie_at_same_bitrate() {
        let v = json!({
            "streamingData": {
                "adaptiveFormats": [
                    {"itag": 140, "mimeType": "audio/mp4", "bitrate": 128_000,
                     "signatureCipher": "s=abc%3D&sp=sig&url=http://googlevideo.com/videoplayback?n=xyz"},
                    {"itag": 140, "mimeType": "audio/mp4", "bitrate": 128_000, "url": "http://plain"}
                ]
            }
        });
        let picked = ranked_audio_streams(&v).into_iter().next().expect("stream");
        assert_eq!(picked.url, "http://plain");
        assert!(picked.sig.is_none());
    }

    #[test]
    fn stream_label_names_settings() {
        assert_eq!(
            format_audio_stream(141, 256_000, "AUDIO_QUALITY_HIGH"),
            "itag 141 · AAC 256 kbps · high (Premium)"
        );
        assert_eq!(
            format_audio_stream(140, 128_000, ""),
            "itag 140 · AAC 128 kbps · medium"
        );
        assert_eq!(
            format_audio_stream(139, 48_000, ""),
            "itag 139 · AAC HE 48 kbps · low"
        );
        assert_eq!(
            format_audio_stream(999, 192_000, ""),
            "itag 999 · AAC 192 kbps"
        );
    }

    #[test]
    fn plaintext_n_param_still_needs_unwrap() {
        let v = json!({
            "streamingData": {
                "adaptiveFormats": [
                    {"mimeType": "audio/mp4", "bitrate": 128_000, "url": "http://aac?n=xyz&id=1"}
                ]
            }
        });
        let picked = ranked_audio_streams(&v).into_iter().next().expect("stream");
        let sig = picked.sig.expect("n-sig");
        assert!(sig.s.is_empty());
        assert_eq!(sig.n.as_deref(), Some("xyz"));
    }

    #[test]
    fn parse_cipher_and_stitch() {
        let raw =
            "s=abc%3D&sp=sig&url=https%3A%2F%2Fgooglevideo.com%2Fvideoplayback%3Fn%3Dxyz%26id%3D1";
        let parsed = parse_cipher(raw).expect("cipher");
        assert_eq!(parsed.s, "abc=");
        let out = stitch_url(&parsed.url, &parsed.sp, Some("SIG"), Some("NVAL"));
        assert!(out.contains("sig=SIG"));
        assert!(out.contains("n=NVAL"));
    }

    #[test]
    fn player_js_reject_waits_after_the_second_miss() {
        assert!(!reject_waits(1, None));
        assert!(!reject_waits(0, Some(Duration::from_secs(1))));
        assert!(reject_waits(2, Some(Duration::from_secs(4))));
        assert!(!reject_waits(2, Some(Duration::from_secs(5))));
    }

    #[test]
    fn player_js_needs_the_cipher_export() {
        assert!(!usable_player_js("})(_yt_player)"));
        let mut js = "})(_yt_player)".to_string();
        js.push_str(&"x".repeat(1000));
        assert!(usable_player_js(&js));
        assert!(!usable_player_js(&"x".repeat(1001)));
    }

    #[test]
    fn player_js_url_prefers_ias_en() {
        assert_eq!(
            abs_yt_url("/s/player/abc/player_es6.vflset/nl_NL/base.js"),
            "https://www.youtube.com/s/player/abc/player_ias.vflset/en_US/base.js"
        );
    }

    #[test]
    fn yt_b64_and_descramble() {
        assert_eq!(yt_b64("YQ==").expect("b64"), b"a");
        assert_eq!(descramble_challenge("AA==").expect("scr"), "a");
    }

    #[test]
    fn ceiling_orders_aac_itags() {
        let v = json!({
            "streamingData": {
                "adaptiveFormats": [
                    {"itag": 140, "mimeType": "audio/mp4", "bitrate": 128_000, "url": "http://n"},
                    {"itag": 141, "mimeType": "audio/mp4", "bitrate": 256_000, "url": "http://h"},
                    {"itag": 139, "mimeType": "audio/mp4", "bitrate": 48_000, "url": "http://l"}
                ]
            }
        });
        let streams = ranked_audio_streams(&v);
        let itags = |ceiling| {
            let mut ranked: Vec<_> = streams.iter().cloned().map(|s| (s, "")).collect();
            apply_ceiling(&mut ranked, ceiling);
            ranked.into_iter().map(|(s, _)| s.itag).collect::<Vec<_>>()
        };
        assert_eq!(itags(AudioCeiling::Normal), vec![140]);
        assert_eq!(itags(AudioCeiling::High), vec![141, 140]);
        assert_eq!(itags(AudioCeiling::Low), vec![139, 140]);
    }

    struct ScriptGuard;

    impl Drop for ScriptGuard {
        fn drop(&mut self) {
            clear_player_script();
        }
    }

    fn plain(tag: &str, itag: i64) -> Result<Value, String> {
        let bitrate = if itag == 141 { 256_000 } else { 128_000 };
        Ok(json!({
            "playabilityStatus": { "status": "OK" },
            "streamingData": {
                "adaptiveFormats": [{
                    "itag": itag,
                    "mimeType": "audio/mp4; codecs=\"mp4a.40.2\"",
                    "bitrate": bitrate,
                    "url": format!("http://{tag}/{itag}")
                }]
            }
        }))
    }

    #[test]
    fn signed_in_high_stops_once_itag_141_is_ranked() {
        let _guard = ScriptGuard;
        set_player_script(
            true,
            vec![
                ("IOS_PRODUCER", plain("ios", 140)),
                ("ANDROID_VR", plain("vr", 140)),
                ("ANDROID", plain("android", 141)),
                ("VISIONOS", plain("vision", 141)),
                ("TVHTML5", plain("tv", 141)),
                ("WEB_REMIX", plain("web", 141)),
            ],
        );
        let picks = Innertube::new()
            .audio_urls("vid", AudioCeiling::High)
            .expect("picks");
        assert_eq!(picks[0].itag, 141);
        assert_eq!(
            take_player_calls(),
            ["IOS_PRODUCER", "ANDROID_VR", "ANDROID"]
        );
    }

    #[test]
    fn remembered_client_is_tried_first() {
        let _guard = ScriptGuard;
        let tube = Innertube::new();
        set_player_script(
            true,
            vec![
                ("IOS_PRODUCER", plain("ios", 140)),
                ("ANDROID_VR", plain("vr", 140)),
                ("ANDROID", plain("android", 141)),
            ],
        );
        tube.audio_urls("vid", AudioCeiling::High).expect("learn");
        assert_eq!(
            take_player_calls(),
            ["IOS_PRODUCER", "ANDROID_VR", "ANDROID"]
        );

        set_player_script(
            true,
            vec![
                ("IOS_PRODUCER", plain("ios2", 141)),
                ("ANDROID", plain("android2", 141)),
            ],
        );
        let picks = tube.audio_urls("vid", AudioCeiling::High).expect("again");
        assert_eq!(picks[0].itag, 141);
        assert_eq!(take_player_calls(), ["ANDROID"]);
    }

    #[test]
    fn failed_client_falls_through_the_walk() {
        let _guard = ScriptGuard;
        let tube = Innertube::new();
        set_player_script(
            true,
            vec![
                ("IOS_PRODUCER", plain("ios", 140)),
                ("ANDROID_VR", plain("vr", 140)),
                ("ANDROID", plain("android", 140)),
                ("VISIONOS", plain("vision", 140)),
                ("TVHTML5", plain("tv", 141)),
            ],
        );
        tube.audio_urls("vid", AudioCeiling::High).expect("learn");
        assert_eq!(
            take_player_calls(),
            [
                "IOS_PRODUCER",
                "ANDROID_VR",
                "ANDROID",
                "VISIONOS",
                "TVHTML5"
            ]
        );

        set_player_script(
            true,
            vec![
                ("TVHTML5", Err("down".into())),
                ("IOS_PRODUCER", plain("ios2", 140)),
                ("ANDROID_VR", plain("vr2", 140)),
                ("ANDROID", plain("android2", 141)),
            ],
        );
        let picks = tube
            .audio_urls("vid", AudioCeiling::High)
            .expect("fallback");
        assert_eq!(picks[0].itag, 141);
        assert_eq!(
            take_player_calls(),
            ["TVHTML5", "IOS_PRODUCER", "ANDROID_VR", "ANDROID"]
        );
    }

    fn ciphered(tag: &str, itag: i64) -> Result<Value, String> {
        Ok(json!({
            "playabilityStatus": { "status": "OK" },
            "streamingData": {
                "adaptiveFormats": [{
                    "itag": itag,
                    "mimeType": "audio/mp4; codecs=\"mp4a.40.2\"",
                    "bitrate": 256_000,
                    "signatureCipher": format!(
                        "s=abc%3D&sp=sig&url=http%3A%2F%2F{tag}%2F{itag}%3Fn%3Dxyz"
                    )
                }]
            }
        }))
    }

    #[test]
    fn failed_unwrap_keeps_walking() {
        let _guard = ScriptGuard;
        set_player_script(
            true,
            vec![
                ("IOS_PRODUCER", ciphered("ios", 141)),
                ("ANDROID_VR", plain("vr", 141)),
            ],
        );
        let picks = Innertube::new()
            .audio_urls("vid", AudioCeiling::High)
            .expect("picks");
        assert_eq!(picks[0].itag, 141);
        assert!(picks[0].url.contains("vr"));
        assert_eq!(take_player_calls(), ["IOS_PRODUCER", "ANDROID_VR"]);
    }

    #[test]
    fn signed_out_does_not_lead_with_web() {
        let _guard = ScriptGuard;
        let tube = Innertube::new();
        set_player_script(
            true,
            vec![
                ("IOS_PRODUCER", plain("ios", 140)),
                ("ANDROID_VR", plain("vr", 140)),
                ("ANDROID", plain("android", 140)),
                ("VISIONOS", plain("vision", 140)),
                ("TVHTML5", plain("tv", 140)),
                ("WEB_REMIX", plain("web", 141)),
            ],
        );
        tube.audio_urls("vid", AudioCeiling::High).expect("learn");
        assert_eq!(take_player_calls().last().copied(), Some("WEB_REMIX"));

        set_player_script(
            false,
            vec![
                ("WEB_REMIX", plain("web2", 140)),
                ("IOS_PRODUCER", plain("ios2", 140)),
            ],
        );
        let picks = tube
            .audio_urls("vid", AudioCeiling::High)
            .expect("unsigned");
        assert_eq!(picks[0].itag, 140);
        assert_eq!(take_player_calls(), ["IOS_PRODUCER"]);
    }

    #[test]
    fn web_141_pick_leads_with_pot() {
        let _guard = ScriptGuard;
        set_player_script(
            true,
            vec![
                ("IOS_PRODUCER", plain("ios", 140)),
                ("ANDROID_VR", plain("vr", 140)),
                ("ANDROID", plain("android", 140)),
                ("VISIONOS", plain("vision", 140)),
                ("TVHTML5", plain("tv", 140)),
                ("WEB_REMIX", web_high()),
            ],
        );
        let picks = Innertube::new()
            .audio_urls("vid", AudioCeiling::High)
            .expect("picks");
        let web_141: Vec<_> = picks.iter().filter(|p| p.itag == 141).collect();
        assert_eq!(web_141.len(), 2);
        assert!(web_141[0].url.contains("pot=test-pot"));
        assert!(web_141[0].url.contains("potc=1"));
        assert!(!web_141[1].url.contains("pot="));
        // High keeps WEB 140 as the fallback after 141. That URL needs pot too.
        let web_140: Vec<_> = picks
            .iter()
            .filter(|p| p.url.contains("://web/140"))
            .collect();
        assert_eq!(web_140.len(), 2);
        assert!(web_140[0].url.contains("pot=test-pot"));
        assert!(!web_140[1].url.contains("pot="));
        assert!(picks.iter().all(|p| p.itag == 141 || p.itag == 140));
        assert_eq!(take_player_calls().last().copied(), Some("WEB_REMIX"));
    }

    fn web_high() -> Result<Value, String> {
        Ok(json!({
            "playabilityStatus": { "status": "OK" },
            "streamingData": {
                "adaptiveFormats": [
                    {
                        "itag": 141,
                        "mimeType": "audio/mp4; codecs=\"mp4a.40.2\"",
                        "bitrate": 256_000,
                        "url": "http://web/141"
                    },
                    {
                        "itag": 140,
                        "mimeType": "audio/mp4; codecs=\"mp4a.40.2\"",
                        "bitrate": 128_000,
                        "url": "http://web/140"
                    },
                    {
                        "itag": 137,
                        "mimeType": "video/mp4; codecs=\"avc1.640028\"",
                        "bitrate": 400_000,
                        "url": "http://web/137"
                    }
                ]
            }
        }))
    }
}
