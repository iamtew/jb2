# Handoff

This file is the project todo. Meat Bag **todo** means add or update items here with enough context for the next Clanker (what, where, why, done-when). Do not create a separate TODO.md.

Spec: [docs/md/internal-player.md](docs/md/internal-player.md). Agents: [AGENTS.md](AGENTS.md). Audio: [`.cursor/rules/internal-speaker.mdc`](.cursor/rules/internal-speaker.mdc). Admin chrome: [`.cursor/rules/admin-panel.mdc`](.cursor/rules/admin-panel.mdc). Clean compile: [`.cursor/rules/clean-build.mdc`](.cursor/rules/clean-build.mdc).

## Open

None. Signed-in itag 141 landed 2026-12-06 (see Speaker).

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
