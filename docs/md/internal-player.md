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

Google login is not required for v0. Age-gated and `LOGIN_REQUIRED` tracks fail with a clear message.

Not this spec: IFrame/watch-page as decoder, mpv/yt-dlp, likes, shuffle, fullscreen, gapless, video on stream.

## Search and requests

InnerTube search. Reuse existing Music JSON walkers where they match.

Watch URLs and bare IDs queue that `videoId` as audio even if it is not a Music “song” row. Blacklist and `maxDuration` still apply.

## Queue

When internal is on, JB2’s list is the only queue. Next, previous, seed, skip, pause, seek are local. Do not correct a pear queue.

## Now-playing

Internal mode emits song and position on JB2 `/api/events`. Overlay and admin use that. Do not dual-feed pear’s WebSocket in this mode. Pear mode keeps the existing socket.
