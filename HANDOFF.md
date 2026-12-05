# Internal player handoff

Experiment branch `internal-yt`. Do not merge to `master` until Meat Bag says ship it.

Pear stays the default speaker. `internalPlayer` is off unless the operator turns it on. Public README / Quick Start stay pear-only until Meat Bag asks otherwise.

Spec: [docs/md/internal-player.md](docs/md/internal-player.md).

## Current

**Next:** stream with the Settings switch on. Confirm search, `!sr`, skip, overlay seek bar, pear closed. Cipher unwrap needs WebView2 Runtime on the box.

Agents: mark a level `done` when its “done when” is true, name the files you touched, and set **Next**.

## Levels

| Level | Status | Done when |
|-------|--------|-----------|
| 0 docs | done | This file, spec, AGENTS experiment note. |
| 1 switch | done | `internalPlayer` default false. Off = pear. On = skip pear. |
| 2 play one | done | Hidden WebView2 cipher unwrap, InnerTube player, rodio AAC, pause/seek, JB2 `event: song`. |
| 3 search / !sr | done | InnerTube search + songrequest + Add/Now. Watch URLs play as audio. |
| 4 queue / seed | done | Local queue is the only list. Next/prev/seed. No pear queue writes. |
| 5 overlay | done | Overlay + admin now-playing from `/api/events` `song` when internal. |

## Speaker (chosen)

Extract + rodio: InnerTube `player` → audio URL → optional `s`/`n` unwrap in a 1×1 hidden WebView2 → rodio (AAC in MP4). No YouTube UI. Viz is WASAPI loopback on the default device.

Not this branch: hidden YouTube IFrame as the decoder, mpv/yt-dlp sidecar, replacing pear on master.

## Files

- [`src/ytplay/`](src/ytplay/) speaker
- [`webroot/sig.html`](webroot/sig.html) cipher helper page
- [`src/config.rs`](src/config.rs) `internalPlayer`
- [`src/server.rs`](src/server.rs) internal routes and command mapping
- Overlay [`webroot/overlay/now.js`](webroot/overlay/now.js), admin [`webroot/admin/app.js`](webroot/admin/app.js)

## Out of scope until a later level says otherwise

Likes, shuffle, fullscreen, gapless, video on stream, Google login, plugin loader.
