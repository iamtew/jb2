use crate::jsonutil::as_string;
use serde_json::{json, Value};
use std::time::Duration;

mod parse;
pub use parse::*;
pub(crate) use parse::normalize_match_text;

const DEFAULT_TIMEOUT: Duration = Duration::from_secs(5);
/// Public web key the YouTube Music site itself ships; not an operator secret.
const INNERTUBE_BROWSE: &str =
    "https://music.youtube.com/youtubei/v1/browse?alt=json&key=AIzaSyC9XL3ZjWddXya6X74dJoCTL-WEYFDNX30";
pub const INNERTUBE_UA: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/144.0.0.0 Safari/537.36";

pub fn route_for_path(path: &str) -> String {
    let mut path = path.strip_prefix("/cmd/ytmd").unwrap_or(path).to_string();
    if path.ends_with('/') {
        path.pop();
    }
    if path.is_empty() {
        return "/api/v1/".into();
    }
    let mut segments: Vec<&str> = path.trim_start_matches('/').split('/').collect();
    if segments.len() > 1 {
        let last = segments[segments.len() - 1].to_ascii_lowercase();
        if is_supported_method(&last) {
            segments.pop();
        }
    }
    let trimmed = format!("/{}", segments.join("/"));
    if trimmed == "/" {
        return "/api/v1/".into();
    }
    if let Some(rest) = trimmed.strip_prefix("/queue/") {
        return format!("/api/v1/queue/{rest}");
    }
    format!("/api/v1{trimmed}")
}

pub fn resolve_upstream_method(request_method: &str, path: &str) -> String {
    let mut command = path.strip_prefix("/cmd/ytmd").unwrap_or(path).to_string();
    if command.ends_with('/') {
        command.pop();
    }
    if command.is_empty() {
        return request_method.to_string();
    }
    let segments: Vec<&str> = command.trim_start_matches('/').split('/').collect();
    if let Some(last) = segments.last() {
        let last = last.to_ascii_lowercase();
        if is_supported_method(&last) {
            let method = last.to_ascii_uppercase();
            if method == "GET" {
                return request_method.to_string();
            }
            return method;
        }
    }
    if command == "/queue/{index}" || command == "/queue/index" {
        if request_method.eq_ignore_ascii_case("GET") {
            return "PATCH".into();
        }
        return request_method.to_string();
    }
    match command.as_str() {
        "/play" | "/pause" | "/toggle-play" | "/previous" | "/next" | "/seek-to" | "/go-back"
        | "/go-forward" | "/toggle-mute" | "/switch-repeat" | "/like" | "/dislike" | "/volume"
        | "/fullscreen" => "POST".into(),
        "/shuffle" => {
            if request_method.eq_ignore_ascii_case("POST") {
                "POST".into()
            } else {
                "GET".into()
            }
        }
        "/queue" => {
            if matches!(
                request_method.to_ascii_uppercase().as_str(),
                "POST" | "PATCH" | "DELETE"
            ) {
                request_method.to_ascii_uppercase()
            } else {
                "GET".into()
            }
        }
        _ => request_method.to_string(),
    }
}

fn is_supported_method(segment: &str) -> bool {
    matches!(
        segment.to_ascii_lowercase().as_str(),
        "get" | "post" | "put" | "patch" | "delete"
    )
}

#[derive(Clone, Debug, Default)]
pub struct SpotifyOembed {
    pub query: String,
    pub title: String,
    pub artist: String,
    pub thumbnail: String,
}

pub fn lookup_spotify_track_query(track_url: &str) -> Result<SpotifyOembed, String> {
    let oembed = format!(
        "https://open.spotify.com/oembed?url={}",
        url::form_urlencoded::byte_serialize(track_url.as_bytes()).collect::<String>()
    );
    let resp = ureq::get(&oembed)
        .set("Accept", "application/json")
        .set("User-Agent", INNERTUBE_UA)
        .timeout(DEFAULT_TIMEOUT)
        .call()
        .map_err(|e| format!("spotify oEmbed: {e}"))?;
    if resp.status() != 200 {
        return Err(format!("spotify oEmbed: HTTP {}", resp.status()));
    }
    let payload: Value = resp
        .into_json()
        .map_err(|e| format!("spotify oEmbed: {e}"))?;
    let (title, author, thumbnail) = oembed_title_author_thumb(&payload);
    let query = format!("{title} {author}").trim().to_string();
    if query.is_empty() {
        return Err("spotify oEmbed: empty title and artist".into());
    }
    Ok(SpotifyOembed {
        query,
        title,
        artist: author,
        thumbnail,
    })
}

/// Watch-page title/channel for the command-log card. Does not decide playability.
pub fn lookup_youtube_oembed(video_id: &str) -> Option<(String, String, String)> {
    let video_id = video_id.trim();
    if video_id.is_empty() {
        return None;
    }
    let watch = format!("https://www.youtube.com/watch?v={video_id}");
    let oembed = format!(
        "https://www.youtube.com/oembed?format=json&url={}",
        url::form_urlencoded::byte_serialize(watch.as_bytes()).collect::<String>()
    );
    let resp = ureq::get(&oembed)
        .set("Accept", "application/json")
        .set("User-Agent", INNERTUBE_UA)
        .timeout(DEFAULT_TIMEOUT)
        .call()
        .ok()?;
    if resp.status() != 200 {
        return None;
    }
    let payload: Value = resp.into_json().ok()?;
    let (title, author, thumbnail) = oembed_title_author_thumb(&payload);
    if title.is_empty() && author.is_empty() {
        return None;
    }
    Some((title, author, thumbnail))
}

fn oembed_title_author_thumb(payload: &Value) -> (String, String, String) {
    (
        as_string(payload.get("title").unwrap_or(&Value::Null)),
        as_string(payload.get("author_name").unwrap_or(&Value::Null)),
        as_string(payload.get("thumbnail_url").unwrap_or(&Value::Null)),
    )
}

fn innertube_client_version() -> String {
    let now = chrono_lite_ymd();
    format!("1.{now}.01.00")
}

fn chrono_lite_ymd() -> String {
    // YYYYMMDD in UTC without extra crate
    let secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs();
    // civil date from unix days (proleptic Gregorian)
    let z = (secs / 86400) as i64 + 719468;
    let era = if z >= 0 { z } else { z - 146096 } / 146097;
    let doe = (z - era * 146097) as u64;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let y = yoe as i64 + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = if m <= 2 { y + 1 } else { y };
    format!("{y:04}{m:02}{d:02}")
}

pub(crate) fn browse_id_for_playlist(playlist_id: &str) -> String {
    if playlist_id.starts_with("VL") {
        playlist_id.to_string()
    } else {
        format!("VL{playlist_id}")
    }
}

pub fn post_innertube_browse(browse_id: &str) -> Result<Value, String> {
    post_innertube_browse_with(browse_id, None)
}

pub fn post_innertube_browse_with(browse_id: &str, params: Option<&str>) -> Result<Value, String> {
    post_innertube_browse_body(innertube_browse_body(browse_id, params))
}

/// Next playlist page. Same signed POST as browse, continuation instead of `browseId`.
pub fn post_innertube_browse_continuation(continuation: &str) -> Result<Value, String> {
    let mut body = innertube_browse_body("", None);
    if let Some(obj) = body.as_object_mut() {
        obj.remove("browseId");
        obj.insert("continuation".into(), json!(continuation));
    }
    post_innertube_browse_body(body)
}

fn post_innertube_browse_body(body: Value) -> Result<Value, String> {
    let resp = crate::ytplay::session::attach_innertube(
        ureq::post(INNERTUBE_BROWSE)
            .set("Content-Type", "application/json")
            .set("User-Agent", INNERTUBE_UA)
            .set("X-Goog-Api-Format-Version", "2")
            .timeout(Duration::from_secs(15)),
    )
    .send_json(body)
    .map_err(|e| e.to_string())?;
    if resp.status() >= 400 {
        let status = resp.status();
        let text = resp.into_string().unwrap_or_default();
        if text.is_empty() {
            return Err(format!("innertube browse returned {status}"));
        }
        return Err(format!("innertube browse returned {status}: {text}"));
    }
    resp.into_json()
        .map_err(|e| format!("failed to decode innertube response: {e}"))
}

fn innertube_browse_body(browse_id: &str, params: Option<&str>) -> Value {
    // Homepage client when the Music page parse stored one. Player stays gl=US.
    let (client, user) = crate::ytplay::innertube::homepage_browse_context().unwrap_or_else(|| {
        (
            json!({
                "clientName": "WEB_REMIX",
                "clientVersion": innertube_client_version(),
                "hl": "en",
                "gl": "US"
            }),
            json!({}),
        )
    });
    let mut body = json!({
        "context": {
            "client": client,
            "user": user
        },
        "browseId": browse_id
    });
    if let Some(p) = params.map(str::trim).filter(|s| !s.is_empty()) {
        body["params"] = json!(p);
    }
    body
}

pub fn lookup_playlist_by_id(playlist_id: &str) -> Result<PlaylistLookup, String> {
    lookup_playlist_via_innertube(playlist_id)
}

fn lookup_playlist_via_innertube(playlist_id: &str) -> Result<PlaylistLookup, String> {
    let payload = post_innertube_browse(&browse_id_for_playlist(playlist_id))?;
    let mut lookup = parse_playlist_payload(playlist_id, &payload)
        .ok_or_else(|| format!("innertube returned no tracks for playlist \"{playlist_id}\""))?;
    if lookup.tracks.is_empty() {
        return Err(format!(
            "innertube returned no tracks for playlist \"{playlist_id}\""
        ));
    }
    let mut token = playlist_continuation_token(&payload);
    let mut seen_tokens = std::collections::HashSet::new();
    while let Some(next) = token {
        if !seen_tokens.insert(next.clone()) {
            break;
        }
        let Ok(more) = post_innertube_browse_continuation(&next) else {
            break;
        };
        let Some(page) = parse_playlist_payload(playlist_id, &more) else {
            break;
        };
        let before = lookup.tracks.len();
        let mut seen: std::collections::HashSet<String> = lookup
            .tracks
            .iter()
            .map(|t| t.video_id.to_lowercase())
            .collect();
        for track in page.tracks {
            if seen.insert(track.video_id.to_lowercase()) {
                lookup.tracks.push(track);
            }
        }
        if lookup.tracks.len() == before {
            break;
        }
        token = playlist_continuation_token(&more);
    }
    if lookup.name.trim().eq_ignore_ascii_case(playlist_id) {
        if let Some(album_id) = extract_album_browse_id(&payload) {
            if let Ok(album_payload) = post_innertube_browse(&album_id) {
                let name = extract_playlist_name(&album_payload);
                if !name.trim().is_empty() {
                    lookup.name = name;
                }
            }
        }
    }
    Ok(lookup)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn oembed_reads_title_author_thumb() {
        let (title, author, thumb) = oembed_title_author_thumb(&json!({
            "title": "The X-Files Opening Credits",
            "author_name": "Emily Hinnekens",
            "thumbnail_url": "https://i.ytimg.com/vi/v4-GcS1UQyg/hqdefault.jpg"
        }));
        assert_eq!(title, "The X-Files Opening Credits");
        assert_eq!(author, "Emily Hinnekens");
        assert!(thumb.contains("v4-GcS1UQyg"));
    }

    #[test]
    fn innertube_browse_body_omits_empty_params() {
        let plain = innertube_browse_body("UCabc", None);
        assert_eq!(plain["browseId"], "UCabc");
        assert!(plain.get("params").is_none());
        let with = innertube_browse_body("UCabc", Some("ggMore"));
        assert_eq!(with["params"], "ggMore");
    }
}
