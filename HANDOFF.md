# Handoff

This file is the project todo. Meat Bag **todo** means add or update items here with enough context for the next Clanker. Do not create a separate TODO.md.

Spec: [docs/md/internal-player.md](docs/md/internal-player.md). Agents: [AGENTS.md](AGENTS.md). Audio: [`.cursor/rules/internal-speaker.mdc`](.cursor/rules/internal-speaker.mdc). Admin chrome: [`.cursor/rules/admin-panel.mdc`](.cursor/rules/admin-panel.mdc). Clean compile: [`.cursor/rules/clean-build.mdc`](.cursor/rules/clean-build.mdc).

## Campaign: deprecate pear

Meat Bag live-checked the internal speaker **2026-12-05**: play, overlay, `!sr`, dock seek/volume. It is the product. Pear deletion continues from here.

Until a deletion slice lands, pear stays as opt-in fallback (`applied` false). Do not leave a half-removed speaker.

### Landed (internal as default)

| Phase | Status |
|-------|--------|
| 0–3 charter, HTTP compat, default on, product copy | landed |
| 4 live check | passed 2026-12-05 |

New / empty stores: `internalPlayer` default **on**. Existing sqlite `false` is still not migrated (this box stays pear until the YouTube tab + Restart). HTTP `/cmd/ytmd/*` stays a compatibility alias onto the current speaker.

### Next (pear)

One slice, one commit. Do not rewrite [`src/ytplay/audio.rs`](src/ytplay/audio.rs) Range / seek fill.

1. **Copy that still apologizes.** About, Home, README, docs: say what JB2 does. Do not lead with “the older app will not connect.” Fallback may stay one quiet sentence until the code is gone, then delete it.
2. **Quick Start pear appendix** stays until the fallback code is gone, then go. Stop teaching pear as a setup step in the main path.
3. **Delete the fallback speaker.** Pear HTTP client, JWT/Allow, queue slave, `-ytmd_host` / `-ytmd_port`, overlay WS 26538, YouTube-tab off path. `/cmd/ytmd/*` stays mapped to the internal hub. Meat Bag check: stored `internalPlayer=false` — migrate on, or drop the flag with the off path.
4. **`src/ytmd/` name.** After the client is gone, rename or fold InnerTube walkers. Split only if a rename is not enough.

Stream Deck / Streamer.bot keep talking to JB2 on port 42420 (`/cmd/jb/*` and `/cmd/ytmd/*`).

## Control Panel polish (not blocked on pear)

Human-first. Function first; shared chrome second. Lasting rules in [`.cursor/rules/admin-panel.mdc`](.cursor/rules/admin-panel.mdc).

- **About copy** — [`webroot/admin/index.html`](webroot/admin/index.html) `.about-blurb` and Player `<dd>` still talk about what we are not (pear, old YouTube Music Desktop). Same smell on Home / README / docs. Rewrite in the positive: viewers request, JB2 plays YouTube Music, overlay on stream.
- **Tab structure** — labels and sections on every Control Panel tab. Same rhythm where it fits: heading, status in a shared place, then blocks. Do not force a unique tab into a fake grid. Shared tokens: line-height, letter-spacing, where muted status / feedback sits.
- **Settings** — logical sections for humans (look, windows on start, playback policy, song limits / blacklist, import). Not one flat pile of mixed fields.
- **Seed loading** — when playlists or tracks are loading, a visible animated progress bar (or equally obvious busy state). `#seedStatusLine` “loading…” at the top is too easy to miss.
- **Tab row** — compact mode currently visually hides labels (`.tabs--compact .tab span`). Keep every tab; ellipsis the label so part of the word remains. Icon-only is too hard to read.
- **Dialogs** — no `window.alert` / `confirm` / `prompt`. In-app dialog that matches the panel. Today: `confirm` on Twitch/YouTube remove login and queue Clear in [`webroot/admin/app.js`](webroot/admin/app.js).

## Build

`cargo build` / `just build` / `cargo test` stay warning-clean. Fix warnings in the slice that introduced them.

## Regression watch (speaker)

Live audio is the play check. Unit tests passing is not.

2026-12-05: seek-bar “robustness” set `want` on decoder `SeekFrom::End`, restarted googlevideo Range at EOF, 403, no music. Restore from the last commit that actually played.

Do not stack seek-coalesce / fill-loop rewrites on a working stream.

## Speaker (keep while pear still exists)

Extract + rodio: InnerTube `player` → audio URL → optional `s`/`n` unwrap in a **hidden** 1×1 WebView2 → rodio (AAC in MP4 only). No YouTube UI. Viz is WASAPI loopback on the default device.

Routing follows `applied` (boot snapshot). sqlite `internalPlayer` is the tab checkbox until Restart. Cipher view is not the login window. Login is a **visible** WebView2. Cookies: `youtube.cookies` beside sqlite. WEB posts send SAPISIDHASH + Origin. Play prefers plaintext AAC (IOS_PRODUCER / ANDROID_VR / ANDROID / VISIONOS), WEB_REMIX last. No preflight GET. googlevideo always sends Range.

`#youtube` owns the switch (`POST /api/config`). Status is `GET /api/internal/status`. Overlay/admin pick the feed from `GET /api/ytmd` (`internalPlayer: true` → SSE `event: song` + `/api/internal/now`; else 26538 WS).

## Session

Unsigned InnerTube works with no cookie file. Age-gated / `LOGIN_REQUIRED` need Login.

1. **Login** (`POST /api/internal/login`) opens a visible WebView2 on `https://www.youtube.com/channel_switcher`. Operator picks the **channel that should play music**. After SAPISID, the window loads YouTube Music, then they close it.
2. Poll cookies until `SAPISID` / `__Secure-3PAPISID`. Write Netscape `youtube.cookies`. Never git. Never `public_json`.
3. **Remove login** deletes the file, clears the in-memory header, and flags the next login window to `DeleteAllCookies`. Does not flip `internalPlayer`.

## Known gaps (speaker)

- Restart required after toggling `internalPlayer`.
- Hidden sig WebView2 needs the WebView2 Runtime. Ciphered 141-class AAC fails until that helper is up; plaintext AAC can still play.
- rodio/symphonia: AAC in MP4 only. Opus/WebM skipped on purpose.
- like / dislike / shuffle / repeat / fullscreen / mute stay `"command not used"` on the internal speaker.

## Files

| Path | Role |
|------|------|
| [`src/ytplay/`](src/ytplay/) | speaker: `mod.rs` hub, `innertube.rs`, `audio.rs`, `sig.rs`, `session.rs`, `login.rs` |
| [`webroot/sig.html`](webroot/sig.html) | cipher helper page (`window.jb2Unwrap`) |
| [`src/config.rs`](src/config.rs) | `internalPlayer`, `internalMusicOnly`, `internalVolume` |
| [`src/server.rs`](src/server.rs) | skip pear when on; `/api/internal/*`; `/cmd/ytmd` mapped locally |
| [`src/tray.rs`](src/tray.rs) | process Restart; boots hidden sig WebView2 if the flag is on at start |
| [`webroot/admin/index.html`](webroot/admin/index.html) | Control Panel tabs |
| [`webroot/admin/app.js`](webroot/admin/app.js) | flag save; SSE `song` when `/api/ytmd` says internal |
| [`webroot/overlay/now.js`](webroot/overlay/now.js) | same SSE path |
