# Internal player handoff

Experiment branch `internal-yt`. Do not merge to `master` until Meat Bag says ship it.

Pear stays the default speaker. `internalPlayer` is off unless the operator turns it on. Public README / Quick Start stay pear-only until Meat Bag asks otherwise.

Spec: [docs/md/internal-player.md](docs/md/internal-player.md).

## Current

**Next:** level 2 — play one `videoId` (WebView2 sig, InnerTube player, rodio).

Agents: mark a level `done` when its “done when” is true, name the files you touched, and set **Next**.

## Levels

| Level | Status | Done when |
|-------|--------|-----------|
| 0 docs | done | This file, spec, AGENTS experiment note. No runtime change. |
| 1 switch | done | `internalPlayer` default false. Off = identical to master. On = skip pear auth. |
| 2 play one | pending | Hidden WebView2 cipher unwrap, InnerTube player, rodio AAC, pause/seek, JB2 position events. |
| 3 search / !sr | pending | Search + songrequest + Add/Now on internal. Any public `videoId` as audio. |
| 4 queue / seed | pending | Local queue is the only list. Next/prev/seed. No pear queue writes. |
| 5 overlay | pending | Overlay + admin now-playing from JB2 SSE. Pear can be closed. |

## Speaker (chosen)

Extract + rodio: InnerTube `player` → audio URL → optional `s`/`n` unwrap in a 1×1 hidden WebView2 → rodio (AAC in MP4). No YouTube UI. Viz is WASAPI loopback on the default device.

Not this branch: hidden YouTube IFrame as the decoder, mpv/yt-dlp sidecar, replacing pear on master.

## Out of scope until a later level says otherwise

Likes, shuffle, fullscreen, gapless, video on stream, Google login, plugin loader.
