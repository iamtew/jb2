# Handoff

This file is the project todo. Meat Bag **todo** means add or update items here with enough context for the next Clanker. Do not create a separate TODO.md.

Spec: [docs/md/internal-player.md](docs/md/internal-player.md). Agents: [AGENTS.md](AGENTS.md). Audio: [`.cursor/rules/internal-speaker.mdc`](.cursor/rules/internal-speaker.mdc). Admin chrome: [`.cursor/rules/admin-panel.mdc`](.cursor/rules/admin-panel.mdc). Clean compile: [`.cursor/rules/clean-build.mdc`](.cursor/rules/clean-build.mdc).

## Campaign: internal speaker

Live-checked **2026-12-05**: play, overlay, `!sr`, dock seek/volume. Pear fallback deleted **2026-12-05**. Stored `internalPlayer=false` migrates on. `/cmd/ytmd/*` stays a hub alias.

### Next

1. **`src/ytmd/` name.** Pear HTTP client is gone. Rename or fold InnerTube walkers. Split only if a rename is not enough.

Stream Deck / Streamer.bot keep talking to JB2 on port 42420 (`/cmd/jb/*` and `/cmd/ytmd/*`).

## Control Panel polish

Human-first. Function first; shared chrome second. Lasting rules in [`.cursor/rules/admin-panel.mdc`](.cursor/rules/admin-panel.mdc).

- **Tab structure** — labels and sections on every Control Panel tab. Same rhythm where it fits: heading, status in a shared place, then blocks. Do not force a unique tab into a fake grid. Shared tokens: line-height, letter-spacing, where muted status / feedback sits.
- **Settings** — logical sections for humans (look, windows on start, playback policy, song limits / blacklist, import). Not one flat pile of mixed fields.
- **Tab row** — compact mode currently visually hides labels (`.tabs--compact .tab span`). Keep every tab; ellipsis the label so part of the word remains. Icon-only is too hard to read.
- **Dialogs** — no `window.alert` / `confirm` / `prompt`. In-app dialog that matches the panel. Today: `confirm` on Twitch/YouTube remove login and queue Clear in [`webroot/admin/app.js`](webroot/admin/app.js).

## Build

`cargo build` / `just build` / `cargo test` stay warning-clean. Fix warnings in the slice that introduced them.

## Regression watch (speaker)

Live audio is the play check. Unit tests passing is not.

2026-12-05: seek-bar “robustness” set `want` on decoder `SeekFrom::End`, restarted googlevideo Range at EOF, 403, no music. Restore from the last commit that actually played.

Do not stack seek-coalesce / fill-loop rewrites on a working stream.

## Speaker

Extract + rodio: InnerTube `player` → audio URL → optional `s`/`n` unwrap in a **hidden** 1×1 WebView2 → rodio (AAC in MP4 only). No YouTube UI. Viz is WASAPI loopback on the default device.

Cipher view is not the login window. Login is a **visible** WebView2. Cookies: `youtube.cookies` beside sqlite. WEB posts send SAPISIDHASH + Origin. Play prefers plaintext AAC (IOS_PRODUCER / ANDROID_VR / ANDROID / VISIONOS), WEB_REMIX last. No preflight GET. googlevideo always sends Range.

`GET /api/internal/status` is session + Music-only. Overlay/admin take SSE `event: song` + `/api/internal/now`.

## Session

Unsigned InnerTube works with no cookie file. Age-gated / `LOGIN_REQUIRED` need Login.

1. **Login** (`POST /api/internal/login`) opens a visible WebView2 on `https://www.youtube.com/channel_switcher`. Operator picks the **channel that should play music**. After SAPISID, the window loads YouTube Music, then they close it.
2. Poll cookies until `SAPISID` / `__Secure-3PAPISID`. Write Netscape `youtube.cookies`. Never git. Never `public_json`.
3. **Remove login** deletes the file, clears the in-memory header, and flags the next login window to `DeleteAllCookies`.

## Known gaps (speaker)

- Hidden sig WebView2 needs the WebView2 Runtime. Ciphered 141-class AAC fails until that helper is up; plaintext AAC can still play.
- rodio/symphonia: AAC in MP4 only. Opus/WebM skipped on purpose.
- like / dislike / shuffle / repeat / fullscreen / mute stay `"command not used"`.

## Files

| Path | Role |
|------|------|
| [`src/ytplay/`](src/ytplay/) | speaker: `mod.rs` hub, `innertube.rs`, `audio.rs`, `sig.rs`, `session.rs`, `login.rs` |
| [`webroot/sig.html`](webroot/sig.html) | cipher helper page (`window.jb2Unwrap`) |
| [`src/config.rs`](src/config.rs) | `internalPlayer` (always true after migrate), `internalMusicOnly`, `internalVolume` |
| [`src/server.rs`](src/server.rs) | `/api/internal/*`; `/cmd/ytmd` mapped to the hub |
| [`src/tray.rs`](src/tray.rs) | process Restart; boots hidden sig WebView2 |
| [`webroot/admin/index.html`](webroot/admin/index.html) | Control Panel tabs |
| [`webroot/admin/app.js`](webroot/admin/app.js) | SSE `song` + `/api/internal/now` |
| [`webroot/overlay/now.js`](webroot/overlay/now.js) | same SSE path |
