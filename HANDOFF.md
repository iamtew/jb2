# Internal player handoff

Experiment branch `internal-yt`. Do not merge or push until Meat Bag says ship it.

Pear stays the default speaker. Public README / Quick Start stay pear-only.

Spec: [docs/md/internal-player.md](docs/md/internal-player.md).

## Current

Levels 0–7 landed, plus a foot-gun pass. Switch lives on Control Panel **YouTube**. Login is a visible WebView2; cookies are `youtube.cookies` beside sqlite.

Speaker routing follows `applied` (boot snapshot). sqlite `internalPlayer` is the tab checkbox until restart. Seed add/remove stay on the local hub. Seek restarts the Range GET. `n` unwraps even without `s`. `lastError` is real.

**Next (code):** live-check holes + volume pill.

1. **Tray Restart is dead.** Systray Restart claims the listen port is already in use and then does nothing. The old process still holds the port; restart never actually replaces it. Fix: release the bind (or kill the old listener) before the new process starts, so Restart works.
2. **Internal queue is broken after the first song.** One track plays. The next either never starts, or the UI looks like it is playing with no audio. Trace hub next/index + rodio sink reuse (stale generation, sink not replaced, playhead ticking without a live decoder). First song staying good is the check.
3. **Volume pill.** Slider for speaker volume. Tabler icon, small pill next to the Twitch Cmds pill; click opens a popup slider like other apps. Persist with the rest of config. Wire to the internal rodio sink (pear path only if it already has a volume hook — do not invent one).

**Next (Meat Bag):** after those land, re-check Restart from the tray, two-plus queued tracks with audio on each, volume pill next to Twitch Cmds.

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
| 6 YouTube tab | done | Control Panel tab owns the switch, status, Login / Remove login. Settings checkbox is gone. |
| 7 session | done | Netscape cookies on InnerTube. Login window dumps SAPISID. Account line from `account/account_menu`. |

126 unit tests green at last land. No live stream check yet.

## Speaker (chosen)

Extract + rodio: InnerTube `player` → audio URL → optional `s`/`n` unwrap in a **hidden** 1×1 WebView2 → rodio (AAC in MP4 only). No YouTube UI. Viz is WASAPI loopback on the default device.

Not this branch: IFrame as decoder, mpv/yt-dlp sidecar, plugin loader, replacing pear on master.

Cipher WebView2 is **not** the login window. Login (level 7) is a **visible** WebView2. Two jobs, two views.

## Control Panel tab (level 6)

`#youtube` mirrors Twitch. Switch is `POST /api/config` `{internalPlayer}`. Status is `GET /api/internal/status` (`internalPlayer`, `applied`, `signedIn`, `account`, `lastError`). “Restart to apply” when sqlite ≠ process snapshot. Do not scrape `/api/ytmd`.

## Session (level 7)

Unsigned InnerTube still works with no file. Age-gated / `LOGIN_REQUIRED` need Login.

1. **Login** (`POST /api/internal/login`) opens a visible WebView2 on `https://www.youtube.com/channel_switcher`. Operator picks account + channel, then closes the window.
2. Poll cookies (`music.youtube.com`, `youtube.com`, `google.com`, `accounts.google.com`) until `SAPISID` / `__Secure-3PAPISID`.
3. Write Netscape `youtube.cookies` beside `jb2.sqlite`. Never git. Never `public_json`.
4. InnerTube sends `Cookie` when the file is present. Cipher unwrap stays the hidden `sig` view.
5. Account name from InnerTube `account/account_menu`.
6. **Remove login** (`POST /api/internal/logout`) deletes the file and clears the header. Does not flip `internalPlayer`.

No pasted cookies. No Google OAuth client in JB2. One cookie file, one `Cookie` string on ureq. No SAPISIDHASH unless Cookie-only fails in a live-check.

## Known gaps (code already landed)

- Restart required after toggling `internalPlayer`. Routing follows `applied`. Live switch is YAGNI until someone hates the restart.
- Hidden sig WebView2 needs the WebView2 Runtime. Ciphered 141-class AAC fails until that helper is up; plaintext AAC can still play.
- rodio/symphonia: AAC in MP4 only. Opus/WebM is skipped on purpose.
- `GET /api/internal/player-script` is `204` until InnerTube has fetched player JS (`prime` on first play or first script poll).
- `event: song` only after the internal hub has actually played (`generation > 0`) so pear mode is not spammed.
- Overlay/admin: internal uses SSE `song` + `GET /api/internal/now`. Pear still uses 26538 WS. Overlay/admin still pick the feed from `/api/ytmd` (the YouTube tab does not).
- Live check (play a real id with pear closed) ran: first song works; queue after that does not. Tray Restart fails with port-in-use. See Next (code).

## Files

| Path | Role |
|------|------|
| [`src/ytplay/`](src/ytplay/) | speaker: `mod.rs` hub, `innertube.rs`, `audio.rs`, `sig.rs`, `session.rs`, `login.rs` |
| [`webroot/sig.html`](webroot/sig.html) | cipher helper page (`window.jb2Unwrap`) |
| [`src/config.rs`](src/config.rs) | `internalPlayer` |
| [`src/server.rs`](src/server.rs) | skip pear when on; `/api/internal/*`; `/cmd/ytmd` mapped locally |
| [`src/tray.rs`](src/tray.rs) | boots hidden sig WebView2 if the flag is on at start |
| [`webroot/admin/index.html`](webroot/admin/index.html) | YouTube tab (`#page-youtube`) |
| [`webroot/admin/app.js`](webroot/admin/app.js) | flag save; SSE `song` when `/api/ytmd` says internal |
| [`webroot/overlay/now.js`](webroot/overlay/now.js) | same SSE path |

## Out of scope until a later line says otherwise

Likes, shuffle, fullscreen, gapless, video on stream, library/liked playlists as a product, plugin loader, documenting this in Quick Start.
