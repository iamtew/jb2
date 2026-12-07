# Handoff

This file is the project todo. Meat Bag **todo** means add or update items here with enough context for the next Clanker (what, where, why, done-when). Do not create a separate TODO.md.

Spec: [docs/md/internal-player.md](docs/md/internal-player.md). Agents: [AGENTS.md](AGENTS.md). Audio: [`.cursor/rules/internal-speaker.mdc`](.cursor/rules/internal-speaker.mdc). Admin chrome: [`.cursor/rules/admin-panel.mdc`](.cursor/rules/admin-panel.mdc). Clean compile: [`.cursor/rules/clean-build.mdc`](.cursor/rules/clean-build.mdc).

## Open

Song-request pass (2026-12-07). Nine items, one queue. Do not touch [`src/ytplay/audio.rs`](src/ytplay/audio.rs). Live audio is still the play check.

### Locked behavior

1. **Shuffle button** is gone from the Control Panel dock. `/cmd/ytmd/shuffle` still returns `command not used`. Like, dislike, repeat, fullscreen, and `queue/next` stay that way. `updateHz`, catalog fonts, and `internalPlayer` stay.
2. **Requester.** `Track.requester` (JSON `requester`). Empty for seed, Control Panel Add/Now, and Streamer.bot unless `by=` is set. Chat `!sr` stores the Twitch display name. Queue row appends ` · Name`. Overlay third line (the old album slot, shared with Stage via `now.js`) is `requested by Name`, hidden when empty.
3. **`!wrongsong`.** Removes that viewer's latest unplayed request (`kind == request`, after the current row, or any row when nothing is current). Does not remove the playing row. `@nick removed Artist - Title from the queue.` or `@nick you have no song waiting.` Display name, ASCII case-insensitive.
4. **Caps.** `maxQueue` and `maxPerUser`. `0` = off. Clamp to 200. Count unplayed `kind == request` only (not the current row, not previous, not seed). An empty requester (panel, Streamer.bot without `by`) skips both caps; those rows still count toward `maxQueue` for viewers. Chat always has a requester. Errors: `queue is full`, `you already have N songs waiting`.
5. **`!song`** aliases `!si` (cooldown id `si`). **`!when`** is its own id. Next unplayed request by that viewer uses the same position and ETA as accept (`request_place_sentence`) plus the label. Only row is the current one: `your song is playing now: Artist - Title.` Otherwise `you have no song waiting.`
6. **`!skip`.** IRC `badges` contains `broadcaster` or `moderator`. VIP is not enough. Others get `@nick mods only.` Same skip as dock Next (`player.skip(1)` plus queue emit). Nothing playing: `nothing is playing.`
7. **Announce.** `announceNowPlaying` default false. One chat line when a **request** track starts (`finish_play` only, not the 400ms song clock, not seek, not pause). Seed does not announce. `Now playing: Artist - Title` plus ` (requested by Name)` when the requester is set. The same video id does not announce twice in a row. Restore sets that id so pressing play on the saved row stays quiet.
8. **Queue snapshot.** sqlite kv key `queue`, not inside the config JSON. `{"index": <number or null>, "items": [{videoId, title, artist, duration, kind, requester}]}`. Saved when the list or the current index changes. Restored on boot, paused, no audio. Playhead starts at 0 when they press play. `playWhenSilent` does not auto-start the restored row. Bad JSON: log and start empty. The save listener holds `App` until process exit.
9. **`bannedVideoIds`.** Separate from the substring blacklist. Trim, drop empty, dedupe ASCII case-insensitive, keep the first spelling. Empty list stays empty (no default refill). After the id is known: `request blocked by banned video id`.

### Commands and HTTP

`TWITCH_COMMAND_IDS`: `sr`, `q`, `si`, `jb`, `when`, `wrongsong`, `skip`. Short aliases share the cooldown id: `!song` → `si`, `!w` → `when`, `!ws` → `wrongsong`, `!sk` → `skip`. `!jb` lists every pair. The Commands page rows come from `CHAT_COMMAND_ROWS` in [`webroot/admin/app.js`](webroot/admin/app.js).

`GET /cmd/jb/songrequest` takes optional `by=` (display name). Omitted means no requester and no per-user cap.

### Files

[`src/config.rs`](src/config.rs) fields, normalize, `apply_patch`, kv `queue`. [`src/policy.rs`](src/policy.rs) `video_banned`. [`src/ytplay/mod.rs`](src/ytplay/mod.rs) track, counts, `take_latest_unplayed`, export/restore, listeners. [`src/server.rs`](src/server.rs) request gate, `when`, skip, remove, boot restore. [`src/twitch.rs`](src/twitch.rs) commands and badges. Admin settings and queue label. [`webroot/overlay/now.js`](webroot/overlay/now.js) plus the `?v=` on overlay and stage. Docs: requests, twitch, admin, http, overlay, stage.

### Done when

`cargo test` is warning-clean. Chat `!sr` stores a name. `!wrongsong`, `!when`, mod `!skip`, caps, video-id ban, the announce switch, and a restart that keeps the queue paused all behave as above. The dock has no shuffle button.

### Status

Landed in code 2026-12-07. `cargo test` is the check. Live chat and a restart are the Meat Bag check.

- [x] 1 shuffle button
- [x] 2 requester
- [x] 3 wrongsong
- [x] 4 caps
- [x] 5 song and when
- [x] 6 mod skip
- [x] 7 announce
- [x] 8 persist queue
- [x] 9 video-id ban

## Now

Internal speaker live-checked **2026-12-05**: play, overlay, `!sr`, dock seek/volume. Catalog/search walkers in [`src/ytm/`](src/ytm/). `/cmd/ytmd/*` and `/cmd/jb/*` are player routes on 42420.

Control Panel: page heads, Settings groups, in-app `<dialog>`, bottom bar is Music / Twitch / Jukeboks (narrow: group menus; wide: all page tabs, outline around groups; hashes unchanged). Lasting rules in [`.cursor/rules/admin-panel.mdc`](.cursor/rules/admin-panel.mdc).

`just screenshots` ([`scripts/docs-shots.ps1`](scripts/docs-shots.ps1)) starts a **throwaway** JB2: temp sqlite, spare port, `-quiet`, `-bind 127.0.0.1`. Never reuse `:42420` or the Meat Bag store. `-quiet` skips Open on start pages and the tray toast for that launch only ([`src/tray.rs`](src/tray.rs)).

`cargo build` / `just build` / `cargo test` stay warning-clean.

## Do not

Live audio is the play check. Unit tests passing is not.

2026-12-05: seek-bar “robustness” set `want` on decoder `SeekFrom::End`, restarted googlevideo Range at EOF, 403, no music. Restore [`src/ytplay/audio.rs`](src/ytplay/audio.rs) from the last commit that actually played. Do not stack seek-coalesce / fill-loop rewrites on a working stream. Full list: [`.cursor/rules/internal-speaker.mdc`](.cursor/rules/internal-speaker.mdc).

## Speaker

Extract + rodio: InnerTube `player` → audio URL → optional `s`/`n` unwrap in a **hidden** 1×1 WebView2 → rodio (AAC in MP4 only). No YouTube UI. Viz is WASAPI loopback on the default device.

Cipher view is not the login window. Login is a **visible** WebView2. Cookies: `youtube.cookies` beside sqlite. WEB posts send SAPISIDHASH + Origin. Play prefers plaintext AAC (IOS_PRODUCER / ANDROID_VR / ANDROID / VISIONOS), WEB_REMIX last. No preflight GET. googlevideo always sends Range.

`GET /api/internal/status` is session + Music-only + current AAC itag/bitrate. Overlay/admin take SSE `event: song` + `/api/internal/now`. Unsigned play is itag 140. Signed-in play is WEB_REMIX itag 141 after `sig` / `n` unwrap. The opened URL has no `pot`. Checked live 2026-12-06: JPEGMAFIA — BALD! (`QpZ-ldyJr-s`) and 1539 N. Calvert, both `itag 141 · AAC … · high (Premium)`.

## Session

Unsigned InnerTube works with no cookie file. Age-gated / `LOGIN_REQUIRED` need Login.

1. **Login** (`POST /api/internal/login`) opens a visible WebView2 on `https://www.youtube.com/channel_switcher`. Operator picks the **channel that should play music**. After SAPISID, the window loads YouTube Music, then they close it.
2. Poll cookies until `SAPISID` / `__Secure-3PAPISID`. Write Netscape `youtube.cookies`. Never git. Never `public_json`.
3. **Remove login** deletes the file, clears the in-memory header, and flags the next login window to `DeleteAllCookies`.

## Known gaps (speaker)

- Hidden sig WebView2 needs the WebView2 Runtime. Ciphered 141-class AAC fails until that helper is up; plaintext AAC can still play.
- rodio/symphonia: AAC in MP4 only. Opus/WebM skipped on purpose.
- like / dislike / shuffle / repeat / fullscreen stay `"command not used"`.

## Files

| Path | Role |
|------|------|
| [`src/ytplay/`](src/ytplay/) | speaker: `mod.rs` hub, `innertube.rs`, `audio.rs`, `sig.rs`, `session.rs`, `login.rs` |
| [`src/ytm/`](src/ytm/) | catalog: InnerTube browse/search/playlist walkers, `/cmd/ytmd` path map |
| [`webroot/sig.html`](webroot/sig.html) | cipher helper page (`window.jb2Unwrap`) |
| [`src/config.rs`](src/config.rs) | `internalPlayer` (on), `internalMusicOnly`, `internalVolume` |
| [`src/server.rs`](src/server.rs) | `/api/internal/*`; `/cmd/ytmd` mapped to the hub |
| [`src/tray.rs`](src/tray.rs) | process Restart; `-quiet`; boots hidden sig WebView2 |
| [`scripts/docs-shots.ps1`](scripts/docs-shots.ps1) | `just screenshots` → `docs/img` |
| [`webroot/admin/index.html`](webroot/admin/index.html) | Control Panel pages |
| [`webroot/admin/app.js`](webroot/admin/app.js) | SSE `song` + `/api/internal/now` |
| [`webroot/overlay/now.js`](webroot/overlay/now.js) | same SSE path |
