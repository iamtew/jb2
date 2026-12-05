# Internal speaker as product default

Campaign on `master`. Spec: [docs/md/internal-player.md](docs/md/internal-player.md). Agents: [AGENTS.md](AGENTS.md). Audio foot-gun: [`.cursor/rules/internal-speaker.mdc`](.cursor/rules/internal-speaker.mdc).

## Goal

JB2 plays YouTube audio itself. Operators install JB2 + WebView2 Runtime, Login if age-gated, and stream. Pear-desktop is an **optional fallback** behind the YouTube tab checkbox, not a setup step. Stream Deck / Streamer.bot keep talking to JB2 on port 42420 (`/cmd/jb/*` and `/cmd/ytmd/*`).

## Chosen

- New / empty stores: `internalPlayer` default **on**.
- Existing `jb2.sqlite` with `false` is **not** migrated. This box stays pear until Meat Bag flips the YouTube tab and Restarts.
- Pear stays in the tree as fallback (`applied` false): Allow, JWT, queue slave, overlay WS 26538.
- HTTP API stays. `/cmd/ytmd/*` is a compatibility alias onto the current speaker, not “talk to pear directly”.

## Non-goals (this campaign)

- Delete pear client, queue slave, `-ytmd_host` / `-ytmd_port`, or overlay 26538 WS.
- Live speaker switch without Restart.
- Likes, shuffle, repeat, fullscreen, mute, gapless, video on stream.
- Any “robustness” rewrite of [`src/ytplay/audio.rs`](src/ytplay/audio.rs) Range / seek fill.

## Phases

| Phase | Status | Done when |
|-------|--------|-----------|
| 0 charter | landed | This file + AGENTS note the campaign. |
| 1 HTTP compat | landed | Internal `/cmd/ytmd` maps toggle-play, ±10s, volume. `seed_status` reads the hub. |
| 2 default on | landed | New/empty store default true (`serde default_true`). Stored `false` stays false. |
| 3 product copy | landed | README, docs site, Home/About/YouTube tab: JB2 plays audio; pear is optional fallback. |
| 4 live check | Meat Bag | This box: speaker on → Restart → two+ tracks, overlay, `!sr`, dock seek/volume, `/cmd/jb/songinfo` + `/cmd/ytmd/next`. |

**Next (code):** none from this campaign until phase 4 is done or pear deletion starts.

**Next (Meat Bag):** phase 4 live check. This box still has sqlite `internalPlayer=false` until the YouTube tab is on and Restart. Silence or 403 → `git checkout <last-playing> -- src/ytplay/audio.rs`. Do not rewrite Range fill.

Agents: update the phase table when a slice lands. Keep the spec in sync.

## Regression watch

Live audio is the play check. Unit tests passing is not.

2026-12-05: seek-bar “robustness” set `want` on decoder `SeekFrom::End`, restarted googlevideo Range at EOF, 403, no music. Restore from the last commit that actually played.

Do not stack seek-coalesce / fill-loop rewrites on a working stream.

## Speaker (landed, levels 0–7)

Extract + rodio: InnerTube `player` → audio URL → optional `s`/`n` unwrap in a **hidden** 1×1 WebView2 → rodio (AAC in MP4 only). No YouTube UI. Viz is WASAPI loopback on the default device.

Routing follows `applied` (boot snapshot). sqlite `internalPlayer` is the tab checkbox until Restart. Cipher view is not the login window. Login is a **visible** WebView2. Cookies: `youtube.cookies` beside sqlite. WEB posts send SAPISIDHASH + Origin. Play prefers plaintext AAC (IOS_PRODUCER / ANDROID_VR / ANDROID / VISIONOS), WEB_REMIX last. No preflight GET. googlevideo always sends Range.

`#youtube` owns the switch (`POST /api/config`). Status is `GET /api/internal/status`. Overlay/admin pick the feed from `GET /api/ytmd` (`internalPlayer: true` → SSE `event: song` + `/api/internal/now`; else 26538 WS).

## Session

Unsigned InnerTube works with no cookie file. Age-gated / `LOGIN_REQUIRED` need Login.

1. **Login** (`POST /api/internal/login`) opens a visible WebView2 on `https://www.youtube.com/channel_switcher`. Operator picks the **channel that should play music**. After SAPISID, the window loads YouTube Music, then they close it.
2. Poll cookies until `SAPISID` / `__Secure-3PAPISID`. Write Netscape `youtube.cookies`. Never git. Never `public_json`.
3. **Remove login** deletes the file, clears the in-memory header, and flags the next login window to `DeleteAllCookies`. Does not flip `internalPlayer`.

## Known gaps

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
| [`webroot/admin/index.html`](webroot/admin/index.html) | YouTube tab (`#page-youtube`) |
| [`webroot/admin/app.js`](webroot/admin/app.js) | flag save; SSE `song` when `/api/ytmd` says internal |
| [`webroot/overlay/now.js`](webroot/overlay/now.js) | same SSE path |

## Later (not this campaign)

Delete pear client, queue slave, CLI ytmd host/port, overlay 26538 WS. Split InnerTube parsers out of `src/ytmd/`. Only after internal has been the daily speaker without a fallback need.
