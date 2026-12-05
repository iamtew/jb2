# Internal player handoff

Experiment branch `internal-yt`. Do not merge or push until Meat Bag says ship it.

Pear stays the default speaker. Public README / Quick Start stay pear-only.

Spec: [docs/md/internal-player.md](docs/md/internal-player.md).

## Current

**Next (code):** Control Panel **YouTube** tab (Twitch-shaped) + optional Google session. Spec section *Control Panel tab* and *Session*. Do not start until Meat Bag says go.

**Next (Meat Bag):** live-check with the Settings checkbox on: one `videoId`, a non-Music watch URL, skip, overlay seek, pear closed. WebView2 Runtime must be on the box.

Agents: update this file when a slice lands. Keep the spec in sync.

## Levels

| Level | Status | Done when |
|-------|--------|-----------|
| 0 docs | done | This file, spec, AGENTS note. |
| 1 switch | done | `internalPlayer` default false. Off = pear. On = skip pear. |
| 2 play one | done | Hidden WebView2 cipher unwrap, InnerTube player, rodio AAC, pause/seek, `event: song`. |
| 3 search / !sr | done | InnerTube search + songrequest + Add/Now. Watch URLs as audio. |
| 4 queue / seed | done | Local queue only. Next/prev/seed. No pear queue writes. |
| 5 overlay | done | Overlay + admin now-playing from `/api/events` `song` when internal. |
| 6 YouTube tab | **not started** | Control Panel tab owns the switch, status, Login / Remove login. Settings checkbox moves here (one place). |
| 7 session | **not started** | Signed-in InnerTube (cookies on disk). Age-gate / `LOGIN_REQUIRED` can play. Account line shows who is signed in. |

117 unit tests green at last land. No live stream check yet.

## Speaker (chosen)

Extract + rodio: InnerTube `player` → audio URL → optional `s`/`n` unwrap in a **hidden** 1×1 WebView2 → rodio (AAC in MP4 only). No YouTube UI. Viz is WASAPI loopback on the default device.

Not this branch: IFrame as decoder, mpv/yt-dlp sidecar, plugin loader, replacing pear on master.

Cipher WebView2 is **not** the login window. Login (level 7) is a **visible** WebView2. Two jobs, two views.

## Control Panel tab (level 6)

Mirror **Twitch** (`#page-twitch`): own tab, own status, own buttons. Do not grow Settings.

Suggested chrome:

- Status: speaker `pear` / `internal`, last error, “restart to apply” if the saved flag ≠ process flag.
- Switch: `internalPlayer` (same sqlite field). Restart still applies.
- Account: name or “not signed in”. **Login** / **Remove login** (disabled until level 7 wires them).
- Short muted copy: experimental; pear path untouched when off.

Move the checkbox out of Settings when this tab exists. One switch, one screen.

HTTP: reuse `/api/config` for the flag. Status can be a small `/api/internal/status` later (`internalPlayer`, `applied`, `signedIn`, `account`) so the tab does not scrape `/api/ytmd`.

## Session (level 7)

Unsigned InnerTube is v0. Age-gated and `LOGIN_REQUIRED` fail with a clear message. A Google session fixes a lot of that and can unlock higher itags. It is optional; anonymous must still work.

Pattern (same idea as Twitch Login, different vendor):

1. **Login** opens a visible WebView2 on `https://www.youtube.com/channel_switcher` (or Music home after Google). Operator picks account + channel, then closes the window.
2. Poll cookies from that view (`music.youtube.com`, `youtube.com`, `google.com`, `accounts.google.com`) until a Music session looks ready (`SAPISID` / `__Secure-3PAPISID` class).
3. Write Netscape cookies next to the operator store (beside `jb2.sqlite` or `%LOCALAPPDATA%\JB2\`). Never git. Never `public_json`. Mask in any API like Twitch `***`.
4. InnerTube `player` / search / browse send `Cookie` when a file is present. Cipher unwrap stays the hidden `sig` view.
5. Status line: account name (and optional avatar) from InnerTube `account/account_menu` when cookies work.
6. **Remove login** deletes the cookie file, clears the in-memory header, does not flip `internalPlayer`.

Do not ask the operator to paste cookies. Do not put OAuth client secrets in JB2 for Google; the window is the login.

Ponytail: one cookie file, one `Cookie` string on ureq. No second auth stack.

## Known gaps (code already landed)

- Restart required after toggling `internalPlayer`. Live switch is YAGNI until someone hates the restart.
- Hidden sig WebView2 needs the WebView2 Runtime. Ciphered 141-class AAC fails until that helper is up; plaintext AAC can still play.
- rodio/symphonia: AAC in MP4 only. Opus/WebM is skipped on purpose.
- `GET /api/internal/player-script` is `204` until InnerTube has fetched player JS (`prime` on first play or first script poll).
- `event: song` only after the internal hub has actually played (`generation > 0`) so pear mode is not spammed.
- Seek is decoder seek; a miss does not yet restart the Range GET.
- Seed enqueue on internal plays the first allowed track if idle; pear slave-correction is idle.
- Overlay/admin: internal uses SSE `song` + `GET /api/internal/now`. Pear still uses 26538 WS. Do not dual-feed.
- Live check (play a real id with pear closed) has not been run in this handoff.

## Files

| Path | Role |
|------|------|
| [`src/ytplay/`](src/ytplay/) | speaker: `mod.rs` hub, `innertube.rs`, `audio.rs`, `sig.rs` |
| [`webroot/sig.html`](webroot/sig.html) | cipher helper page (`window.jb2Unwrap`) |
| [`src/config.rs`](src/config.rs) | `internalPlayer` |
| [`src/server.rs`](src/server.rs) | skip pear when on; `/api/internal/*`; `/cmd/ytmd` mapped locally |
| [`src/tray.rs`](src/tray.rs) | boots hidden sig WebView2 if the flag is on at start |
| [`webroot/admin/index.html`](webroot/admin/index.html) | Settings checkbox (moves in level 6) |
| [`webroot/admin/app.js`](webroot/admin/app.js) | flag save; SSE `song` when `/api/ytmd` says internal |
| [`webroot/overlay/now.js`](webroot/overlay/now.js) | same SSE path |

## Out of scope until a later line says otherwise

Likes, shuffle, fullscreen, gapless, video on stream, library/liked playlists as a product, plugin loader, documenting this in Quick Start.
