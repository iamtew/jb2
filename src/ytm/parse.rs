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
    /// Catalog audio (`MUSIC_VIDEO_TYPE_ATV`), not a music video or upload.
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

/// Live search rows carry `musicVideoType`. ATV is the song. There is no Songs shelf
/// in that response, and the artist is not suffixed with ` - Topic`.
/// A row with no type still trusts Song/Single/EP, or a channel ending in ` - Topic`.
fn catalog_audio(renderer: &Value, byline: &str) -> bool {
    match music_video_type(renderer).as_str() {
        "MUSIC_VIDEO_TYPE_ATV" => true,
        "" => official_song_byline(byline) || topic_channel(byline),
        _ => topic_channel(byline),
    }
}

fn topic_channel(byline: &str) -> bool {
    byline.split('•').any(|part| {
        part.trim()
            .to_ascii_lowercase()
            .ends_with(" - topic")
    })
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

pub fn lookup_from_search_payload(
    payload: &Value,
    query: &str,
    allow_videos: bool,
) -> Result<(String, SongLookup), String> {
    search_decision(payload, query, allow_videos).0.ok_or_else(|| {
        format!("no close enough match on YouTube Music for \"{query}\"")
    })
}

/// Same pick as [`lookup_from_search_payload`], plus the rows and score parts behind it.
/// Catalog rows are scored first. Videos run only when that pass is empty and `allow_videos` is on.
pub fn search_decision(
    payload: &Value,
    query: &str,
    allow_videos: bool,
) -> (Option<(String, SongLookup)>, Value) {
    let (rows, capped) = collect_search_rows(payload, 40);
    let official = score_pass(&rows, query, true);
    let video = if official.hit.is_none() && allow_videos {
        Some(score_pass(&rows, query, false))
    } else {
        None
    };
    let chosen = official
        .hit
        .as_ref()
        .filter(|entry| !entry.video_id.is_empty())
        .map(|entry| ("official", entry))
        .or_else(|| {
            video
                .as_ref()
                .and_then(|pass| pass.hit.as_ref())
                .filter(|entry| !entry.video_id.is_empty())
                .map(|entry| ("video", entry))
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
        "video" => video.as_ref().and_then(|pass| pass.best_idx),
        _ => None,
    };
    let mut traced = Vec::with_capacity(rows.len());
    for (i, row) in rows.iter().enumerate() {
        let parts = score_query(query, &row.entry.title, &row.entry.artist);
        let picked_row = winner_idx == Some(i);
        let skip = row_skip(
            i,
            row.entry.official,
            &parts,
            pass_name,
            &official,
            video.as_ref(),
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
            "skip": if picked_row { "" } else { skip.as_str() },
            "picked": picked_row,
        }));
    }
    let trace = json!({
        "query": query,
        "allowVideos": allow_videos,
        "pass": pass_name,
        "picked": picked,
        "capped": capped,
        "rows": traced,
        "step": "mixed",
    });
    (hit, trace)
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
}

fn score_pass(rows: &[SearchRow], query: &str, official_only: bool) -> Pass {
    let mut matched = Vec::new();
    let mut has_duration = false;
    for (i, row) in rows.iter().enumerate() {
        if row.entry.official != official_only {
            continue;
        }
        if let Some(score) = query_relevance_score(query, &row.entry.title, &row.entry.artist) {
            matched.push((i, score));
            if row.entry.duration_seconds > 0 {
                has_duration = true;
            }
        }
    }
    if matched.is_empty() {
        return Pass {
            hit: None,
            best_idx: None,
            best_score: i32::MIN,
            no_duration: Vec::new(),
        };
    }
    let mut best_idx = None;
    let mut best_score = i32::MIN;
    let mut no_duration = Vec::new();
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
    }
}

fn row_skip(
    index: usize,
    official_row: bool,
    parts: &ScoreParts,
    pass_name: &str,
    official: &Pass,
    video: Option<&Pass>,
) -> String {
    // Videos stay out unless the official pass missed and the fallback is on.
    let mine = if official_row {
        official
    } else if let Some(pass) = video {
        pass
    } else {
        return "not official".into();
    };
    if parts.score.is_none() {
        return unscored_skip(parts);
    }
    if mine.no_duration.contains(&index) {
        return "no duration".into();
    }
    let won = (official_row && pass_name == "official") || (!official_row && pass_name == "video");
    if !won {
        return if official_row {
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

fn normalize_match_text(value: &str) -> String {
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
    if candidate.to_ascii_lowercase().contains(" view") {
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
            if let Some(nested) = map.get("playNavigationEndpoint") {
                let id = extract_video_id_deep(nested, depth + 1);
                if !id.is_empty() {
                    return id;
                }
            }
            for nested in map.values() {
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
    };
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
    let entries = collect_queue_entries_for_command(payload);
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
        assert!(
            query_relevance_score(
                "lok hur manga grisar ar vi nu",
                "Hur många grisar är vi nu",
                "LOK",
            )
            .is_some()
        );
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
        let official = query_relevance_score(
            "beastie boys sabotage",
            "Sabotage",
            "Beastie Boys",
        )
        .expect("official song");
        let upload = query_relevance_score(
            "beastie boys sabotage",
            "SunnyMedowz - Beastie Boys - SABOTAGE (Live, awesome!!)",
            "",
        )
        .expect("upload title");
        assert!(official > upload);
        // Both are negative. A floor at 1 would tie them and the earlier row would win.
        let tight = query_relevance_score(
            "sabotage",
            "Sabotage",
            "one two three four five six",
        )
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
            lookup_from_search_payload(&payload, "get lucky", false).expect("song");
        assert_eq!(
            lookup.artist,
            "Daft Punk, Pharrell Williams & Nile Rodgers"
        );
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
            lookup_from_search_payload(&payload, "everlong", false).expect("long");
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
        let miss = lookup_from_search_payload(&video_only, "beastie boys sabotage", false)
            .expect_err("video only");
        assert!(miss.contains("no close enough match"));
        let (picked, _) =
            lookup_from_search_payload(&video_only, "beastie boys sabotage", true).expect("video");
        assert_eq!(picked, "fanVid");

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
            lookup_from_search_payload(&both, "beastie boys sabotage", false).expect("song");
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
            lookup_from_search_payload(&loose_first, "sabotage", false).expect("ranked");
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
        let (id, _) = lookup_from_search_payload(&card_hides_song, "beastie boys sabotage", false)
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
        let (hit, trace) = search_decision(&both, "beastie boys sabotage", false);
        let (id, _) = hit.expect("song");
        assert_eq!(id, "official");
        let (lookup_id, _) =
            lookup_from_search_payload(&both, "beastie boys sabotage", false).expect("same pick");
        assert_eq!(lookup_id, id);
        assert_eq!(trace["pass"], "official");
        assert_eq!(trace["picked"], "official");
        assert_eq!(trace["allowVideos"], false);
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
        let (hit, trace) = search_decision(&mixed, "barbie girl", false);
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
                "navigationEndpoint": { "watchEndpoint": { "videoId": "AWFQx0gGXjs" } }
            }
        }]);
        assert!(search_decision(&video_only, "barbie girl", false).0.is_none());
        let (id, _) = search_decision(&video_only, "barbie girl", true).0.expect("video");
        assert_eq!(id, "AWFQx0gGXjs");
    }

    /// One full Billboard Hot 100 from each of October, November, and December 2026.
    /// Uses `typed_search` and `dev/jb2.sqlite`, the same session as `just run`.
    /// Not part of `cargo test`. Run with `--ignored`.
    #[ignore]
    #[test]
    fn hot100_mixed_search_picks_the_chart_artist() {
        // Last Saturday chart of each month. Headliner stops before a feature, a peer list, or an orchestra.
        let charts: &[(&str, &[(u8, &str, &str)])] = &[
            ("2026-10-31", &[
                (1, "Ella Langley", "Choosin' Texas"),
                (2, "Tate McRae", "Housewife"),
                (3, "Olivia Rodrigo", "Expectations"),
                (4, "Zach Bryan", "Lies"),
                (5, "Taylor Swift", "Patient Zero"),
                (6, "Stella Lefty", "Boston"),
                (7, "Morgan Wallen", "Been By Now"),
                (8, "Tame Impala", "Dracula"),
                (9, "ADELA", "Nicole Kidman"),
                (10, "Olivia Rodrigo", "Stupid Song"),
                (11, "Ariana Grande", "Hate That I Made You Love Me"),
                (12, "Karol G", "BbY WOW"),
                (13, "Dominic Fike", "Babydoll"),
                (14, "Bruno Mars", "I Just Might"),
                (15, "Zara Larsson", "Midnight Sun"),
                (16, "Ella Langley", "Loving Life Again"),
                (17, "Ella Langley", "Be Her"),
                (18, "Koe Wetzel", "Jaded"),
                (19, "Bruno Mars", "Risk It All"),
                (20, "Malcolm Todd", "Earrings"),
                (21, "Morgan Wallen", "Last Thing You Need"),
                (22, "Zach Bryan", "Lodi When"),
                (23, "Ella Langley", "I Can't Love You Anymore"),
                (24, "Drake", "Janice STFU"),
                (25, "ADELA", "Ain't In LA"),
                (26, "Olivia Rodrigo", "The Cure"),
                (27, "Olivia Rodrigo", "Drop Dead"),
                (28, "Ashe", "Stop The Wedding!"),
                (29, "Teddy Swims", "Mr. Know It All"),
                (30, "KATSEYE", "Animal"),
                (31, "Drake", "Solar Eclipse"),
                (32, "Tame Impala", "Loser"),
                (33, "Luke Combs", "Rethink Some Things"),
                (34, "Lil Baby", "Dead Fresh"),
                (35, "Zach Bryan", "Robot Killed The Working Man"),
                (36, "Noah Kahan", "Orbiter"),
                (37, "sombr", "My Body Isn't Ready"),
                (38, "Sienna Spiro", "Great Expectation"),
                (39, "Drake", "Quebec"),
                (40, "Ariana Grande", "Petal"),
                (41, "Zara Larsson", "Lush Life"),
                (42, "Steve Lacy", "Oh Yeah?"),
                (43, "Cody Johnson", "Take Me Back (Leave Me There)"),
                (44, "Jhene Aiko", "So Good"),
                (45, "Zach Bryan", "Plainsman"),
                (46, "Belly Gang Kushington", "WTF GOIN"),
                (47, "Drake", "Cold Shoulder"),
                (48, "Lainey Wilson", "Phone, Keys, Wallet"),
                (49, "Taylor Swift", "I Knew It, I Knew You"),
                (50, "Zach Bryan", "Backwards"),
                (51, "Zach Bryan", "You'll Get By"),
                (52, "Riley Green", "Think As You Drunk"),
                (53, "Zach Bryan", "Dog Days"),
                (54, "Alyssa Grace", "Bloodstream"),
                (55, "Stella Lefty", "Something To Lose"),
                (56, "Dexter", "Freakin' Out"),
                (57, "Cardi B", "AH HA"),
                (58, "Temper City", "Self Aware"),
                (59, "Corey Kent", "Empty Words"),
                (60, "Zach Bryan", "Is The Blue Tangled In You?"),
                (61, "Steve Lacy", "The Feeling"),
                (62, "Justice", "Flower In A Hurricane"),
                (63, "Steve Lacy", "Nothing"),
                (64, "Lauren Alaina", "All My Exes"),
                (65, "Luke Bryan", "Country And She Knows It"),
                (66, "Zach John King", "Get To Drinkin'"),
                (67, "Shaboozey", "Cowgirl"),
                (68, "Miranda Lambert", "Snakeskin Boots"),
                (69, "Audrey Hobert", "Sue Me"),
                (70, "Noah Kahan", "Draw You Out"),
                (71, "Shakira X Burna Boy", "Dai Dai (FIFA World Cup Official Song 2026)"),
                (72, "Jamie Miller", "Babydoll"),
                (73, "Harry Styles", "Coming Up Roses"),
                (74, "Zach Top", "South Of Sanity"),
                (75, "Hudson Westbrook", "Painted You Pretty"),
                (76, "BabyChiefDoit", "Ghetto Love Story"),
                (77, "Dan + Shay", "Say So"),
                (78, "Kacey Musgraves", "Mexico Honey"),
                (79, "John Morgan", "Kid Myself"),
                (80, "boa", "Duvet"),
                (81, "Dolly Babe", "Pink Blush"),
                (82, "Olivia Rodrigo", "Honeybee"),
                (83, "Beyonce", "Morning Dew (Donk)"),
                (84, "Taylor Swift", "Babylon"),
                (85, "Olivia Rodrigo", "Maggots For Brains"),
                (86, "comehelpglo", "onsra"),
                (87, "Jelly Roll", "Hands Up"),
                (88, "Karol G", "Ahi"),
                (89, "Riley Green", "My Way"),
                (90, "Drake", "Classic"),
                (91, "Taylor Swift", "Pink Clouding"),
                (92, "Bailey Zimmerman", "Chevy Silverado"),
                (93, "Gunna", "Pop It"),
                (94, "Blake Whiten", "Bet On That"),
                (95, "Drake", "I'm Spent"),
                (96, "Elevation Worship", "God I'm Just Grateful"),
                (97, "Cameron Whitcomb", "Kingdom Of Fear"),
                (98, "Thekidszn", "Impulsive"),
                (99, "Olivia Rodrigo", "Cigarette Smoke"),
                (100, "Megan Moroney", "Medicine"),
            ]),
            ("2026-11-28", &[
                (1, "Ella Langley", "Choosin' Texas"),
                (2, "Stella Lefty", "Boston"),
                (3, "Tame Impala", "Dracula"),
                (4, "Mariah Carey", "All I Want For Christmas Is You"),
                (5, "Wham!", "Last Christmas"),
                (6, "Tate McRae", "Housewife"),
                (7, "Olivia Rodrigo", "Stupid Song"),
                (8, "Karol G", "BbY WOW"),
                (9, "Bobby Helms", "Jingle Bell Rock"),
                (10, "ADELA", "Nicole Kidman"),
                (11, "Ashe", "Stop The Wedding!"),
                (12, "Taylor Swift", "Patient Zero"),
                (13, "Ariana Grande", "Hate That I Made You Love Me"),
                (14, "Brenda Lee", "Rockin' Around The Christmas Tree"),
                (15, "Koe Wetzel", "Jaded"),
                (16, "Dominic Fike", "Babydoll"),
                (17, "Morgan Wallen", "Last Thing You Need"),
                (18, "Morgan Wallen", "Been By Now"),
                (19, "Bruno Mars", "I Just Might"),
                (20, "Olivia Rodrigo", "Expectations"),
                (21, "Ella Langley", "Loving Life Again"),
                (22, "Ella Langley", "Be Her"),
                (23, "Ariana Grande", "Santa Tell Me"),
                (24, "Malcolm Todd", "Earrings"),
                (25, "Zach Bryan", "Lies"),
                (26, "sombr", "My Body Isn't Ready"),
                (27, "Andy Williams", "It's The Most Wonderful Time Of The Year"),
                (28, "Kelly Clarkson", "Underneath The Tree"),
                (29, "ADELA", "Ain't In LA"),
                (30, "Jamie Miller", "Babydoll"),
                (31, "Nat King Cole", "The Christmas Song (Merry Christmas To You)"),
                (32, "Dean Martin", "Let It Snow! Let It Snow! Let It Snow!"),
                (33, "The Ronettes", "Sleigh Ride"),
                (34, "Olivia Rodrigo", "The Cure"),
                (35, "Noah Kahan", "Orbiter"),
                (36, "Cody Johnson", "Take Me Back (Leave Me There)"),
                (37, "Ariana Grande", "Petal"),
                (38, "KATSEYE", "Animal"),
                (39, "Michael Buble", "It's Beginning To Look A Lot Like Christmas"),
                (40, "Darlene Love", "Christmas (Baby Please Come Home)"),
                (41, "Lil Baby", "Dead Fresh"),
                (42, "Jose Feliciano", "Feliz Navidad"),
                (43, "Tame Impala", "Loser"),
                (44, "Lainey Wilson", "Phone, Keys, Wallet"),
                (45, "Justice", "Flower In A Hurricane"),
                (46, "Luke Combs", "Rethink Some Things"),
                (47, "Burl Ives", "A Holly Jolly Christmas"),
                (48, "Belly Gang Kushington", "WTF GOIN"),
                (49, "Jhene Aiko", "So Good"),
                (50, "Zara Larsson", "Lush Life"),
                (51, "Don Toliver", "Party With The Boys"),
                (52, "Sienna Spiro", "Great Expectation"),
                (53, "Steve Lacy", "Nothing"),
                (54, "Zach John King", "Get To Drinkin'"),
                (55, "Corey Kent", "Empty Words"),
                (56, "Steve Lacy", "Oh Yeah?"),
                (57, "Riley Green", "Think As You Drunk"),
                (58, "Stella Lefty", "Something To Lose"),
                (59, "Temper City", "Self Aware"),
                (60, "Harry Styles", "Coming Up Roses"),
                (61, "Steve Lacy", "The Feeling"),
                (62, "Drake", "Cold Shoulder"),
                (63, "Drake", "Solar Eclipse"),
                (64, "Future", "Ya Hit"),
                (65, "Hudson Westbrook", "Painted You Pretty"),
                (66, "Alyssa Grace", "Bloodstream"),
                (67, "Dan + Shay", "Say So"),
                (68, "Shaboozey", "Cowgirl"),
                (69, "Dexter", "Freakin' Out"),
                (70, "Cardi B", "AH HA"),
                (71, "Noah Kahan", "Draw You Out"),
                (72, "Olivia Rodrigo", "Take Me Home (4 Christmas)"),
                (73, "Ella Langley", "Here Then We're Gone"),
                (74, "Miranda Lambert", "Snakeskin Boots"),
                (75, "Drake", "Quebec"),
                (76, "boa", "Duvet"),
                (77, "Jelly Roll", "Hands Up"),
                (78, "Olivia Rodrigo", "Cigarette Smoke"),
                (79, "Kameron Marlowe", "No Need For Leavin'"),
                (80, "Lil Baby", "From The Back"),
                (81, "Mack Geiger", "Pouring"),
                (82, "Mack Geiger", "String By"),
                (83, "Fuerza Regida", "Suzuki"),
                (84, "Dolly Babe", "Pink Blush"),
                (85, "Blake Whiten", "Bet On That"),
                (86, "Jason Aldean", "Anytime Soon"),
                (87, "Faouzia", "Unethical"),
                (88, "Latto", "Okayyy"),
                (89, "Greylan James", "Water At A Wedding"),
                (90, "ATEEZ", "UP"),
                (91, "Russell Dickerson", "Worth Your Wild"),
                (92, "BabyChiefDoit", "Ghetto Love Story"),
                (93, "comehelpglo", "onsra"),
                (94, "Megan Thee Stallion", "Thin Ice"),
                (95, "John Morgan", "Kid Myself"),
                (96, "Thekidszn", "Impulsive"),
                (97, "Megan Moroney", "Medicine"),
                (98, "Elevation Worship", "God I'm Just Grateful"),
                (99, "Bruno Mars", "Dance With Me"),
                (100, "Lil Baby", "Mr. Do Something"),
            ]),
            ("2026-12-19", &[
                (1, "Mariah Carey", "All I Want For Christmas Is You"),
                (2, "Wham!", "Last Christmas"),
                (3, "Bobby Helms", "Jingle Bell Rock"),
                (4, "Brenda Lee", "Rockin' Around The Christmas Tree"),
                (5, "Andy Williams", "It's The Most Wonderful Time Of The Year"),
                (6, "Ariana Grande", "Santa Tell Me"),
                (7, "Kelly Clarkson", "Underneath The Tree"),
                (8, "The Ronettes", "Sleigh Ride"),
                (9, "Nat King Cole", "The Christmas Song (Merry Christmas To You)"),
                (10, "Jose Feliciano", "Feliz Navidad"),
                (11, "Dean Martin", "Let It Snow! Let It Snow! Let It Snow!"),
                (12, "Burl Ives", "A Holly Jolly Christmas"),
                (13, "Darlene Love", "Christmas (Baby Please Come Home)"),
                (14, "Michael Buble", "It's Beginning To Look A Lot Like Christmas"),
                (15, "Don Toliver", "Vogue"),
                (16, "Frank Sinatra", "Jingle Bells"),
                (17, "Nat King Cole", "Deck The Halls"),
                (18, "Bing Crosby", "White Christmas"),
                (19, "Chuck Berry", "Run Rudolph Run"),
                (20, "Perry Como", "It's Beginning To Look A Lot Like Christmas"),
                (21, "Stella Lefty", "Boston"),
                (22, "Gene Autry", "Here Comes Santa Claus (Right Down Santa Claus Lane)"),
                (23, "Eartha Kitt", "Santa Baby"),
                (24, "Gene Autry", "Rudolph The Red-Nosed Reindeer"),
                (25, "Elvis Presley", "Blue Christmas"),
                (26, "Tate McRae", "Housewife"),
                (27, "Paul McCartney", "Wonderful Christmastime"),
                (28, "Kelly Clarkson", "Santa, Can't You Hear Me"),
                (29, "Olivia Rodrigo", "Stupid Song"),
                (30, "Vince Guaraldi Trio", "Christmastime Is Here"),
                (31, "ADELA", "Nicole Kidman"),
                (32, "John & Yoko", "Happy Xmas (War Is Over)"),
                (33, "Justin Bieber", "Mistletoe"),
                (34, "Ashe", "Stop The Wedding!"),
                (35, "Karol G", "BbY WOW"),
                (36, "Eagles", "Please Come Home For Christmas"),
                (37, "Justice", "Flower In A Hurricane"),
                (38, "Michael Buble", "Holly Jolly Christmas"),
                (39, "Morgan Wallen", "Last Thing You Need"),
                (40, "Don Toliver", "MSG"),
                (41, "Taylor Swift", "Patient Zero"),
                (42, "Sia", "Snowman"),
                (43, "The Beach Boys", "Little Saint Nick"),
                (44, "Thurl Ravenscroft", "You're A Mean One, Mr. Grinch"),
                (45, "Don Toliver", "Centerstage"),
                (46, "Andy Williams", "Happy Holiday / The Holiday Season"),
                (47, "Ed Sheeran", "Merry Christmas"),
                (48, "Koe Wetzel", "Jaded"),
                (49, "Darlene Love", "Winter Wonderland"),
                (50, "Donny Hathaway", "This Christmas"),
                (51, "Don Toliver", "$100,000,000"),
                (52, "Jamie Miller", "Babydoll"),
                (53, "Ella Langley", "Be Her"),
                (54, "Malcolm Todd", "Earrings"),
                (55, "ADELA", "Ain't In LA"),
                (56, "Olivia Rodrigo", "Expectations"),
                (57, "Don Toliver", "Party With The Boys"),
                (58, "Don Toliver", "2 Much $"),
                (59, "Don Toliver", "Donchella"),
                (60, "Don Toliver", "New Life"),
                (61, "Morgan Wallen", "Been By Now"),
                (62, "Noah Kahan", "Orbiter"),
                (63, "Don Toliver", "Creme Brulee"),
                (64, "Don Toliver", "Are You In Love?"),
                (65, "sombr", "My Body Isn't Ready"),
                (66, "Olivia Rodrigo", "Take Me Home (4 Christmas)"),
                (67, "Zach Bryan", "Lies"),
                (68, "Luke Combs", "Rethink Some Things"),
                (69, "Ariana Grande", "Petal"),
                (70, "Don Toliver", "Surreal"),
                (71, "Don Toliver", "War Hero"),
                (72, "KATSEYE", "Animal"),
                (73, "Don Toliver", "Company, Pt. 4"),
                (74, "Don Toliver", "Headache"),
                (75, "Don Toliver", "Leave This Moment"),
                (76, "Cody Johnson", "Take Me Back (Leave Me There)"),
                (77, "Corey Kent", "Empty Words"),
                (78, "Don Toliver", "Let's Get Back"),
                (79, "Sienna Spiro", "Great Expectation"),
                (80, "Jhene Aiko", "So Good"),
                (81, "Tame Impala", "Loser"),
                (82, "Steve Lacy", "Nothing"),
                (83, "Harry Styles", "Coming Up Roses"),
                (84, "Hudson Westbrook", "Painted You Pretty"),
                (85, "Travis Scott", "Burn This Shit Down"),
                (86, "Belly Gang Kushington", "WTF GOIN"),
                (87, "Noah Kahan", "Draw You Out"),
                (88, "Temper City", "Self Aware"),
                (89, "Stella Lefty", "Something To Lose"),
                (90, "Lainey Wilson", "Phone, Keys, Wallet"),
                (91, "Drake", "Cold Shoulder"),
                (92, "Alyssa Grace", "Bloodstream"),
                (93, "ENHYPEN", "I Want You"),
                (94, "Elton John", "Step Into Christmas"),
                (95, "Slayyyter", "Brand New Chanel$"),
                (96, "Drake", "Solar Eclipse"),
                (97, "Dan + Shay", "Say So"),
                (98, "Zach John King", "Get To Drinkin'"),
                (99, "Steve Lacy", "Oh Yeah?"),
                (100, "FINNEAS", "My Moon My Man"),
            ]),
        ];
        // Same files as `just run`: dev/jb2.sqlite and dev/youtube.cookies.
        let root = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"));
        let store = crate::config::Store::new(root.join("dev").join("jb2.sqlite"))
            .expect("dev/jb2.sqlite");
        let app = crate::server::App::new(store, root.join("webroot"));
        assert!(
            crate::ytplay::session::snapshot().signed_in,
            "dev/youtube.cookies is not a signed-in YouTube session"
        );
        let allow_videos = app
            .store
            .get()
            .map(|cfg| cfg.allow_videos)
            .unwrap_or(false);
        let mut misses = Vec::new();
        for (week, chart) in charts {
            for (rank, headliner, title) in *chart {
                let query = format!("{headliner} {title}");
                let (hit, trace) = match app.typed_search(&query, allow_videos) {
                    Ok(found) => found,
                    Err(err) => {
                        let line = format!("{week} #{rank}. {query} — search failed: {err}");
                        eprintln!("{line}");
                        misses.push(line);
                        continue;
                    }
                };
                let Some((id, lookup)) = hit else {
                    let line = format!("{week} #{rank}. {query} — no catalog song");
                    eprintln!("{line}");
                    misses.push(line);
                    continue;
                };
                let artist_norm = normalize_match_text(&lookup.artist);
                let artist_words: std::collections::HashSet<&str> =
                    artist_norm.split_whitespace().collect();
                let wanted = significant_query_tokens(&normalize_match_text(headliner));
                let catalog = trace["pass"] == "official";
                let named = wanted.iter().all(|word| artist_words.contains(word.as_str()));
                if catalog && named {
                    continue;
                }
                let line = format!(
                    "{week} #{rank}. {query} — picked {} / {} / {}",
                    id, lookup.title, lookup.artist
                );
                eprintln!("{line}");
                misses.push(line);
            }
        }
        assert!(
            misses.is_empty(),
            "{} Hot 100 misses:\n{}",
            misses.len(),
            misses.join("\n")
        );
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
            lookup_from_search_payload(&payload, "beastie boys sabotage", false).expect("atv");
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
            lookup_from_search_payload(&topic_only, "beastie boys sabotage", false).expect("topic");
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
            lookup_from_search_payload(&payload, "everlong", false).expect("studio");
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
        let (id, _) = lookup_from_search_payload(&payload, "everlong", false).expect("studio");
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
