//! InnerTube player + stream pick. AAC in MP4 only (rodio/symphonia).

use serde_json::{json, Value};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use super::sig;

const SEARCH_URL: &str = "https://music.youtube.com/youtubei/v1/search?prettyPrint=false";
const PLAYER_URL: &str = "https://music.youtube.com/youtubei/v1/player?prettyPrint=false";
const PLAYER_URL_WWW: &str = "https://www.youtube.com/youtubei/v1/player?prettyPrint=false";
const ORIGIN: &str = "https://music.youtube.com";
const CLIENT_VER: &str = "1.20250409.01.00";
pub const UA_WEB: &str = crate::ytmd::INNERTUBE_UA;
const UA_ANDROID_YT: &str = "com.google.android.youtube/21.26.364 (Linux; U; Android 11) gzip";
const UA_IOS: &str =
    "com.google.ios.youtube/21.26.4 (iPhone16,2; U; CPU iOS 18_3_2 like Mac OS X;)";
const UA_TV: &str = "Mozilla/5.0 (ChromiumStylePlatform) Cobalt/25.lts.30.1034943-gold (unlike Gecko), Unknown_TV_Unknown_0/Unknown (Unknown, Unknown)";

const PREMIUM_FLOOR: i64 = 250_000;

#[derive(Clone)]
pub struct Innertube {
    version: Arc<Mutex<Option<String>>>,
    sts: Arc<Mutex<Option<u64>>>,
    player_js: Arc<Mutex<Option<String>>>,
}

impl Innertube {
    pub fn new() -> Self {
        Self {
            version: Arc::new(Mutex::new(None)),
            sts: Arc::new(Mutex::new(None)),
            player_js: Arc::new(Mutex::new(None)),
        }
    }

    pub fn player_js(&self) -> Option<String> {
        self.player_js.lock().ok().and_then(|s| s.clone())
    }

    pub fn audio_url(&self, video_id: &str) -> Result<(String, &'static str), String> {
        self.ensure_player_js();
        let attempts = [
            (PLAYER_URL, self.web_remix(), Some(UA_WEB)),
            (PLAYER_URL_WWW, self.web_creator(), Some(UA_WEB)),
            (PLAYER_URL_WWW, self.tv(), Some(UA_TV)),
            (PLAYER_URL_WWW, self.ios(), Some(UA_IOS)),
            (PLAYER_URL_WWW, self.android(), Some(UA_ANDROID_YT)),
        ];
        let mut last = "no playable audio URL from Innertube".to_string();
        let mut login = None;
        let mut reason = None;
        let mut ranked: Vec<(PickedStream, &'static str)> = Vec::new();
        let sts = self
            .sts
            .lock()
            .ok()
            .and_then(|slot| *slot)
            .unwrap_or_else(signature_timestamp);
        for (url, context, ua) in attempts {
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
            match post_json(url, body, ua) {
                Ok(v) => {
                    let ua_s = ua.unwrap_or(UA_WEB);
                    for stream in ranked_audio_streams(&v) {
                        if ranked.iter().any(|(s, _)| s.url == stream.url) {
                            continue;
                        }
                        ranked.push((stream, ua_s));
                    }
                    if ranked
                        .iter()
                        .any(|(s, _)| s.sig.is_none() && good_enough(s))
                    {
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
                    if reason.is_none() && login.is_none() {
                        last = err;
                    }
                }
            }
        }
        ranked.sort_by(|a, b| stream_order(&a.0, &b.0));
        for (stream, ua) in ranked {
            match resolve_stream(&stream) {
                Ok(url) => {
                    if stream_alive(&url, ua) {
                        return Ok((url, ua));
                    }
                    last = "stream rejected".into();
                }
                Err(err) => last = err,
            }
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

    pub fn search(&self, query: &str) -> Result<Value, String> {
        let body = json!({
            "context": self.web_remix(),
            "query": query
        });
        post_json(SEARCH_URL, body, Some(UA_WEB))
    }

    fn ensure_player_js(&self) {
        if self.player_js().is_some() {
            return;
        }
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
        if let Some(ver) = extract_client_version(&text) {
            if let Ok(mut slot) = self.version.lock() {
                *slot = Some(ver);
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
                    if let Some(sts) = extract_player_sts(&js) {
                        if let Ok(mut slot) = self.sts.lock() {
                            *slot = Some(sts);
                        }
                    }
                    if let Ok(mut slot) = self.player_js.lock() {
                        *slot = Some(js);
                    }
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

    fn web_creator(&self) -> Value {
        json!({
            "client": {
                "clientName": "WEB_CREATOR",
                "clientVersion": "1.20260708.06.00",
                "hl": "en",
                "gl": "US"
            }
        })
    }

    fn tv(&self) -> Value {
        json!({
            "client": {
                "clientName": "TVHTML5",
                "clientVersion": "7.20260707.07.00",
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

    fn ios(&self) -> Value {
        json!({
            "client": {
                "clientName": "IOS",
                "clientVersion": "21.26.4",
                "deviceMake": "Apple",
                "deviceModel": "iPhone16,2",
                "osName": "iPhone",
                "osVersion": "18.3.2.22D82",
                "hl": "en",
                "gl": "US"
            }
        })
    }
}

pub fn audio_get(
    url: &str,
    ua: &str,
    start: u64,
    cookie: Option<&str>,
) -> Result<(Box<dyn std::io::Read + Send>, Option<u64>, Option<f64>), String> {
    let web = ua == UA_WEB || ua == UA_TV;
    let mut req = ureq::get(url)
        .set("User-Agent", ua)
        .timeout(Duration::from_secs(30));
    if let Some(c) = cookie.filter(|c| !c.is_empty()) {
        req = req.set("Cookie", c);
    }
    if web {
        req = req
            .set("Origin", ORIGIN)
            .set("Referer", "https://music.youtube.com/");
    }
    if web || start > 0 {
        req = req.set("Range", &format!("bytes={start}-"));
    }
    let resp = req.call().map_err(|e| format!("stream: {e}"))?;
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
    match super::session::cookie_header() {
        Some(c) => req.set("Cookie", &c),
        None => req,
    }
}

fn post_json(url: &str, body: Value, ua: Option<&str>) -> Result<Value, String> {
    let mut req = attach_cookie(
        ureq::post(url)
            .set("Content-Type", "application/json")
            .set("User-Agent", ua.unwrap_or(UA_WEB))
            .set("X-Goog-Api-Format-Version", "2")
            .timeout(Duration::from_secs(15)),
    );
    if ua == Some(UA_WEB) || ua == Some(UA_TV) {
        req = req.set("Origin", ORIGIN);
    }
    let resp = req.send_json(body).map_err(|e| e.to_string())?;
    if resp.status() >= 400 {
        let status = resp.status();
        let text = resp.into_string().unwrap_or_default();
        return Err(format!("innertube player {status}: {text}"));
    }
    resp.into_json()
        .map_err(|e| format!("failed to decode innertube response: {e}"))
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
    let (sig, n) = sig::unwrap(s, n)?;
    Ok(stitch_url(
        &stream.url,
        &need.sp,
        sig.as_deref(),
        n.as_deref(),
    ))
}

fn stream_alive(url: &str, ua: &str) -> bool {
    let web = ua == UA_WEB || ua == UA_TV;
    let mut req = attach_cookie(
        ureq::get(url)
            .set("User-Agent", ua)
            .set("Range", "bytes=0-2047")
            .timeout(Duration::from_secs(8)),
    );
    if web {
        req = req
            .set("Origin", ORIGIN)
            .set("Referer", "https://music.youtube.com/");
    }
    match req.call() {
        Ok(r) => r.status() == 200 || r.status() == 206,
        Err(ureq::Error::Status(code, _)) => code == 200 || code == 206,
        Err(_) => false,
    }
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

#[derive(Clone)]
struct PickedStream {
    bitrate: i64,
    url: String,
    audio: bool,
    sig: Option<SigNeed>,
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
    let bitrate = fmt
        .get("bitrate")
        .or_else(|| fmt.get("averageBitrate"))
        .and_then(Value::as_i64)
        .unwrap_or(0);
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
        bitrate,
        url,
        audio,
        sig,
    })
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
    fn rank(s: &PickedStream) -> u8 {
        if s.audio && s.sig.is_none() {
            0
        } else if s.audio {
            1
        } else {
            2
        }
    }
    match rank(a).cmp(&rank(b)) {
        std::cmp::Ordering::Equal => b.bitrate.cmp(&a.bitrate),
        other => other,
    }
}

fn good_enough(s: &PickedStream) -> bool {
    s.audio && s.bitrate >= PREMIUM_FLOOR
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
mod tests {
    use super::*;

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
    fn plaintext_aac_before_ciphered() {
        let v = json!({
            "streamingData": {
                "adaptiveFormats": [
                    {"mimeType": "audio/mp4", "bitrate": 128_000, "url": "http://aac"},
                    {"mimeType": "audio/mp4", "bitrate": 256_000,
                     "signatureCipher": "s=abc%3D&sp=sig&url=http://googlevideo.com/videoplayback?n=xyz"}
                ]
            }
        });
        let picked = ranked_audio_streams(&v).into_iter().next().expect("stream");
        assert_eq!(picked.url, "http://aac");
        assert!(picked.sig.is_none());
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
    fn player_js_url_prefers_ias_en() {
        assert_eq!(
            abs_yt_url("/s/player/abc/player_es6.vflset/nl_NL/base.js"),
            "https://www.youtube.com/s/player/abc/player_ias.vflset/en_US/base.js"
        );
    }
}
