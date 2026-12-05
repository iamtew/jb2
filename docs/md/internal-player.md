# Internal YouTube player

Experiment spec. Not in the public docs nav. Operator switch, off by default.

JB2 stays the jukebox: policy, Twitch, seed, overlay look, queue order. This backend is only the speaker plus search for `videoId`s.

## Switch

`internalPlayer` on config (sqlite). Boolean. Default `false`. Restart to apply.

- **Off:** pear-desktop path unchanged (Allow, JWT, queue slave, overlay WebSocket on 26538).
- **On:** do not wait for Allow. Do not write pear’s queue. Play audio in-process.

No plugin architecture. Two speakers, one flag.

## Speaker

Extract + rodio (background, no YouTube window):

1. InnerTube `player` for the current `videoId`.
2. Prefer a plaintext AAC-in-MP4 URL. Ciphered 141-class AAC is unwrapped by a 1×1 hidden WebView2 that runs YouTube player JS (`s` / `n` only). That view is not the music player.
3. rodio decodes AAC in MP4 on a worker thread. googlevideo bytes fill with ureq on another thread. Opus/WebM is out (decoder cannot).
4. Output is the default device so existing loopback viz still hears it.

A Google session is not required for v0. Age-gated and `LOGIN_REQUIRED` tracks fail with a clear message. Optional sign-in is specified below; it is not built yet.

Not this spec: IFrame/watch-page as decoder, mpv/yt-dlp, likes, shuffle, fullscreen, gapless, video on stream.

## Search and requests

InnerTube search. Reuse existing Music JSON walkers where they match.

Watch URLs and bare IDs queue that `videoId` as audio even if it is not a Music “song” row. Blacklist and `maxDuration` still apply.

## Queue

When internal is on, JB2’s list is the only queue. Next, previous, seed, skip, pause, seek are local. Do not correct a pear queue.

## Now-playing

Internal mode emits song and position on JB2 `/api/events` (`event: song`). Overlay and admin use that, plus `GET /api/internal/now` on connect. Do not dual-feed pear’s WebSocket in this mode. Pear mode keeps the existing socket.

`GET /api/internal/player-script` returns cached YouTube player JS for the hidden cipher page (`data.script`). `204` means not fetched yet.

## Control Panel tab (not built)

YouTube integration gets its own Control Panel tab, same shape as **Twitch**: status, the `internalPlayer` switch, Login / Remove login. The Settings checkbox is a placeholder; move it when the tab exists so the flag lives in one place. Restart still applies the speaker.

## Session (not built)

Optional Google login for age-gated / `LOGIN_REQUIRED` tracks and some higher-quality itags.

- **Login:** visible WebView2, YouTube channel switcher, operator picks account and channel, closes the window.
- Cookies land in a Netscape file next to the operator store (not sqlite public config, not git). InnerTube calls send `Cookie` when that file exists.
- Cipher unwrap stays the hidden 1×1 WebView2. Login is a second, visible view.
- **Remove login** deletes the cookie file. It does not turn the internal speaker off.
- Unsigned must keep working when no file is present.

See [HANDOFF.md](../../HANDOFF.md) for the agent slice list and gaps.
