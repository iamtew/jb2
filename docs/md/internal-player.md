# Internal YouTube player

Public page: [YouTube](youtube.md). This file is the operator spec.

JB2 stays the jukebox: policy, Twitch, seed, overlay look, queue order. This backend is the speaker plus search for `videoId`s.

`/cmd/ytmd/*` is a player route onto the hub.

## Speaker

Extract + rodio (background, no YouTube window):

1. InnerTube `player` for the current `videoId`. IOS_PRODUCER / ANDROID_VR / ANDROID / VISIONOS first (plaintext AAC). Signed-in adds TVHTML5 with cookies, then WEB_REMIX. The client that last returned the ceiling itag is tried first on the next open, and the walk stops once that itag resolves (signed-in high keeps going past plaintext 140 until itag 141; a failed cipher unwrap does not count). Signed out, a remembered WEB or TV client stays in place. A failed client falls back through this same list. Do not send Music Origin or SAPISIDHASH on the mobile clients (that 400s the player).
2. The saved audio quality picks the AAC itag. **Low** is itag 139 (AAC HE, 48 kbps), then 140. **Normal** is itag 140 (AAC, 128 kbps). **High** is itag 141 (AAC, 256 kbps), then 140, and only when the session is Premium. Nothing saved means High for a known Premium account and Normal otherwise. Cipher unwrap is `s` / `n` in the hidden 1×1 view: the player script's URL helper writes `sig`, and its `/n/` helper rewrites `n`. ExecuteScript does not wait on that Promise, so the view polls. WEB googlevideo opens with the minted `pot`. The same URL with no `pot` is the fallback if that token is rejected. Do not Range-probe googlevideo before play. If 141 will not open, try plaintext 140. The YouTube speaker line shows itag, codec, kbps, and quality. A quality change applies on the next track.
3. rodio decodes AAC in MP4 on a worker thread. googlevideo bytes fill with ureq on another thread, always with a Range header. Opus/WebM is out (decoder cannot).
4. Output is Settings → Playback → Output (`speakerDevice`). Empty follows the current Windows default, including while a song is playing. A named device stays on that output. A missing name falls back to the Windows default and playback continues. The overlay visualizer copies the decoded samples from that playback, so other apps on the same device do not move the spectrum.

A Google session is recommended. Age-gated and `LOGIN_REQUIRED` tracks fail with a clear message until Login has written cookies. Unsigned play still works for tracks that do not need a login.

## Search and requests

Free-text search (`!sr`, the dock field, and a Spotify title) is not a 1-to-1 match with the YouTube Music desktop client. Which row it queues is still being refined. InnerTube search posts a body meant to follow the Music web client's search POST: that page's context (`client`, `user`, `request`), with that page's cold and hot hashes on `client.configInfo` and `originalUrl` left as the homepage, plus the fields the Music page adds on send (screen, clock, `musicAppInfo`, `adSignalsInfo`, and on a query `suggestStats` and `inlineSettingStatus`) and its API key. No page yet: `hl=en` and no `gl`. The player client still sends `gl=US`. Reuse existing Music JSON walkers where they match. A typed request stays on the first mixed page when that page has the song by the named artist. Otherwise, when a next-page token is present (`nextContinuationData.continuation`, or a search `continuationCommand.token`), it posts that continuation and picks from both pages. The Library tab's `reloadContinuationData` is not that token. The request text has to match every significant word after accents fold to plain letters. A soft hyphen stays inside the word. A roman numeral is its own word.

`internalMusicOnly` (default on) refuses watch URLs and bare IDs that are not YouTube Music songs. Off queues that `videoId` as audio even if it is not a Music row. Blacklist always applies. A typed or Spotify hit with no length is refused. A pasted watch URL still queues when the length is missing, and `maxDuration` applies when a duration is known. Control Panel → YouTube keeps Music-only as a draft until Save.

## Queue

JB2’s list is the only queue (previous / current / upcoming, play-from-row, last track pauses). **Clear** stops playback and empties that list, so nothing stays loaded. Pause holds the current song. Next, previous, seed, skip, pause, seek, play-from-queue, and seed remove are local. Play by queue index, not the first matching `videoId`. The next and previous rows are prepared while the current song plays. A manual switch keeps that song audible until the new decoder loads, and queue and now-playing events move as soon as that row is claimed. Requests insert after earlier requests, before seed. Each track gets a fresh rodio sink.

## Now-playing

`event: song` goes out when the track, pause, or loading flag changes, including `position` at that moment and `audioStream` / `lastError`. A moving playhead does not send another event. The Control Panel dock and the overlay advance the bar on their own clock between those events. A song event corrects the time. Pause and loading hold the bar. While `loading` is true, the Control Panel dock seek row says **Opening this song…** and shows a moving busy bar until that row is audible. Overlay and Overlay Stage still hold their bars. A dock seek stays where it was dragged until the player position catches up. Overlay Stage uses the same overlay script. Both pages also read `GET /api/internal/now` on connect.

`GET /api/internal/player-script` returns cached YouTube player JS for the hidden cipher page (`data.script`). `204` means not fetched yet. Process start fetches that script once in the background (`player js: prime` in the log). A play or cipher poll that arrives during the download waits for it instead of starting a second one. A failed fetch leaves the cache empty. The next caller tries once more. After a second miss, the next try waits 5 seconds.

## Control Panel tab

YouTube has its own Control Panel tab (`#youtube`), same shape as **Twitch**: speaker line, a session card (channel, @handle, email, photo, and **Premium** or **Free** once YouTube says), Login / Remove login, then Music-only and audio quality. Play errors sit under the speaker line, not inside the account name. If the WebView2 Runtime is missing, `#youtubeFormFeedback` says `The WebView2 Runtime is missing. Install it from https://developer.microsoft.com/microsoft-edge/webview2/. Play still works at Normal.` That line is `webviewRuntime` on `GET /api/internal/status`, not `lastError`. Music-only and audio quality stay a draft until Save. Audio quality then applies from the next track.

On first open with no Google session, an in-app dialog asks to sign in. **Not now** dismisses it; the same dialog returns if a play fails because a login is required.

`GET /api/internal/status` is `internalPlayer` (true), `applied` (true), `internalMusicOnly`, `allowOfficialVideo` and `allowUserVideo` (both default false; typed search may leave the song for an official video, then a YouTube upload), `audioQuality` (`low`, `normal`, or `high` — the quality the next track will use), `signedIn`, `account`, `handle`, `email`, `photo`, `premium` (true, false, or null until a signed-in TV reply says), `lastError` (last play failure), `webviewRuntime` (empty when the WebView2 environment started; otherwise the missing-Runtime sentence), `audioItag`, `audioBitrate`, `audioStream` (e.g. `itag 141 · AAC 256 kbps · high (Premium)`). Music-only and audio quality save through `POST /api/config`. A non-Premium `audioQuality: high` is stored as `normal`. Dock volume pill is `internalVolume` (0–100, default 100). It opens a vertical slider: 100 at the top, 0 at the bottom, Mute under the track. Dragging sets the speaker immediately (`POST /cmd/ytmd/volume?volume=N&save=0`). Releasing the slider writes sqlite `internalVolume`. Mute (`POST /cmd/ytmd/toggle-mute`) writes too. A restart restores that settled level.

Audio quality rows:

- **Low** — itag 139, AAC HE, 48 kbps. Anyone, including signed out.
- **Normal** — itag 140, AAC, 128 kbps. Anyone. Default when nothing is saved and the account is not Premium.
- **High** — itag 141, AAC, 256 kbps. Premium only. Disabled in the panel otherwise.

## Session

Google login for age-gated / `LOGIN_REQUIRED` tracks and Premium AAC (itag 141).

- **Login:** visible WebView2, YouTube channel switcher, then YouTube Music. Operator picks the **channel that should play music** and closes the window. The session card must show that channel.
- Cookies land in `youtube.cookies` next to the operator store (not sqlite public config, not git). InnerTube WEB calls send `Cookie` plus `SAPISIDHASH` (Cookie-only was not enough for the bot-check).
- Cipher unwrap stays the hidden 1×1 WebView2. Login is a second, visible view.
- **Remove login** deletes the cookie file and wipes the login WebView cookies so the next Login starts signed out.
- Unsigned still works when no file is present.

Catalog walkers: [`src/ytm/`](../../src/ytm/).
