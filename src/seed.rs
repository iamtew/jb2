use crate::ytmd;
use serde_json::Value;
use std::collections::{HashMap, HashSet};
use std::sync::Mutex;

pub struct State {
    inner: Mutex<Inner>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum RowKind {
    Request,
    Filler,
}

#[derive(Clone, PartialEq, Eq)]
struct Row {
    id: String,
    kind: RowKind,
}

struct Inner {
    active: bool,
    seed_ids: HashSet<String>,
    /// Upcoming order JB2 owns. Not rebuilt from pear's indexes.
    order: Vec<Row>,
    /// Request ids that have been the current track. They stay in Previous.
    played: HashSet<String>,
    /// Video ids that actually landed in the queue for each playlist.
    playlists: HashMap<String, Vec<String>>,
}

impl State {
    pub fn new() -> Self {
        Self {
            inner: Mutex::new(Inner {
                active: false,
                seed_ids: HashSet::new(),
                order: Vec::new(),
                played: HashSet::new(),
                playlists: HashMap::new(),
            }),
        }
    }

    pub fn register_enqueue(&self, playlist_id: &str, video_ids: &[String]) {
        let mut s = self.inner.lock().expect("seed");
        let playlist_key = normalize_id(playlist_id);
        for video_id in video_ids {
            let normalized = normalize_id(video_id);
            if normalized.is_empty() {
                continue;
            }
            if !playlist_key.is_empty() {
                let list = s.playlists.entry(playlist_key.clone()).or_default();
                if !list.contains(&normalized) {
                    list.push(normalized.clone());
                }
            }
            s.seed_ids.insert(normalized.clone());
            s.played.remove(&normalized);
            s.order.retain(|row| row.id != normalized);
            s.order.push(Row {
                id: normalized,
                kind: RowKind::Filler,
            });
        }
        if !s.seed_ids.is_empty() {
            s.active = true;
        }
    }

    pub fn append_request(&self, video_id: &str) {
        let mut s = self.inner.lock().expect("seed");
        let normalized = normalize_id(video_id);
        if normalized.is_empty() {
            return;
        }
        s.seed_ids.remove(&normalized);
        for list in s.playlists.values_mut() {
            list.retain(|id| id != &normalized);
        }
        s.playlists.retain(|_, list| !list.is_empty());
        s.played.remove(&normalized);
        // Requests sit in front of filler. A drag may have mixed them; a new request clumps again.
        let mut requests = Vec::new();
        let mut filler = Vec::new();
        for row in s.order.drain(..) {
            if row.id == normalized {
                continue;
            }
            match row.kind {
                RowKind::Request => requests.push(row),
                RowKind::Filler => filler.push(row),
            }
        }
        requests.push(Row {
            id: normalized,
            kind: RowKind::Request,
        });
        s.order = requests;
        s.order.append(&mut filler);
        s.active = true;
    }

    pub fn clear_upcoming(&self) {
        let mut s = self.inner.lock().expect("seed");
        s.order.clear();
        s.seed_ids.clear();
        s.playlists.clear();
        s.active = false;
    }

    /// Apply a Control Panel drag to the book. Indexes may be previous, current,
    /// or upcoming. `to` is the pre-removal index; `to == len` appends.
    /// The playing video stays the playhead. A request with no copy left below
    /// the playhead is parked, so a later reconcile does not lift it.
    pub fn reorder(
        &self,
        queue_payload: &Value,
        current_video_id: &str,
        from: i32,
        to: i32,
    ) -> bool {
        let mut s = self.inner.lock().expect("seed");
        let ids = ordered_queue_ids(queue_payload);
        let current = ytmd::resolve_current_queue_index(queue_payload, current_video_id);
        let Some(next) = splice_queue_ids(&ids, from, to) else {
            return false;
        };
        if current < 0 || (current as usize) >= ids.len() {
            return false;
        }
        let new_current = index_after_splice(from, to, current);
        if new_current < 0 || (new_current as usize) >= next.len() {
            return false;
        }
        let mut kinds: HashMap<String, RowKind> = HashMap::new();
        for row in &s.order {
            kinds.insert(row.id.clone(), row.kind);
        }
        for id in &s.played {
            kinds.entry(id.clone()).or_insert(RowKind::Request);
        }
        // Follow each row by its old index. The same video can sit in history
        // and in upcoming; the first copy is the wrong one to ask.
        let mut keep_playing: HashSet<String> = HashSet::new();
        let mut park: HashSet<String> = HashSet::new();
        for (old_index, id) in ids.iter().enumerate() {
            if id.is_empty() {
                continue;
            }
            let new_index = index_after_splice(from, to, old_index as i32);
            if new_index > new_current {
                keep_playing.insert(id.clone());
            } else if kinds.get(id) == Some(&RowKind::Request) {
                park.insert(id.clone());
            }
        }
        for id in &keep_playing {
            s.played.remove(id);
        }
        for id in &park {
            if !keep_playing.contains(id) {
                s.played.insert(id.clone());
            }
        }
        let upcoming = &next[(new_current as usize) + 1..];
        let mut order: Vec<Row> = Vec::new();
        for id in upcoming {
            if id.is_empty() || order.iter().any(|row| &row.id == id) {
                continue;
            }
            order.push(Row {
                id: id.clone(),
                kind: kinds.get(id).copied().unwrap_or(RowKind::Filler),
            });
        }
        s.order = order;
        s.active = !s.seed_ids.is_empty() || s.order.iter().any(|row| row.kind == RowKind::Request);
        true
    }

    pub fn snapshot(&self) -> (bool, usize, usize) {
        let s = self.inner.lock().expect("seed");
        (s.active, s.seed_ids.len(), s.playlists.len())
    }

    pub fn request_count(&self) -> usize {
        self.inner
            .lock()
            .expect("seed")
            .order
            .iter()
            .filter(|row| row.kind == RowKind::Request)
            .count()
    }

    pub fn is_active(&self) -> bool {
        self.inner.lock().expect("seed").active
    }

    pub fn video_id_set(&self) -> HashSet<String> {
        self.inner.lock().expect("seed").seed_ids.clone()
    }

    pub fn video_ids_for_playlist(&self, playlist_id: &str) -> HashSet<String> {
        let s = self.inner.lock().expect("seed");
        s.playlists
            .get(&normalize_id(playlist_id))
            .map(|ids| ids.iter().cloned().collect())
            .unwrap_or_default()
    }

    pub fn classify_video_id(&self, video_id: &str) -> &'static str {
        let s = self.inner.lock().expect("seed");
        let normalized = normalize_id(video_id);
        if normalized.is_empty() {
            return "unknown";
        }
        if s.played.contains(&normalized)
            || s.order
                .iter()
                .any(|row| row.id == normalized && row.kind == RowKind::Request)
        {
            return "request";
        }
        if s.seed_ids.contains(&normalized) {
            return "seed";
        }
        "other"
    }

    /// First row that is not where the book says it belongs: `(from, to)`.
    pub fn first_move(&self, queue_payload: &Value, current_video_id: &str) -> Option<(i32, i32)> {
        let s = self.inner.lock().expect("seed");
        let ids = ordered_queue_ids(queue_payload);
        let current = ytmd::resolve_current_queue_index(queue_payload, current_video_id);
        first_misplaced(&ids, current, &s.order)
    }

    pub fn sync_from_queue(&self, queue_payload: &Value, current_video_id: &str) {
        let mut s = self.inner.lock().expect("seed");
        sync_from_queue_locked(&mut s, queue_payload, current_video_id);
    }

    /// True only when both ids are known and different. An empty before-id is not a skip.
    pub fn playhead_moved(before: &str, current: &str) -> bool {
        let before = before.trim();
        !before.is_empty() && !current.trim().eq_ignore_ascii_case(before)
    }

    /// Next, previous, or play-from-row moved the playhead. Requests now at or
    /// before current were skipped; they stay in history instead of being lifted.
    pub fn note_passed(&self, queue_payload: &Value, current_video_id: &str) {
        let mut s = self.inner.lock().expect("seed");
        let ids = ordered_queue_ids(queue_payload);
        let current = ytmd::resolve_current_queue_index(queue_payload, current_video_id);
        if current < 0 {
            return;
        }
        for (index, id) in ids.iter().enumerate() {
            if index as i32 > current || id.is_empty() {
                continue;
            }
            let is_request = s.played.contains(id)
                || s.order
                    .iter()
                    .any(|row| &row.id == id && row.kind == RowKind::Request);
            if is_request {
                s.played.insert(id.clone());
            }
        }
    }
}

/// Upcoming order JB2 wants. Unplayed requests keep book order even if pear
/// parked them in history. Filler stays after them unless a drag mixed the book.
fn desired_upcoming(queue_ids: &[String], current_index: i32, order: &[Row]) -> Vec<String> {
    if current_index < 0 {
        return Vec::new();
    }
    let start = (current_index as usize).saturating_add(1);
    let upcoming = queue_ids.get(start..).unwrap_or(&[]);
    let mut desired = Vec::new();
    let mut used = HashSet::new();
    for row in order {
        if row.id.is_empty() || !used.insert(row.id.clone()) {
            continue;
        }
        let in_queue = queue_ids.iter().any(|id| id == &row.id);
        if !in_queue {
            continue;
        }
        if queue_ids.get(current_index as usize) == Some(&row.id)
            && !upcoming.iter().any(|id| id == &row.id)
        {
            continue;
        }
        let in_upcoming = upcoming.iter().any(|id| id == &row.id);
        if row.kind == RowKind::Filler && !in_upcoming {
            used.remove(&row.id);
            continue;
        }
        desired.push(row.id.clone());
    }
    for id in upcoming {
        if id.is_empty() || !used.insert(id.clone()) {
            continue;
        }
        desired.push(id.clone());
    }
    desired
}

fn first_misplaced(
    queue_ids: &[String],
    current_index: i32,
    order: &[Row],
) -> Option<(i32, i32)> {
    if current_index < 0 {
        return None;
    }
    let desired = desired_upcoming(queue_ids, current_index, order);
    let start = current_index + 1;
    for (offset, want) in desired.iter().enumerate() {
        if want.is_empty() {
            continue;
        }
        let to = start + offset as i32;
        if queue_ids.get(to as usize) == Some(want) {
            continue;
        }
        // Whole list: a request pear inserted at index 0 is still ours to move.
        let Some(from) = queue_ids
            .iter()
            .enumerate()
            .rposition(|(index, id)| id == want && index as i32 != to)
        else {
            continue;
        };
        let from = from as i32;
        if from == to {
            continue;
        }
        // YTMD splices the row out first. Moving it forward lands one slot early
        // unless the destination is the post-removal index.
        let to = if from < to { to - 1 } else { to };
        if from == to {
            continue;
        }
        return Some((from, to));
    }
    None
}

/// `wanted` ids that were absent from `before` and showed up in `live`.
pub fn ids_landed(before: &HashSet<String>, wanted: &[String], live: &[String]) -> Vec<String> {
    let have: HashSet<&str> = live.iter().map(String::as_str).collect();
    let mut out = Vec::new();
    for id in wanted {
        if before.contains(id) || !have.contains(id.as_str()) || out.iter().any(|seen| seen == id)
        {
            continue;
        }
        out.push(id.clone());
    }
    out
}

/// Highest queue index whose video id is in `targets` and not in `skip`.
pub fn highest_matching_index(
    queue_ids: &[String],
    targets: &HashSet<String>,
    skip: &HashSet<String>,
) -> Option<(i32, String)> {
    let mut best: Option<(i32, String)> = None;
    for (index, id) in queue_ids.iter().enumerate() {
        if id.is_empty() || skip.contains(id) || !targets.contains(id) {
            continue;
        }
        best = Some((index as i32, id.clone()));
    }
    best
}

/// `to` is the pre-removal index. `to == ids.len()` appends after the last row.
pub fn splice_queue_ids(ids: &[String], from: i32, to: i32) -> Option<Vec<String>> {
    if from == to || from < 0 || to < 0 {
        return None;
    }
    let from_u = from as usize;
    let to_u = to as usize;
    if from_u >= ids.len() || to_u > ids.len() {
        return None;
    }
    let mut next = ids.to_vec();
    let item = next.remove(from_u);
    let insert_at = if from < to { to_u - 1 } else { to_u };
    let insert_at = insert_at.min(next.len());
    next.insert(insert_at, item);
    Some(next)
}

/// Where `index` sits after pear removes `from` and inserts at the pre-removal `to`.
fn index_after_splice(from: i32, to: i32, index: i32) -> i32 {
    let insert_at = if from < to { to - 1 } else { to };
    if index == from {
        return insert_at;
    }
    let mut index = index;
    if from < index {
        index -= 1;
    }
    if insert_at <= index {
        index += 1;
    }
    index
}

/// First move that makes `live` match `want`. `to` is the post-removal index pear expects.
pub fn first_order_move(live: &[String], want: &[String]) -> Option<(i32, i32)> {
    if live.len() != want.len() {
        return None;
    }
    for (index, id) in want.iter().enumerate() {
        if live.get(index) == Some(id) {
            continue;
        }
        let from = live.iter().rposition(|seen| seen == id)? as i32;
        let to = index as i32;
        if from == to {
            continue;
        }
        let to = if from < to { to - 1 } else { to };
        if from == to {
            continue;
        }
        return Some((from, to));
    }
    None
}

pub fn ordered_queue_ids(payload: &Value) -> Vec<String> {
    let items = ytmd::queue_video_ids_by_index(payload);
    if items.is_empty() {
        return Vec::new();
    }
    let max = items.keys().copied().max().unwrap_or(-1);
    (0..=max)
        .map(|index| items.get(&index).cloned().unwrap_or_default())
        .collect()
}

fn sync_from_queue_locked(s: &mut Inner, queue_payload: &Value, current_video_id: &str) {
    let items = ytmd::queue_video_ids_by_index(queue_payload);
    // No usable video ids: keep the book. A bad read must not forget the queue JB2 owns.
    if items.is_empty() {
        if s.seed_ids.is_empty() && !s.order.iter().any(|row| row.kind == RowKind::Request) {
            s.active = false;
        }
        return;
    }
    let ids = ordered_queue_ids(queue_payload);
    let mut present = HashSet::new();
    for id in &ids {
        if !id.is_empty() {
            present.insert(id.clone());
        }
    }
    let current_index = ytmd::resolve_current_queue_index(queue_payload, current_video_id);
    let current_id = if current_index >= 0 {
        ids.get(current_index as usize).cloned().unwrap_or_default()
    } else {
        normalize_id(current_video_id)
    };
    if !current_id.is_empty() {
        let is_request = s.played.contains(&current_id)
            || s.order
                .iter()
                .any(|row| row.id == current_id && row.kind == RowKind::Request);
        if is_request {
            s.played.insert(current_id.clone());
        } else if s.active {
            s.seed_ids.insert(current_id.clone());
        }
    }
    s.seed_ids.retain(|id| present.contains(id));
    for list in s.playlists.values_mut() {
        list.retain(|id| s.seed_ids.contains(id));
    }
    s.playlists.retain(|_, list| !list.is_empty());
    let upcoming_from = if current_index >= 0 {
        (current_index as usize).saturating_add(1)
    } else {
        0
    };
    s.order.retain(|row| {
        let Some(index) = ids.iter().position(|id| id == &row.id) else {
            return false;
        };
        if row.kind == RowKind::Request {
            if s.played.contains(&row.id) {
                return false;
            }
            index as i32 != current_index
        } else {
            current_index >= 0 && index as i32 > current_index
        }
    });
    // New filler (radio, or a row we have not booked) is appended once, then owned.
    if current_index >= 0 {
        for id in ids.iter().skip(upcoming_from) {
            if id.is_empty() || s.played.contains(id) {
                continue;
            }
            if s.order.iter().any(|row| &row.id == id) {
                continue;
            }
            s.order.push(Row {
                id: id.clone(),
                kind: RowKind::Filler,
            });
        }
    }
    let request_present = s.order.iter().any(|row| row.kind == RowKind::Request);
    s.active = !s.seed_ids.is_empty() || request_present;
}

fn normalize_id(video_id: &str) -> String {
    video_id.trim().to_lowercase()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn ids(values: &[&str]) -> Vec<String> {
        values.iter().map(|id| (*id).to_string()).collect()
    }

    fn req(id: &str) -> Row {
        Row {
            id: id.to_string(),
            kind: RowKind::Request,
        }
    }

    fn fill(id: &str) -> Row {
        Row {
            id: id.to_string(),
            kind: RowKind::Filler,
        }
    }

    fn queue(rows: &[(&str, bool)]) -> Value {
        json!({
            "items": rows.iter().map(|(id, selected)| json!({
                "videoId": id,
                "selected": selected,
            })).collect::<Vec<_>>()
        })
    }

    #[test]
    fn request_slot_is_next_not_after_seed_tail() {
        let tail = ids(&["s1", "s2", "s3", "r1"]);
        let requests = vec![req("r1")];
        assert_eq!(
            desired_upcoming(&tail, 0, &requests),
            ids(&["r1", "s2", "s3"])
        );
        assert_eq!(first_misplaced(&tail, 0, &requests), Some((3, 1)));

        let packed = ids(&["s1", "r1", "s2", "s3"]);
        assert_eq!(
            desired_upcoming(&packed, 0, &requests),
            ids(&["r1", "s2", "s3"])
        );
        assert_eq!(first_misplaced(&packed, 0, &requests), None);

        let both = ids(&["s1", "s2", "r1", "r2"]);
        let requests = vec![req("r1"), req("r2")];
        assert_eq!(
            desired_upcoming(&both, 0, &requests),
            ids(&["r1", "r2", "s2"])
        );
        assert_eq!(first_misplaced(&both, 0, &requests), Some((2, 1)));
    }

    #[test]
    fn request_in_history_lifts_after_current_and_earlier_request() {
        let history = ids(&["r1", "prev", "cur", "seed"]);
        let order = vec![req("r1"), fill("seed")];
        assert_eq!(desired_upcoming(&history, 2, &order), ids(&["r1", "seed"]));
        // from 0 → pear index 2, which is the slot after current once 0 is removed.
        assert_eq!(first_misplaced(&history, 2, &order), Some((0, 2)));

        let second = ids(&["r2", "old", "cur", "r1", "seed"]);
        let order = vec![req("r1"), req("r2"), fill("seed")];
        assert_eq!(
            desired_upcoming(&second, 2, &order),
            ids(&["r1", "r2", "seed"])
        );
        assert_eq!(first_misplaced(&second, 2, &order), Some((0, 3)));
    }

    #[test]
    fn played_request_stays_in_history() {
        let s = State::new();
        s.append_request("r");
        s.sync_from_queue(&queue(&[("r", true), ("seed", false)]), "r");
        assert_eq!(s.request_count(), 0);
        assert_eq!(s.classify_video_id("r"), "request");
        let later = queue(&[("r", false), ("cur", true), ("seed", false)]);
        s.sync_from_queue(&later, "cur");
        assert_eq!(s.request_count(), 0);
        assert_eq!(s.first_move(&later, "cur"), None);
    }

    #[test]
    fn sync_keeps_request_book_order() {
        let s = State::new();
        s.append_request("r1");
        s.append_request("r2");
        let q = queue(&[("cur", true), ("r2", false), ("r1", false), ("s1", false)]);
        s.sync_from_queue(&q, "cur");
        let order = s.book_ids();
        assert_eq!(order, ids(&["r1", "r2", "s1"]));
        assert_eq!(s.first_move(&q, "cur"), Some((2, 1)));
    }

    #[test]
    fn landed_ids_are_only_the_new_rows() {
        let before = HashSet::from(["a".into()]);
        let wanted = ids(&["b", "c", "b"]);
        let live = ids(&["a", "b"]);
        assert_eq!(ids_landed(&before, &wanted, &live), ids(&["b"]));
        assert!(ids_landed(&before, &wanted, &ids(&["a"])).is_empty());
    }

    #[test]
    fn unchanged_playhead_keeps_a_parked_request() {
        assert!(!State::playhead_moved("cur", "cur"));
        assert!(!State::playhead_moved("cur", "CUR"));
        assert!(!State::playhead_moved("", "next"));
        assert!(State::playhead_moved("cur", "next"));
        let s = State::new();
        s.append_request("r1");
        let q = queue(&[("r1", false), ("cur", true), ("s1", false)]);
        s.sync_from_queue(&q, "cur");
        assert_eq!(s.request_count(), 1);
        assert!(s.first_move(&q, "cur").is_some());
    }

    #[test]
    fn passed_request_is_not_lifted() {
        let s = State::new();
        s.append_request("r1");
        s.append_request("r2");
        let before = queue(&[("cur", true), ("r1", false), ("r2", false)]);
        s.sync_from_queue(&before, "cur");
        let after = queue(&[("cur", false), ("r1", false), ("r2", true)]);
        s.note_passed(&after, "r2");
        s.sync_from_queue(&after, "r2");
        assert_eq!(s.request_count(), 0);
        assert_eq!(s.first_move(&after, "r2"), None);
        assert_eq!(s.classify_video_id("r1"), "request");
    }

    #[test]
    fn reorder_parks_an_upcoming_request_above_current() {
        let s = State::new();
        s.append_request("r1");
        s.append_request("d");
        let q = queue(&[("cur", true), ("r1", false), ("d", false)]);
        s.sync_from_queue(&q, "cur");
        assert!(s.reorder(&q, "cur", 2, 0));
        assert_eq!(s.book_ids(), ids(&["r1"]));
        assert_eq!(s.classify_video_id("d"), "request");
        let parked = queue(&[("d", false), ("cur", true), ("r1", false)]);
        s.sync_from_queue(&parked, "cur");
        assert_eq!(s.book_ids(), ids(&["r1"]));
        assert_eq!(s.first_move(&parked, "cur"), None);
    }

    #[test]
    fn reorder_pulls_a_history_row_into_upcoming() {
        let s = State::new();
        s.append_request("r1");
        s.sync_from_queue(&queue(&[("r1", true)]), "r1");
        let q = queue(&[("r1", false), ("cur", true), ("s1", false)]);
        s.sync_from_queue(&q, "cur");
        assert_eq!(s.book_ids(), ids(&["s1"]));
        assert!(s.reorder(&q, "cur", 0, 2));
        assert_eq!(s.book_ids(), ids(&["r1", "s1"]));
        let moved = queue(&[("cur", true), ("r1", false), ("s1", false)]);
        s.sync_from_queue(&moved, "cur");
        assert_eq!(s.book_ids(), ids(&["r1", "s1"]));
        assert_eq!(s.first_move(&moved, "cur"), None);
    }

    #[test]
    fn reorder_keeps_the_current_video_as_playhead() {
        let s = State::new();
        let q = queue(&[("a", false), ("cur", true), ("d", false), ("e", false)]);
        s.sync_from_queue(&q, "cur");
        assert_eq!(s.book_ids(), ids(&["d", "e"]));
        assert!(s.reorder(&q, "cur", 1, 3));
        assert_eq!(s.book_ids(), ids(&["e"]));
        let after = queue(&[("a", false), ("d", false), ("cur", true), ("e", false)]);
        s.sync_from_queue(&after, "cur");
        assert_eq!(s.book_ids(), ids(&["e"]));
        assert_eq!(s.first_move(&after, "cur"), None);
    }

    #[test]
    fn reorder_appends_a_previous_row_when_nothing_is_next() {
        let s = State::new();
        let q = queue(&[("a", false), ("cur", true)]);
        s.sync_from_queue(&q, "cur");
        assert!(s.book_ids().is_empty());
        assert!(s.reorder(&q, "cur", 0, 2));
        assert_eq!(s.book_ids(), ids(&["a"]));
        assert_eq!(
            splice_queue_ids(&ids(&["a", "cur"]), 0, 2).unwrap(),
            ids(&["cur", "a"])
        );
        assert_eq!(
            first_order_move(&ids(&["a", "cur"]), &ids(&["cur", "a"])),
            Some((1, 0))
        );
    }

    #[test]
    fn reorder_leaves_a_history_request_where_it_sits() {
        let s = State::new();
        s.append_request("r1");
        s.append_request("r2");
        let q = queue(&[("r1", false), ("cur", true), ("r2", false), ("s1", false)]);
        s.sync_from_queue(&q, "cur");
        assert!(s.reorder(&q, "cur", 3, 2));
        assert_eq!(s.book_ids(), ids(&["s1", "r2"]));
        assert_eq!(s.classify_video_id("r1"), "request");
        let after = queue(&[("r1", false), ("cur", true), ("s1", false), ("r2", false)]);
        s.sync_from_queue(&after, "cur");
        assert_eq!(s.book_ids(), ids(&["s1", "r2"]));
        assert_eq!(s.first_move(&after, "cur"), None);
    }

    #[test]
    fn reorder_parks_a_repeated_video_when_no_copy_stays_upcoming() {
        let s = State::new();
        s.append_request("r1");
        let q = queue(&[("r1", false), ("cur", true), ("r1", false)]);
        s.sync_from_queue(&q, "cur");
        assert!(s.reorder(&q, "cur", 2, 0));
        assert!(s.book_ids().is_empty());
        assert_eq!(s.classify_video_id("r1"), "request");
        let parked = queue(&[("r1", false), ("r1", false), ("cur", true)]);
        s.sync_from_queue(&parked, "cur");
        assert!(s.book_ids().is_empty());
        assert_eq!(s.first_move(&parked, "cur"), None);
    }

    #[test]
    fn reorder_keeps_a_repeated_video_that_is_still_upcoming() {
        let s = State::new();
        s.append_request("r1");
        let q = queue(&[("r1", false), ("cur", true), ("r1", false), ("s1", false)]);
        s.sync_from_queue(&q, "cur");
        assert!(s.reorder(&q, "cur", 3, 2));
        assert_eq!(s.book_ids(), ids(&["s1", "r1"]));
        let after = queue(&[("r1", false), ("cur", true), ("s1", false), ("r1", false)]);
        s.sync_from_queue(&after, "cur");
        assert_eq!(s.book_ids(), ids(&["s1", "r1"]));
        assert_eq!(s.first_move(&after, "cur"), None);
    }

    #[test]
    fn reorder_is_what_the_next_move_enforces() {
        let s = State::new();
        s.append_request("r1");
        s.append_request("r2");
        let q = queue(&[("cur", true), ("r1", false), ("r2", false), ("s1", false)]);
        s.sync_from_queue(&q, "cur");
        assert!(s.reorder(&q, "cur", 3, 1));
        assert_eq!(s.book_ids(), ids(&["s1", "r1", "r2"]));
        assert_eq!(s.first_move(&q, "cur"), Some((3, 1)));
    }

    #[test]
    fn unreadable_queue_does_not_clear_seed() {
        let s = State::new();
        s.register_enqueue("pl", &["s1".into()]);
        s.sync_from_queue(&json!({"items": [{"title": "no id"}]}), "s1");
        assert!(s.is_active());
        assert_eq!(s.video_id_set().len(), 1);
        s.sync_from_queue(&json!({"items": []}), "s1");
        assert!(s.is_active());
        assert!(s.video_ids_for_playlist("pl").contains("s1"));
    }

    #[test]
    fn playlist_ids_stay_separate() {
        let s = State::new();
        s.register_enqueue("a", &["a1".into(), "a2".into()]);
        s.register_enqueue("B", &["b1".into()]);
        let a = s.video_ids_for_playlist("A");
        let b = s.video_ids_for_playlist("b");
        assert_eq!(a.len(), 2);
        assert!(a.contains("a1") && a.contains("a2"));
        assert_eq!(b.len(), 1);
        assert!(b.contains("b1"));
        assert!(a.is_disjoint(&b));
        let (_, videos, playlists) = s.snapshot();
        assert_eq!(videos, 3);
        assert_eq!(playlists, 2);

        let queue = ids(&["cur", "a2", "b1"]);
        let targets = s.video_ids_for_playlist("a");
        assert_eq!(
            highest_matching_index(&queue, &targets, &HashSet::new()),
            Some((1, "a2".into()))
        );
    }

    impl State {
        fn book_ids(&self) -> Vec<String> {
            self.inner
                .lock()
                .expect("seed")
                .order
                .iter()
                .map(|row| row.id.clone())
                .collect()
        }
    }
}
