# Internal YouTube player

Public page: [YouTube](youtube.md). This file is the operator spec. New stores default on.

JB2 stays the jukebox: policy, Twitch, seed, overlay look, queue order. This backend is the speaker plus search for `videoId`s. Pear-desktop is an optional fallback.

## Switch

`internalPlayer` on config (sqlite). Boolean. Default `true` for new / empty stores. A stored `false` is not migrated. Restart to apply. Search, song request, queue, overlay feed, and `/cmd/ytmd` follow the boot snapshot (`applied`), not the checkbox, until restart.

- **On:** do not wait for Allow. Do not write pear’s queue. Play audio in-process.
- **Off:** pear-desktop fallback (Allow, JWT, queue slave, overlay WebSocket on 26538).

No plugin architecture. Two speakers, one flag.

## Speaker

Extract + rodio (background, no YouTube window):

1. InnerTube `player` for the current `videoId`. IOS_PRODUCER / ANDROID_VR / ANDROID / VISIONOS first (plaintext AAC). WEB_REMIX last, with session headers. Do not send Music Origin or SAPISIDHASH on the mobile clients (that 400s the player).
2. Prefer a plaintext AAC-in-MP4 URL. Ciphered 141-class AAC is unwrapped by a 1×1 hidden WebView2 that runs YouTube player JS (`s` / `n` only). That view is not the music player. Do not Range-probe googlevideo before play (that was `Stream rejected`).
3. rodio decodes AAC in MP4 on a worker thread. googlevideo bytes fill with ureq on another thread, always with a Range header. Opus/WebM is out (decoder cannot).
4. Output is the default device so existing loopback viz still hears it.

A Google session is optional. Age-gated and `LOGIN_REQUIRED` tracks fail with a clear message until Login has written cookies.

Not this spec: IFrame/watch-page as decoder, mpv/yt-dlp, likes, shuffle, fullscreen, gapless, video on stream. Pear fallback deletion is the current campaign: [HANDOFF.md](../../HANDOFF.md).

## Search and requests

InnerTube search. Reuse existing Music JSON walkers where they match.

`internalMusicOnly` (default on) refuses watch URLs and bare IDs that are not YouTube Music songs. Off queues that `videoId` as audio even if it is not a Music row. Blacklist always applies. `maxDuration` applies when a duration is known (Music search hit). Applies immediately.

## Queue

When internal is on, JB2’s list is the only queue (same jukebox as pear: previous / current / upcoming, play-from-row, last track pauses). Next, previous, seed, skip, pause, seek, play-from-queue, and seed remove are local. Play by queue index, not the first matching `videoId`. Auto-advance emits `event: queue`. Do not correct a pear queue. Requests insert after earlier requests, before seed. Each track gets a fresh rodio sink.

## Now-playing

Internal mode emits song and position on JB2 `/api/events` (`event: song`). Overlay and admin use that, plus `GET /api/internal/now` on connect. Do not dual-feed pear’s WebSocket in this mode. Pear mode keeps the existing socket.

`GET /api/internal/player-script` returns cached YouTube player JS for the hidden cipher page (`data.script`). `204` means not fetched yet.

## Control Panel tab

YouTube has its own Control Panel tab (`#youtube`), same shape as **Twitch**: speaker line, a session card (channel, @handle, email, photo), Login / Remove login, then the `internalPlayer` switch and Music-only. Session and Music-only are grayed and disabled while the speaker checkbox is off. Play errors sit under the speaker line, not inside the account name. Tray **Restart** relaunches the process (needed after the speaker switch). Music-only applies immediately.

`GET /api/internal/status` is `internalPlayer` (sqlite), `applied` (boot), `internalMusicOnly`, `signedIn`, `account`, `handle`, `email`, `photo`, `lastError` (last play or login failure). Flags save through `POST /api/config`. Dock volume pill is `internalVolume` (0–100, default 100). The slider applies while dragging (`POST /api/config`); rodio is set before sqlite writes. Pear only if `/api/v1/volume` already exists.

## Session

Optional Google login for age-gated / `LOGIN_REQUIRED` tracks and some higher-quality itags.

- **Login:** visible WebView2, YouTube channel switcher, then YouTube Music. Operator picks the **channel that should play music** and closes the window. The session card must show that channel.
- Cookies land in `youtube.cookies` next to the operator store (not sqlite public config, not git). InnerTube WEB calls send `Cookie` plus `SAPISIDHASH` (Cookie-only was not enough for the bot-check).
- Cipher unwrap stays the hidden 1×1 WebView2. Login is a second, visible view.
- **Remove login** deletes the cookie file and wipes the login WebView cookies so the next Login starts signed out. It does not turn the internal speaker off.
- Unsigned must keep working when no file is present.

See [HANDOFF.md](../../HANDOFF.md) for the agent slice list and gaps.
