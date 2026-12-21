use crate::envelope::Envelope;
use crate::jsonutil::{as_bool, as_f64, as_string, nested_map};
use serde::Serialize;
use serde_json::{json, Value};
use std::collections::HashSet;
use unicode_normalization::char::is_combining_mark;
use unicode_normalization::UnicodeNormalization;

#[cfg(test)]
#[derive(Clone, Debug, Default)]
pub struct CurrentSong {
    pub title: String,
    pub artist: String,
}

#[derive(Clone, Debug, Default)]
pub struct SongLookup {
    pub title: String,
    pub artist: String,
    pub duration: i32,
}

#[derive(Clone, Debug, Serialize)]
pub struct SearchHit {
    #[serde(rename = "videoId", skip_serializing_if = "String::is_empty")]
    pub video_id: String,
    pub title: String,
    pub artist: String,
    pub duration: i32,
    /// `song`, `album`, `artist`, or `playlist`. Only `song` carries `videoId`.
    pub kind: String,
    #[serde(rename = "browseId", skip_serializing_if = "String::is_empty")]
    pub browse_id: String,
}

#[derive(Clone, Debug, Default)]
pub struct QueueEntrySummary {
    pub title: String,
    pub artist: String,
    pub video_id: String,
    pub duration_seconds: i32,
    pub duration_label: String,
    pub display_text: String,
    /// YouTube's "12M plays" or "3.7M views" on the row. 0 when the page did not say.
    pub plays: u64,
    /// Catalog audio (`MUSIC_VIDEO_TYPE_ATV` or `MUSIC_VIDEO_TYPE_OFFICIAL_SOURCE_MUSIC`).
    pub official: bool,
}

#[derive(Clone, Debug)]
pub struct TrackLookup {
    pub video_id: String,
    pub title: String,
    pub artist: String,
    pub duration: i32,
}

#[derive(Clone, Debug)]
pub struct PlaylistLookup {
    pub id: String,
    pub name: String,
    pub tracks: Vec<TrackLookup>,
}

pub fn flatten_song_payload(song_payload: &Value) -> Value {
    let mut song_data = song_payload.clone();
    if !song_data.is_object() {
        song_data = json!({});
    }
    let nested_data = nested_map(&song_data, "data").cloned();
    if let Some(nested) = nested_data {
        merge_obj(&mut song_data, &nested);
    }
    let nested_song = nested_map(&song_data, "song").cloned();
    if let Some(nested) = nested_song {
        merge_obj(&mut song_data, &nested);
    }
    song_data
}

fn merge_obj(dst: &mut Value, src: &Value) {
    if let (Some(d), Some(s)) = (dst.as_object_mut(), src.as_object()) {
        for (k, v) in s {
            d.insert(k.clone(), v.clone());
        }
    }
}

#[cfg(test)]
pub fn parse_current_song(song_payload: &Value) -> CurrentSong {
    let song_data = flatten_song_payload(song_payload);
    let mut title = as_string(song_data.get("title").unwrap_or(&Value::Null));
    let mut artist = as_string(song_data.get("artist").unwrap_or(&Value::Null));
    if title.is_empty() {
        title = as_string(song_data.get("name").unwrap_or(&Value::Null));
    }
    if artist.is_empty() {
        artist = as_string(song_data.get("artistName").unwrap_or(&Value::Null));
    }
    CurrentSong { title, artist }
}

pub fn current_song_video_id(song_payload: &Value) -> String {
    let song_data = flatten_song_payload(song_payload);
    let mut id = as_string(song_data.get("videoId").unwrap_or(&Value::Null));
    if id.is_empty() {
        id = as_string(song_data.get("video_id").unwrap_or(&Value::Null));
    }
    id
}

#[cfg(test)]
pub fn song_elapsed_seconds(song_payload: &Value) -> i32 {
    let song_data = flatten_song_payload(song_payload);
    as_f64(song_data.get("elapsedSeconds").unwrap_or(&Value::Null))
        .map(|n| n as i32)
        .unwrap_or(0)
}

/// YT leftover queue: current still selected, upcoming rows remain, clock at 0, isPaused false.
#[cfg(test)]
pub fn song_clock_at_zero(song_payload: &Value) -> bool {
    song_elapsed_seconds(song_payload) == 0
}

/// Empty queue, paused, or last row finished. Leftover upcoming rows still count as idle when paused.
/// `isPaused: false` + elapsed 0 is YT's ended-queue pose — caller re-samples elapsed.
#[cfg(test)]
pub fn playback_idle(song_payload: &Value, queue_payload: &Value) -> bool {
    let items = queue_item_video_ids(queue_payload);
    if items.is_empty() {
        return true;
    }
    let current_id = current_song_video_id(song_payload);
    if current_id.trim().is_empty() {
        return true;
    }
    let song = parse_current_song(song_payload);
    if song.title.is_empty() && song.artist.is_empty() {
        return true;
    }
    let current_index = resolve_current_queue_index(queue_payload, &current_id);
    if current_index < 0 {
        return true;
    }
    let song_data = flatten_song_payload(song_payload);
    if as_bool(song_data.get("isPaused").unwrap_or(&Value::Null)).unwrap_or(false) {
        return true;
    }
    let duration = as_f64(song_data.get("songDuration").unwrap_or(&Value::Null))
        .map(|n| n as i32)
        .filter(|n| *n > 0)
        .unwrap_or(0);
    if duration <= 0 {
        return false;
    }
    let elapsed = song_elapsed_seconds(song_payload);
    elapsed >= duration
}

pub fn list_search_results(payload: &Value, limit: usize) -> Vec<SearchHit> {
    if limit == 0 {
        return Vec::new();
    }
    let mut out = Vec::new();
    let mut seen = HashSet::new();
    walk_search_hits(payload, limit, &mut out, &mut seen);
    out
}

/// Album, playlist, or artist page for `GET /cmd/jb/search?browse=`.
/// ponytail: 100 album/playlist/artist songs; one Songs Show-all fetch, no further paging.
pub fn search_browse(browse_id: &str) -> Result<(String, Vec<SearchHit>), String> {
    let browse_id = browse_id.trim();
    let kind = browse_target(browse_id).ok_or_else(|| "bad browse id".to_string())?;
    let id = if kind == "playlist" {
        super::browse_id_for_playlist(browse_id)
    } else {
        browse_id.to_string()
    };
    let payload = super::post_innertube_browse(&id)?;
    if kind == "artist" {
        let items = list_artist_page(&payload);
        if items.is_empty() {
            return Err("no songs or albums".into());
        }
        return Ok((extract_playlist_name(&payload), items));
    }
    let lookup = parse_playlist_payload(&id, &payload).ok_or_else(|| "no tracks".to_string())?;
    let items = lookup
        .tracks
        .into_iter()
        .take(100)
        .map(|t| SearchHit {
            video_id: t.video_id,
            title: t.title,
            artist: t.artist,
            duration: t.duration,
            kind: "song".into(),
            browse_id: String::new(),
        })
        .collect();
    Ok((lookup.name, items))
}

pub fn browse_target(id: &str) -> Option<&'static str> {
    let id = id.trim();
    if id.is_empty()
        || id.len() > 80
        || !id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
    {
        return None;
    }
    if id.starts_with("MPREb_") && id.len() > 8 {
        Some("album")
    } else if id.starts_with("UC") && id.len() >= 10 {
        Some("artist")
    } else if (id.starts_with("VL") || id.starts_with("PL")) && id.len() > 4 {
        Some("playlist")
    } else {
        None
    }
}

const ARTIST_SONG_CAP: usize = 100;
const ARTIST_ALBUM_CAP: usize = 40;

/// Preview Songs shelf, then Show-all if present, then Albums carousel.
pub fn list_artist_page(payload: &Value) -> Vec<SearchHit> {
    let mut songs = list_artist_top_songs(payload, ARTIST_SONG_CAP);
    if let Some((id, params)) = songs_more_browse(payload) {
        if let Ok(more) = super::post_innertube_browse_with(&id, Some(&params)) {
            let extra: Vec<SearchHit> = list_search_results(&more, ARTIST_SONG_CAP)
                .into_iter()
                .filter(|h| h.kind == "song")
                .collect();
            if extra.len() > songs.len() {
                songs = extra;
            }
        }
    }
    songs.truncate(ARTIST_SONG_CAP);
    let mut albums = list_artist_albums(payload, ARTIST_ALBUM_CAP);
    if let Some((id, params)) = albums_more_browse(payload) {
        if let Ok(more) = super::post_innertube_browse_with(&id, Some(&params)) {
            let extra: Vec<SearchHit> = list_search_results(&more, ARTIST_ALBUM_CAP)
                .into_iter()
                .filter(|h| h.kind == "album")
                .collect();
            if extra.len() > albums.len() {
                albums = extra;
            }
        }
    }
    albums.truncate(ARTIST_ALBUM_CAP);
    songs.append(&mut albums);
    songs
}

pub fn list_artist_top_songs(payload: &Value, limit: usize) -> Vec<SearchHit> {
    if limit == 0 {
        return Vec::new();
    }
    let mut out = Vec::new();
    let mut seen = HashSet::new();
    collect_matching_shelves(payload, limit, &mut out, &mut seen, is_top_songs_shelf);
    out
}

pub fn list_artist_albums(payload: &Value, limit: usize) -> Vec<SearchHit> {
    if limit == 0 {
        return Vec::new();
    }
    let mut out = Vec::new();
    let mut seen = HashSet::new();
    collect_matching_shelves(payload, limit, &mut out, &mut seen, is_albums_shelf);
    out.retain(|h| h.kind == "album");
    out.truncate(limit);
    out
}

/// Songs shelf Show-all: `browseId` + `params` for a second Innertube call.
pub fn songs_more_browse(value: &Value) -> Option<(String, String)> {
    shelf_more_for(value, is_top_songs_shelf)
}

pub fn albums_more_browse(value: &Value) -> Option<(String, String)> {
    shelf_more_for(value, is_albums_shelf)
}

fn shelf_more_for(value: &Value, pred: fn(&Value) -> bool) -> Option<(String, String)> {
    match value {
        Value::Array(arr) => arr.iter().find_map(|v| shelf_more_for(v, pred)),
        Value::Object(map) => {
            for key in ["musicShelfRenderer", "musicCarouselShelfRenderer"] {
                let Some(shelf) = map.get(key) else {
                    continue;
                };
                if pred(shelf) {
                    if let Some(pair) = shelf_more_browse(shelf) {
                        return Some(pair);
                    }
                }
            }
            map.values().find_map(|v| shelf_more_for(v, pred))
        }
        _ => None,
    }
}

fn shelf_more_browse(shelf: &Value) -> Option<(String, String)> {
    let browse = shelf
        .pointer("/bottomEndpoint/browseEndpoint")
        .or_else(|| {
            shelf.pointer("/moreContentButton/buttonRenderer/navigationEndpoint/browseEndpoint")
        })?;
    let id = browse.get("browseId")?.as_str()?.trim();
    let params = browse.get("params")?.as_str()?.trim();
    if id.is_empty() || params.is_empty() {
        return None;
    }
    Some((id.to_string(), params.to_string()))
}

fn walk_search_hits(
    value: &Value,
    limit: usize,
    out: &mut Vec<SearchHit>,
    seen: &mut HashSet<String>,
) -> bool {
    if out.len() >= limit {
        return true;
    }
    match value {
        Value::Object(map) => {
            if let Some(shelf) = map.get("musicCardShelfRenderer") {
                if push_search_hit(shelf, limit, out, seen) {
                    return true;
                }
            }
            if let Some(item) = map.get("musicResponsiveListItemRenderer") {
                if push_search_hit(item, limit, out, seen) {
                    return true;
                }
            }
            if let Some(item) = map.get("musicTwoRowItemRenderer") {
                if push_search_hit(item, limit, out, seen) {
                    return true;
                }
            }
            for nested in map.values() {
                if walk_search_hits(nested, limit, out, seen) {
                    return true;
                }
            }
        }
        Value::Array(arr) => {
            for item in arr {
                if walk_search_hits(item, limit, out, seen) {
                    return true;
                }
            }
        }
        _ => {}
    }
    false
}

fn push_search_hit(
    renderer: &Value,
    limit: usize,
    out: &mut Vec<SearchHit>,
    seen: &mut HashSet<String>,
) -> bool {
    let Some(hit) = classify_renderer(renderer) else {
        return false;
    };
    let key = if hit.kind == "song" {
        format!("v:{}", hit.video_id.to_lowercase())
    } else {
        format!("b:{}:{}", hit.kind, hit.browse_id.to_lowercase())
    };
    if !seen.insert(key) {
        return false;
    }
    out.push(hit);
    out.len() >= limit
}

fn classify_renderer(renderer: &Value) -> Option<SearchHit> {
    let (flex_title, flex_byline) = if renderer.get("flexColumns").is_some() {
        let (title, _) = extract_flex_column_metadata(renderer);
        let byline = renderer
            .get("flexColumns")
            .and_then(|v| v.as_array())
            .and_then(|cols| cols.get(1))
            .map(extract_flex_column_text)
            .unwrap_or_default();
        (title, byline)
    } else {
        (String::new(), String::new())
    };
    let mut title = flex_title;
    if title.is_empty() {
        title = extract_text_from_runs(renderer.get("title").unwrap_or(&Value::Null));
    }
    if title.is_empty() {
        return None;
    }
    let mut byline = flex_byline;
    if byline.is_empty() {
        byline = extract_text_from_runs(renderer.get("subtitle").unwrap_or(&Value::Null));
    }
    let (kind, browse_id) = kind_and_browse(renderer, &byline);
    let video_id = extract_video_id_from_value(renderer);
    if kind == "song" && video_id.is_empty() {
        return None;
    }
    if kind != "song" && browse_id.is_empty() {
        return None;
    }
    let mut duration = extract_fixed_column_duration(renderer);
    if duration == 0 {
        duration = parse_duration_seconds(&extract_duration_token_from_subtitle(&byline));
    }
    let (video_id, browse_id) = if kind == "song" {
        (video_id, String::new())
    } else {
        (String::new(), browse_id)
    };
    Some(SearchHit {
        video_id,
        title,
        artist: display_artist(&byline),
        duration,
        kind: kind.to_string(),
        browse_id,
    })
}

fn kind_and_browse(renderer: &Value, byline: &str) -> (&'static str, String) {
    if let Some(pair) = nav_page_kind(renderer) {
        return pair;
    }
    let token = type_token(byline);
    if matches!(token, "album" | "artist" | "playlist") {
        let id = direct_browse_id(renderer);
        if browse_id_matches(token, &id) {
            return (token, id);
        }
        return (token, String::new());
    }
    ("song", String::new())
}

/// Root, onTap, then title runs. Skip byline — a song's artist link is not the item.
fn item_browse_endpoint(renderer: &Value) -> Option<&Value> {
    renderer
        .pointer("/navigationEndpoint/browseEndpoint")
        .or_else(|| renderer.pointer("/onTap/browseEndpoint"))
        .or_else(|| first_run_browse(renderer.get("title")))
        .or_else(|| title_flex_browse(renderer))
}

fn first_run_browse(text: Option<&Value>) -> Option<&Value> {
    let runs = text?.get("runs")?.as_array()?;
    runs.iter()
        .find_map(|run| run.pointer("/navigationEndpoint/browseEndpoint"))
}

fn title_flex_browse(renderer: &Value) -> Option<&Value> {
    let col = renderer.get("flexColumns")?.as_array()?.first()?;
    let text = nested_map(col, "musicResponsiveListItemFlexColumnRenderer")
        .and_then(|flex| flex.get("text"))
        .or_else(|| col.get("text"));
    first_run_browse(text)
}

fn nav_page_kind(renderer: &Value) -> Option<(&'static str, String)> {
    kind_from_browse(item_browse_endpoint(renderer)?)
}

fn kind_from_browse(browse: &Value) -> Option<(&'static str, String)> {
    let id = browse
        .get("browseId")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .trim()
        .to_string();
    if id.is_empty() {
        return None;
    }
    let page = browse
        .pointer("/browseEndpointContextSupportedConfigs/browseEndpointContextMusicConfig/pageType")
        .and_then(|v| v.as_str())
        .unwrap_or("");
    let kind = match page {
        "MUSIC_PAGE_TYPE_ALBUM" => "album",
        "MUSIC_PAGE_TYPE_ARTIST" => "artist",
        "MUSIC_PAGE_TYPE_PLAYLIST" => "playlist",
        _ if id.starts_with("MPREb_") => "album",
        _ if id.starts_with("UC") => "artist",
        _ if id.starts_with("VL") || id.starts_with("PL") => "playlist",
        _ => return None,
    };
    Some((kind, id))
}

fn direct_browse_id(renderer: &Value) -> String {
    item_browse_endpoint(renderer)
        .and_then(|browse| browse.get("browseId"))
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .trim()
        .to_string()
}

fn byline_head(byline: &str) -> String {
    byline
        .split('•')
        .next()
        .unwrap_or("")
        .trim()
        .to_ascii_lowercase()
}

fn type_token(byline: &str) -> &'static str {
    match byline_head(byline).as_str() {
        "album" => "album",
        "artist" => "artist",
        "playlist" => "playlist",
        "song" | "video" | "music" | "single" | "ep" => "song",
        _ => "",
    }
}

/// Official Music song. `type_token` also maps Video onto `song` for the search list.
fn official_song_byline(byline: &str) -> bool {
    matches!(byline_head(byline).as_str(), "song" | "single" | "ep")
}

/// Live search rows carry `musicVideoType`. ATV and OFFICIAL_SOURCE_MUSIC are the song.
/// There is no Songs shelf in that response, and the artist is not suffixed with ` - Topic`.
/// A row with no type still trusts Song/Single/EP, or a channel ending in ` - Topic`.
fn catalog_audio(renderer: &Value, byline: &str) -> bool {
    match music_video_type(renderer).as_str() {
        "MUSIC_VIDEO_TYPE_ATV" | "MUSIC_VIDEO_TYPE_OFFICIAL_SOURCE_MUSIC" => true,
        "" => official_song_byline(byline) || topic_channel(byline),
        _ => topic_channel(byline),
    }
}

fn topic_channel(byline: &str) -> bool {
    byline
        .split('•')
        .any(|part| part.trim().to_ascii_lowercase().ends_with(" - topic"))
}

fn music_video_type(value: &Value) -> String {
    music_video_type_at(value, 0)
}

/// First type on this renderer. `contents` and `menu` are other rows.
fn music_video_type_at(value: &Value, depth: i32) -> String {
    if depth > 12 {
        return String::new();
    }
    match value {
        Value::Object(map) => {
            if let Some(kind) = map.get("musicVideoType").and_then(Value::as_str) {
                if kind.starts_with("MUSIC_VIDEO_TYPE_") {
                    return kind.to_string();
                }
            }
            for (key, nested) in map {
                if matches!(key.as_str(), "contents" | "menu" | "buttons") {
                    continue;
                }
                let kind = music_video_type_at(nested, depth + 1);
                if !kind.is_empty() {
                    return kind;
                }
            }
            String::new()
        }
        Value::Array(items) => {
            for item in items {
                let kind = music_video_type_at(item, depth + 1);
                if !kind.is_empty() {
                    return kind;
                }
            }
            String::new()
        }
        _ => String::new(),
    }
}

fn browse_id_matches(kind: &str, id: &str) -> bool {
    match kind {
        "album" => id.starts_with("MPREb_"),
        "artist" => id.starts_with("UC"),
        "playlist" => id.starts_with("VL") || id.starts_with("PL"),
        _ => false,
    }
}

fn display_artist(byline: &str) -> String {
    let artist = extract_artist_from_search_subtitle(byline);
    if is_result_type_word(&artist) {
        String::new()
    } else {
        artist
    }
}

fn is_result_type_word(s: &str) -> bool {
    matches!(
        s.trim().to_ascii_lowercase().as_str(),
        "video" | "song" | "music" | "single" | "ep" | "album" | "artist" | "playlist"
    )
}

fn collect_matching_shelves(
    value: &Value,
    limit: usize,
    out: &mut Vec<SearchHit>,
    seen: &mut HashSet<String>,
    pred: fn(&Value) -> bool,
) {
    if out.len() >= limit {
        return;
    }
    match value {
        Value::Array(arr) => {
            for item in arr {
                collect_matching_shelves(item, limit, out, seen, pred);
                if out.len() >= limit {
                    return;
                }
            }
        }
        Value::Object(map) => {
            for key in ["musicShelfRenderer", "musicCarouselShelfRenderer"] {
                let Some(shelf) = map.get(key) else {
                    continue;
                };
                if !pred(shelf) {
                    continue;
                }
                if let Some(contents) = shelf.get("contents") {
                    walk_search_hits(contents, limit, out, seen);
                }
                if out.len() >= limit {
                    return;
                }
            }
            for (key, nested) in map {
                if matches!(
                    key.as_str(),
                    "musicShelfRenderer" | "musicCarouselShelfRenderer"
                ) && pred(nested)
                {
                    continue;
                }
                collect_matching_shelves(nested, limit, out, seen, pred);
                if out.len() >= limit {
                    return;
                }
            }
        }
        _ => {}
    }
}

fn shelf_title(shelf: &Value) -> String {
    let direct = extract_text_from_runs(shelf.get("title").unwrap_or(&Value::Null));
    if !direct.trim().is_empty() {
        return direct;
    }
    for path in [
        "/header/musicCarouselShelfBasicHeaderRenderer/title",
        "/header/musicShelfHeaderRenderer/title",
    ] {
        if let Some(v) = shelf.pointer(path) {
            let t = extract_text_from_runs(v);
            if !t.trim().is_empty() {
                return t;
            }
        }
    }
    String::new()
}

fn is_top_songs_shelf(shelf: &Value) -> bool {
    let title = shelf_title(shelf).trim().to_ascii_lowercase();
    title == "top songs" || title == "songs"
}

fn is_albums_shelf(shelf: &Value) -> bool {
    shelf_title(shelf).trim().eq_ignore_ascii_case("albums")
}

#[cfg(test)]
pub fn lookup_from_search_payload(
    payload: &Value,
    query: &str,
    allow_official_video: bool,
    allow_user_video: bool,
) -> Result<(String, SongLookup), String> {
    search_decision(payload, query, allow_official_video, allow_user_video)
        .0
        .ok_or_else(|| format!("no close enough match on YouTube Music for \"{query}\""))
}

/// The pick, plus the rows and score parts behind it.
/// The song pass runs first. An official music video is scored when that pass is empty.
/// It is queued only when `allow_official_video` is on. A user upload runs only when
/// both of those missed and `allow_user_video` is on.
pub fn search_decision(
    payload: &Value,
    query: &str,
    allow_official_video: bool,
    allow_user_video: bool,
) -> (Option<(String, SongLookup)>, Value) {
    search_decision_pages(&[payload], query, allow_official_video, allow_user_video)
}

/// One pick from every page. Each page keeps its own 40-row cap. A video id that
/// already appeared on an earlier page is dropped. Rows on the same page stay, so a
/// card and a list item that share an id can still both be scored.
pub fn search_decision_pages(
    pages: &[&Value],
    query: &str,
    allow_official_video: bool,
    allow_user_video: bool,
) -> (Option<(String, SongLookup)>, Value) {
    let mut rows = Vec::new();
    let mut capped = false;
    let mut seen = HashSet::new();
    for (page_index, page) in pages.iter().enumerate() {
        let (part, part_capped) = collect_search_rows(page, 40);
        capped |= part_capped;
        for row in part {
            let fresh = seen.insert(row.entry.video_id.clone());
            if page_index > 0 && !fresh {
                continue;
            }
            rows.push(row);
        }
    }
    let official = score_pass(&rows, query, "official");
    // Score the official video even when its switch is off. A matching OMV
    // still blocks the upload. The switch only decides whether we queue it.
    let omv = if official.hit.is_none() && (allow_official_video || allow_user_video) {
        Some(score_pass(&rows, query, "omv"))
    } else {
        None
    };
    let omv_playable = omv.as_ref().is_some_and(|pass| {
        pass.hit
            .as_ref()
            .is_some_and(|entry| !entry.video_id.is_empty())
    });
    let ugc = if official.hit.is_none() && !omv_playable && allow_user_video {
        Some(score_pass(&rows, query, "ugc"))
    } else {
        None
    };
    let chosen = official
        .hit
        .as_ref()
        .filter(|entry| !entry.video_id.is_empty())
        .map(|entry| ("official", entry))
        .or_else(|| {
            if !allow_official_video {
                return None;
            }
            omv.as_ref()
                .and_then(|pass| pass.hit.as_ref())
                .filter(|entry| !entry.video_id.is_empty())
                .map(|entry| ("omv", entry))
        })
        .or_else(|| {
            ugc.as_ref()
                .and_then(|pass| pass.hit.as_ref())
                .filter(|entry| !entry.video_id.is_empty())
                .map(|entry| ("ugc", entry))
        });
    let pass_name = chosen.as_ref().map(|(name, _)| *name).unwrap_or("none");
    let hit = chosen.map(|(_, entry)| {
        (
            entry.video_id.clone(),
            SongLookup {
                title: entry.title.clone(),
                artist: entry.artist.clone(),
                duration: entry.duration_seconds,
            },
        )
    });
    let picked = hit.as_ref().map(|(id, _)| id.clone());
    let winner_idx = match pass_name {
        "official" => official.best_idx,
        "omv" => omv.as_ref().and_then(|pass| pass.best_idx),
        "ugc" => ugc.as_ref().and_then(|pass| pass.best_idx),
        _ => None,
    };
    let mut traced = Vec::with_capacity(rows.len());
    for (i, row) in rows.iter().enumerate() {
        let mut parts = score_query(query, &row.entry.title, &row.entry.artist);
        let bonus = play_bonus(row.entry.plays);
        if let Some(score) = parts.score.as_mut() {
            *score = score.saturating_add(bonus);
        }
        let picked_row = winner_idx == Some(i);
        let skip = row_skip(
            i,
            row_lane(row),
            &parts,
            is_this_song(query, &row.entry.title, &row.entry.artist),
            pass_name,
            &official,
            omv.as_ref(),
            ugc.as_ref(),
        );
        traced.push(json!({
            "title": row.entry.title,
            "artist": row.entry.artist,
            "videoId": row.entry.video_id,
            "duration": row.entry.duration_seconds,
            "videoType": short_video_type(&row.video_type),
            "byline": row.byline,
            "official": row.entry.official,
            "officialWhy": official_why(&row.video_type, &row.byline),
            "score": parts.score,
            "titleHits": parts.title_hits,
            "artistHits": parts.artist_hits,
            "extra": parts.extra,
            "missing": parts.missing,
            "titleBonus": parts.title_bonus,
            "artistBonus": parts.artist_bonus,
            "tokenBonus": parts.token_bonus,
            "exactBonus": parts.exact_bonus,
            "extraPenalty": parts.extra_penalty,
            "plays": row.entry.plays,
            "playBonus": bonus,
            "skip": if picked_row { "" } else { skip.as_str() },
            "picked": picked_row,
        }));
    }
    let trace = json!({
        "query": query,
        "allowOfficialVideo": allow_official_video,
        "allowUserVideo": allow_user_video,
        "pass": pass_name,
        "picked": picked,
        "capped": capped,
        "rows": traced,
        "step": "mixed",
    });
    (hit, trace)
}

/// Page 2 when the song pass is empty, or the winning song stuffed the artist into the title.
/// A query that is the whole title (`barbie girl` / Aqua) is finished. A shorter query
/// such as `never gonna` is not that song: the title still has words the query did not
/// name, so the song pass is empty and page 2 runs.
pub fn needs_another_page(query: &str, payload: &Value) -> bool {
    let (rows, _) = collect_search_rows(payload, 40);
    let official = score_pass(&rows, query, "official");
    let Some(hit) = official.hit.filter(|entry| !entry.video_id.is_empty()) else {
        return true;
    };
    if artist_only_prefix(query, &hit.title, &hit.artist) > 0 {
        return false;
    }
    !query_is_title_prefix(query, &hit.title)
}

fn query_is_title_prefix(query: &str, title: &str) -> bool {
    let query_tokens = significant_query_tokens(&normalize_match_text(query));
    let title_tokens = significant_query_tokens(&normalize_match_text(&song_title_text(title)));
    !query_tokens.is_empty()
        && query_tokens.len() <= title_tokens.len()
        && query_tokens
            .iter()
            .zip(title_tokens.iter())
            .all(|(query_token, title_token)| query_token == title_token)
}

/// Next-page token: `nextContinuationData.continuation`, or a search
/// `continuationCommand.token`. `reloadContinuationData` is not one. A live
/// WEB_REMIX search (2026-12-17) put that string only on the Library tab, and
/// posting it returned the library shelf. A command token counts when `request`
/// is `CONTINUATION_REQUEST_TYPE_SEARCH`, or when the command sits on a results
/// shelf and has no request type.
/// Next playlist page. Search tokens stay on [`continuation_token`].
pub fn playlist_continuation_token(payload: &Value) -> Option<String> {
    let mut token = None;
    walk_values(payload, &mut |value| {
        if token.is_some() {
            return;
        }
        let Some(shelf) = nested_map(value, "musicPlaylistShelfRenderer")
            .or_else(|| nested_map(value, "musicPlaylistShelfContinuation"))
        else {
            return;
        };
        if let Some(found) = shelf
            .get("continuations")
            .and_then(|c| c.as_array())
            .and_then(|rows| rows.first())
            .and_then(|row| text_token(row.get("nextContinuationData"), "continuation"))
        {
            token = Some(found);
            return;
        }
        if let Some(cmd) = shelf
            .pointer("/continuations/0/nextContinuationData/continuationCommand")
            .or_else(|| shelf.get("continuationCommand"))
        {
            token = text_token(Some(cmd), "token");
        }
    });
    token
}

pub fn continuation_token(payload: &Value) -> Option<String> {
    let mut next_page = None;
    let mut command = None;
    walk_continuation(payload, false, &mut next_page, &mut command);
    // The results page's nextContinuationData is the next page. A command token
    // is the fallback. Walk order is not document order, so the first hit is not
    // the one to trust when both shapes are present.
    next_page.or(command)
}

fn walk_continuation(
    value: &Value,
    on_shelf: bool,
    next_page: &mut Option<String>,
    command: &mut Option<String>,
) {
    match value {
        Value::Object(map) => {
            if next_page.is_none() {
                if let Some(token) = text_token(map.get("nextContinuationData"), "continuation") {
                    *next_page = Some(token);
                }
            }
            if command.is_none() {
                if let Some(cmd) = map.get("continuationCommand") {
                    if let Some(token) = text_token(Some(cmd), "token") {
                        let request = cmd.get("request").and_then(|v| v.as_str()).unwrap_or("");
                        let search = request == "CONTINUATION_REQUEST_TYPE_SEARCH";
                        let shelf_bare = request.is_empty() && on_shelf;
                        if search || shelf_bare {
                            *command = Some(token);
                        }
                    }
                }
            }
            for (key, nested) in map {
                let shelf = on_shelf
                    || key == "musicShelfRenderer"
                    || key == "itemSectionRenderer";
                walk_continuation(nested, shelf, next_page, command);
            }
        }
        Value::Array(arr) => {
            for item in arr {
                walk_continuation(item, on_shelf, next_page, command);
            }
        }
        _ => {}
    }
}

fn text_token(value: Option<&Value>, key: &str) -> Option<String> {
    let token = value?.get(key)?.as_str()?.trim();
    if token.is_empty() {
        None
    } else {
        Some(token.to_string())
    }
}

pub fn lookup_song_in_search_payload(payload: &Value, video_id: &str) -> Option<SongLookup> {
    let entry = find_queue_entry_for_video_id(payload, video_id)?;
    if entry.title.is_empty() && entry.artist.is_empty() {
        return None;
    }
    Some(SongLookup {
        title: entry.title,
        artist: entry.artist,
        duration: entry.duration_seconds,
    })
}

fn find_queue_entry_for_video_id(payload: &Value, video_id: &str) -> Option<QueueEntrySummary> {
    let mut best = QueueEntrySummary::default();
    let mut best_score = -1;
    walk_values(payload, &mut |value| {
        if let Value::Object(_) = value {
            if !map_references_video_id(value, video_id) {
                return;
            }
            let mut entry = enrich_search_entry(value, summarize_queue_entry(value));
            if entry.video_id.is_empty() {
                entry.video_id = video_id.to_string();
            }
            let score = song_lookup_score(&entry);
            if score > best_score {
                best = entry;
                best_score = score;
            }
        }
    });
    if best_score >= 0 {
        Some(best)
    } else {
        None
    }
}

struct SearchRow {
    entry: QueueEntrySummary,
    byline: String,
    video_type: String,
}

struct ScoreParts {
    score: Option<i32>,
    missing: Vec<String>,
    title_hits: Vec<String>,
    artist_hits: Vec<String>,
    extra: Vec<String>,
    title_bonus: i32,
    artist_bonus: i32,
    token_bonus: i32,
    exact_bonus: i32,
    extra_penalty: i32,
    empty: bool,
}

struct Pass {
    hit: Option<QueueEntrySummary>,
    best_idx: Option<usize>,
    best_score: i32,
    no_duration: Vec<usize>,
    not_artist: Vec<usize>,
    live: Vec<usize>,
}

/// Song, official music video, or user upload. Anything else is not scored.
fn row_lane(row: &SearchRow) -> &'static str {
    if row.entry.official {
        "official"
    } else if row.video_type == "MUSIC_VIDEO_TYPE_OMV" {
        "omv"
    } else if row.video_type == "MUSIC_VIDEO_TYPE_UGC" {
        "ugc"
    } else {
        ""
    }
}

fn score_pass(rows: &[SearchRow], query: &str, lane: &str) -> Pass {
    let mut matched = Vec::new();
    for (i, row) in rows.iter().enumerate() {
        if row_lane(row) != lane {
            continue;
        }
        // A karaoke or a cover is not this song, even when it scores.
        if !is_this_song(query, &row.entry.title, &row.entry.artist) {
            continue;
        }
        if let Some(score) = query_relevance_score(query, &row.entry.title, &row.entry.artist) {
            matched.push((i, score.saturating_add(play_bonus(row.entry.plays))));
        }
    }
    if matched.is_empty() {
        return Pass {
            hit: None,
            best_idx: None,
            best_score: i32::MIN,
            no_duration: Vec::new(),
            not_artist: Vec::new(),
            live: Vec::new(),
        };
    }
    // The query names the artist first. A row that keeps those words in the
    // artist field beats one that only stuffed them into the title. A search
    // that never named an artist leaves every prefix at 0, so Barbie Girl stays.
    let best_prefix = matched
        .iter()
        .map(|(i, _)| artist_only_prefix(query, &rows[*i].entry.title, &rows[*i].entry.artist))
        .max()
        .unwrap_or(0);
    let mut not_artist = Vec::new();
    if best_prefix > 0 {
        matched.retain(|(i, _)| {
            let keep = artist_only_prefix(query, &rows[*i].entry.title, &rows[*i].entry.artist)
                == best_prefix;
            if !keep {
                not_artist.push(*i);
            }
            keep
        });
    }
    // `(Live)` and `- Live` rank under the studio row. A page with only the
    // live recording still uses it. Asking for "live" keeps those rows in.
    let mut live = Vec::new();
    let asked_for_live = significant_query_tokens(&normalize_match_text(query))
        .iter()
        .any(|token| token == "live");
    if !asked_for_live {
        let studio = matched
            .iter()
            .any(|(i, _)| !is_live_version(&rows[*i].entry.title));
        if studio {
            matched.retain(|(i, _)| {
                let keep = !is_live_version(&rows[*i].entry.title);
                if !keep {
                    live.push(*i);
                }
                keep
            });
        }
    }
    let mut best_idx = None;
    let mut best_score = i32::MIN;
    let mut no_duration = Vec::new();
    // Among songs, a timed row still beats one with no length. A karaoke never
    // reaches this list, so it cannot erase the real row.
    let has_duration = matched
        .iter()
        .any(|(i, _)| rows[*i].entry.duration_seconds > 0);
    for (i, score) in matched {
        if has_duration && rows[i].entry.duration_seconds <= 0 {
            no_duration.push(i);
            continue;
        }
        if score > best_score {
            best_score = score;
            best_idx = Some(i);
        }
    }
    let hit = best_idx.map(|i| rows[i].entry.clone());
    Pass {
        hit,
        best_idx,
        best_score,
        no_duration,
        not_artist,
        live,
    }
}

/// `(Live)`, `(Live at Wembley)`, or a `- Live` / `/ Live` suffix. The band Live is not one.
fn is_live_version(title: &str) -> bool {
    let lower = title.to_ascii_lowercase();
    if lower.contains(" - live") || lower.contains(" / live") {
        return true;
    }
    let mut rest = lower.as_str();
    while let Some(start) = rest.find(['(', '[']) {
        rest = &rest[start + 1..];
        let end = rest.find([')', ']']).unwrap_or(rest.len());
        if rest[..end].split_whitespace().any(|word| word == "live") {
            return true;
        }
        rest = &rest[end..];
    }
    false
}

fn strip_live_suffix(title: &str) -> &str {
    let lower = title.to_ascii_lowercase();
    for mark in [" - live", " / live"] {
        if let Some(i) = lower.rfind(mark) {
            return title[..i].trim_end();
        }
    }
    title
}

/// Leading query words that are in the artist and not in the title.
/// `huntr golden` / HUNTR / Golden is 1. A title that already holds `huntr` is 0.
fn artist_only_prefix(query: &str, title: &str, artist: &str) -> usize {
    let title_tokens = significant_query_tokens(&normalize_match_text(&song_title_text(title)));
    let title_words: HashSet<&str> = title_tokens.iter().map(String::as_str).collect();
    let artist_norm = normalize_match_text(artist);
    let artist_words: HashSet<&str> = artist_norm.split_whitespace().collect();
    let mut n = 0;
    for token in significant_query_tokens(&normalize_match_text(query)) {
        if title_words.contains(token.as_str()) || !artist_words.contains(token.as_str()) {
            break;
        }
        n += 1;
    }
    n
}

/// Karaoke, tribute, cover, and the same stand-ins. Whole words, already normalized.
const JUNK_PHRASES: &[&[&str]] = &[
    &["karaoke"],
    &["originally", "performed"],
    &["performed", "by"],
    &["in", "the", "style"],
    &["tribute"],
    &["homage"],
    &["instrumental"],
    &["sped", "up"],
    &["nightcore"],
    &["type", "beat"],
    &["reproduction"],
    &["cover"],
    &["parody"],
    &["remix"],
    &["rmx"],
];

fn has_junk_marker(normalized: &str) -> bool {
    junk_phrase_hit(normalized, |_| true)
}

/// A junk phrase the query already named is the song, not a stand-in.
fn has_unasked_junk(query: &str, text: &str) -> bool {
    let asked_norm = normalize_match_text(query);
    let asked: HashSet<&str> = asked_norm.split_whitespace().collect();
    let normalized = normalize_match_text(text);
    junk_phrase_hit(&normalized, |phrase| {
        !phrase.iter().all(|word| asked.contains(word))
    })
}

fn junk_phrase_hit(normalized: &str, keep: impl Fn(&[&str]) -> bool) -> bool {
    let words: Vec<&str> = normalized.split_whitespace().collect();
    JUNK_PHRASES.iter().any(|phrase| {
        keep(phrase) && words.windows(phrase.len()).any(|window| window == *phrase)
    })
}

fn is_edition_token(token: &str) -> bool {
    matches!(
        token,
        "remaster"
            | "remastered"
            | "full"
            | "length"
            | "deluxe"
            | "anniversary"
            | "version"
            | "edition"
            | "mono"
            | "stereo"
            | "radio"
            | "edit"
            | "explicit"
            | "clean"
            | "extended"
    ) || (token.len() == 4 && token.bytes().all(|b| b.is_ascii_digit()))
}

/// Feat credits and edition notes are not the song title. A subtitle in parentheses stays.
fn paren_is_note(inner: &str) -> bool {
    let norm = normalize_match_text(inner);
    if norm.is_empty() || has_junk_marker(&norm) {
        return true;
    }
    let tokens: Vec<&str> = norm.split_whitespace().collect();
    if tokens
        .first()
        .copied()
        .is_some_and(|token| matches!(token, "feat" | "ft" | "featuring"))
    {
        return true;
    }
    tokens.iter().copied().all(is_edition_token) || tokens.iter().any(|token| *token == "live")
}

fn song_title_text(title: &str) -> String {
    let title = strip_live_suffix(title);
    let mut out = String::new();
    let mut depth = 0;
    let mut group = String::new();
    for ch in title.chars() {
        match ch {
            '(' | '[' => {
                if depth > 0 {
                    group.push(ch);
                }
                depth += 1;
            }
            ')' | ']' if depth > 0 => {
                depth -= 1;
                if depth == 0 {
                    if !paren_is_note(&group) {
                        out.push(' ');
                        out.push_str(&group);
                    }
                    group.clear();
                } else {
                    group.push(ch);
                }
            }
            _ => {
                if depth == 0 {
                    out.push(ch);
                } else {
                    group.push(ch);
                }
            }
        }
    }
    if depth > 0 {
        out.push(' ');
        out.push_str(&group);
    }
    out
}

fn without_parens(title: &str) -> String {
    let mut out = String::new();
    let mut depth = 0;
    for ch in title.chars() {
        match ch {
            '(' | '[' => depth += 1,
            ')' | ']' if depth > 0 => depth -= 1,
            _ if depth == 0 => out.push(ch),
            _ => {}
        }
    }
    out
}

/// Words outside parentheses are the song. A subtitle in parentheses is not a
/// different song. Words that are the title itself still have to be in the query.
fn is_this_song(query: &str, title: &str, artist: &str) -> bool {
    let artist_norm = normalize_match_text(artist);
    if has_unasked_junk(query, title) || has_unasked_junk(query, artist) {
        return false;
    }
    let cleaned = normalize_match_text(&song_title_text(title));
    if cleaned.is_empty() {
        return false;
    }
    let query_tokens = significant_query_tokens(&normalize_match_text(query));
    let core = normalize_match_text(&without_parens(strip_live_suffix(title)));
    let core_tokens = significant_query_tokens(&core);
    let title_tokens = if core_tokens.is_empty() {
        significant_query_tokens(&cleaned)
    } else {
        core_tokens
    };
    let query_words: HashSet<&str> = query_tokens.iter().map(String::as_str).collect();
    if title_tokens
        .iter()
        .any(|token| !query_words.contains(token.as_str()))
    {
        return false;
    }
    let title_words: HashSet<&str> = title_tokens.iter().map(String::as_str).collect();
    let artist_words: HashSet<&str> = artist_norm.split_whitespace().collect();
    query_tokens
        .iter()
        .all(|token| title_words.contains(token.as_str()) || artist_words.contains(token.as_str()))
}

fn row_skip(
    index: usize,
    lane: &str,
    parts: &ScoreParts,
    this_song: bool,
    pass_name: &str,
    official: &Pass,
    omv: Option<&Pass>,
    ugc: Option<&Pass>,
) -> String {
    // A video lane stays out unless that fallback ran.
    let mine = match lane {
        "official" => Some(official),
        "omv" => omv,
        "ugc" => ugc,
        _ => None,
    };
    let Some(mine) = mine else {
        return "not official".into();
    };
    if parts.score.is_none() {
        return unscored_skip(parts);
    }
    if !this_song {
        return "not the song".into();
    }
    if mine.not_artist.contains(&index) {
        return "not the artist".into();
    }
    if mine.live.contains(&index) {
        return "live".into();
    }
    if mine.no_duration.contains(&index) {
        return "no duration".into();
    }
    let won = lane == pass_name;
    if !won {
        return if lane == "official" {
            "lost".into()
        } else {
            "not official".into()
        };
    }
    if mine.best_idx == Some(index) {
        return String::new();
    }
    if parts.score == Some(mine.best_score) {
        return "tie, later row".into();
    }
    "lost".into()
}

fn unscored_skip(parts: &ScoreParts) -> String {
    if parts.empty {
        return "empty".into();
    }
    if parts.missing.is_empty() {
        return "no match".into();
    }
    format!("missing: {}", parts.missing.join(" "))
}

fn official_why(video_type: &str, byline: &str) -> &'static str {
    if video_type == "MUSIC_VIDEO_TYPE_ATV" {
        return "ATV";
    }
    if video_type == "MUSIC_VIDEO_TYPE_OFFICIAL_SOURCE_MUSIC" {
        return "source";
    }
    if video_type.is_empty() {
        match byline_head(byline).as_str() {
            "song" => return "byline song",
            "single" => return "byline single",
            "ep" => return "byline ep",
            _ => {}
        }
    }
    if topic_channel(byline) {
        return "topic";
    }
    "not official"
}

fn short_video_type(raw: &str) -> String {
    raw.strip_prefix("MUSIC_VIDEO_TYPE_")
        .unwrap_or(raw)
        .to_string()
}

fn collect_search_rows(payload: &Value, limit: usize) -> (Vec<SearchRow>, bool) {
    if limit == 0 {
        return (Vec::new(), false);
    }
    let mut out = Vec::new();
    let capped = collect_search_walk(payload, limit, &mut out);
    (out, capped)
}

fn collect_search_walk(value: &Value, limit: usize, out: &mut Vec<SearchRow>) -> bool {
    match value {
        Value::Object(map) => {
            if let Some(shelf) = map.get("musicCardShelfRenderer") {
                let wrap = json!({"musicCardShelfRenderer": shelf});
                if push_search_row(&wrap, limit, out) {
                    return true;
                }
            }
            if let Some(item) = map.get("musicResponsiveListItemRenderer") {
                let wrap = json!({"musicResponsiveListItemRenderer": item});
                if push_search_row(&wrap, limit, out) {
                    return true;
                }
            }
            for nested in map.values() {
                if collect_search_walk(nested, limit, out) {
                    return true;
                }
            }
        }
        Value::Array(arr) => {
            for item in arr {
                if collect_search_walk(item, limit, out) {
                    return true;
                }
            }
        }
        _ => {}
    }
    false
}

fn push_search_row(wrap: &Value, limit: usize, out: &mut Vec<SearchRow>) -> bool {
    let row = search_row_from(wrap);
    if row.entry.video_id.is_empty() {
        return false;
    }
    out.push(row);
    out.len() >= limit
}

fn search_row_from(wrap: &Value) -> SearchRow {
    let entry = enrich_search_entry(wrap, summarize_queue_entry(wrap));
    let (byline, video_type) = if let Some(shelf) = nested_map(wrap, "musicCardShelfRenderer") {
        let byline = extract_text_from_runs(shelf.get("subtitle").unwrap_or(&Value::Null));
        (byline, music_video_type(shelf))
    } else if let Some(item) = nested_map(wrap, "musicResponsiveListItemRenderer") {
        (flex_byline(item), music_video_type(item))
    } else {
        (String::new(), String::new())
    };
    SearchRow {
        entry,
        byline,
        video_type,
    }
}

fn query_relevance_score(query: &str, title: &str, artist: &str) -> Option<i32> {
    score_query(query, title, artist).score
}

fn score_query(query: &str, title: &str, artist: &str) -> ScoreParts {
    let mut parts = ScoreParts {
        score: None,
        missing: Vec::new(),
        title_hits: Vec::new(),
        artist_hits: Vec::new(),
        extra: Vec::new(),
        title_bonus: 0,
        artist_bonus: 0,
        token_bonus: 0,
        exact_bonus: 0,
        extra_penalty: 0,
        empty: false,
    };
    let query_norm = normalize_match_text(query);
    let haystack = normalize_match_text(&format!("{title} {artist}"));
    if query_norm.is_empty() || haystack.is_empty() {
        parts.empty = true;
        return parts;
    }
    let words: HashSet<&str> = haystack.split_whitespace().collect();
    let title_norm = normalize_match_text(title);
    let title_words: HashSet<&str> = title_norm.split_whitespace().collect();
    let tokens = significant_query_tokens(&query_norm);
    if tokens.is_empty() {
        if query_norm == haystack || words.contains(query_norm.as_str()) {
            let bonus = 1000 + query_norm.len() as i32;
            parts.score = Some(bonus);
            parts.exact_bonus = bonus;
        } else {
            parts.missing.push(query_norm);
        }
        return parts;
    }
    for token in &tokens {
        if !words.contains(token.as_str()) {
            parts.missing.push(token.clone());
            continue;
        }
        if title_words.contains(token.as_str()) {
            parts.title_hits.push(token.clone());
        } else {
            parts.artist_hits.push(token.clone());
        }
    }
    if !parts.missing.is_empty() {
        return parts;
    }
    parts.title_bonus = parts.title_hits.len() as i32 * 15;
    parts.artist_bonus = parts.artist_hits.len() as i32 * 5;
    parts.token_bonus = tokens.len() as i32 * 100;
    if query_norm == haystack {
        parts.exact_bonus = 1000 + query_norm.len() as i32;
    }
    // A longer title that merely contains the query used to gain 1000. Extra words lower the rank.
    let token_set: HashSet<&str> = tokens.iter().map(String::as_str).collect();
    parts.extra = haystack
        .split_whitespace()
        .filter(|word| !token_set.contains(word))
        .map(|word| word.to_string())
        .collect();
    parts.extra_penalty = parts.extra.len() as i32 * 20;
    parts.score = Some(
        parts.title_bonus + parts.artist_bonus + parts.token_bonus + parts.exact_bonus
            - parts.extra_penalty,
    );
    parts
}

fn significant_query_tokens(normalized_query: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut seen = std::collections::HashSet::new();
    for part in normalized_query.split_whitespace() {
        if is_match_stopword(part) {
            continue;
        }
        if part.chars().count() < 2 {
            continue;
        }
        if seen.insert(part.to_string()) {
            out.push(part.to_string());
        }
    }
    out
}

pub(crate) fn normalize_match_text(value: &str) -> String {
    let value = value.trim();
    if value.is_empty() {
        return String::new();
    }
    let mut b = String::new();
    let mut last_space = true;
    for ch in value.chars() {
        // Soft hyphen is invisible and sits inside a word. A gap would split naive.
        if ch == '\u{00AD}' {
            continue;
        }
        // Ⅳ used to be a gap, so it split the word. NFKD turns it into iv.
        // Digits and ligatures stay inside the word (part4, office).
        let split = ch.is_numeric() && ch.is_alphabetic();
        if split {
            push_match_char(&mut b, &mut last_space, ' ');
        }
        fold_one(ch, &mut b, &mut last_space);
        if split {
            push_match_char(&mut b, &mut last_space, ' ');
        }
    }
    b.trim().to_string()
}

fn fold_one(ch: char, b: &mut String, last_space: &mut bool) {
    // NFKD can emit uppercase (Ⅳ → IV, Å → Å). Lowercase, then decompose once more.
    let piece = ch.to_string().nfkd().collect::<String>().to_lowercase();
    for r in piece.nfkd() {
        if is_combining_mark(r) {
            continue;
        }
        if let Some(spelled) = fold_leftover(r) {
            for c in spelled.chars() {
                push_match_char(b, last_space, c);
            }
        } else {
            push_match_char(b, last_space, r);
        }
    }
}

/// Letters compatibility decomposition does not turn into ASCII.
fn fold_leftover(r: char) -> Option<&'static str> {
    match r {
        'ß' => Some("ss"),
        'æ' => Some("ae"),
        'ø' => Some("o"),
        'ł' => Some("l"),
        'ð' => Some("d"),
        'þ' => Some("th"),
        _ => None,
    }
}

fn push_match_char(b: &mut String, last_space: &mut bool, r: char) {
    if r.is_ascii_alphanumeric() {
        b.push(r);
        *last_space = false;
    } else if !*last_space {
        b.push(' ');
        *last_space = true;
    }
}

fn is_match_stopword(token: &str) -> bool {
    matches!(
        token,
        "a" | "an"
            | "the"
            | "and"
            | "or"
            | "of"
            | "to"
            | "for"
            | "in"
            | "on"
            | "at"
            | "by"
            | "ft"
            | "feat"
            | "featuring"
            | "with"
            | "vs"
            | "versus"
            | "official"
            | "video"
            | "audio"
            | "lyrics"
            | "lyric"
            | "hd"
            | "hq"
            | "mv"
    )
}

fn enrich_search_entry(value: &Value, mut entry: QueueEntrySummary) -> QueueEntrySummary {
    if let Some(shelf) = nested_map(value, "musicCardShelfRenderer") {
        if entry.title.is_empty() {
            entry.title = extract_text_from_runs(shelf.get("title").unwrap_or(&Value::Null));
        }
        let subtitle = extract_text_from_runs(shelf.get("subtitle").unwrap_or(&Value::Null));
        entry.official = catalog_audio(shelf, &subtitle);
        if entry.artist.is_empty() {
            entry.artist = extract_artist_from_search_subtitle(&subtitle);
        }
        if entry.duration_seconds == 0 {
            entry.duration_seconds =
                parse_duration_seconds(&extract_duration_token_from_subtitle(&subtitle));
        }
        if entry.video_id.is_empty() {
            entry.video_id = extract_video_id_from_value(shelf);
        }
    }
    if let Some(renderer) = extract_queue_renderer_candidate(value) {
        let (flex_title, flex_artist) = extract_flex_column_metadata(renderer);
        if entry.title.is_empty() {
            entry.title = flex_title;
        }
        if entry.artist.is_empty() {
            entry.artist = flex_artist;
        }
        if entry.duration_seconds == 0 {
            entry.duration_seconds = extract_fixed_column_duration(renderer);
        }
        if entry.video_id.is_empty() {
            entry.video_id = extract_video_id_from_value(renderer);
        }
    }
    if let Some(item) = nested_map(value, "musicResponsiveListItemRenderer") {
        let byline = flex_byline(item);
        entry.official = catalog_audio(item, &byline);
    }
    if entry.duration_seconds == 0 {
        if let Some(d) = as_f64(value.get("songDuration").unwrap_or(&Value::Null)) {
            entry.duration_seconds = d as i32;
        }
    }
    if entry.duration_seconds == 0 {
        if let Some(d) = as_f64(value.get("lengthSeconds").unwrap_or(&Value::Null)) {
            entry.duration_seconds = d as i32;
        }
    }
    entry
}

fn extract_flex_column_metadata(renderer: &Value) -> (String, String) {
    let Some(columns) = renderer.get("flexColumns").and_then(|v| v.as_array()) else {
        return (String::new(), String::new());
    };
    let title = columns
        .first()
        .map(extract_flex_column_text)
        .unwrap_or_default();
    let artist = columns
        .get(1)
        .map(|c| display_artist(&extract_flex_column_text(c)))
        .unwrap_or_default();
    (title, artist)
}

fn flex_byline(renderer: &Value) -> String {
    renderer
        .get("flexColumns")
        .and_then(|v| v.as_array())
        .and_then(|columns| columns.get(1))
        .map(extract_flex_column_text)
        .unwrap_or_default()
}

fn extract_flex_column_text(column: &Value) -> String {
    if let Some(flex) = nested_map(column, "musicResponsiveListItemFlexColumnRenderer") {
        return extract_text_from_runs(flex.get("text").unwrap_or(&Value::Null));
    }
    extract_text_from_runs(column.get("text").unwrap_or(&Value::Null))
}

fn extract_fixed_column_duration(renderer: &Value) -> i32 {
    let Some(columns) = renderer.get("fixedColumns").and_then(|v| v.as_array()) else {
        return 0;
    };
    for column in columns {
        if let Some(flex) = nested_map(column, "musicResponsiveListItemFixedColumnRenderer") {
            let d = parse_duration_seconds(&extract_text_from_runs(
                flex.get("text").unwrap_or(&Value::Null),
            ));
            if d > 0 {
                return d;
            }
        }
    }
    0
}

/// `2.3K plays` and `3.7M views` on a search row. Menu labels like "Play next" do not match.
fn parse_audience_count(text: &str) -> Option<u64> {
    let lower = text.trim().to_ascii_lowercase();
    let at = lower.rfind(" plays").or_else(|| lower.rfind(" views"))?;
    let head = lower[..at].trim();
    let count = head
        .split(['•', '·', ' '])
        .next_back()
        .unwrap_or(head)
        .trim();
    let count = count.replace(',', "");
    let (digits, mult) = if let Some(n) = count.strip_suffix('k') {
        (n, 1_000.0)
    } else if let Some(n) = count.strip_suffix('m') {
        (n, 1_000_000.0)
    } else if let Some(n) = count.strip_suffix('b') {
        (n, 1_000_000_000.0)
    } else {
        (count.as_str(), 1.0)
    };
    let n: f64 = digits.trim().parse().ok()?;
    if !n.is_finite() || n < 0.0 {
        return None;
    }
    Some((n * mult) as u64)
}

fn extract_play_count(value: &Value) -> u64 {
    let mut best = 0u64;
    // The wrap is one row. `contents` and a nested renderer are other rows.
    walk_play_count(value, true, &mut best);
    best
}

fn walk_play_count(value: &Value, at_wrap: bool, best: &mut u64) {
    match value {
        Value::String(text) => {
            if let Some(n) = parse_audience_count(text) {
                *best = (*best).max(n);
            }
        }
        Value::Array(items) => {
            for item in items {
                walk_play_count(item, false, best);
            }
        }
        Value::Object(map) => {
            for (key, nested) in map {
                if matches!(key.as_str(), "contents" | "menu" | "buttons") {
                    continue;
                }
                let row = matches!(
                    key.as_str(),
                    "musicResponsiveListItemRenderer" | "musicCardShelfRenderer"
                );
                if row && !at_wrap {
                    continue;
                }
                walk_play_count(nested, false, best);
            }
        }
        _ => {}
    }
}

/// Each extra digit of plays is 15 points. 2K cannot outrank 80M on the name alone.
fn play_bonus(plays: u64) -> i32 {
    if plays < 10 {
        return 0;
    }
    let mut n = plays;
    let mut digits = 0;
    while n >= 10 {
        n /= 10;
        digits += 1;
    }
    digits * 15
}

fn extract_artist_from_search_subtitle(subtitle: &str) -> String {
    let subtitle = subtitle.trim();
    if subtitle.is_empty() {
        return String::new();
    }
    for sep in [" • ", "•", " · "] {
        if !subtitle.contains(sep) {
            continue;
        }
        for part in subtitle.split(sep) {
            if let Some(artist) = artist_token(part) {
                return artist;
            }
        }
        return String::new();
    }
    artist_token(subtitle).unwrap_or_default()
}

fn artist_token(part: &str) -> Option<String> {
    let candidate = part.trim();
    if candidate.is_empty() || is_result_type_word(candidate) {
        return None;
    }
    // "12K plays" and "3.7M views" are counts. "The Play" is a name.
    if parse_audience_count(candidate).is_some() {
        return None;
    }
    if parse_duration_seconds(candidate) > 0 {
        return None;
    }
    Some(candidate.to_string())
}

fn extract_duration_token_from_subtitle(subtitle: &str) -> String {
    let parts: Vec<&str> = subtitle.split('•').collect();
    for part in parts.iter().rev() {
        let candidate = part.trim();
        if parse_duration_seconds(candidate) > 0 {
            return candidate.to_string();
        }
    }
    String::new()
}

fn extract_video_id_from_value(value: &Value) -> String {
    let id = as_string(value.get("videoId").unwrap_or(&Value::Null));
    if !id.is_empty() {
        return id;
    }
    if let Some(nested) = nested_map(value, "onTap") {
        let id = extract_video_id_from_watch_endpoint(
            nested.get("watchEndpoint").unwrap_or(&Value::Null),
        );
        if !id.is_empty() {
            return id;
        }
    }
    if let Some(nested) = nested_map(value, "navigationEndpoint") {
        let id = extract_video_id_from_watch_endpoint(
            nested.get("watchEndpoint").unwrap_or(&Value::Null),
        );
        if !id.is_empty() {
            return id;
        }
    }
    let id =
        extract_video_id_from_watch_endpoint(value.get("watchEndpoint").unwrap_or(&Value::Null));
    if !id.is_empty() {
        return id;
    }
    extract_video_id_deep(value, 0)
}

fn extract_video_id_deep(value: &Value, depth: i32) -> String {
    if depth > 10 {
        return String::new();
    }
    match value {
        Value::Object(map) => {
            let id = extract_video_id_from_watch_endpoint(
                map.get("watchEndpoint").unwrap_or(&Value::Null),
            );
            if !id.is_empty() {
                return id;
            }
            // playlistItemData.videoId is this row. Menu ids stay skipped below.
            let id = as_string(map.get("videoId").unwrap_or(&Value::Null));
            if !id.is_empty() {
                return id;
            }
            if let Some(nested) = map.get("playNavigationEndpoint") {
                let id = extract_video_id_deep(nested, depth + 1);
                if !id.is_empty() {
                    return id;
                }
            }
            for (key, nested) in map {
                // Same skip as music_video_type. A menu Play-next id is another row.
                if matches!(key.as_str(), "contents" | "menu" | "buttons") {
                    continue;
                }
                let id = extract_video_id_deep(nested, depth + 1);
                if !id.is_empty() {
                    return id;
                }
            }
        }
        Value::Array(arr) => {
            for item in arr {
                let id = extract_video_id_deep(item, depth + 1);
                if !id.is_empty() {
                    return id;
                }
            }
        }
        _ => {}
    }
    String::new()
}

fn extract_video_id_from_watch_endpoint(value: &Value) -> String {
    as_string(value.get("videoId").unwrap_or(&Value::Null))
}

fn map_references_video_id(value: &Value, video_id: &str) -> bool {
    if as_string(value.get("videoId").unwrap_or(&Value::Null)).eq_ignore_ascii_case(video_id) {
        return true;
    }
    if as_string(value.get("id").unwrap_or(&Value::Null)).eq_ignore_ascii_case(video_id) {
        return true;
    }
    if extract_video_id_from_value(value).eq_ignore_ascii_case(video_id) {
        return true;
    }
    if let Some(shelf) = nested_map(value, "musicCardShelfRenderer") {
        if extract_video_id_from_value(shelf).eq_ignore_ascii_case(video_id) {
            return true;
        }
    }
    if let Some(item) = nested_map(value, "musicResponsiveListItemRenderer") {
        if as_string(item.get("videoId").unwrap_or(&Value::Null)).eq_ignore_ascii_case(video_id)
            || extract_video_id_from_value(item).eq_ignore_ascii_case(video_id)
        {
            return true;
        }
    }
    if let Some(nested) = nested_map(value, "watchEndpoint") {
        if as_string(nested.get("videoId").unwrap_or(&Value::Null)).eq_ignore_ascii_case(video_id) {
            return true;
        }
    }
    if is_queue_entry_like(value) {
        return summarize_queue_entry(value)
            .video_id
            .eq_ignore_ascii_case(video_id);
    }
    false
}

fn song_lookup_score(entry: &QueueEntrySummary) -> i32 {
    let mut score = 0;
    if !entry.title.is_empty() {
        score += 1;
    }
    if !entry.artist.is_empty() {
        score += 1;
    }
    if entry.duration_seconds > 0 {
        score += 1;
    }
    score
}

pub fn build_song_request_response(
    video_id: &str,
    queue_payload: &Value,
    lookup: &SongLookup,
    song_payload: Option<&Value>,
) -> Envelope {
    let mut data = json!({"videoId": video_id});
    let mut title = lookup.title.clone();
    let mut artist = lookup.artist.clone();
    if let Some(obj) = queue_payload.as_object() {
        if !obj.is_empty() {
            let (mut payload_title, mut payload_artist) = extract_song_metadata(queue_payload);
            if let Some(nested) = nested_map(queue_payload, "data") {
                let (t, a) = extract_song_metadata(nested);
                if payload_title.is_empty() {
                    payload_title = t;
                }
                if payload_artist.is_empty() {
                    payload_artist = a;
                }
            }
            if let Some(nested) = nested_map(queue_payload, "song") {
                let (t, a) = extract_song_metadata(nested);
                if payload_title.is_empty() {
                    payload_title = t;
                }
                if payload_artist.is_empty() {
                    payload_artist = a;
                }
            }
            if !payload_title.is_empty() {
                title = payload_title;
            }
            if !payload_artist.is_empty() {
                artist = payload_artist;
            }
        }
    }
    if !title.is_empty() {
        data["title"] = json!(title);
    }
    if !artist.is_empty() {
        data["artist"] = json!(artist);
    }
    let mut message = if !artist.is_empty() && !title.is_empty() {
        format!("Added to queue: {artist} - {title}.")
    } else if !title.is_empty() {
        format!("Added to queue: {title}.")
    } else {
        format!("Added to queue: {video_id}.")
    };
    if let Some(song) = song_payload {
        if let Some((pos, wait)) = queue_position_and_wait(queue_payload, song, video_id) {
            message.push_str(&format!(
                " #{pos} in queue ~{} until play.",
                format_wait(wait)
            ));
        }
    }
    Envelope::ok_msg(message, data)
}

/// 1-based index from the current track, plus seconds until `video_id` starts.
/// If the video is not in the queue yet, treat it as appended after remaining items.
fn queue_position_and_wait(
    queue_payload: &Value,
    song_payload: &Value,
    video_id: &str,
) -> Option<(usize, i32)> {
    let video_id = video_id.trim();
    if video_id.is_empty() {
        return None;
    }
    let items = ordered_queue_items_array(queue_payload)?;
    if items.is_empty() {
        return Some((1, 0));
    }
    let song_data = flatten_song_payload(song_payload);
    let current_id = current_song_video_id(song_payload);
    let mut start = resolve_current_queue_index(queue_payload, &current_id);
    if start < 0 {
        start = 0;
    }
    let start_u = start as usize;
    let mut found = None;
    for i in start_u..items.len() {
        if queue_item_video_id(&items[i]).eq_ignore_ascii_case(video_id) {
            found = Some(i);
        }
    }
    // Missing from this snapshot: assume INSERT_AT_END after remaining rows.
    let end = found.unwrap_or(items.len());
    let pos = end - start_u + 1;
    if found == Some(start_u) {
        return Some((1, 0));
    }
    let current_entry = summarize_queue_entry(&items[start_u]);
    let mut wait = current_remaining_seconds(&song_data, Some(&current_entry));
    // ponytail: missing lengths count as 0, so ETA can be short; add when YTMD always sends durations.
    for item in &items[start_u + 1..end] {
        wait += summarize_queue_entry(item).duration_seconds;
    }
    Some((pos, wait))
}

fn current_remaining_seconds(song_data: &Value, current: Option<&QueueEntrySummary>) -> i32 {
    let duration = as_f64(song_data.get("songDuration").unwrap_or(&Value::Null))
        .map(|n| n as i32)
        .filter(|n| *n > 0)
        .or_else(|| current.map(|e| e.duration_seconds).filter(|n| *n > 0))
        .unwrap_or(0);
    let elapsed = as_f64(song_data.get("elapsedSeconds").unwrap_or(&Value::Null))
        .map(|n| n as i32)
        .unwrap_or(0);
    (duration - elapsed).max(0)
}

fn format_wait(total_seconds: i32) -> String {
    let s = total_seconds.max(0);
    format!("{}:{:02}", s / 60, s % 60)
}

fn extract_song_metadata(payload: &Value) -> (String, String) {
    let mut title = as_string(payload.get("title").unwrap_or(&Value::Null));
    if title.is_empty() {
        title = as_string(payload.get("name").unwrap_or(&Value::Null));
    }
    let mut artist = as_string(payload.get("artist").unwrap_or(&Value::Null));
    if artist.is_empty() {
        artist = as_string(payload.get("artistName").unwrap_or(&Value::Null));
    }
    (title, artist)
}

/// Tracks on the playlist shelf or its continuation. None when neither is present.
fn collect_playlist_shelf_entries(payload: &Value) -> Option<Vec<QueueEntrySummary>> {
    let mut shelf = None;
    walk_values(payload, &mut |value| {
        if shelf.is_some() {
            return;
        }
        if let Some(found) = nested_map(value, "musicPlaylistShelfRenderer")
            .or_else(|| nested_map(value, "musicPlaylistShelfContinuation"))
        {
            shelf = Some(found.clone());
        }
    });
    let shelf = shelf?;
    let contents = shelf.get("contents")?;
    let mut collected = Vec::new();
    let mut seen = std::collections::HashSet::new();
    walk_queue_entry_nodes(contents, &mut collected, &mut seen);
    Some(collected)
}

fn collect_queue_entries_for_command(payload: &Value) -> Vec<QueueEntrySummary> {
    if payload.is_null() {
        return Vec::new();
    }
    if let Some(ordered) = ordered_queue_items_array(payload) {
        let mut collected = Vec::new();
        for item in ordered {
            if !is_queue_entry_like(item) {
                continue;
            }
            let entry = summarize_queue_entry(item);
            if entry.title.is_empty() && entry.artist.is_empty() && entry.video_id.is_empty() {
                continue;
            }
            collected.push(entry);
        }
        return collected;
    }
    // Innertube browse: root `contents` is an object, not a queue array.
    collect_queue_entries_walk(payload)
}

fn collect_queue_entries_walk(payload: &Value) -> Vec<QueueEntrySummary> {
    let mut collected = Vec::new();
    let mut seen = std::collections::HashSet::new();
    walk_queue_entry_nodes(payload, &mut collected, &mut seen);
    collected
}

fn walk_queue_entry_nodes(
    value: &Value,
    collected: &mut Vec<QueueEntrySummary>,
    seen: &mut std::collections::HashSet<String>,
) {
    match value {
        Value::Array(arr) => {
            for item in arr {
                walk_queue_entry_nodes(item, collected, seen);
            }
        }
        Value::Object(obj) => {
            if is_queue_entry_like(value) {
                let entry = summarize_queue_entry(value);
                if !(entry.title.is_empty() && entry.artist.is_empty() && entry.video_id.is_empty())
                {
                    let key = entry.video_id.trim().to_lowercase();
                    if !key.is_empty() && seen.insert(key) {
                        collected.push(entry);
                    }
                }
            }
            for key in ["items", "entries", "contents", "content", "queue"] {
                if let Some(nested) = obj.get(key) {
                    walk_queue_entry_nodes(nested, collected, seen);
                }
            }
            for (key, nested) in obj {
                if matches!(
                    key.as_str(),
                    "items" | "entries" | "contents" | "content" | "queue"
                ) {
                    continue;
                }
                walk_queue_entry_nodes(nested, collected, seen);
            }
        }
        _ => {}
    }
}

pub fn ordered_queue_items_array(payload: &Value) -> Option<&Vec<Value>> {
    match payload {
        Value::Array(arr) => Some(arr),
        Value::Object(map) => {
            if let Some(nested) = map.get("data") {
                if let Some(items) = ordered_queue_items_array(nested) {
                    return Some(items);
                }
            }
            for key in ["items", "entries", "contents", "content", "queue"] {
                if let Some(Value::Array(items)) = map.get(key) {
                    return Some(items);
                }
            }
            None
        }
        _ => None,
    }
}

fn summarize_queue_entry(value: &Value) -> QueueEntrySummary {
    let mut title;
    let mut artist;
    let mut video_id;
    let mut duration_seconds;
    if let Some(renderer) = extract_queue_renderer_candidate(value) {
        title = extract_text_from_runs(renderer.get("title").unwrap_or(&Value::Null));
        artist = normalize_byline_artist(renderer.get("longBylineText").unwrap_or(&Value::Null));
        video_id = as_string(renderer.get("videoId").unwrap_or(&Value::Null));
        duration_seconds = parse_duration_seconds(&extract_text_from_runs(
            renderer.get("lengthText").unwrap_or(&Value::Null),
        ));
    } else {
        title = extract_text_from_runs(value.get("title").unwrap_or(&Value::Null));
        artist = normalize_byline_artist(value.get("longBylineText").unwrap_or(&Value::Null));
        video_id = as_string(value.get("videoId").unwrap_or(&Value::Null));
        duration_seconds = parse_duration_seconds(&extract_text_from_runs(
            value.get("lengthText").unwrap_or(&Value::Null),
        ));
    }
    if title.is_empty() {
        title = as_string(value.get("title").unwrap_or(&Value::Null));
    }
    if artist.is_empty() {
        artist = as_string(value.get("artist").unwrap_or(&Value::Null));
    }
    if video_id.is_empty() {
        video_id = as_string(value.get("id").unwrap_or(&Value::Null));
    }
    if duration_seconds == 0 {
        duration_seconds =
            parse_duration_seconds(&as_string(value.get("duration").unwrap_or(&Value::Null)));
    }
    let mut display_text = title.clone();
    if !artist.is_empty() {
        display_text = format!("{artist} - {title}");
    }
    let mut entry = QueueEntrySummary {
        title,
        artist,
        video_id,
        duration_seconds,
        duration_label: format_minutes(duration_seconds),
        display_text,
        official: false,
        plays: 0,
    };
    entry.plays = extract_play_count(value);
    entry = enrich_search_entry(value, entry);
    if entry.display_text.is_empty() {
        entry.display_text = if !entry.artist.is_empty() && !entry.title.is_empty() {
            format!("{} - {}", entry.artist, entry.title)
        } else {
            entry.title.clone()
        };
    }
    if entry.duration_label.is_empty() && entry.duration_seconds > 0 {
        entry.duration_label = format_minutes(entry.duration_seconds);
    }
    entry
}

fn extract_queue_renderer_candidate(value: &Value) -> Option<&Value> {
    let obj = value.as_object()?;
    for key in [
        "playlistPanelVideoRenderer",
        "videoRenderer",
        "musicResponsiveListItemRenderer",
        "playlistPanelRenderer",
    ] {
        if let Some(v) = obj.get(key) {
            if v.is_object() {
                return Some(v);
            }
        }
    }
    for key in ["primaryRenderer", "renderer"] {
        if let Some(nested) = obj.get(key) {
            if let Some(r) = extract_queue_renderer_candidate(nested) {
                return Some(r);
            }
        }
    }
    if let Some(nested) = obj.get("playlistPanelVideoWrapperRenderer") {
        if let Some(r) = extract_queue_renderer_candidate(nested) {
            return Some(r);
        }
    }
    for candidate in obj.values() {
        if candidate.is_object() {
            if let Some(r) = extract_queue_renderer_candidate(candidate) {
                return Some(r);
            }
        }
    }
    None
}

fn is_queue_entry_like(value: &Value) -> bool {
    if extract_queue_renderer_candidate(value).is_some() {
        return true;
    }
    let Some(obj) = value.as_object() else {
        return false;
    };
    obj.contains_key("playlistPanelVideoRenderer")
        || obj.contains_key("videoRenderer")
        || obj.contains_key("musicResponsiveListItemRenderer")
        || obj.contains_key("title")
        || obj.contains_key("longBylineText")
        || obj.contains_key("videoId")
        || obj.contains_key("id")
}

fn extract_text_from_runs(value: &Value) -> String {
    // A run that is only ", " or " & " must keep its spaces. Trimming every
    // piece turns "Daft Punk" + ", " + "Pharrell" into "Daft Punk,Pharrell".
    fn piece(s: &str) -> &str {
        let trimmed = s.trim();
        if trimmed.chars().any(|c| c.is_alphanumeric()) {
            trimmed
        } else {
            s
        }
    }
    match value {
        Value::Null => String::new(),
        Value::String(s) => piece(s).to_string(),
        Value::Array(arr) => arr
            .iter()
            .map(extract_text_from_runs)
            .collect::<Vec<_>>()
            .join(""),
        Value::Object(map) => {
            if let Some(Value::Array(runs)) = map.get("runs") {
                return runs
                    .iter()
                    .map(extract_text_from_runs)
                    .collect::<Vec<_>>()
                    .join("");
            }
            if let Some(Value::String(t)) = map.get("text") {
                return piece(t).to_string();
            }
            if let Some(Value::String(t)) = map.get("simpleText") {
                return piece(t).to_string();
            }
            String::new()
        }
        _ => String::new(),
    }
}

fn normalize_byline_artist(value: &Value) -> String {
    display_artist(&extract_text_from_runs(value))
}

fn parse_duration_seconds(value: &str) -> i32 {
    let value = value.trim();
    if value.is_empty() {
        return 0;
    }
    let parts: Vec<&str> = value.split(':').collect();
    if parts.len() == 2 {
        if let (Ok(m), Ok(s)) = (parts[0].parse::<i32>(), parts[1].parse::<i32>()) {
            return m * 60 + s;
        }
    }
    if parts.len() == 3 {
        if let (Ok(h), Ok(m), Ok(s)) = (
            parts[0].parse::<i32>(),
            parts[1].parse::<i32>(),
            parts[2].parse::<i32>(),
        ) {
            return h * 3600 + m * 60 + s;
        }
    }
    0
}

fn format_minutes(total_seconds: i32) -> String {
    format!("{:02}:{:02}", total_seconds / 60, total_seconds % 60)
}

#[cfg(test)]
pub fn queue_item_video_ids(payload: &Value) -> Vec<String> {
    let Some(items) = ordered_queue_items_array(payload) else {
        return Vec::new();
    };
    items
        .iter()
        .map(summarize_queue_entry)
        .filter(|e| !e.video_id.is_empty())
        .map(|e| e.video_id)
        .collect()
}

pub fn current_queue_index(payload: &Value) -> i32 {
    let Some(items) = ordered_queue_items_array(payload) else {
        return -1;
    };
    for (index, item) in items.iter().enumerate() {
        if as_bool(item.get("selected").unwrap_or(&Value::Null)).unwrap_or(false) {
            return index as i32;
        }
        if let Some(renderer) = extract_queue_renderer_candidate(item) {
            if as_bool(renderer.get("selected").unwrap_or(&Value::Null)).unwrap_or(false) {
                return index as i32;
            }
        }
    }
    -1
}

pub fn resolve_current_queue_index(payload: &Value, current_video_id: &str) -> i32 {
    let index = current_queue_index(payload);
    if index >= 0 {
        return index;
    }
    queue_index_for_video_id(payload, current_video_id, true)
}

pub fn queue_index_for_video_id(payload: &Value, video_id: &str, prefer_last: bool) -> i32 {
    let video_id = video_id.trim().to_lowercase();
    if video_id.is_empty() {
        return -1;
    }
    let Some(items) = ordered_queue_items_array(payload) else {
        return -1;
    };
    if prefer_last {
        for index in (0..items.len()).rev() {
            if queue_item_video_id(&items[index]).eq_ignore_ascii_case(&video_id) {
                return index as i32;
            }
        }
        return -1;
    }
    for (index, item) in items.iter().enumerate() {
        if queue_item_video_id(item).eq_ignore_ascii_case(&video_id) {
            return index as i32;
        }
    }
    -1
}

fn queue_item_video_id(item: &Value) -> String {
    let entry = summarize_queue_entry(item);
    if !entry.video_id.trim().is_empty() {
        return entry.video_id;
    }
    extract_video_id_from_value(item).trim().to_string()
}

pub fn queue_video_ids_by_index(payload: &Value) -> std::collections::HashMap<i32, String> {
    let mut result = std::collections::HashMap::new();
    let Some(items) = ordered_queue_items_array(payload) else {
        return result;
    };
    for (index, item) in items.iter().enumerate() {
        let video_id = queue_item_video_id(item).trim().to_lowercase();
        if !video_id.is_empty() {
            result.insert(index as i32, video_id);
        }
    }
    result
}

pub fn parse_playlist_payload(playlist_id: &str, payload: &Value) -> Option<PlaylistLookup> {
    let mut name = extract_playlist_name(payload);
    if name.is_empty() {
        name = playlist_id.to_string();
    }
    // Playlist pages also carry related shelves. Those videos are not this list.
    let entries = collect_playlist_shelf_entries(payload)
        .unwrap_or_else(|| collect_queue_entries_for_command(payload));
    let mut tracks = Vec::new();
    let mut seen = std::collections::HashSet::new();
    for entry in entries {
        let video_id = entry.video_id.trim().to_string();
        if video_id.is_empty() {
            continue;
        }
        if !seen.insert(video_id.to_lowercase()) {
            continue;
        }
        tracks.push(TrackLookup {
            video_id,
            title: entry.title,
            artist: entry.artist,
            duration: entry.duration_seconds,
        });
    }
    if tracks.is_empty() {
        return None;
    }
    Some(PlaylistLookup {
        id: playlist_id.to_string(),
        name,
        tracks,
    })
}

pub fn extract_playlist_name(payload: &Value) -> String {
    let mut found = String::new();
    walk_values(payload, &mut |value| {
        if !found.is_empty() {
            return;
        }
        let Some(obj) = value.as_object() else {
            return;
        };
        if let Some(header) = obj.get("header") {
            for key in [
                "musicResponsiveHeaderRenderer",
                "musicDetailHeaderRenderer",
                "musicEditablePlaylistDetailHeaderRenderer",
                "musicImmersiveHeaderRenderer",
            ] {
                if let Some(renderer) = nested_map(header, key) {
                    let title =
                        extract_text_from_runs(renderer.get("title").unwrap_or(&Value::Null));
                    if !title.is_empty() {
                        found = title;
                        return;
                    }
                }
            }
        }
        for key in ["musicResponsiveHeaderRenderer", "musicDetailHeaderRenderer"] {
            if let Some(header) = nested_map(value, key) {
                let title = extract_text_from_runs(header.get("title").unwrap_or(&Value::Null));
                if !title.is_empty() {
                    found = title;
                    return;
                }
            }
        }
        if let Some(shelf) = nested_map(value, "musicPlaylistShelfRenderer") {
            let title = extract_text_from_runs(shelf.get("title").unwrap_or(&Value::Null));
            if !title.is_empty() {
                found = title;
                return;
            }
        }
        if let Some(micro) = nested_map(value, "microformatDataRenderer") {
            let title = extract_text_from_runs(micro.get("title").unwrap_or(&Value::Null));
            if !title.is_empty() {
                found = title;
                return;
            }
        }
        let title = extract_text_from_runs(value.get("title").unwrap_or(&Value::Null));
        if !title.is_empty() && obj.contains_key("contents") {
            found = title;
        }
    });
    found
}

pub fn extract_album_browse_id(payload: &Value) -> Option<String> {
    let mut found = None;
    walk_values(payload, &mut |value| {
        if found.is_some() {
            return;
        }
        if let Some(id) = value.get("browseId").and_then(|v| v.as_str()) {
            let id = id.trim();
            if id.starts_with("MPREb_") {
                found = Some(id.to_string());
            }
        }
    });
    found
}

fn walk_values(value: &Value, f: &mut dyn FnMut(&Value)) {
    f(value);
    match value {
        Value::Object(map) => {
            for nested in map.values() {
                walk_values(nested, f);
            }
        }
        Value::Array(arr) => {
            for item in arr {
                walk_values(item, f);
            }
        }
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn list_item(id: &str, title: &str, artist: &str) -> Value {
        json!({
            "musicResponsiveListItemRenderer": {
                "videoId": id,
                "title": { "runs": [{ "text": title }] },
                "longBylineText": { "runs": [{ "text": artist }] }
            }
        })
    }

    #[test]
    fn parse_playlist_from_innertube_shelf() {
        let payload = json!({
            "header": {
                "musicDetailHeaderRenderer": {
                    "title": { "runs": [{ "text": "Mix" }] }
                }
            },
            "contents": {
                "twoColumnBrowseResultsRenderer": {
                    "secondaryContents": {
                        "sectionListRenderer": {
                            "contents": [{
                                "musicPlaylistShelfRenderer": {
                                    "contents": [
                                        list_item("vidA", "Track A", "Artist A"),
                                        list_item("vidB", "Track B", "Artist B")
                                    ]
                                }
                            }]
                        }
                    }
                }
            }
        });
        let lookup = parse_playlist_payload("PL1", &payload).expect("tracks");
        assert_eq!(lookup.name, "Mix");
        assert_eq!(
            lookup
                .tracks
                .iter()
                .map(|t| t.video_id.as_str())
                .collect::<Vec<_>>(),
            ["vidA", "vidB"]
        );
        assert!(playlist_continuation_token(&payload).is_none());
    }

    #[test]
    fn playlist_continuation_is_the_shelf_token() {
        let payload = json!({
            "musicPlaylistShelfRenderer": {
                "contents": [list_item("vidA", "Track A", "Artist A")],
                "continuations": [{
                    "nextContinuationData": { "continuation": "page-2" }
                }]
            },
            "reloadContinuationData": { "continuation": "library" }
        });
        assert_eq!(
            playlist_continuation_token(&payload).as_deref(),
            Some("page-2")
        );
        let more = json!({
            "continuationContents": {
                "musicPlaylistShelfContinuation": {
                    "contents": [list_item("vidB", "Track B", "Artist B")]
                }
            }
        });
        let lookup = parse_playlist_payload("PL1", &more).expect("page 2");
        assert_eq!(lookup.tracks[0].video_id, "vidB");
        assert!(playlist_continuation_token(&more).is_none());
    }

    #[test]
    fn playlist_shelf_ignores_a_related_row() {
        let payload = json!({
            "contents": {
                "twoColumnBrowseResultsRenderer": {
                    "secondaryContents": {
                        "sectionListRenderer": {
                            "contents": [
                                {
                                    "musicPlaylistShelfRenderer": {
                                        "contents": [
                                            list_item("vidA", "Track A", "Artist A")
                                        ]
                                    }
                                },
                                {
                                    "musicCarouselShelfRenderer": {
                                        "contents": [
                                            list_item("related", "Other", "Someone")
                                        ]
                                    }
                                }
                            ]
                        }
                    }
                }
            }
        });
        let lookup = parse_playlist_payload("PL1", &payload).expect("tracks");
        assert_eq!(
            lookup
                .tracks
                .iter()
                .map(|t| t.video_id.as_str())
                .collect::<Vec<_>>(),
            ["vidA"]
        );
    }

    #[test]
    fn menu_id_is_not_the_row() {
        let row = json!({
            "musicResponsiveListItemRenderer": {
                "flexColumns": [
                    flex("Track A"),
                    flex("Artist A")
                ],
                "menu": {
                    "menuRenderer": {
                        "items": [{
                            "menuNavigationItemRenderer": {
                                "navigationEndpoint": {
                                    "watchEndpoint": { "videoId": "playNext" }
                                }
                            }
                        }]
                    }
                }
            }
        });
        assert!(extract_video_id_from_value(&row).is_empty());
        let own = json!({
            "musicResponsiveListItemRenderer": {
                "playlistItemData": { "videoId": "ownId" },
                "menu": {
                    "menuRenderer": {
                        "items": [{
                            "menuNavigationItemRenderer": {
                                "navigationEndpoint": {
                                    "watchEndpoint": { "videoId": "playNext" }
                                }
                            }
                        }]
                    }
                }
            }
        });
        assert_eq!(extract_video_id_from_value(&own), "ownId");
    }

    fn flex(text: &str) -> Value {
        json!({
            "musicResponsiveListItemFlexColumnRenderer": {
                "text": { "runs": [{ "text": text }] }
            }
        })
    }

    fn watch_type(video_id: &str, kind: &str) -> Value {
        json!({
            "videoId": video_id,
            "watchEndpointMusicSupportedConfigs": {
                "watchEndpointMusicConfig": { "musicVideoType": kind }
            }
        })
    }

    fn play_button(video_id: &str, kind: &str) -> Value {
        json!({
            "musicItemThumbnailOverlayRenderer": {
                "content": {
                    "musicPlayButtonRenderer": {
                        "playNavigationEndpoint": { "watchEndpoint": watch_type(video_id, kind) }
                    }
                }
            }
        })
    }

    #[test]
    fn music_catalog_hit_finds_video_id() {
        let payload = json!({
            "musicResponsiveListItemRenderer": {
                "flexColumns": [
                    {
                        "musicResponsiveListItemFlexColumnRenderer": {
                            "text": { "runs": [{ "text": "Never Gonna" }] }
                        }
                    },
                    {
                        "musicResponsiveListItemFlexColumnRenderer": {
                            "text": { "runs": [{ "text": "Song • Rick Astley • 3:33" }] }
                        }
                    }
                ],
                "navigationEndpoint": {
                    "watchEndpoint": { "videoId": "dQw4w9WgXcQ" }
                }
            }
        });
        let hit = lookup_song_in_search_payload(&payload, "dQw4w9WgXcQ").expect("hit");
        assert_eq!(hit.title, "Never Gonna");
        assert_eq!(hit.artist, "Rick Astley");
        assert!(lookup_song_in_search_payload(&payload, "xxxxxxxxxxx").is_none());
    }

    #[test]
    fn search_hit_song_keeps_video_album_does_not() {
        let payload = json!([
            {
                "musicResponsiveListItemRenderer": {
                    "flexColumns": [
                        flex("Never Gonna"),
                        flex("Song • Rick Astley • 3:33")
                    ],
                    "navigationEndpoint": {
                        "watchEndpoint": { "videoId": "dQw4w9WgXcQ" }
                    }
                }
            },
            {
                "musicResponsiveListItemRenderer": {
                    "flexColumns": [
                        flex("Whenever You Need Somebody"),
                        flex("Album • Rick Astley")
                    ],
                    "navigationEndpoint": {
                        "browseEndpoint": {
                            "browseId": "MPREb_abc",
                            "browseEndpointContextSupportedConfigs": {
                                "browseEndpointContextMusicConfig": {
                                    "pageType": "MUSIC_PAGE_TYPE_ALBUM"
                                }
                            }
                        }
                    },
                    "overlay": {
                        "musicItemThumbnailOverlayRenderer": {
                            "content": {
                                "musicPlayButtonRenderer": {
                                    "playNavigationEndpoint": {
                                        "watchEndpoint": { "videoId": "guessedVid" }
                                    }
                                }
                            }
                        }
                    }
                }
            },
            {
                "musicResponsiveListItemRenderer": {
                    "flexColumns": [
                        flex("Rick Astley"),
                        flex("Artist")
                    ],
                    "navigationEndpoint": {
                        "browseEndpoint": {
                            "browseId": "UCrickastleyxxxxxxxxxxxx",
                            "browseEndpointContextSupportedConfigs": {
                                "browseEndpointContextMusicConfig": {
                                    "pageType": "MUSIC_PAGE_TYPE_ARTIST"
                                }
                            }
                        }
                    },
                    "overlay": {
                        "musicItemThumbnailOverlayRenderer": {
                            "content": {
                                "musicPlayButtonRenderer": {
                                    "playNavigationEndpoint": {
                                        "watchEndpoint": { "videoId": "artistGuess" }
                                    }
                                }
                            }
                        }
                    }
                }
            }
        ]);
        let hits = list_search_results(&payload, 8);
        assert_eq!(hits.len(), 3);
        assert_eq!(hits[0].kind, "song");
        assert_eq!(hits[0].video_id, "dQw4w9WgXcQ");
        assert_eq!(hits[0].artist, "Rick Astley");
        assert_eq!(hits[1].kind, "album");
        assert_eq!(hits[1].browse_id, "MPREb_abc");
        assert!(hits[1].video_id.is_empty());
        assert_eq!(hits[1].artist, "Rick Astley");
        assert_eq!(hits[2].kind, "artist");
        assert_eq!(hits[2].browse_id, "UCrickastleyxxxxxxxxxxxx");
        assert!(hits[2].video_id.is_empty());
        assert!(hits[2].artist.is_empty());
    }

    fn artist_browse_nav(id: &str) -> Value {
        json!({
            "browseEndpoint": {
                "browseId": id,
                "browseEndpointContextSupportedConfigs": {
                    "browseEndpointContextMusicConfig": {
                        "pageType": "MUSIC_PAGE_TYPE_ARTIST"
                    }
                }
            }
        })
    }

    fn play_overlay(video_id: &str) -> Value {
        json!({
            "musicItemThumbnailOverlayRenderer": {
                "content": {
                    "musicPlayButtonRenderer": {
                        "playNavigationEndpoint": {
                            "watchEndpoint": { "videoId": video_id }
                        }
                    }
                }
            }
        })
    }

    #[test]
    fn search_keeps_artist_card_with_ontap() {
        let payload = json!([{
            "musicCardShelfRenderer": {
                "title": { "runs": [{ "text": "JPEGMAFIA" }] },
                "subtitle": { "runs": [{ "text": "Artist" }] },
                "onTap": artist_browse_nav("UCjpegmafiaxxxxxxxxxxxxx"),
                "overlay": play_overlay("playVid")
            }
        }]);
        let hits = list_search_results(&payload, 8);
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].kind, "artist");
        assert_eq!(hits[0].title, "JPEGMAFIA");
        assert_eq!(hits[0].browse_id, "UCjpegmafiaxxxxxxxxxxxxx");
        assert!(hits[0].video_id.is_empty());
    }

    #[test]
    fn search_keeps_artist_two_row_tile() {
        let payload = json!([{
            "musicTwoRowItemRenderer": {
                "title": { "runs": [{ "text": "JPEGMAFIA" }] },
                "subtitle": { "runs": [{ "text": "Artist" }] },
                "onTap": artist_browse_nav("UCjpegmafiaxxxxxxxxxxxxx"),
                "overlay": play_overlay("playVid")
            }
        }]);
        let hits = list_search_results(&payload, 8);
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].kind, "artist");
        assert_eq!(hits[0].browse_id, "UCjpegmafiaxxxxxxxxxxxxx");
        assert!(hits[0].video_id.is_empty());
    }

    #[test]
    fn search_keeps_artist_browse_on_title_run() {
        let payload = json!([{
            "musicResponsiveListItemRenderer": {
                "flexColumns": [
                    {
                        "musicResponsiveListItemFlexColumnRenderer": {
                            "text": {
                                "runs": [{
                                    "text": "JPEGMAFIA",
                                    "navigationEndpoint": artist_browse_nav("UCjpegmafiaxxxxxxxxxxxxx")
                                }]
                            }
                        }
                    },
                    flex("Artist")
                ]
            }
        }]);
        let hits = list_search_results(&payload, 8);
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].kind, "artist");
        assert_eq!(hits[0].browse_id, "UCjpegmafiaxxxxxxxxxxxxx");
        assert!(hits[0].video_id.is_empty());
    }

    #[test]
    fn search_song_byline_artist_link_stays_song() {
        let payload = json!([{
            "musicResponsiveListItemRenderer": {
                "flexColumns": [
                    flex("Never Gonna"),
                    {
                        "musicResponsiveListItemFlexColumnRenderer": {
                            "text": {
                                "runs": [
                                    { "text": "Song • " },
                                    {
                                        "text": "Rick Astley",
                                        "navigationEndpoint": artist_browse_nav("UCrickastleyxxxxxxxxxxxx")
                                    },
                                    { "text": " • 3:33" }
                                ]
                            }
                        }
                    }
                ],
                "navigationEndpoint": {
                    "watchEndpoint": { "videoId": "dQw4w9WgXcQ" }
                }
            }
        }]);
        let hits = list_search_results(&payload, 8);
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].kind, "song");
        assert_eq!(hits[0].video_id, "dQw4w9WgXcQ");
        assert_eq!(hits[0].title, "Never Gonna");
        assert!(hits[0].browse_id.is_empty());
    }

    #[test]
    fn artist_top_songs_ignore_other_shelves() {
        let payload = json!({
            "contents": [
                {
                    "musicCarouselShelfRenderer": {
                        "title": { "runs": [{ "text": "Albums" }] },
                        "contents": [{
                            "musicResponsiveListItemRenderer": {
                                "flexColumns": [flex("Other"), flex("Song • Nobody")],
                                "navigationEndpoint": {
                                    "watchEndpoint": { "videoId": "notTop" }
                                }
                            }
                        }]
                    }
                },
                {
                    "musicShelfRenderer": {
                        "title": { "runs": [{ "text": "Top songs" }] },
                        "contents": [{
                            "musicResponsiveListItemRenderer": {
                                "flexColumns": [flex("Together Forever"), flex("Song • Rick Astley")],
                                "navigationEndpoint": {
                                    "watchEndpoint": { "videoId": "topVid" }
                                }
                            }
                        }]
                    }
                }
            ]
        });
        let hits = list_artist_top_songs(&payload, 20);
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].video_id, "topVid");
        assert_eq!(hits[0].kind, "song");
    }

    #[test]
    fn songs_more_browse_reads_bottom_endpoint() {
        let payload = json!({
            "musicShelfRenderer": {
                "title": { "runs": [{ "text": "Songs" }] },
                "contents": [{
                    "musicResponsiveListItemRenderer": {
                        "flexColumns": [flex("One"), flex("Song • JPEGMAFIA")],
                        "navigationEndpoint": { "watchEndpoint": { "videoId": "s1" } }
                    }
                }],
                "bottomEndpoint": {
                    "browseEndpoint": {
                        "browseId": "UCjpegmafiaxxxxxxxxxxxxx",
                        "params": "ggMoreSongs"
                    }
                }
            }
        });
        assert_eq!(
            songs_more_browse(&payload),
            Some(("UCjpegmafiaxxxxxxxxxxxxx".into(), "ggMoreSongs".into()))
        );
    }

    #[test]
    fn artist_page_lists_songs_then_albums() {
        let payload = json!({
            "contents": [
                {
                    "musicShelfRenderer": {
                        "title": { "runs": [{ "text": "Songs" }] },
                        "contents": [{
                            "musicResponsiveListItemRenderer": {
                                "flexColumns": [flex("Lean Beef Patty"), flex("Song • JPEGMAFIA")],
                                "navigationEndpoint": { "watchEndpoint": { "videoId": "song1" } }
                            }
                        }]
                    }
                },
                {
                    "musicCarouselShelfRenderer": {
                        "title": { "runs": [{ "text": "Albums" }] },
                        "contents": [{
                            "musicTwoRowItemRenderer": {
                                "title": { "runs": [{ "text": "I LAY DOWN MY LIFE FOR YOU" }] },
                                "subtitle": { "runs": [{ "text": "Album" }] },
                                "navigationEndpoint": {
                                    "browseEndpoint": {
                                        "browseId": "MPREb_jpegalbumxxxx",
                                        "browseEndpointContextSupportedConfigs": {
                                            "browseEndpointContextMusicConfig": {
                                                "pageType": "MUSIC_PAGE_TYPE_ALBUM"
                                            }
                                        }
                                    }
                                }
                            }
                        }]
                    }
                }
            ]
        });
        let hits = list_artist_page(&payload);
        assert_eq!(hits.len(), 2);
        assert_eq!(hits[0].kind, "song");
        assert_eq!(hits[0].video_id, "song1");
        assert_eq!(hits[1].kind, "album");
        assert_eq!(hits[1].browse_id, "MPREb_jpegalbumxxxx");
        assert_eq!(hits[1].title, "I LAY DOWN MY LIFE FOR YOU");
    }

    #[test]
    fn artist_albums_read_carousel_header_title() {
        let payload = json!({
            "musicCarouselShelfRenderer": {
                "header": {
                    "musicCarouselShelfBasicHeaderRenderer": {
                        "title": { "runs": [{ "text": "Albums" }] }
                    }
                },
                "contents": [{
                    "musicTwoRowItemRenderer": {
                        "title": { "runs": [{ "text": "Veteran" }] },
                        "subtitle": { "runs": [{ "text": "Album" }] },
                        "navigationEndpoint": {
                            "browseEndpoint": {
                                "browseId": "MPREb_veteranxxxxxxxx",
                                "browseEndpointContextSupportedConfigs": {
                                    "browseEndpointContextMusicConfig": {
                                        "pageType": "MUSIC_PAGE_TYPE_ALBUM"
                                    }
                                }
                            }
                        }
                    }
                }]
            }
        });
        let hits = list_artist_albums(&payload, 40);
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].kind, "album");
        assert_eq!(hits[0].title, "Veteran");
        assert_eq!(hits[0].browse_id, "MPREb_veteranxxxxxxxx");
    }

    #[test]
    fn browse_target_rejects_junk() {
        assert_eq!(browse_target("MPREb_abc"), Some("album"));
        assert_eq!(browse_target("UCrickastleyxxxxxxxxxxxx"), Some("artist"));
        assert_eq!(browse_target("PLabcde"), Some("playlist"));
        assert_eq!(browse_target("../etc"), None);
        assert_eq!(browse_target("dQw4w9WgXcQ"), None);
    }

    #[test]
    fn query_requires_every_significant_token_as_whole_word() {
        assert!(query_relevance_score("TEW020 game boy", "Game Boy", "Someone Else").is_none());
        assert!(query_relevance_score("TEW020 game boy", "Game Boy", "TEW020").is_some());
        assert!(query_relevance_score("boy", "boyfriend", "x").is_none());
        assert!(query_relevance_score(
            "lok hur manga grisar ar vi nu",
            "Hur många grisar är vi nu",
            "LOK",
        )
        .is_some());
        assert!(query_relevance_score("cafe", "Café", "").is_some());
        // ß and æ are not decomposed by NFKD. The leftover map spells them.
        assert!(query_relevance_score("strasse", "Straße", "").is_some());
        assert!(query_relevance_score("aero", "æro", "").is_some());
        assert!(query_relevance_score("oslo", "øslo", "").is_some());
        assert!(query_relevance_score("luk", "łuk", "").is_some());
        assert!(query_relevance_score("ord", "orð", "").is_some());
        assert!(query_relevance_score("thorn", "þorn", "").is_some());
        // NFKD emits uppercase. A lowercase-only-at-the-start fold keeps IV and Å.
        assert_eq!(normalize_match_text("Part \u{2163}"), "part iv");
        assert_eq!(normalize_match_text("x\u{212B}"), "xa");
        // A jammed roman numeral stays its own word. A ligature and a digit do not split.
        assert_eq!(
            normalize_match_text("Final Fantasy\u{2166}"),
            "final fantasy vii"
        );
        assert_eq!(normalize_match_text("o\u{FB03}ce"), "office");
        assert_eq!(normalize_match_text("part4"), "part4");
        assert_eq!(normalize_match_text("part\u{FF14}"), "part4");
        assert_eq!(normalize_match_text("na\u{00AD}ive"), "naive");
        assert!(
            query_relevance_score("never gonna", "Never Gonna Give You Up", "Rick Astley")
                .is_some()
        );
        let official = query_relevance_score("beastie boys sabotage", "Sabotage", "Beastie Boys")
            .expect("official song");
        let upload = query_relevance_score(
            "beastie boys sabotage",
            "SunnyMedowz - Beastie Boys - SABOTAGE (Live, awesome!!)",
            "",
        )
        .expect("upload title");
        assert!(official > upload);
        // Both are negative. A floor at 1 would tie them and the earlier row would win.
        let tight = query_relevance_score("sabotage", "Sabotage", "one two three four five six")
            .expect("tight");
        let loose = query_relevance_score(
            "sabotage",
            "Sabotage one two three four five six seven eight nine ten",
            "",
        )
        .expect("loose");
        assert!(tight < 0 && loose < 0);
        assert!(tight > loose);
    }

    #[test]
    fn artist_runs_keep_separator_spaces() {
        let payload = json!({
            "musicCardShelfRenderer": {
                "title": { "runs": [{ "text": "Get Lucky" }] },
                "subtitle": { "runs": [
                    { "text": "Song" },
                    { "text": " • " },
                    { "text": "Daft Punk" },
                    { "text": ", " },
                    { "text": "Pharrell Williams" },
                    { "text": " & " },
                    { "text": "Nile Rodgers" },
                    { "text": " • " },
                    { "text": "6:10" }
                ]},
                "onTap": { "watchEndpoint": watch_type("gl", "MUSIC_VIDEO_TYPE_ATV") }
            }
        });
        let (_, lookup) =
            lookup_from_search_payload(&payload, "get lucky", false, false).expect("song");
        assert_eq!(lookup.artist, "Daft Punk, Pharrell Williams & Nile Rodgers");
        assert_eq!(lookup.duration, 370);
    }

    #[test]
    fn hour_long_song_keeps_its_length() {
        // A one-word artist outscores Foo Fighters. A clock of 1:02:03 used to
        // parse as no length, so the shorter row won.
        let payload = json!([
            {
                "musicCardShelfRenderer": {
                    "title": { "runs": [{ "text": "Everlong" }] },
                    "subtitle": { "runs": [{ "text": "Song • X • 1:02:03" }] },
                    "onTap": { "watchEndpoint": watch_type("long", "MUSIC_VIDEO_TYPE_ATV") }
                }
            },
            {
                "musicResponsiveListItemRenderer": {
                    "flexColumns": [
                        flex("Everlong"),
                        flex("Song • Foo Fighters • 3:00")
                    ],
                    "overlay": play_button("short", "MUSIC_VIDEO_TYPE_ATV")
                }
            }
        ]);
        let (id, lookup) =
            lookup_from_search_payload(&payload, "everlong", false, false).expect("long");
        assert_eq!(id, "long");
        assert_eq!(lookup.duration, 3723);
    }

    #[test]
    fn official_song_wins_unless_videos_are_allowed() {
        let video_only = json!([{
            "musicResponsiveListItemRenderer": {
                "flexColumns": [
                    flex("SunnyMedowz - Beastie Boys - SABOTAGE (Live, awesome!!)"),
                    flex("Video • SunnyMedowz • 3:12")
                ],
                "navigationEndpoint": { "watchEndpoint": { "videoId": "fanVid" } }
            }
        }]);
        let miss = lookup_from_search_payload(&video_only, "beastie boys sabotage", false, false)
            .expect_err("video only");
        assert!(miss.contains("no close enough match"));
        let miss_live =
            lookup_from_search_payload(&video_only, "beastie boys sabotage", true, false)
                .expect_err("live upload is not the song");
        assert!(miss_live.contains("no close enough match"));

        let both = json!([
            {
                "musicResponsiveListItemRenderer": {
                    "flexColumns": [
                        flex("SunnyMedowz - Beastie Boys - SABOTAGE (Live, awesome!!)"),
                        flex("Video • SunnyMedowz • 3:12")
                    ],
                    "navigationEndpoint": { "watchEndpoint": { "videoId": "fanVid" } }
                }
            },
            {
                "musicResponsiveListItemRenderer": {
                    "flexColumns": [
                        flex("Sabotage"),
                        flex("Song • Beastie Boys • 4:05")
                    ],
                    "navigationEndpoint": { "watchEndpoint": { "videoId": "official" } }
                }
            }
        ]);
        let (id, lookup) =
            lookup_from_search_payload(&both, "beastie boys sabotage", false, false).expect("song");
        assert_eq!(id, "official");
        assert_eq!(lookup.title, "Sabotage");
        assert_eq!(lookup.artist, "Beastie Boys");

        let loose_first = json!([
            {
                "musicResponsiveListItemRenderer": {
                    "flexColumns": [
                        flex("Sabotage one two three four five six seven eight nine ten"),
                        flex("Song • Nobody • 3:00")
                    ],
                    "navigationEndpoint": { "watchEndpoint": { "videoId": "loose" } }
                }
            },
            {
                "musicResponsiveListItemRenderer": {
                    "flexColumns": [
                        flex("Sabotage"),
                        flex("Song • one two three four five six • 3:00")
                    ],
                    "navigationEndpoint": { "watchEndpoint": { "videoId": "tight" } }
                }
            }
        ]);
        let (id, _) =
            lookup_from_search_payload(&loose_first, "sabotage", false, false).expect("ranked");
        assert_eq!(id, "tight");

        let card_hides_song = json!({
            "musicCardShelfRenderer": {
                "title": { "runs": [{ "text": "Beastie Boys Sabotage" }] },
                "subtitle": { "runs": [{ "text": "Video • SunnyMedowz • 3:12" }] },
                "navigationEndpoint": { "watchEndpoint": { "videoId": "fanVid" } },
                "contents": [{
                    "musicResponsiveListItemRenderer": {
                        "flexColumns": [
                            flex("Sabotage"),
                            flex("Song • Beastie Boys • 4:05")
                        ],
                        "navigationEndpoint": { "watchEndpoint": { "videoId": "official" } }
                    }
                }]
            }
        });
        let (id, _) =
            lookup_from_search_payload(&card_hides_song, "beastie boys sabotage", false, false)
                .expect("song inside the card");
        assert_eq!(id, "official");
    }

    #[test]
    fn search_trace_names_pick_and_skip() {
        let both = json!([
            {
                "musicResponsiveListItemRenderer": {
                    "flexColumns": [
                        flex("SunnyMedowz - Beastie Boys - SABOTAGE (Live, awesome!!)"),
                        flex("Video • SunnyMedowz • 3:12")
                    ],
                    "navigationEndpoint": { "watchEndpoint": { "videoId": "fanVid" } }
                }
            },
            {
                "musicResponsiveListItemRenderer": {
                    "flexColumns": [
                        flex("Sabotage"),
                        flex("Song • Beastie Boys • 4:05")
                    ],
                    "navigationEndpoint": { "watchEndpoint": { "videoId": "official" } }
                }
            }
        ]);
        let (hit, trace) = search_decision(&both, "beastie boys sabotage", false, false);
        let (id, _) = hit.expect("song");
        assert_eq!(id, "official");
        let (lookup_id, _) =
            lookup_from_search_payload(&both, "beastie boys sabotage", false, false)
                .expect("same pick");
        assert_eq!(lookup_id, id);
        assert_eq!(trace["pass"], "official");
        assert_eq!(trace["picked"], "official");
        assert_eq!(trace["allowOfficialVideo"], false);
        assert_eq!(trace["allowUserVideo"], false);
        assert_eq!(trace["capped"], false);
        let rows = trace["rows"].as_array().expect("rows");
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[0]["videoId"], "fanVid");
        assert_eq!(rows[0]["skip"], "not official");
        assert_eq!(rows[0]["officialWhy"], "not official");
        assert_eq!(rows[0]["picked"], false);
        assert!(rows[0]["score"].as_i64().is_some());
        assert_eq!(rows[1]["videoId"], "official");
        assert_eq!(rows[1]["picked"], true);
        assert_eq!(rows[1]["skip"], "");
        assert_eq!(rows[1]["officialWhy"], "byline song");
        assert!(rows[1]["titleHits"]
            .as_array()
            .unwrap()
            .iter()
            .any(|v| v == "sabotage"));
        assert!(rows[1]["artistHits"]
            .as_array()
            .unwrap()
            .iter()
            .any(|v| v == "beastie"));
        let score = rows[1]["score"].as_i64().unwrap();
        let parts = rows[1]["titleBonus"].as_i64().unwrap()
            + rows[1]["artistBonus"].as_i64().unwrap()
            + rows[1]["tokenBonus"].as_i64().unwrap()
            + rows[1]["exactBonus"].as_i64().unwrap()
            - rows[1]["extraPenalty"].as_i64().unwrap();
        assert_eq!(score, parts);
        assert_eq!(
            score,
            query_relevance_score("beastie boys sabotage", "Sabotage", "Beastie Boys").unwrap()
                as i64
        );
    }

    #[test]
    fn mixed_page_picks_aqua_over_dream() {
        let mixed = json!([
            {
                "musicResponsiveListItemRenderer": {
                    "flexColumns": [
                        flex("Barbie Girl"),
                        flex("Song • Aqua • 3:18")
                    ],
                    "navigationEndpoint": { "watchEndpoint": { "videoId": "za3gK5IqW1w" } }
                }
            },
            {
                "musicResponsiveListItemRenderer": {
                    "flexColumns": [
                        flex("Barbie Girl"),
                        flex("Song • Dream • 3:16")
                    ],
                    "navigationEndpoint": { "watchEndpoint": { "videoId": "FmTXdiRdZBg" } }
                }
            },
            {
                "musicResponsiveListItemRenderer": {
                    "flexColumns": [
                        flex("Barbie Girl"),
                        flex("Video • Pizza Music • 3:15")
                    ],
                    "navigationEndpoint": { "watchEndpoint": { "videoId": "AWFQx0gGXjs" } }
                }
            }
        ]);
        let (hit, trace) = search_decision(&mixed, "barbie girl", false, false);
        let (id, lookup) = hit.expect("catalog song");
        assert_eq!(id, "za3gK5IqW1w");
        assert_eq!(lookup.artist, "Aqua");
        assert_eq!(trace["step"], "mixed");
        assert_eq!(trace["pass"], "official");
        let rows = trace["rows"].as_array().expect("rows");
        assert_eq!(rows[0]["picked"], true);
        assert_eq!(rows[1]["videoId"], "FmTXdiRdZBg");
        assert_eq!(rows[1]["picked"], false);
        assert_eq!(rows[2]["official"], false);
        assert_eq!(rows[2]["skip"], "not official");

        let video_only = json!([{
            "musicResponsiveListItemRenderer": {
                "flexColumns": [
                    flex("Barbie Girl"),
                    flex("Video • Pizza Music • 3:15")
                ],
                "overlay": play_button("AWFQx0gGXjs", "MUSIC_VIDEO_TYPE_UGC")
            }
        }]);
        assert!(search_decision(&video_only, "barbie girl", false, false)
            .0
            .is_none());
        let (id, _) = search_decision(&video_only, "barbie girl", false, true)
            .0
            .expect("upload");
        assert_eq!(id, "AWFQx0gGXjs");

        let omv_only = json!([{
            "musicResponsiveListItemRenderer": {
                "flexColumns": [
                    flex("Barbie Girl"),
                    flex("Video • Aqua • 3:18")
                ],
                "overlay": play_button("omv", "MUSIC_VIDEO_TYPE_OMV")
            }
        }]);
        assert!(search_decision(&omv_only, "barbie girl", false, false)
            .0
            .is_none());
        let (id, _) = search_decision(&omv_only, "barbie girl", true, false)
            .0
            .expect("official video");
        assert_eq!(id, "omv");

        let both_videos = json!([
            {
                "musicResponsiveListItemRenderer": {
                    "flexColumns": [
                        flex("Barbie Girl"),
                        flex("Video • Pizza Music • 3:15")
                    ],
                    "overlay": play_button("upload", "MUSIC_VIDEO_TYPE_UGC")
                }
            },
            {
                "musicResponsiveListItemRenderer": {
                    "flexColumns": [
                        flex("Barbie Girl"),
                        flex("Video • Aqua • 3:18")
                    ],
                    "overlay": play_button("officialVid", "MUSIC_VIDEO_TYPE_OMV")
                }
            }
        ]);
        let (id, _) = search_decision(&both_videos, "barbie girl", true, true)
            .0
            .expect("official video beats the upload");
        assert_eq!(id, "officialVid");
        assert!(
            search_decision(&both_videos, "barbie girl", false, true)
                .0
                .is_none(),
            "a matching official video blocks the upload"
        );

        let upload_past_other = json!([
            {
                "musicResponsiveListItemRenderer": {
                    "flexColumns": [
                        flex("Barbie Girl"),
                        flex("Video • Pizza Music • 3:15")
                    ],
                    "overlay": play_button("upload", "MUSIC_VIDEO_TYPE_UGC")
                }
            },
            {
                "musicResponsiveListItemRenderer": {
                    "flexColumns": [
                        flex("Never Gonna"),
                        flex("Video • Aqua • 3:18")
                    ],
                    "overlay": play_button("otherVid", "MUSIC_VIDEO_TYPE_OMV")
                }
            }
        ]);
        let (id, _) = search_decision(&upload_past_other, "barbie girl", false, true)
            .0
            .expect("upload when no official video matches");
        assert_eq!(id, "upload");

        let source = json!([{
            "musicResponsiveListItemRenderer": {
                "flexColumns": [
                    flex("Shape of You"),
                    flex("Song • Ed Sheeran • 3:53")
                ],
                "overlay": play_button("shape", "MUSIC_VIDEO_TYPE_OFFICIAL_SOURCE_MUSIC")
            }
        }]);
        let (id, lookup) = search_decision(&source, "ed sheeran shape of you", false, false)
            .0
            .expect("source");
        assert_eq!(id, "shape");
        assert_eq!(lookup.artist, "Ed Sheeran");
    }

    #[test]
    fn karaoke_does_not_beat_the_song() {
        let page = json!([
            {
                "musicResponsiveListItemRenderer": {
                    "flexColumns": [
                        flex("Housewife (Originally Performed by Tate McRae) (Karaoke Version)"),
                        flex("Song • karaoke SESH • 3:12")
                    ],
                    "navigationEndpoint": { "watchEndpoint": { "videoId": "karaoke" } }
                }
            },
            {
                "musicResponsiveListItemRenderer": {
                    "flexColumns": [
                        flex("Housewife"),
                        flex("Song • Tate McRae")
                    ],
                    "navigationEndpoint": { "watchEndpoint": { "videoId": "real" } }
                }
            }
        ]);
        let (hit, trace) = search_decision(&page, "tate mcrae housewife", false, false);
        let (id, lookup) = hit.expect("real song");
        assert_eq!(id, "real");
        assert_eq!(lookup.artist, "Tate McRae");
        let rows = trace["rows"].as_array().expect("rows");
        assert_eq!(rows[0]["skip"], "not the song");
        assert_eq!(rows[1]["duration"], 0);
        assert_eq!(rows[1]["picked"], true);

        let karaoke_only = json!([page[0].clone()]);
        assert!(
            search_decision(&karaoke_only, "tate mcrae housewife", false, false)
                .0
                .is_none()
        );
    }

    #[test]
    fn cover_me_keeps_the_real_title() {
        assert!(is_this_song("cover me", "Cover Me", "Bruce Springsteen"));
        assert!(!is_this_song(
            "tate mcrae housewife",
            "Housewife (Karaoke Version)",
            "karaoke SESH"
        ));
        assert!(!is_this_song(
            "cover me",
            "Cover Me (Karaoke Version)",
            "karaoke SESH"
        ));
    }

    #[test]
    fn feat_credit_in_the_title_is_not_the_artist() {
        let page = json!([
            {
                "musicResponsiveListItemRenderer": {
                    "flexColumns": [
                        flex("Wonderful Christmastime (feat. Paul McCartney)"),
                        flex("Song • Straight No Chaser • 3:40")
                    ],
                    "navigationEndpoint": { "watchEndpoint": { "videoId": "cover" } }
                }
            },
            {
                "musicResponsiveListItemRenderer": {
                    "flexColumns": [
                        flex("Wonderful Christmastime (Full Length Version / Remastered 2011)"),
                        flex("Song • Paul McCartney")
                    ],
                    "navigationEndpoint": { "watchEndpoint": { "videoId": "real" } }
                }
            }
        ]);
        let (id, lookup) = search_decision(
            &page,
            "paul mccartney wonderful christmastime",
            false,
            false,
        )
        .0
        .expect("real song");
        assert_eq!(id, "real");
        assert_eq!(lookup.artist, "Paul McCartney");
    }

    #[test]
    fn named_artist_beats_the_same_title() {
        let page = json!([
            {
                "musicResponsiveListItemRenderer": {
                    "flexColumns": [
                        flex("Barbie Girl"),
                        flex("Song • Dream • 3:16")
                    ],
                    "navigationEndpoint": { "watchEndpoint": { "videoId": "FmTXdiRdZBg" } }
                }
            },
            {
                "musicResponsiveListItemRenderer": {
                    "flexColumns": [
                        flex("Barbie Girl"),
                        flex("Song • Aqua • 3:18")
                    ],
                    "navigationEndpoint": { "watchEndpoint": { "videoId": "za3gK5IqW1w" } }
                }
            }
        ]);
        let (id, _) = search_decision(&page, "aqua barbie girl", false, false)
            .0
            .expect("aqua");
        assert_eq!(id, "za3gK5IqW1w");
    }

    #[test]
    fn headliner_stays_in_the_artist_field() {
        let stuffed = json!([
            {
                "musicResponsiveListItemRenderer": {
                    "flexColumns": [
                        flex("Golden Huntr"),
                        flex("Song • AYA MUSIC • 3:10")
                    ],
                    "navigationEndpoint": { "watchEndpoint": { "videoId": "fan" } }
                }
            },
            {
                "musicResponsiveListItemRenderer": {
                    "flexColumns": [
                        flex("Golden"),
                        flex("Song • HUNTR/X • 3:12")
                    ],
                    "navigationEndpoint": { "watchEndpoint": { "videoId": "real" } }
                }
            }
        ]);
        let (hit, trace) = search_decision(&stuffed, "huntr golden", false, false);
        let (id, lookup) = hit.expect("huntr");
        assert_eq!(id, "real");
        assert_eq!(lookup.artist, "HUNTR/X");
        assert_eq!(trace["rows"][0]["skip"], "not the artist");

        let swapped = json!([
            {
                "musicResponsiveListItemRenderer": {
                    "flexColumns": [
                        flex("Olivia Rodrigo"),
                        flex("Song • maggots for brains • 2:40")
                    ],
                    "navigationEndpoint": { "watchEndpoint": { "videoId": "swap" } }
                }
            },
            {
                "musicResponsiveListItemRenderer": {
                    "flexColumns": [
                        flex("Maggots For Brains"),
                        flex("Song • Olivia Rodrigo • 2:41")
                    ],
                    "navigationEndpoint": { "watchEndpoint": { "videoId": "real" } }
                }
            }
        ]);
        let (id, _) = search_decision(&swapped, "olivia rodrigo maggots for brains", false, false)
            .0
            .expect("olivia");
        assert_eq!(id, "real");
    }

    #[test]
    fn live_version_ranks_below_the_studio_cut() {
        let page = json!([
            {
                "musicResponsiveListItemRenderer": {
                    "flexColumns": [
                        flex("Everlong (Live at Wembley)"),
                        flex("Song • Foo Fighters • 5:10")
                    ],
                    "navigationEndpoint": { "watchEndpoint": { "videoId": "live" } }
                }
            },
            {
                "musicResponsiveListItemRenderer": {
                    "flexColumns": [
                        flex("Everlong"),
                        flex("Song • Foo Fighters • 4:10")
                    ],
                    "navigationEndpoint": { "watchEndpoint": { "videoId": "studio" } }
                }
            }
        ]);
        let (hit, trace) = search_decision(&page, "everlong", false, false);
        let (id, _) = hit.expect("studio");
        assert_eq!(id, "studio");
        assert_eq!(trace["rows"][0]["skip"], "live");

        let only_live = json!([page[0].clone()]);
        let (id, _) = search_decision(&only_live, "everlong", false, false)
            .0
            .expect("live still plays");
        assert_eq!(id, "live");

        let band = json!([{
            "musicResponsiveListItemRenderer": {
                "flexColumns": [
                    flex("Lightning Crashes"),
                    flex("Song • Live • 4:52")
                ],
                "navigationEndpoint": { "watchEndpoint": { "videoId": "band" } }
            }
        }]);
        let (id, lookup) = search_decision(&band, "lightning crashes", false, false)
            .0
            .expect("band");
        assert_eq!(id, "band");
        assert_eq!(lookup.artist, "Live");
    }

    #[test]
    fn more_plays_beats_the_short_name() {
        let page = json!([
            {
                "musicResponsiveListItemRenderer": {
                    "flexColumns": [
                        flex("Housewife"),
                        flex("Song • X • 2K plays • 3:10")
                    ],
                    "navigationEndpoint": { "watchEndpoint": { "videoId": "cover" } }
                }
            },
            {
                "musicResponsiveListItemRenderer": {
                    "flexColumns": [
                        flex("Housewife"),
                        flex("Song • Tate McRae • 80M plays • 3:12")
                    ],
                    "navigationEndpoint": { "watchEndpoint": { "videoId": "real" } }
                }
            }
        ]);
        let (id, lookup) = search_decision(&page, "housewife", false, false)
            .0
            .expect("tate");
        assert_eq!(id, "real");
        assert_eq!(lookup.artist, "Tate McRae");
    }

    #[test]
    fn length_beats_a_play_count_with_no_length() {
        // The real row is a card with a length and no count. The short name has plays.
        let page = json!([
            {
                "musicResponsiveListItemRenderer": {
                    "flexColumns": [
                        flex("Housewife"),
                        flex("Song • X • 12M plays")
                    ],
                    "navigationEndpoint": { "watchEndpoint": { "videoId": "cover" } }
                }
            },
            {
                "musicCardShelfRenderer": {
                    "title": { "runs": [{ "text": "Housewife" }] },
                    "subtitle": { "runs": [{ "text": "Song • Tate McRae • 3:29" }] },
                    "navigationEndpoint": { "watchEndpoint": { "videoId": "real" } }
                }
            }
        ]);
        let (hit, trace) = search_decision(&page, "housewife", false, false);
        let (id, _) = hit.expect("tate");
        assert_eq!(id, "real");
        let rows = trace["rows"].as_array().expect("rows");
        assert_eq!(rows[0]["plays"], 12_000_000);
        assert_eq!(rows[0]["skip"], "no duration");
        assert_eq!(rows[1]["plays"], 0);
    }

    #[test]
    fn nested_song_plays_stay_on_that_row() {
        let page = json!({
            "musicCardShelfRenderer": {
                "title": { "runs": [{ "text": "Housewife" }] },
                "subtitle": { "runs": [{ "text": "Song • X • 2K plays" }] },
                "navigationEndpoint": { "watchEndpoint": { "videoId": "cover" } },
                "contents": [{
                    "musicResponsiveListItemRenderer": {
                        "flexColumns": [
                            flex("Housewife"),
                            flex("Song • Tate McRae • 80M plays • 3:12")
                        ],
                        "navigationEndpoint": { "watchEndpoint": { "videoId": "real" } }
                    }
                }]
            }
        });
        let (hit, trace) = search_decision(&page, "housewife", false, false);
        let (id, _) = hit.expect("tate");
        assert_eq!(id, "real");
        let rows = trace["rows"].as_array().expect("rows");
        assert_eq!(rows[0]["videoId"], "cover");
        assert_eq!(rows[0]["plays"], 2_000);
        assert_eq!(rows[1]["plays"], 80_000_000);
    }

    #[test]
    fn play_count_is_not_an_artist_name() {
        let page = json!([{
            "musicResponsiveListItemRenderer": {
                "flexColumns": [
                    flex("Housewife"),
                    flex("Song • The Play • 12K plays • 3:10")
                ],
                "navigationEndpoint": { "watchEndpoint": { "videoId": "band" } }
            }
        }]);
        let (id, lookup) = search_decision(&page, "the play housewife", false, false)
            .0
            .expect("band");
        assert_eq!(id, "band");
        assert_eq!(lookup.artist, "The Play");
    }

    fn song_row(id: &str, title: &str, artist: &str) -> Value {
        let byline = format!("Song • {artist} • 3:24");
        json!({
            "musicResponsiveListItemRenderer": {
                "flexColumns": [
                    flex(title),
                    flex(&byline)
                ],
                "navigationEndpoint": { "watchEndpoint": { "videoId": id } }
            }
        })
    }

    #[test]
    fn stuffed_title_loses_once_the_catalog_artist_is_on_the_next_page() {
        let blanks = song_row("blanks", "Believer - Imagine Dragons", "Blanks");
        let real = song_row("real", "Believer", "Imagine Dragons");
        let query = "imagine dragons believer";
        let (only, _) = search_decision(&json!([blanks.clone()]), query, false, false);
        let (id, lookup) = only.expect("blanks");
        assert_eq!(id, "blanks");
        assert_eq!(lookup.artist, "Blanks");
        assert!(needs_another_page(query, &json!([blanks.clone()])));
        assert!(continuation_token(&json!([blanks.clone()])).is_none());

        let (hit, _) =
            search_decision_pages(&[&json!([blanks]), &json!([real])], query, false, false);
        let (id, lookup) = hit.expect("dragons");
        assert_eq!(id, "real");
        assert_eq!(lookup.artist, "Imagine Dragons");
        assert!(!needs_another_page(
            query,
            &json!([song_row("real", "Believer", "Imagine Dragons")])
        ));
    }

    #[test]
    fn soundtrack_subtitle_is_still_the_song() {
        let soundtrack = song_row(
            "vegas",
            "Vegas (From the Original Motion Picture Soundtrack ELVIS)",
            "Doja Cat",
        );
        let page = json!([
            soundtrack.clone(),
            song_row("other", "Agora Hills", "Doja Cat"),
            song_row("tango", "I Ain't Worried (Tango 32)", "DJ Zavodnov"),
            song_row("real", "I Ain't Worried", "OneRepublic"),
        ]);
        let (id, lookup) = search_decision(&page, "doja cat vegas", false, false)
            .0
            .expect("vegas");
        assert_eq!(id, "vegas");
        assert_eq!(lookup.artist, "Doja Cat");
        assert!(!needs_another_page("doja cat vegas", &json!([soundtrack])));

        let (id, lookup) = search_decision(&page, "onerepublic i ain't worried", false, false)
            .0
            .expect("one republic");
        assert_eq!(id, "real");
        assert_eq!(lookup.artist, "OneRepublic");
        let tango_only = json!([song_row(
            "tango",
            "I Ain't Worried (Tango 32)",
            "DJ Zavodnov"
        )]);
        assert!(
            search_decision(&tango_only, "onerepublic i ain't worried", false, false)
                .0
                .is_none()
        );
    }

    #[test]
    fn title_only_hit_does_not_ask_for_another_page() {
        let aqua = song_row("za3gK5IqW1w", "Barbie Girl", "Aqua");
        assert!(!needs_another_page("barbie girl", &json!([aqua])));
        // Extra title words are not this song, so the empty song pass asks for page 2.
        let rick = song_row("lYBUbBu4W08", "Never Gonna Give You Up", "Rick Astley");
        assert!(needs_another_page("never gonna", &json!([rick])));
    }

    #[test]
    fn continuation_token_is_the_next_page_not_the_library_reload() {
        let page = json!({
            "reloadContinuationData": { "continuation": "library" },
            "shelf": { "nextContinuationData": { "continuation": "page-2" } }
        });
        assert_eq!(continuation_token(&page).as_deref(), Some("page-2"));
        let library_only = json!({
            "reloadContinuationData": { "continuation": "library" }
        });
        assert!(continuation_token(&library_only).is_none());
        let command = json!({
            "continuationCommand": { "token": "page-2", "request": "CONTINUATION_REQUEST_TYPE_SEARCH" }
        });
        assert_eq!(continuation_token(&command).as_deref(), Some("page-2"));
        // `a` sorts before `shelf`. The command token must not beat the next page.
        let both = json!({
            "a": { "continuationCommand": { "token": "decoy" } },
            "shelf": { "nextContinuationData": { "continuation": "  page-2  " } }
        });
        assert_eq!(continuation_token(&both).as_deref(), Some("page-2"));
        assert!(continuation_token(&json!({
            "nextContinuationData": { "continuation": "   " }
        }))
        .is_none());
        // A chip or library command is not page 2.
        let chip = json!({
            "continuationCommand": { "token": "chip", "request": "CONTINUATION_REQUEST_TYPE_BROWSE" }
        });
        assert!(continuation_token(&chip).is_none());
        let untyped = json!({
            "continuationCommand": { "token": "chip" }
        });
        assert!(continuation_token(&untyped).is_none());
        let shelf = json!({
            "musicShelfRenderer": {
                "continuations": [{
                    "continuationCommand": { "token": "page-2" }
                }]
            }
        });
        assert_eq!(continuation_token(&shelf).as_deref(), Some("page-2"));
    }

    #[test]
    fn joined_pages_drop_a_repeated_video_id() {
        let first = song_row("real", "Believer", "Imagine Dragons");
        let again = song_row("real", "Believer", "Imagine Dragons");
        let (hit, trace) = search_decision_pages(
            &[&json!([first]), &json!([again])],
            "imagine dragons believer",
            false,
            false,
        );
        assert_eq!(hit.expect("song").0, "real");
        let rows = trace["rows"].as_array().expect("rows");
        assert_eq!(rows.len(), 1);
        let twice = json!([
            song_row("real", "Believer", "Imagine Dragons"),
            song_row("real", "Believer", "Imagine Dragons")
        ]);
        let (_, trace) = search_decision(&twice, "imagine dragons believer", false, false);
        assert_eq!(trace["rows"].as_array().expect("rows").len(), 2);
    }

    /// Unset or blank keeps `stored`. `0` and `1` override this run.
    fn hot100_flag(raw: Option<&str>, stored: bool) -> Result<bool, String> {
        match raw.map(str::trim).filter(|text| !text.is_empty()) {
            None => Ok(stored),
            Some("0") => Ok(false),
            Some("1") => Ok(true),
            Some(other) => Err(format!("hot100 flag must be 0 or 1, got {other}")),
        }
    }

    /// Unset or blank is one second. Anything else is a whole number of seconds.
    fn hot100_delay_secs(raw: Option<&str>) -> Result<u64, String> {
        match raw.map(str::trim).filter(|text| !text.is_empty()) {
            None => Ok(1),
            Some(text) => text.parse().map_err(|_| {
                format!("HOT100_DELAY_SECS must be a whole number of seconds, got {text}")
            }),
        }
    }

    /// A set env path, relative to the repo root unless it is already absolute.
    fn hot100_env_path(root: &std::path::Path, key: &str, default_rel: &str) -> std::path::PathBuf {
        match std::env::var(key) {
            Ok(value) if !value.trim().is_empty() => {
                let path = std::path::PathBuf::from(value.trim());
                if path.is_absolute() {
                    path
                } else {
                    root.join(path)
                }
            }
            _ => root.join(default_rel),
        }
    }

    #[test]
    fn hot100_flag_keeps_stored_unless_zero_or_one() {
        assert_eq!(hot100_flag(None, true).unwrap(), true);
        assert_eq!(hot100_flag(Some(""), true).unwrap(), true);
        assert_eq!(hot100_flag(Some("0"), true).unwrap(), false);
        assert_eq!(hot100_flag(Some("1"), false).unwrap(), true);
        assert!(hot100_flag(Some("yes"), false).is_err());
    }

    /// Benchmark. Not part of `cargo test`. Source note: `tests/hot100-monthly.md`.
    /// One Billboard Hot 100 per month, January 2017 through December 2026.
    /// Duplicate headliner and title rows are removed. The earliest chart date stays.
    /// The list is `tests/hot100-monthly.jsonl` unless `HOT100_LIST` is set.
    /// Uses `typed_search` and `dev/jb2.sqlite`, the same session as `just run`.
    /// Run with `just hot100`. Stop that server first. `HOT100_OFFICIAL` and
    /// `HOT100_USER` are `0` or `1`. Unset keeps the sqlite flags.
    /// Results append to `target/hot100-10y-results.jsonl` unless `HOT100_RESULTS`
    /// is set. A row already there is not searched again. A live search waits
    /// `HOT100_DELAY_SECS` (default 1) so a chart run does not trip YouTube's rate limit.
    /// A finished run prints the pass and miss counts. Misses stay in the results file.
    #[ignore = "live benchmark, 3870 YouTube searches"]
    #[test]
    fn hot100_mixed_search_picks_the_chart_artist() {
        use std::io::Write;

        fn result_slot(kind: &str) -> usize {
            match kind {
                "pass" => 0,
                "picked" => 1,
                "none" => 2,
                "fail" => 3,
                other => panic!("bad result {other}"),
            }
        }

        fn tally(
            by_year: &mut std::collections::BTreeMap<String, [u32; 4]>,
            year: &str,
            kind: &str,
        ) {
            by_year.entry(year.to_string()).or_default()[result_slot(kind)] += 1;
        }

        fn totals(by_year: &std::collections::BTreeMap<String, [u32; 4]>) -> [u32; 4] {
            let mut total = [0u32; 4];
            for row in by_year.values() {
                for (i, n) in row.iter().enumerate() {
                    total[i] += n;
                }
            }
            total
        }

        fn report(by_year: &std::collections::BTreeMap<String, [u32; 4]>, results: &str) -> String {
            let total = totals(by_year);
            let mut lines = vec![format!(
                "{} songs: {} passed, {} wrong artist, {} no catalog song, {} search failed",
                total.iter().sum::<u32>(),
                total[0],
                total[1],
                total[2],
                total[3]
            )];
            for (year, row) in by_year {
                lines.push(format!(
                    "{year}: {} passed, {} wrong artist, {} no catalog song, {} search failed",
                    row[0], row[1], row[2], row[3]
                ));
            }
            lines.push(format!("results: {results}"));
            lines.join("\n")
        }

        let root = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"));
        let list_is_default = std::env::var("HOT100_LIST")
            .ok()
            .map(|value| value.trim().is_empty())
            .unwrap_or(true);
        let list_path = hot100_env_path(&root, "HOT100_LIST", "tests/hot100-monthly.jsonl");
        let list = std::fs::read_to_string(&list_path)
            .unwrap_or_else(|err| panic!("{}: {err}", list_path.display()));
        let mut charts = Vec::new();
        for (n, line) in list.lines().enumerate() {
            if line.is_empty() {
                continue;
            }
            let row: Value = serde_json::from_str(line)
                .unwrap_or_else(|err| panic!("hot 100 line {}: {err}", n + 1));
            charts.push((
                row["date"].as_str().expect("date").to_string(),
                u8::try_from(row["rank"].as_u64().expect("rank")).expect("rank"),
                row["headliner"].as_str().expect("headliner").to_string(),
                row["title"].as_str().expect("title").to_string(),
            ));
        }
        if list_is_default {
            assert_eq!(charts.len(), 3_870, "one row per headliner and title");
        } else {
            assert!(!charts.is_empty(), "hot 100 list is empty");
        }

        let results_path =
            hot100_env_path(&root, "HOT100_RESULTS", "target/hot100-10y-results.jsonl");
        let results_label = results_path
            .strip_prefix(&root)
            .unwrap_or(results_path.as_path())
            .to_string_lossy()
            .replace('\\', "/");
        std::fs::create_dir_all(results_path.parent().expect("target")).expect("target");
        let mut saved: std::collections::HashMap<(String, u8), String> =
            std::collections::HashMap::new();
        if results_path.exists() {
            let prev = std::fs::read_to_string(&results_path).expect("read results");
            let mut keep = 0usize;
            let mut torn = false;
            for (n, line) in prev.split_inclusive('\n').enumerate() {
                let body = line.trim_end_matches(['\r', '\n']);
                if body.is_empty() {
                    keep += line.len();
                    continue;
                }
                match serde_json::from_str::<Value>(body) {
                    Ok(row) => {
                        let date = row["date"].as_str().expect("date").to_string();
                        let rank = u8::try_from(row["rank"].as_u64().expect("rank")).expect("rank");
                        let kind = row["result"].as_str().expect("result").to_string();
                        saved.insert((date, rank), kind);
                        keep += line.len();
                    }
                    // A killed run can leave a half line. Drop it and keep the rest.
                    Err(_) if !line.ends_with('\n') => {
                        torn = true;
                        break;
                    }
                    Err(err) => panic!("results line {}: {err}", n + 1),
                }
            }
            if torn {
                let file = std::fs::OpenOptions::new()
                    .write(true)
                    .open(&results_path)
                    .expect("truncate results");
                file.set_len(keep as u64).expect("truncate results");
            }
        }
        let mut out = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(&results_path)
            .expect("append results");

        // Same files as `just run`: dev/jb2.sqlite and dev/youtube.cookies.
        let store =
            crate::config::Store::new(root.join("dev").join("jb2.sqlite")).expect("dev/jb2.sqlite");
        let app = crate::server::App::new(store, root.join("webroot"));
        assert!(
            crate::ytplay::session::snapshot().signed_in,
            "dev/youtube.cookies is not a signed-in YouTube session"
        );
        let cfg = app.store.get().ok();
        let official_env = std::env::var("HOT100_OFFICIAL").ok();
        let user_env = std::env::var("HOT100_USER").ok();
        let delay_env = std::env::var("HOT100_DELAY_SECS").ok();
        let allow_official_video = hot100_flag(
            official_env.as_deref(),
            cfg.as_ref()
                .map(|cfg| cfg.allow_official_video)
                .unwrap_or(false),
        )
        .unwrap_or_else(|err| panic!("{err}"));
        let allow_user_video = hot100_flag(
            user_env.as_deref(),
            cfg.as_ref()
                .map(|cfg| cfg.allow_user_video)
                .unwrap_or(false),
        )
        .unwrap_or_else(|err| panic!("{err}"));
        let delay_secs =
            hot100_delay_secs(delay_env.as_deref()).unwrap_or_else(|err| panic!("{err}"));
        let mut by_year: std::collections::BTreeMap<String, [u32; 4]> =
            std::collections::BTreeMap::new();
        let mut last_year = String::new();
        for (n, (week, rank, headliner, title)) in charts.iter().enumerate() {
            let year = &week[..4];
            if year != last_year {
                eprintln!("year {year}");
                last_year = year.to_string();
            }
            let key = (week.clone(), *rank);
            let kind = if let Some(kind) = saved.get(&key) {
                kind.clone()
            } else {
                let query = format!("{headliner} {title}");
                let (kind, row) =
                    match app.typed_search(&query, allow_official_video, allow_user_video) {
                        Err(err) => {
                            eprintln!("{week} #{rank}. {query} — search failed: {err}");
                            let row = json!({
                                "date": week,
                                "rank": rank,
                                "headliner": headliner,
                                "title": title,
                                "result": "fail",
                                "error": err,
                            });
                            ("fail", row)
                        }
                        Ok((None, _)) => {
                            eprintln!("{week} #{rank}. {query} — no catalog song");
                            let row = json!({
                                "date": week,
                                "rank": rank,
                                "headliner": headliner,
                                "title": title,
                                "result": "none",
                            });
                            ("none", row)
                        }
                        Ok((Some((id, lookup)), trace)) => {
                            let artist_norm = normalize_match_text(&lookup.artist);
                            let artist_words: std::collections::HashSet<&str> =
                                artist_norm.split_whitespace().collect();
                            let wanted = significant_query_tokens(&normalize_match_text(headliner));
                            let catalog = trace["pass"] == "official";
                            let named = wanted
                                .iter()
                                .all(|word| artist_words.contains(word.as_str()));
                            if catalog && named {
                                let row = json!({
                                    "date": week,
                                    "rank": rank,
                                    "headliner": headliner,
                                    "title": title,
                                    "result": "pass",
                                });
                                ("pass", row)
                            } else {
                                eprintln!(
                                    "{week} #{rank}. {query} — picked {} / {} / {}",
                                    id, lookup.title, lookup.artist
                                );
                                let row = json!({
                                    "date": week,
                                    "rank": rank,
                                    "headliner": headliner,
                                    "title": title,
                                    "result": "picked",
                                    "videoId": id,
                                    "pickedTitle": lookup.title,
                                    "pickedArtist": lookup.artist,
                                });
                                ("picked", row)
                            }
                        }
                    };
                writeln!(out, "{row}").expect("write result");
                out.flush().expect("flush result");
                let owned = kind.to_string();
                saved.insert(key, owned.clone());
                if delay_secs > 0 {
                    std::thread::sleep(std::time::Duration::from_secs(delay_secs));
                }
                owned
            };
            tally(&mut by_year, year, &kind);
            if (n + 1) % 100 == 0 {
                let total = totals(&by_year);
                let miss = total[1] + total[2] + total[3];
                eprintln!(
                    "{}/{} {week} pass {} miss {miss}",
                    n + 1,
                    charts.len(),
                    total[0]
                );
            }
        }
        let summary = report(&by_year, &results_label);
        eprintln!("{summary}");
    }

    #[test]
    fn atv_wins_when_byline_says_video() {
        let payload = json!([
            {
                "musicCardShelfRenderer": {
                    "title": { "runs": [{ "text": "Sabotage (Official Music Video)" }] },
                    "subtitle": { "runs": [{ "text": "Video • Beastie Boys • 3:04" }] },
                    "onTap": { "watchEndpoint": watch_type("omv", "MUSIC_VIDEO_TYPE_OMV") }
                }
            },
            {
                "musicResponsiveListItemRenderer": {
                    "flexColumns": [
                        flex("SunnyMedowz - Beastie Boys - SABOTAGE (Live, awesome!!)"),
                        flex("Video • SunnyMedowz • 3:12")
                    ],
                    "overlay": play_button("fan", "MUSIC_VIDEO_TYPE_UGC")
                }
            },
            {
                "musicResponsiveListItemRenderer": {
                    "flexColumns": [
                        flex("Sabotage"),
                        flex("Video • Beastie Boys • 4:05")
                    ],
                    "overlay": play_button("B8CD2Rco8cQ", "MUSIC_VIDEO_TYPE_ATV")
                }
            }
        ]);
        let (id, lookup) =
            lookup_from_search_payload(&payload, "beastie boys sabotage", false, false)
                .expect("atv");
        assert_eq!(id, "B8CD2Rco8cQ");
        assert_eq!(lookup.title, "Sabotage");
        assert_eq!(lookup.artist, "Beastie Boys");

        let topic_only = json!([{
            "musicResponsiveListItemRenderer": {
                "flexColumns": [
                    flex("Sabotage"),
                    flex("Video • Beastie Boys - Topic • 4:05")
                ],
                "navigationEndpoint": { "watchEndpoint": { "videoId": "topic" } }
            }
        }]);
        let (id, _) =
            lookup_from_search_payload(&topic_only, "beastie boys sabotage", false, false)
                .expect("topic");
        assert_eq!(id, "topic");
    }

    #[test]
    fn card_type_ignores_nested_upload() {
        // `menu` and `contents` sort before `onTap`. Their type must not win.
        let payload = json!({
            "musicCardShelfRenderer": {
                "title": { "runs": [{ "text": "Everlong" }] },
                "subtitle": { "runs": [{ "text": "Song • Foo Fighters • 4:11" }] },
                "onTap": { "watchEndpoint": watch_type("studio", "MUSIC_VIDEO_TYPE_ATV") },
                "menu": {
                    "menuRenderer": {
                        "items": [{
                            "menuNavigationItemRenderer": {
                                "navigationEndpoint": {
                                    "watchEndpoint": watch_type("other", "MUSIC_VIDEO_TYPE_UGC")
                                }
                            }
                        }]
                    }
                },
                "contents": [{
                    "musicResponsiveListItemRenderer": {
                        "flexColumns": [
                            flex("Everlong"),
                            flex("Video • First to Eleven • 3:00")
                        ],
                        "overlay": play_button("cover", "MUSIC_VIDEO_TYPE_UGC")
                    }
                }]
            }
        });
        let (id, lookup) =
            lookup_from_search_payload(&payload, "everlong", false, false).expect("studio");
        assert_eq!(id, "studio");
        assert_eq!(lookup.artist, "Foo Fighters");
    }

    #[test]
    fn timed_catalog_song_beats_shorter_cover() {
        // The cover's artist is one word, so it outscores Foo Fighters.
        // The catalog row is the one with a length. Play-count rows have none.
        let payload = json!([
            {
                "musicResponsiveListItemRenderer": {
                    "flexColumns": [
                        flex("Everlong"),
                        flex("Song • X")
                    ],
                    "overlay": play_button("cover", "MUSIC_VIDEO_TYPE_ATV")
                }
            },
            {
                "musicCardShelfRenderer": {
                    "title": { "runs": [{ "text": "Everlong" }] },
                    "subtitle": { "runs": [{ "text": "Song • Foo Fighters • 4:11" }] },
                    "onTap": { "watchEndpoint": watch_type("studio", "MUSIC_VIDEO_TYPE_ATV") }
                }
            }
        ]);
        let (id, _) =
            lookup_from_search_payload(&payload, "everlong", false, false).expect("studio");
        assert_eq!(id, "studio");
    }

    #[test]
    fn parse_playlist_from_queue_items_array() {
        let payload = json!({
            "items": [
                { "videoId": "q1", "title": "One", "artist": "A" },
                { "videoId": "q2", "title": "Two", "artist": "B" }
            ]
        });
        let lookup = parse_playlist_payload("PL1", &payload).expect("tracks");
        assert_eq!(
            lookup
                .tracks
                .iter()
                .map(|t| t.video_id.as_str())
                .collect::<Vec<_>>(),
            ["q1", "q2"]
        );
    }

    #[test]
    fn song_request_reply_includes_position_and_wait() {
        let queue = json!({
            "items": [
                { "videoId": "cur", "title": "Now", "artist": "A", "duration": "3:00" },
                { "videoId": "mid", "title": "Mid", "artist": "B", "duration": "2:00" },
                { "videoId": "new", "title": "Title", "artist": "Artist", "duration": "3:33" }
            ]
        });
        let song = json!({
            "videoId": "cur",
            "elapsedSeconds": 40,
            "songDuration": 180
        });
        let lookup = SongLookup {
            title: "Title".into(),
            artist: "Artist".into(),
            duration: 213,
        };
        let env = build_song_request_response("new", &queue, &lookup, Some(&song));
        assert_eq!(
            env.message.as_deref(),
            Some("Added to queue: Artist - Title. #3 in queue ~4:20 until play.")
        );
    }

    #[test]
    fn song_request_reply_when_added_track_is_already_current() {
        let queue = json!({
            "items": [
                { "videoId": "old", "title": "Old", "artist": "A", "duration": "3:00" },
                {
                    "videoId": "new",
                    "title": "Title",
                    "artist": "Artist",
                    "duration": "3:33",
                    "playlistPanelVideoRenderer": { "selected": true, "videoId": "new" }
                }
            ]
        });
        let song = json!({
            "videoId": "new",
            "elapsedSeconds": 1,
            "songDuration": 213
        });
        let lookup = SongLookup {
            title: "Title".into(),
            artist: "Artist".into(),
            duration: 213,
        };
        let env = build_song_request_response("new", &queue, &lookup, Some(&song));
        assert_eq!(
            env.message.as_deref(),
            Some("Added to queue: Artist - Title. #1 in queue ~0:00 until play.")
        );
    }

    #[test]
    fn song_request_reply_when_video_not_in_queue_snapshot() {
        let queue = json!({
            "items": [
                { "videoId": "cur", "title": "Now", "artist": "A", "duration": "3:00" },
                { "videoId": "mid", "title": "Mid", "artist": "B", "duration": "2:00" }
            ]
        });
        let song = json!({
            "videoId": "cur",
            "elapsedSeconds": 40,
            "songDuration": 180
        });
        let lookup = SongLookup {
            title: "Title".into(),
            artist: "Artist".into(),
            duration: 213,
        };
        let env = build_song_request_response("new", &queue, &lookup, Some(&song));
        assert_eq!(
            env.message.as_deref(),
            Some("Added to queue: Artist - Title. #3 in queue ~4:20 until play.")
        );
    }

    #[test]
    fn playback_idle_empty_queue() {
        let song = json!({"videoId": "cur", "title": "Now", "artist": "A", "songDuration": 180, "elapsedSeconds": 10});
        assert!(playback_idle(&song, &json!({"items": []})));
        assert!(playback_idle(&json!({}), &json!({})));
    }

    #[test]
    fn playback_idle_no_current() {
        let queue = json!({"items": [{"videoId": "a", "title": "A", "artist": "X"}]});
        assert!(playback_idle(&json!({}), &queue));
        assert!(playback_idle(
            &json!({"title": "Now", "artist": "A"}),
            &queue
        ));
    }

    #[test]
    fn playback_idle_finished_last_row() {
        let queue = json!({
            "items": [
                { "videoId": "old", "title": "Old", "artist": "A" },
                { "videoId": "cur", "title": "Now", "artist": "B" }
            ]
        });
        let done = json!({
            "videoId": "cur",
            "title": "Now",
            "artist": "B",
            "songDuration": 180,
            "elapsedSeconds": 180
        });
        assert!(playback_idle(&done, &queue));
    }

    #[test]
    fn playback_idle_mid_track_with_remaining_is_not_idle() {
        let queue = json!({
            "items": [
                { "videoId": "cur", "title": "Now", "artist": "A" },
                { "videoId": "next", "title": "Next", "artist": "B" }
            ]
        });
        let song = json!({
            "videoId": "cur",
            "title": "Now",
            "artist": "A",
            "songDuration": 180,
            "elapsedSeconds": 40
        });
        assert!(!playback_idle(&song, &queue));
        let last_only = json!({"items": [{"videoId": "cur", "title": "Now", "artist": "A"}]});
        assert!(!playback_idle(&song, &last_only));
    }

    #[test]
    fn playback_idle_missing_duration_is_not_idle() {
        let queue = json!({"items": [{"videoId": "cur", "title": "Now", "artist": "A"}]});
        let song = json!({
            "videoId": "cur",
            "title": "Now",
            "artist": "A",
            "elapsedSeconds": 0
        });
        assert!(!playback_idle(&song, &queue));
        assert!(song_clock_at_zero(&song));
    }

    #[test]
    fn playback_idle_paused_with_upcoming_is_idle() {
        let queue = json!({
            "items": [
                { "videoId": "cur", "title": "Now", "artist": "A" },
                { "videoId": "next", "title": "Next", "artist": "B" }
            ]
        });
        let song = json!({
            "videoId": "cur",
            "title": "Now",
            "artist": "A",
            "songDuration": 180,
            "elapsedSeconds": 40,
            "isPaused": true
        });
        assert!(playback_idle(&song, &queue));
    }

    #[test]
    fn playback_idle_yt_leftover_at_zero_needs_resample() {
        let queue = json!({
            "items": [
                { "videoId": "cur", "title": "Now", "artist": "A" },
                { "videoId": "next", "title": "Next", "artist": "B" }
            ]
        });
        let song = json!({
            "videoId": "cur",
            "title": "Now",
            "artist": "A",
            "songDuration": 166,
            "elapsedSeconds": 0,
            "isPaused": false
        });
        assert!(!playback_idle(&song, &queue));
        assert!(song_clock_at_zero(&song));
    }
}
