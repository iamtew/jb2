# HTTP

Skip this page unless you are wiring Streamer.bot or another program. Default bind is `0.0.0.0`, so these addresses work on this PC (`localhost` means this computer) and from another computer on your network. They are not pages on the internet. There is no password. Do not forward the port (default `42420`) out to the internet. Anyone who can open it can change the queue, the settings, and chat as the bot.

![API](../img/admin-api.png)

Control Panel → API is the on-screen form of these addresses.

Answers are JSON: `{ "exitCode": 0|1, "message"?, "data"? }`. `exitCode` 0 worked. App failures are still HTTP 200, with `exitCode` 1. Unknown `/api/*` and `/cmd/jb/*` routes are 404. Stream Deck and Streamer.bot talk to JB2 on this port.

No login is required, so another computer on your network (OBS, Control Panel, Streamer.bot on a second PC) can reach everything. Browser writes (`POST`, `PUT`, `PATCH`, `DELETE`) whose `Origin` does not match the `Host` they were sent to get 403, so a random web page cannot change settings or chat as the bot. The same check covers GET aliases that change the stream (`/cmd/jb/play`, `pause`, `next`, `previous`, `songrequest`, `commands/on`, `commands/off`, and GET `/cmd/ytmd/play`, `volume`, and the other player writes). A mutating GET with `Sec-Fetch-Site: cross-site` is also 403, because an `img` or prefetch often sends no `Origin`. Read-only GETs stay open. `Origin: null` never matches. Clients that send no `Origin` (Streamer.bot, curl) are unaffected. Request bodies over 1 MiB get 413.

| Path | Role |
|---|---|
| `GET /health` | liveness (`data.version` is `{git tag}-{git hash short}`, plus `-dirty` if the build tree was dirty) |
| `GET /api/update` | GitHub `/releases/latest` redirect vs installed tag (`data.installed`, `data.latest`, `data.updateAvailable`, `data.url`). Cached ~10 min. Network miss is `exitCode: 1` with `updateAvailable: false` |
| `GET /cmd/jb/songinfo` | now playing. `message` is the Commands Chat replies line (default `Song: Title — Artist. Playback state: playing.`). Nothing loaded: `Song unavailable. No current track information was returned by the player.` |
| `GET /cmd/jb/queueinfo` | the whole list, message `N in queue` from Chat replies. Fails only when the list is empty: `Queue unavailable. No queue items were returned by the player.` Pause does not fail it |
| `GET /cmd/jb/songrequest?input=` | search and queue (`now=1` plays immediately, `by=` stores who asked, `panel=1` marks a Control Panel add). `message` is the Chat replies line. HTTP leaves `{mention}` empty; chat fills it |
| `GET /cmd/jb/search?input=` | search hits (`browse=` lists album, artist top songs, or playlist tracks; `limit=` 1–40, default 8) |
| `GET /cmd/jb/commands` | Twitch chat commands on/off |
| `GET /cmd/jb/commands/on` `off` | enable or disable Twitch chat commands |
| `GET /cmd/jb/play` `pause` `next` `previous` | transport aliases (`GET` or `POST`) |
| `/cmd/ytmd/*` | player routes (method suffix or `?_method=`). Play, pause, toggle-play, next, previous, seek-to, ±10s, volume, toggle-mute, song, and queue map. Like, dislike, shuffle, repeat, and fullscreen stay unused (`like`, `like-state`, `dislike`, `shuffle`, `repeat-mode`, `switch-repeat`, `fullscreen`). `POST /cmd/ytmd/volume?volume=` sets the speaker, then writes `internalVolume`. `save=0` sets the speaker and skips the write |
| `GET /api/events` | SSE (`twitch` / `chat` / `seed` / `commands` / `cmdHistory` / `queue` / `overlay` / `audioVisualizer` / `song`). `queue` data is `{ rev, items, status }` when that list changes. A write that could not be read back sends `{ rev, refresh: true }` instead, and a bad read does not bump `rev` |
| `GET /api/queue` | Control Panel queue rows (`data.rev`, `data.items`, `data.status`). Same snapshot as `event: queue` |
| `/api/config` | blacklist, bannedVideoIds, maxDuration, maxQueue, maxPerUser, announceNowPlaying, playWhenSilent, speakerDevice, audioQuality, internalMusicOnly, allowOfficialVideo, allowUserVideo, internalVolume, seedPlaylists, clearQueueOnRequest, openHome / openAdmin / openStage / openOverlay / trayToast, Twitch, command cooldowns, chatMessages, overlayLayout, audioVisualizer (`GET`, and `POST` or `PUT` to save). `chatMessages` is the canned chat lines; missing or blank keys fill from the shipped defaults. Edit them on Commands → Chat replies. The queue list is the sqlite key `queue`, not this JSON |
| `GET /api/audio/devices` | speaker outputs for Settings (`data.devices`: `{ name, default }`). Empty `speakerDevice` follows the Windows default |
| `GET /api/ytmd` | `{ internalPlayer: true }`. Overlay and admin take now-playing from SSE |
| `GET /api/internal/now` | speaker snapshot for overlay/admin on connect |
| `GET /api/internal/status` | YouTube tab: session (channel, `@handle`, email, photo, Premium or Free), YouTube Music only, allow official music video (`allowOfficialVideo`), allow regular YouTube video (`allowUserVideo`), `lastError` (last play failure; login env errors stay on `webviewRuntime`), `audioItag` / `audioBitrate` / `audioStream` |
| `POST /api/internal/login` | open the YouTube login window |
| `POST /api/internal/logout` | Remove login: forget the YouTube session |
| `GET /api/internal/player-script` | the cached YouTube player script (`data.script`). 204 while it is still warming |
| `GET` / `PUT /api/overlay` | live overlay layout (`x`, `y`, `canvasW`, `canvasH`, `theme`, `seekStyle`, `seekDir` `lr`/`rl`/`tb`/`bt` default `lr`, opacities, `panelW`/`panelH`, `pulse`, `glass`, `grid` comma list or `off`, `snap` default true, `overlayHidden`, `vizLayers` up to 8 `{ id, x, y, w, h, hidden, style, color, colorDir, bands, mirror, peakFall -1..1 }`, `layers` front-to-back ids, plus `vizX`/`vizY`/`vizW`/`vizH` copies of the first viz layer). `save: true` on PUT writes sqlite and sets `audioVisualizer.enabled` if any viz layer is visible. See [Overlay Stage](stage.md) |
| `GET /sse/audio` | audio analysis SSE (`event: audio`). Frames are `{ "type": "audio", "volume", "bass", "mid", "treble", "spectrum", "beat", "beatStrength" }` plus `volumeLeft` / `volumeRight` when playback is stereo. Status frames are `{ "type": "status", "state": "capturing" \| "silent" \| "error" }`. Not mixed into `/api/events` |
| `GET /api/audio` | one snapshot of the latest analysis frame or status |
| `audioVisualizer` on `/api/config` | capture: `enabled` (default false; Stage overlay save also sets this from any unhidden viz layer), `spectrumBands` (1–32, default 16), `smoothing` (0–1, release only, shared by every viz layer), `updateHz` (stored, not the tick), `bassHz` / `midHz` / `trebleHz` as `[low, high]`. Levels come from JB2 playback. Look per layer lives on overlay `vizLayers`. Frames are 60 Hz. Saving it emits `event: audioVisualizer` with `{ "enabled", "style", "color", "colorDir", "spectrumBands", "smoothing", "mirror", "peakFall" }` (`peakFall` -1..1) on `/api/events` |
| `POST /api/config/import` | merge a JB1 or JB2 JSON dump |
| `/api/seed/*` `/cmd/jb/seed/*` | seed playlists. See [Seed](seed.md) |

Twitch login, connect, and chat routes are listed in [Twitch](twitch.md).

The tray menu opens Home, the Control Panel, Overlay Stage, and the Overlay. The addresses, for when that menu does nothing or another program needs them, are in [Overview](overview.md).
