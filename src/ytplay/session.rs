//! Optional Google session for InnerTube. Netscape file beside sqlite, one Cookie header.

use serde_json::Value;
use sha1::{Digest, Sha1};
use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;
use std::time::Duration;

const ACCOUNT_URL: &str =
    "https://music.youtube.com/youtubei/v1/account/account_menu?prettyPrint=false";
pub const MUSIC_ORIGIN: &str = "https://music.youtube.com";

#[derive(Clone, Debug, Default)]
pub struct CookieRow {
    pub domain: String,
    pub path: String,
    pub secure: bool,
    pub expires: i64,
    pub name: String,
    pub value: String,
}

#[derive(Clone, Debug, Default)]
pub struct Snapshot {
    pub signed_in: bool,
    pub account: String,
    pub handle: String,
    pub email: String,
    pub photo: String,
    /// `None` until `account_menu` says. `Some(true)` is YouTube Premium or Music Premium.
    pub premium: Option<bool>,
}

struct Slot {
    path: PathBuf,
    cookie: String,
    account: String,
    handle: String,
    email: String,
    photo: String,
    premium: Option<bool>,
}

static SLOT: Mutex<Option<Slot>> = Mutex::new(None);
/// Next login window must wipe WebView2 cookies. The netscape file is not that store.
static FORGET_WEBVIEW: AtomicBool = AtomicBool::new(false);
/// `cargo test` is one process and one session slot. A check holds this the
/// whole time. `App::new` holds it while binding so it cannot swap the cookie
/// file under that check.
#[cfg(test)]
static TEST_GATE: Mutex<()> = Mutex::new(());

/// See [`TEST_GATE`]. A poisoned gate still opens: a failed check must not
/// stick the next test.
#[cfg(test)]
pub(crate) fn test_gate() -> std::sync::MutexGuard<'static, ()> {
    TEST_GATE
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// Test helper. Process start splits this so the player-script fetch overlaps the refresh.
#[cfg(test)]
pub fn bind(path: PathBuf) {
    if bind_cookies(path) {
        refresh_account();
    }
}

/// Loads the cookie file. True when a signed-in account refresh should follow.
///
/// The refresh is a separate YouTube call. Boot starts the player-script fetch
/// after this returns and before that refresh, so the two overlap.
pub(crate) fn bind_cookies(path: PathBuf) -> bool {
    let text = fs::read_to_string(&path).unwrap_or_default();
    let rows = parse_netscape(&text);
    let ready = looks_ready(&rows);
    let cookie = cookie_header_from(&rows);
    let mut slot = SLOT.lock().expect("youtube session");
    *slot = Some(Slot {
        path,
        cookie,
        account: String::new(),
        handle: String::new(),
        email: String::new(),
        photo: String::new(),
        premium: None,
    });
    ready
}

pub fn snapshot() -> Snapshot {
    let slot = SLOT.lock().expect("youtube session");
    match slot.as_ref() {
        Some(s) if looks_ready_header(&s.cookie) => Snapshot {
            signed_in: true,
            account: s.account.clone(),
            handle: s.handle.clone(),
            email: s.email.clone(),
            photo: s.photo.clone(),
            premium: s.premium,
        },
        _ => Snapshot::default(),
    }
}

pub fn cookie_header() -> Option<String> {
    let slot = SLOT.lock().expect("youtube session");
    slot.as_ref()
        .map(|s| s.cookie.clone())
        .filter(|c| !c.is_empty())
}

/// Cookie + SAPISIDHASH + Origin for InnerTube WEB posts.
pub fn attach_innertube(req: ureq::Request) -> ureq::Request {
    attach_innertube_at(req, unix_now())
}

fn attach_innertube_at(req: ureq::Request, ts: i64) -> ureq::Request {
    let mut req = req
        .set("Origin", MUSIC_ORIGIN)
        .set("X-Origin", MUSIC_ORIGIN)
        .set("Referer", "https://music.youtube.com/");
    let Some(c) = cookie_header() else {
        return req;
    };
    req = req.set("Cookie", &c);
    if let Some(h) = sapisidhash(&c, MUSIC_ORIGIN, ts) {
        req = req.set("Authorization", &h);
    }
    if let Some(v) = cookie_value(&c, "VISITOR_INFO1_LIVE") {
        req = req.set("X-Goog-Visitor-Id", &v);
    }
    req
}

pub fn sapisidhash(cookie: &str, origin: &str, ts: i64) -> Option<String> {
    let sapisid =
        cookie_value(cookie, "SAPISID").or_else(|| cookie_value(cookie, "__Secure-3PAPISID"))?;
    if sapisid.is_empty() {
        return None;
    }
    let mut hasher = Sha1::new();
    hasher.update(format!("{ts} {sapisid} {origin}").as_bytes());
    let hex: String = hasher
        .finalize()
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect();
    Some(format!("SAPISIDHASH {ts}_{hex}"))
}

fn cookie_value(header: &str, name: &str) -> Option<String> {
    let prefix = format!("{name}=");
    for part in header.split(';') {
        let part = part.trim();
        if let Some(rest) = part.strip_prefix(&prefix) {
            return Some(rest.to_string());
        }
    }
    None
}

pub fn logout() {
    FORGET_WEBVIEW.store(true, Ordering::SeqCst);
    let mut slot = SLOT.lock().expect("youtube session");
    if let Some(s) = slot.as_mut() {
        let _ = fs::remove_file(&s.path);
        s.cookie.clear();
        s.account.clear();
        s.handle.clear();
        s.email.clear();
        s.photo.clear();
        s.premium = None;
    }
}

/// True after Remove login. Login window deletes WebView2 cookies before navigate.
pub fn take_forget_webview() -> bool {
    FORGET_WEBVIEW.load(Ordering::SeqCst)
}

/// Call only after DeleteAllCookies succeeds so a failed wipe is retried.
pub fn clear_forget_webview() {
    FORGET_WEBVIEW.store(false, Ordering::SeqCst);
}

pub fn save_rows(rows: &[CookieRow]) -> Result<(), String> {
    if FORGET_WEBVIEW.load(Ordering::SeqCst) {
        return Err("youtube login forgotten".into());
    }
    if !looks_ready(rows) {
        return Err("YouTube login did not finish (no SAPISID cookie)".into());
    }
    let text = write_netscape(rows);
    let cookie = cookie_header_from(rows);
    let mut refresh = true;
    {
        let mut slot = SLOT.lock().expect("youtube session");
        let s = slot
            .as_mut()
            .ok_or_else(|| "youtube session path not set".to_string())?;
        // Same Cookie header: leave the file and the session card alone.
        // Refresh only when identity is still empty.
        if !s.cookie.is_empty() && s.cookie == cookie {
            refresh = s.account.is_empty()
                && s.handle.is_empty()
                && s.email.is_empty()
                && s.premium.is_none();
        } else {
            fs::write(&s.path, text).map_err(|e| format!("youtube cookies: {e}"))?;
            s.cookie = cookie;
            s.account.clear();
            s.handle.clear();
            s.email.clear();
            s.photo.clear();
            s.premium = None;
        }
    }
    if refresh {
        refresh_account();
    }
    Ok(())
}

pub fn looks_ready(rows: &[CookieRow]) -> bool {
    rows.iter().any(|r| is_session_cookie(&r.name))
}

fn looks_ready_header(header: &str) -> bool {
    header.split(';').any(|part| {
        let name = part.trim().split('=').next().unwrap_or("");
        is_session_cookie(name)
    })
}

fn is_session_cookie(name: &str) -> bool {
    name == "SAPISID" || name == "__Secure-3PAPISID"
}

fn cookie_header_from(rows: &[CookieRow]) -> String {
    let now = unix_now();
    let mut map: HashMap<String, (u8, String)> = HashMap::new();
    for row in rows {
        if row.name.is_empty() {
            continue;
        }
        if row.expires > 0 && row.expires < now {
            continue;
        }
        let rank = yt_cookie_rank(&row.domain);
        match map.get(&row.name) {
            Some((old, _)) if *old >= rank => {}
            _ => {
                map.insert(row.name.clone(), (rank, row.value.clone()));
            }
        }
    }
    let mut parts: Vec<_> = map
        .into_iter()
        .map(|(k, (_, v))| format!("{k}={v}"))
        .collect();
    parts.sort();
    parts.join("; ")
}

fn yt_cookie_rank(domain: &str) -> u8 {
    let d = domain.trim_start_matches('.').to_ascii_lowercase();
    if d == "youtube.com" || d == "music.youtube.com" || d.ends_with(".youtube.com") {
        2
    } else {
        1
    }
}

fn unix_now() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

pub fn parse_netscape(text: &str) -> Vec<CookieRow> {
    let mut out = Vec::new();
    for line in text.lines() {
        let line = line.trim();
        if line.is_empty() || (line.starts_with('#') && !line.starts_with("#HttpOnly_")) {
            continue;
        }
        let http_only = line.starts_with("#HttpOnly_");
        let raw = if http_only {
            &line["#HttpOnly_".len()..]
        } else {
            line
        };
        let cols: Vec<&str> = raw.split('\t').collect();
        if cols.len() < 7 {
            continue;
        }
        out.push(CookieRow {
            domain: cols[0].to_string(),
            path: cols[2].to_string(),
            secure: cols[3].eq_ignore_ascii_case("TRUE"),
            expires: cols[4].parse().unwrap_or(0),
            name: cols[5].to_string(),
            value: cols[6].to_string(),
        });
        let _ = http_only;
    }
    out
}

fn write_netscape(rows: &[CookieRow]) -> String {
    let mut out =
        String::from("# Netscape HTTP Cookie File\n# JB2 YouTube session. Not for git.\n");
    for row in rows {
        let flag = if row.domain.starts_with('.') {
            "TRUE"
        } else {
            "FALSE"
        };
        let secure = if row.secure { "TRUE" } else { "FALSE" };
        out.push_str(&format!(
            "{}\t{}\t{}\t{}\t{}\t{}\t{}\n",
            row.domain, flag, row.path, secure, row.expires, row.name, row.value
        ));
    }
    out
}

pub(crate) fn refresh_account() {
    if cookie_header().is_none() {
        return;
    }
    let body = serde_json::json!({
        "context": {
            "client": {
                "clientName": "WEB_REMIX",
                "clientVersion": "1.20250409.01.00",
                "hl": "en"
            }
        }
    });
    let Ok(resp) = attach_innertube(
        ureq::post(ACCOUNT_URL)
            .set("Content-Type", "application/json")
            .set("User-Agent", crate::ytm::INNERTUBE_UA)
            .set("X-Goog-Api-Format-Version", "2")
            .timeout(Duration::from_secs(15)),
    )
    .send_json(body) else {
        return;
    };
    let Ok(v) = resp.into_json::<Value>() else {
        return;
    };
    let id = identity_from(&v);
    // account_menu names the channel and does not carry Premium. A TVHTML5 reply does.
    let mut premium = premium_from(&v);
    if premium.is_none() {
        premium = premium_from_tv();
    }
    if id.name.is_empty() && id.handle.is_empty() && id.email.is_empty() && premium.is_none() {
        return;
    }
    if let Ok(mut slot) = SLOT.lock() {
        if let Some(s) = slot.as_mut() {
            if !id.name.is_empty() || !id.handle.is_empty() || !id.email.is_empty() {
                s.account = id.name;
                s.handle = id.handle;
                s.email = id.email;
                s.photo = id.photo;
            }
            if premium.is_some() {
                s.premium = premium;
            }
        }
    }
}

/// WEB_REMIX `account_menu` does not include Premium. A TVHTML5 search does:
/// `has_unlimited_entitlement` true means Music Premium, which YouTube Premium includes.
fn premium_from_tv() -> Option<bool> {
    let body = serde_json::json!({
        "context": {
            "client": {
                "clientName": "TVHTML5",
                "clientVersion": "7.20250722.16.00",
                "hl": "en",
                "gl": "US"
            }
        },
        "query": "a"
    });
    let cookie = cookie_header()?;
    let ts = unix_now();
    let mut req = ureq::post("https://music.youtube.com/youtubei/v1/search?prettyPrint=false")
        .set("Content-Type", "application/json")
        .set("User-Agent", crate::ytm::INNERTUBE_UA)
        .set("Origin", MUSIC_ORIGIN)
        .set("Cookie", &cookie)
        .timeout(Duration::from_secs(15));
    if let Some(h) = sapisidhash(&cookie, MUSIC_ORIGIN, ts) {
        req = req.set("Authorization", &h);
    }
    let v = req.send_json(body).ok()?.into_json::<Value>().ok()?;
    premium_from(&v)
}

/// YouTube Music tells Premium on signed-in TV replies:
/// `has_unlimited_entitlement` is Music Premium, `premium_membership` ==
/// `youtube_premium` is YouTube Premium. Entitlement wins when both are present.
pub fn premium_from(v: &Value) -> Option<bool> {
    let services = v
        .pointer("/responseContext/serviceTrackingParams")
        .and_then(Value::as_array)?;
    let mut entitlement = None;
    let mut membership = String::new();
    for service in services {
        let Some(params) = service.get("params").and_then(Value::as_array) else {
            continue;
        };
        for param in params {
            let key = param.get("key").and_then(Value::as_str).unwrap_or("");
            let value = param.get("value").and_then(Value::as_str).unwrap_or("");
            match key {
                "has_unlimited_entitlement" => {
                    entitlement = Some(value.eq_ignore_ascii_case("true"));
                }
                "premium_membership" if membership.is_empty() => membership = value.to_string(),
                _ => {}
            }
        }
    }
    if let Some(flag) = entitlement {
        return Some(flag);
    }
    if membership == "youtube_premium" {
        return Some(true);
    }
    None
}

#[derive(Default)]
struct Identity {
    name: String,
    handle: String,
    email: String,
    photo: String,
}

#[cfg(test)]
pub fn account_name_from(v: &Value) -> Option<String> {
    let name = identity_from(v).name;
    if name.is_empty() {
        None
    } else {
        Some(name)
    }
}

fn identity_from(v: &Value) -> Identity {
    let mut out = Identity::default();
    fill_identity(v, &mut out);
    if !out.handle.is_empty() && !out.handle.starts_with('@') {
        out.handle = format!("@{}", out.handle);
    }
    out
}

fn fill_identity(v: &Value, out: &mut Identity) {
    match v {
        Value::Object(obj) => {
            if out.name.is_empty() {
                if let Some(s) = innertube_text(obj.get("accountName")) {
                    out.name = s;
                }
            }
            if out.email.is_empty() {
                if let Some(s) = innertube_text(obj.get("email")) {
                    out.email = s;
                }
            }
            if out.handle.is_empty() {
                if let Some(s) = innertube_text(obj.get("channelHandle"))
                    .or_else(|| innertube_text(obj.get("handle")))
                {
                    out.handle = s;
                }
            }
            if out.photo.is_empty() {
                if let Some(url) = photo_url(obj.get("accountPhoto")) {
                    out.photo = url;
                }
            }
            for child in obj.values() {
                fill_identity(child, out);
            }
        }
        Value::Array(arr) => {
            for child in arr {
                fill_identity(child, out);
            }
        }
        _ => {}
    }
}

fn innertube_text(v: Option<&Value>) -> Option<String> {
    let v = v?;
    if let Some(s) = v.get("simpleText").and_then(Value::as_str) {
        let s = s.trim();
        if !s.is_empty() {
            return Some(s.to_string());
        }
    }
    if let Some(s) = v
        .get("runs")
        .and_then(Value::as_array)
        .and_then(|a| a.first())
        .and_then(|r| r.get("text"))
        .and_then(Value::as_str)
    {
        let s = s.trim();
        if !s.is_empty() {
            return Some(s.to_string());
        }
    }
    if let Some(s) = v.as_str() {
        let s = s.trim();
        if !s.is_empty() {
            return Some(s.to_string());
        }
    }
    None
}

fn photo_url(v: Option<&Value>) -> Option<String> {
    let thumbs = v?.get("thumbnails")?.as_array()?;
    thumbs
        .last()
        .or_else(|| thumbs.first())
        .and_then(|t| t.get("url"))
        .and_then(Value::as_str)
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
}

pub fn cookie_path_for(store_path: &Path) -> PathBuf {
    store_path.with_file_name("youtube.cookies")
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn netscape_roundtrip_and_sapisid_header() {
        let rows = vec![
            CookieRow {
                domain: ".youtube.com".into(),
                path: "/".into(),
                secure: true,
                expires: 2000000000,
                name: "SAPISID".into(),
                value: "abc".into(),
            },
            CookieRow {
                domain: ".youtube.com".into(),
                path: "/".into(),
                secure: true,
                expires: 2000000000,
                name: "SID".into(),
                value: "xyz".into(),
            },
        ];
        assert!(looks_ready(&rows));
        let text = write_netscape(&rows);
        let parsed = parse_netscape(&text);
        assert_eq!(parsed.len(), 2);
        let header = cookie_header_from(&parsed);
        assert!(header.contains("SAPISID=abc"));
        assert!(header.contains("SID=xyz"));
    }

    #[test]
    fn cookie_header_drops_expired_prefers_youtube_sid() {
        let rows = vec![
            CookieRow {
                domain: "accounts.google.com".into(),
                path: "/".into(),
                secure: true,
                expires: 2000000000,
                name: "SID".into(),
                value: "accounts".into(),
            },
            CookieRow {
                domain: ".youtube.com".into(),
                path: "/".into(),
                secure: true,
                expires: 2000000000,
                name: "SID".into(),
                value: "yt".into(),
            },
            CookieRow {
                domain: ".youtube.com".into(),
                path: "/".into(),
                secure: true,
                expires: 1,
                name: "SAPISID".into(),
                value: "old".into(),
            },
            CookieRow {
                domain: ".youtube.com".into(),
                path: "/".into(),
                secure: true,
                expires: 0,
                name: "HSID".into(),
                value: "sess".into(),
            },
        ];
        let header = cookie_header_from(&rows);
        assert!(header.contains("SID=yt"));
        assert!(!header.contains("SID=accounts"));
        assert!(!header.contains("SAPISID"));
        assert!(header.contains("HSID=sess"));
    }

    #[test]
    fn sapisidhash_known_vector() {
        let h = sapisidhash("SAPISID=sapisid; SID=x", MUSIC_ORIGIN, 0).expect("hash");
        assert_eq!(h, "SAPISIDHASH 0_58b21a55408c4cb4552049cd08a46dbc39cd0771");
    }

    #[test]
    fn account_name_from_menu() {
        let v = json!({
            "actions": [{
                "openPopupAction": {
                    "popup": {
                        "multiPageMenuRenderer": {
                            "header": {
                                "activeAccountHeaderRenderer": {
                                    "accountName": { "simpleText": "Mikael" },
                                    "email": { "simpleText": "mikael@example.com" },
                                    "channelHandle": { "simpleText": "mikaelch" },
                                    "accountPhoto": {
                                        "thumbnails": [{ "url": "https://yt.example/p.jpg" }]
                                    }
                                }
                            }
                        }
                    }
                }
            }]
        });
        assert_eq!(account_name_from(&v).as_deref(), Some("Mikael"));
        let id = identity_from(&v);
        assert_eq!(id.handle, "@mikaelch");
        assert_eq!(id.email, "mikael@example.com");
        assert_eq!(id.photo, "https://yt.example/p.jpg");
        assert_eq!(premium_from(&v), None);
    }

    fn tracking(params: serde_json::Value) -> Value {
        json!({
            "responseContext": {
                "serviceTrackingParams": [{ "service": "GFEEDBACK", "params": params }]
            }
        })
    }

    #[test]
    fn premium_from_tracking_params() {
        assert_eq!(
            premium_from(&tracking(json!([
                {"key": "has_unlimited_entitlement", "value": "True"}
            ]))),
            Some(true)
        );
        assert_eq!(
            premium_from(&tracking(json!([
                {"key": "has_unlimited_entitlement", "value": "False"},
                {"key": "premium_membership", "value": "youtube_premium"}
            ]))),
            Some(false)
        );
        assert_eq!(
            premium_from(&tracking(json!([
                {"key": "premium_membership", "value": "youtube_premium"}
            ]))),
            Some(true)
        );
        assert_eq!(
            premium_from(&tracking(json!([
                {"key": "premium_membership", "value": "non_premium"}
            ]))),
            None
        );
        assert_eq!(premium_from(&json!({})), None);
    }

    #[test]
    fn logout_deletes_cookie_file() {
        // App::new binds this same slot. Hold the gate for the whole check.
        let _gate = test_gate();
        let dir = std::env::temp_dir().join(format!("jb2-yt-sess-{}", std::process::id()));
        let _ = fs::create_dir_all(&dir);
        let path = dir.join("youtube.cookies");
        let rows = vec![CookieRow {
            domain: ".youtube.com".into(),
            path: "/".into(),
            secure: true,
            expires: 0,
            name: "SID".into(),
            value: "x".into(),
        }];
        fs::write(&path, write_netscape(&rows)).expect("write");
        bind(path.clone());
        assert!(cookie_header().unwrap().contains("SID=x"));
        logout();
        assert!(!path.exists());
        assert!(cookie_header().is_none());
        assert!(take_forget_webview());
        assert!(take_forget_webview());
        let ready = vec![CookieRow {
            domain: ".youtube.com".into(),
            path: "/".into(),
            secure: true,
            expires: 0,
            name: "SAPISID".into(),
            value: "sneak".into(),
        }];
        assert!(save_rows(&ready).is_err());
        assert!(!path.exists());
        clear_forget_webview();
        assert!(!take_forget_webview());
        // Same Cookie header must not clear the session card.
        bind(path.clone());
        let keep = vec![CookieRow {
            domain: ".youtube.com".into(),
            path: "/".into(),
            secure: true,
            expires: 0,
            name: "SAPISID".into(),
            value: "keep-card".into(),
        }];
        save_rows(&keep).expect("first save");
        {
            let mut slot = SLOT.lock().expect("youtube session");
            let s = slot.as_mut().expect("slot");
            s.account = "Channel".into();
            s.handle = "@channel".into();
        }
        save_rows(&keep).expect("same cookies");
        let snap = snapshot();
        assert_eq!(snap.account, "Channel");
        assert_eq!(snap.handle, "@channel");
        let _ = fs::remove_dir_all(&dir);
    }
}
