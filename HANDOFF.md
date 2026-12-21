# Handoff

This file is the project todo. Meat Bag **todo** means add or update items here with enough context for the next Clanker (what, where, why, done-when). Do not create a separate TODO.md.

Spec: [docs/md/internal-player.md](docs/md/internal-player.md). Agents: [AGENTS.md](AGENTS.md). Audio: [`.cursor/rules/internal-speaker.mdc`](.cursor/rules/internal-speaker.mdc). Admin chrome: [`.cursor/rules/admin-panel.mdc`](.cursor/rules/admin-panel.mdc). Clean compile: [`.cursor/rules/clean-build.mdc`](.cursor/rules/clean-build.mdc).

## Open

### Search like the Music page

Free-text search is not a 1-to-1 match with the YouTube Music desktop client, and which row it queues is still being refined. That sentence stays in [`docs/md/requests.md`](docs/md/requests.md), [`docs/md/youtube.md`](docs/md/youtube.md), and [`docs/md/internal-player.md`](docs/md/internal-player.md). Later search work rewrites those paragraphs and must not turn them back into a claim that the desktop match is done.

Landed 2026-12-18. The signed-in Enter (this account, Music page, not a signed-out tab) posts the homepage `client` / `user` / `request`, then fills screen, clock, `musicAppInfo`, and `adSignalsInfo`, and copies three strings from that same homepage onto `client.configInfo`: `coldConfigData` from `RAW_COLD_CONFIG_GROUP.configData`, `coldHashData` from `SERIALIZED_COLD_HASH_DATA`, `hotHashData` from `SERIALIZED_HOT_HASH_DATA`. They rotate with the page. They are parsed on the homepage GET [`ensure_player_js`](src/ytplay/innertube.rs) already does, and a later search does not GET again. A page without them does not invent any.

A fresh Enter from the homepage leaves `originalUrl` as `https://music.youtube.com/`. No `&cbrd=1`. `musicAppInfo.pwaInstallabilityStatus` is `PWA_INSTALLABILITY_STATUS_CAN_BE_INSTALLED`. `suggestStats` is `ENTER_KEY` / `youtube-music` / `KEYBOARD`, `zeroPrefixEnabled` true, no `assistedQueryInfo`. Edit times are milliseconds since this process started, not 0. `availableSuggestions` is `{index, type}` only, from `music/get_search_suggestions` for that query (history 25, text suggestion 0, shelf row 46). No suggestion text. A failed suggestion call leaves the list empty and search still runs. `dt` is the time of the send. `u_cd` is this display's color depth. `bc` is `31` (the five capability bits, confirmed on the signed-in page). `u_his` stays `1` (a first document). The capture tab's history length was that tab's own navigations, not a value to copy. `bih` / `biw` and `brdim` use this desktop: screen as the outer size, work area as the viewport. The headless capture's 800×600 window is not this machine. The page gzips the body. JB2 still posts plain JSON. Headers are unchanged. No Songs `params`.

On this session the signed-in Enter post for `Ed Sheeran Barcelona` included `RCu_OEquSEk` as `Song • Ed Sheeran • 3:12`, with no play count on that row, then Mix Factor `IMkOtM-YlDE`. A full document load of the search URL also showed Galway Girl `K0WAS1pyocY` (963M plays) above that. That shelf was not in the Enter post. `Dua Lipa Don't Start Now` Enter started at Love Again `IkL-RjXJLv0`. The document load put official video `oygrmJFKYZY` above it. Catalog track `oNWW0D39moU` was on neither. JB2's plain post matched the Enter rows, including `RCu_OEquSEk` without a play count. The morning 77 million plays row was not on this Enter. Picker was not changed.

**Files:** [`finish_search_body`](src/ytplay/innertube.rs) is now [`fill_context`](src/ytplay/innertube.rs) and [`search_envelope`](src/ytplay/innertube.rs). Also [`suggest_stats`](src/ytplay/innertube.rs), [`ad_signals`](src/ytplay/innertube.rs), [`ensure_player_js`](src/ytplay/innertube.rs), [`gcf_hashes`](src/ytplay/innertube.rs). The search sentences in [`docs/md/youtube.md`](docs/md/youtube.md), [`docs/md/requests.md`](docs/md/requests.md), and [`docs/md/internal-player.md`](docs/md/internal-player.md).

**Checked:** `homepage_context_is_the_search_body` posts the three hash fields when the fixture has them, and does not invent them when it does not. `cargo test` is warning-clean. Meat Bag live check still owed: restart, both switches off, `!sr Ed Sheeran Barcelona`.

Rejected. Do not bring these back:

- Copying the signed-out tab's `client`, visitor, user agent, or `&cbrd=1`
- Hardcoding cold or hot hashes from one capture
- Calling the post done because the keys match while suggestions are empty, edit times are `0`, and the hashes are absent
- Gzip, a new header, or a Songs `params` without a capture that shows it changes the page
- Fetching the homepage again on every search, or when `player_js` is already cached
- Replacing the signed-in homepage `client` with a rebuilt name, version, `hl`, and `gl`
- Changing [`search_decision`](src/ytm/parse.rs), the score weights, or the two video switches in this unit
- Touching [`src/ytplay/audio.rs`](src/ytplay/audio.rs)
- Running the 3870-song test to see if the post worked
- Logging `visitorData`, `rolloutToken`, `deviceExperimentId`, `configInfo`, or the API key

### Logged-in Music search

Landed 2026-12-18. Stored the homepage Innertube context. **Search like the Music page** replaced the stand-in send: cold and hot hashes on `client.configInfo`, homepage `originalUrl`, and the Enter `suggestStats`. No page yet: `hl=en` and no `gl`. The player client still sends `gl=US`. The live `!sr` check is still owed.

**This unit posts the homepage `INNERTUBE_CONTEXT` (`client`, `user`, `request`) plus screen, clock, `musicAppInfo`, `adSignalsInfo`, `suggestStats`, and `inlineSettingStatus`. Search like the Music page replaced the stand-in values in that fill.**

[`Innertube::search`](src/ytplay/innertube.rs) and [`Innertube::search_continuation`](src/ytplay/innertube.rs) both call [`search_body`](src/ytplay/innertube.rs). That builds [`search_context`](src/ytplay/innertube.rs): `clientName` `WEB_REMIX`, `clientVersion`, `hl`, and `gl` when the homepage had one. [`SEARCH_URL`](src/ytplay/innertube.rs) is `https://music.youtube.com/youtubei/v1/search?prettyPrint=false` with no key. [`post_json`](src/ytplay/innertube.rs) already sends `UA_WEB`, `X-Goog-Api-Format-Version: 2`, and [`attach_cookie`](src/ytplay/innertube.rs) → [`attach_innertube`](src/ytplay/session.rs): cookies, SAPISIDHASH, Music Origin, and `X-Goog-Visitor-Id` from the `VISITOR_INFO1_LIVE` cookie. That header is not `client.visitorData`. Leave those headers.

[`ensure_player_js`](src/ytplay/innertube.rs) GETs `https://music.youtube.com/` with those cookies (`Accept-Language: en`, 15s). On that HTML it stores [`extract_client_version`](src/ytplay/innertube.rs) and [`music_page_locale`](src/ytplay/innertube.rs), then fetches the player script. Version and locale are stored before that script GET, and they stay when it fails. Once `player_js` is set, the next call returns there and does not GET the homepage again. [`music_page_locale`](src/ytplay/innertube.rs) only reads 180 characters after `"INNERTUBE_CONTEXT":` and keeps `hl` and `gl`. The rest of the object is dropped. Fallback today, and still the fallback when the page has no context: `hl=en` and no `gl`. [`CLIENT_VER`](src/ytplay/innertube.rs) `1.20250409.01.00` is the version when the page has none. [`Innertube::web_remix`](src/ytplay/innertube.rs) stays `gl=US` for the player. [`post_innertube_browse`](src/ytm/mod.rs) stays `gl=US` for album, playlist, and artist pages. [`refresh_account`](src/ytplay/session.rs) stays the short client.

`search_body` is the only search POST. [`Hub::search`](src/ytplay/mod.rs) and [`Hub::search_continuation`](src/ytplay/mod.rs) call it. [`App::typed_search`](src/server.rs) is chat `!sr`, the dock field, and a Spotify link, including the one continuation page. [`App::search`](src/server.rs) (`GET /cmd/jb/search`) lists the same first page. Both follow this change. Do not edit either function.

On this session (2026-12-18) the homepage context client is `hl=en`, `gl=NL`, `clientName` `WEB_REMIX`, `clientVersion` `1.20261213.16.00`, plus `visitorData`, `deviceExperimentId`, `rolloutToken`, `configInfo`, browser, OS, platform, and `originalUrl`. The context also has `user.lockedSafetyMode` and `request.useSsl`. The same HTML has `INNERTUBE_API_KEY`. Those token values stay out of the repo, the tests, and the log. Ed Sheeran, Barcelona, `RCu_OEquSEk`, is the front song on music.youtube.com for this account (77 million listens). A four-field `typed_search` of `Ed Sheeran Barcelona`, both video switches off, returned no catalog song. A later call with that same client returned the id, card text `Song • Ed Sheeran • 3:12`, no play count. [`search_decision`](src/ytm/parse.rs) takes that id when the row is on the payload. The miss is the POST. The same client on the 32 Ed Sheeran Hot 100 rows: 21 pass, 1 wrong artist (Eraser by Calming Cadence), 10 with no catalog song (New Man, Supermarket Flowers, How Would You Feel (Paean), Barcelona, I Don't Care, Beautiful People, Antisocial, Best Part Of Me, Shivers, The Joker And The Queen). Four of the passes are Ed Sheeran acoustics. That is measured. Do not run it again to confirm the bug.

**Landed.** The homepage context is stored on the GET that already runs, and search posts that `client`, `user`, and `request`. Do not redo this list. The send-time values are the stand-ins **Search like the Music page** replaces.

- Parse the first `"INNERTUBE_CONTEXT":` object. Walk braces, skip JSON strings, then `serde_json`. A wider copy of the 180-character locale window is not the object. Keep [`music_page_locale`](src/ytplay/innertube.rs) for the fallback.
- From that object keep `client`, `user`, and `request`. Send `client` as the page wrote it, including `visitorData`. `clickTracking` stays off. The fill that landed adds screen, clock, `musicAppInfo`, `adSignalsInfo`, and on a query `suggestStats` and `inlineSettingStatus`, with local stand-ins. That is not the page's send.
- Store it in [`ensure_player_js`](src/ytplay/innertube.rs) next to version and locale, including when the script GET fails. [`Innertube::new`](src/ytplay/innertube.rs) grows that slot. The `player_js` early return stays, so a later search does not GET again.
- No object, or the parse fails: [`search_context`](src/ytplay/innertube.rs) as it is now. Search still runs.
- `INNERTUBE_API_KEY` is a quoted string on that same HTML, not a field inside the context. Store it beside the context. Append `&key=` to [`SEARCH_URL`](src/ytplay/innertube.rs) when it is present. Missing or empty: the URL unchanged. [`POT_API_KEY`](src/ytplay/innertube.rs) belongs to `mint_gvs_pot`. It is not this key.
- Continuation uses `search_body`, so it posts the same context and key. The **Next search page** lines that say the body drops `gl` describe the four-field client. Correct those sentences in this file when this lands. The next-page rules stay.
- No Songs `params`. The player still sends `gl=US`. Browse and account refresh stay as they are. A log line that a homepage context was stored is enough. Do not log `visitorData`, `rolloutToken`, `deviceExperimentId`, `configInfo`, or the key.
- Docs in the same unit: the search sentence in [`docs/md/youtube.md`](docs/md/youtube.md), [`docs/md/requests.md`](docs/md/requests.md), and [`docs/md/internal-player.md`](docs/md/internal-player.md). It says search uses the homepage language and country. It should say search posts that page's Innertube context (`client`, `user`, `request`) and its API key. No page yet: `hl=en` and no `gl`. The player client still sends `gl=US`.

**Files:** [`src/ytplay/innertube.rs`](src/ytplay/innertube.rs) (`ensure_player_js`, `search_body`, `search_context`, `SEARCH_URL`, `Innertube::new`). The three doc sentences above. The two `gl` sentences in **Next search page**. Not [`src/ytplay/audio.rs`](src/ytplay/audio.rs). Not [`Innertube::web_remix`](src/ytplay/innertube.rs). Not [`search_decision`](src/ytm/parse.rs). Not [`App::typed_search`](src/server.rs) or [`App::search`](src/server.rs). Not [`post_innertube_browse`](src/ytm/mod.rs). Not the two video switches. Not `internalMusicOnly`.

**Tests:** `cargo test` warning-clean. Call `C:\Users\Mikael\.cargo\bin\cargo.exe`. Add `homepage_context_is_the_search_body` beside [`music_page_locale_is_the_search_country`](src/ytplay/innertube.rs). A fixture context with `client.visitorData`, `user`, `request`, and `clickTracking` posts the three, drops `clickTracking`, adds `adSignalsInfo`, and a query also sends `suggestStats` and `inlineSettingStatus`. The URL gains `&key=` from that fixture's `INNERTUBE_API_KEY`. Use a fake visitor token and a fake key. A fixture with no context still omits `gl`. The locale test stays. No live GET in the test. Do not start `hot100_mixed_search_picks_the_chart_artist`. If it is run anyway, delete `target/hot100-10y-results.jsonl` first, and do not pass `--exact`.

**Done when:** the new test and `cargo test` are warning-clean, and the three docs name the homepage context. Meat Bag live check, after a restart, both video switches off: `!sr Ed Sheeran Barcelona` queues `RCu_OEquSEk` from the row that shows a play count. The bare `Song • Ed Sheeran • 3:12` card means the POST is still the four-field client.

Rejected. Do not bring these back:

- Fetching the homepage again on every search, or when `player_js` is already cached
- Treating the `VISITOR_INFO1_LIVE` header as the logged-in search
- Rebuilding `client` from name, version, `hl`, and `gl`
- Using [`POT_API_KEY`](src/ytplay/innertube.rs) as the search key
- A Songs `params` value as the search
- Putting `gl=US` on the search client, or this context on the player, browse, or account refresh
- Logging the visitor token or the API key
- Changing [`search_decision`](src/ytm/parse.rs), the score weights, or the two video switches
- Touching [`src/ytplay/audio.rs`](src/ytplay/audio.rs)

### Mixed search, then mark catalog

Landed 2026-12-17. [`App::typed_search`](src/server.rs) posts one mixed search ([`Hub::search`](src/ytplay/mod.rs), no Songs `params`). [`search_decision`](src/ytm/parse.rs) marks catalog rows on that page. Trace `step` is `mixed`. Search posts the homepage Innertube context (`client`, `user`, `request`) plus the fields the Music page adds on send (screen, clock, `musicAppInfo`, `adSignalsInfo`, and on a query `suggestStats` and `inlineSettingStatus`) and its API key. No homepage yet: `hl=en` and no `gl`. The player context still sends `gl=US`. `hot100_mixed_search_picks_the_chart_artist` is ignored. It calls `typed_search` with `dev/jb2.sqlite`, the same session as `just run`. Songs are [`tests/hot100-monthly.jsonl`](tests/hot100-monthly.jsonl): one Hot 100 a month, January 2017 through December 2026, read from `https://www.billboard.com/charts/hot-100/YYYY-MM-DD/`. Each month is the last Saturday, except December 2026, which is 2026-12-19 because 2026-12-26 was not published. Duplicate headliner and title rows are removed, and the earliest chart date is kept: 3,870 songs. Where the rows came from, and that this run stays out of `cargo test`, is [`tests/hot100-monthly.md`](tests/hot100-monthly.md). Full run 2026-12-17, both video switches off, 3,870 songs in 2549 seconds: 1492 passed (38.6%), 104 wrong artist, 2274 no catalog song, 0 search failed. By year, passed out of that year's songs: 2017 132/407, 2018 134/385, 2019 126/341, 2020 149/383, 2021 154/403, 2022 172/413, 2023 155/386, 2024 154/406, 2025 143/363, 2026 173/383. The song pass is ATV plus OFFICIAL_SOURCE_MUSIC. An official video was not counted, because that switch was off. A cover whose title contains the artist can still win, such as Believer by Blanks. Run it with `--ignored` when the picker changes. 2026-12-17 run on that session, all 1,200, before the tighter gate: 732 passed, 468 missed, in 613 seconds. A karaoke, tribute, cover, remix, or other stand-in cannot win now, so a stand-in with a length no longer throws out the real song. A parenthetical subtitle on the catalog title, such as a soundtrack credit, is still that song. Words that are the title itself still have to be in the query, so `never gonna` is not Never Gonna Give You Up. Among rows still in the running, a shown play count ranks higher. A row with a length beats a counted row that has none. 238 misses queued a different row (karaoke, tribute, remix). 230 returned no catalog song. By month: Jan 50, Feb 54, Mar 39, Apr 40, May 44, Jun 43, Jul 42, Aug 40, Sep 39, Oct 27, Nov 24, Dec 26. A pass is a catalog row whose artist contains every significant word of the headliner. The misses are karaoke and covers that the catalog mark accepted (Sing2Guitar, karaoke SESH, Vox Freaks, Glee, Straight No Chaser, and the same shape), or no catalog row (Sue Me, Painted You Pretty, Ahi, Classic, I'm Spent, Anytime Soon, Okayyy, Thin Ice, Medicine, Mr. Do Something, Merry Christmas, 2 Much $, Dai Dai). A finished run prints the year summary and exits 0. Misses stay in the results file. Each row is appended to `target/hot100-10y-results.jsonl`, and a row already in that file is not searched again. The +15/+5/−20 weights were not changed. Live check still owed: restart, then `!sr barbie girl` queues Aqua `za3gK5IqW1w`.

**Do not bring back:**

- A Songs `params` value as the `!sr` search, including “update the chip to today’s value”
- A second search when the first page already has the song by the right artist. One next page when it has no song, or the song is the wrong artist, is **Next search page**
- Picking the first row with no score
- Changing the score math so a cover beats the catalog song that is on the page
- Treating `gl=US` as the page the operator is looking at
- Stripping the Music homepage's country off the search client

### Two video toggles

Landed 2026-12-17. Two Playback checkboxes replace `allowVideos`. Both default off. **Allow official music video** (`allowOfficialVideo`) may pick an `OMV` row only when no song matched. **Allow regular YouTube video** (`allowUserVideo`) may pick a `UGC` row only when no song and no official music video matched. Podcasts stay out of both. A saved `allowVideos: true` with neither new key turns both on and is written back without the old field.

The song pass is `MUSIC_VIDEO_TYPE_ATV` plus `MUSIC_VIDEO_TYPE_OFFICIAL_SOURCE_MUSIC`. Shape of You by Ed Sheeran came back as `OFFICIAL_SOURCE_MUSIC` and was skipped. That type is the recording, not a video toggle. A row with no type still counts on Song/Single/EP, or a channel ending in ` - Topic`.

**YouTube Music only** (`internalMusicOnly`) stays the pasted watch-URL check. Do not reuse it as either search switch. A regular upload that [`lookup_internal_music_id`](src/server.rs) cannot resolve is `bad video: not playable on YouTube Music` and is not queued. An official music video does not take that extra hop.

**Files:** [`src/ytm/parse.rs`](src/ytm/parse.rs) `catalog_audio` and `search_decision`. [`src/config.rs`](src/config.rs) the two fields, `apply_patch`, and the bare-config test. [`src/server.rs`](src/server.rs) `typed_search`. [`webroot/admin/index.html`](webroot/admin/index.html) and [`webroot/admin/app.js`](webroot/admin/app.js), replacing `allowVideos`. Docs: [`docs/md/youtube.md`](docs/md/youtube.md), [`docs/md/http.md`](docs/md/http.md), [`docs/md/internal-player.md`](docs/md/internal-player.md). Not [`src/ytplay/audio.rs`](src/ytplay/audio.rs).

**Checked:** `cargo test` is warning-clean. With both switches off, an OMV-only page and a UGC-only page miss. Official-video on, the OMV wins and the upload does not. Regular-video on and official-video off, the upload wins only when no song and no OMV matched. A UGC id that [`lookup_internal_music_id`](src/server.rs) cannot resolve is the bad-video line and is not queued. A pasted URL still follows `internalMusicOnly`. Karaoke and cover rows still cannot beat the song.

### Audit 2026-12-21

Whole-app check. These items are the todo. Do not treat them as landed. Existing search items above stay. **Missing WebView2 runtime** is moved here from later in this file. Live audio is still the play check. Do not touch [`src/ytplay/audio.rs`](src/ytplay/audio.rs) Range fill.

Fix order:

1. [GET mutations skip Origin](#get-mutations-skip-origin)
2. [Missing WebView2 runtime](#missing-webview2-runtime)
3. [Remove login leaves prepared streams](#remove-login-leaves-prepared-streams)
4. [Junk words reject real titles](#junk-words-reject-real-titles)
5. [Seed enqueue skips banned video ids](#seed-enqueue-skips-banned-video-ids)
6. [HTTP skip delete move skip queue_lock](#http-skip-delete-move-skip-queue_lock)
7. [maxDuration skipped when the row has no length](#maxduration-skipped-when-the-row-has-no-length)
8. [Continuation token is untyped](#continuation-token-is-untyped)
9. [Seed browse is unsigned and first page only](#seed-browse-is-unsigned-and-first-page-only)
10. [Login poll rewrites cookies](#login-poll-rewrites-cookies)
11. [Cipher logs can print job payloads](#cipher-logs-can-print-job-payloads)
12. [Prepare wait is shorter than unwrap](#prepare-wait-is-shorter-than-unwrap)
13. [High preload can install a warm 140](#high-preload-can-install-a-warm-140)
14. [SharedWorker fallback opens two event streams](#sharedworker-fallback-opens-two-event-streams)
15. [Worker does not replay overlay to a late tab](#worker-does-not-replay-overlay-to-a-late-tab)
16. [pagehide sleeps every live sub](#pagehide-sleeps-every-live-sub)
17. [Config import does not apply audio quality](#config-import-does-not-apply-audio-quality)
18. [Control Panel focus always GETs now-playing](#control-panel-focus-always-gets-now-playing)
19. [Seek lostpointercapture always cancels](#seek-lostpointercapture-always-cancels)
20. [SSE mailboxes are unbounded](#sse-mailboxes-are-unbounded)
21. [Restart the hidden sig WebView](#restart-the-hidden-sig-webview)
22. [Prepare miss never retries that neighbor](#prepare-miss-never-retries-that-neighbor)
23. [Music-id lookup searches twice](#music-id-lookup-searches-twice)
24. [Nested video id walk](#nested-video-id-walk)
25. [Blacklist substring and empty refill](#blacklist-substring-and-empty-refill)
26. [Skip staff is badges only](#skip-staff-is-badges-only)
27. [LAN Overlay URL](#lan-overlay-url)
28. [HTTP and Twitch doc gaps](#http-and-twitch-doc-gaps)
29. [Bind error and listen log](#bind-error-and-listen-log)
30. [Handler thread cap](#handler-thread-cap)
31. [Overlay app.js cache stamp](#overlay-appjs-cache-stamp)
32. [Dock live region and chat rebuild](#dock-live-region-and-chat-rebuild)
33. [Overlay reduced motion](#overlay-reduced-motion)
34. [Search thumb inline onerror](#search-thumb-inline-onerror)
35. [Search combobox a11y](#search-combobox-a11y)
36. [Overlay playhead rAF never rests](#overlay-playhead-raf-never-rests)
37. [cargo test workflow](#cargo-test-workflow)
38. [Dead leftovers](#dead-leftovers)
39. [Owed live checks](#owed-live-checks)

Notes, not work, unless Meat Bag asks: chat FIFO drop-newest past 32 (already `ponytail:`), `GET /api/internal/status` email on the LAN, `GET /api/internal/player-script` on the LAN, default bind `0.0.0.0`.

### GET mutations skip Origin

[`App::handle`](src/server.rs) checks `Origin` against `Host` only when the method is not GET or HEAD. A random page can still change the stream with a GET: `/cmd/jb/play`, `pause`, `next`, `previous`, `songrequest`, `commands/on`, `commands/off`, and GET `/cmd/ytmd/play`, `volume`, and the other player routes that [`resolve_upstream_method`](src/ytm/mod.rs) turns into POST. [`docs/md/http.md`](docs/md/http.md) says a random page cannot change settings or skip. That sentence is only true for POST, PUT, PATCH, and DELETE.

Keep GET for Streamer.bot, curl, and Stream Deck. Those clients send no `Origin`. When `Origin` is present on a mutating GET, use the same [`origin_allowed`](src/server.rs) check. `img` and prefetch GETs often send no `Origin`, so also reject `Sec-Fetch-Site: cross-site` on those mutating GETs. Read-only GETs stay open.

**Files:** [`src/server.rs`](src/server.rs) (`handle`, `origin_allowed`). [`docs/md/http.md`](docs/md/http.md). Not a password. Not [`src/ytplay/audio.rs`](src/ytplay/audio.rs).

**Tests:** `cargo test` warning-clean. Add a check that a mutating GET with a foreign `Origin` or `Sec-Fetch-Site: cross-site` is 403, and a GET with no `Origin` still runs. Call `C:\Users\Mikael\.cargo\bin\cargo.exe`.

**Done when:** a cross-site GET cannot skip, pause, or queue, Streamer.bot GET with no Origin still works, and the HTTP doc names the GET rule.

Rejected. Do not bring these back:

- Removing GET aliases that Streamer.bot uses
- Adding a password or cookie login on the API
- Checking Origin on read-only GETs
- Touching [`src/ytplay/audio.rs`](src/ytplay/audio.rs)

### Missing WebView2 runtime

Decided. Not built.

Login and the hidden cipher window both need the WebView2 Runtime. [`packaging/jb2.wxs`](packaging/jb2.wxs) does not check for it, and the zip install never runs the MSI. [`docs/md/quick-start.md`](docs/md/quick-start.md) already links the runtime. Most Windows 10 and 11 PCs have it because Edge does. A PC that does not still plays Normal (itag 140). High cannot be unscrambled.

[`src/tray.rs`](src/tray.rs) calls `sig::boot` at startup. `run_webview` in [`src/ytplay/sig.rs`](src/ytplay/sig.rs) logs `internal player sig: …` when `CreateCoreWebView2Environment` fails, and `internal player: hidden WebView2 ready for cipher unwrap` when it works. [`src/ytplay/login.rs`](src/ytplay/login.rs) `start_windows` returns `Login window opened…` before `run_window` runs. A failed environment is only `youtube login: …` in the log. `POST /api/internal/login` therefore tells the panel the window opened. The YouTube tab reads `GET /api/internal/status` in `loadYoutubePanel`. `renderYoutubeStatus` paints `lastError` through `applyYoutubeSpeaker` as `Play: …` on `#youtubePlayError`. A successful play clears `last_error`. Login text goes to `#youtubeFormFeedback` through `setYoutubeFeedback`, which sets `textContent`.

**When either window fails to start because the runtime is missing, the YouTube tab says so. Play at Normal is unchanged. The installer is unchanged.**

- The sentence, on `#youtubeFormFeedback`: `The WebView2 Runtime is missing. Install it from https://developer.microsoft.com/microsoft-edge/webview2/. Play still works at Normal.` Same URL as the quick start. `setYoutubeFeedback` stays `textContent`, so the address is text.
- `sig::boot` fails before the tab is open, and `POST /api/internal/login` returns before `run_window` finishes. The sentence rides on the object `internal_status` already returns, as `webviewRuntime` (empty when the environment started). `renderYoutubeStatus` calls `setYoutubeFeedback` only when that string is non-empty, so a later status poll does not wipe a real login line.
- Login and the cipher window write that same sentence. `start_windows` must not leave `Login window opened` as the only line the operator sees.
- Do not store it in `lastError`. That line is prefixed `Play:` and a successful Normal play clears it.
- Reuse `open_picks`. A cipher miss still skips that itag and Normal still plays. Do not change [`src/ytplay/audio.rs`](src/ytplay/audio.rs).

**Files:** [`src/ytplay/sig.rs`](src/ytplay/sig.rs) (`run_webview`), [`src/ytplay/login.rs`](src/ytplay/login.rs) (`start_windows`, `run_window`), [`src/server.rs`](src/server.rs) (`internal_status`), [`webroot/admin/app.js`](webroot/admin/app.js) (`renderYoutubeStatus`, `setYoutubeFeedback`). When this lands, [`docs/md/internal-player.md`](docs/md/internal-player.md) mentions the YouTube tab sentence. Not [`packaging/jb2.wxs`](packaging/jb2.wxs). Not [`src/ytplay/audio.rs`](src/ytplay/audio.rs). Not a second status poll.

**Tests:** `cargo test` warning-clean. No test that calls `CreateCoreWebView2Environment`. No admin JS test file. Live check: on a PC without the runtime, the YouTube tab shows the sentence, Login does not claim the window opened, and a song still plays at Normal.

Rejected. Do not bring these back:

- Blocking the MSI, or chaining Microsoft's Evergreen bootstrapper
- A startup `confirmInApp` on every launch
- Treating a `sig.html` load error as a missing runtime
- Putting the sentence in `lastError` or on `#youtubePlayError`
- Changing the AAC walk or [`src/ytplay/audio.rs`](src/ytplay/audio.rs)

### Remove login leaves prepared streams

[`POST /api/internal/logout`](src/server.rs) calls [`session::logout`](src/ytplay/session.rs) and clears `lastError`. It does not call [`Hub::invalidate_prepare`](src/ytplay/mod.rs). Neighbor rows in `prep.ready` still hold googlevideo URLs and warm decoders opened with the old cookie ([`HttpSeekBuf::start`](src/ytplay/audio.rs) copies the cookie at open). Next or Previous can still play a signed-in 141 URL after the YouTube card says signed out. Quality ceiling also flips because `snapshot().premium` is gone, while a High preload can still sit in `prep.ready`.

On logout, drop the prepared neighbors. [`invalidate_prepare`](src/ytplay/mod.rs) and [`kick_prepare`](src/ytplay/mod.rs) are private on `Hub` today. Add one public drop on `Hub` that calls them. If a row is loaded, kick prepare after the drop. The next skip cold-opens. Do not rewrite Range fill.

**Files:** [`src/server.rs`](src/server.rs) (logout arm). [`src/ytplay/mod.rs`](src/ytplay/mod.rs) (`invalidate_prepare`, `kick_prepare`, the new public drop). Not [`src/ytplay/audio.rs`](src/ytplay/audio.rs) Range fill.

**Tests:** `cargo test` warning-clean. Existing `invalidate_prepare_drops_the_ready_row` stays. Live check: play signed-in High, Remove login, Next, and the next row is not the old prepared 141 stream.

**Done when:** logout drops the ready neighbor, the card is signed out, and the next skip cold-opens.

Rejected. Do not bring these back:

- Rewriting Range fill to "drop the cookie mid-stream"
- Merging the hidden cipher WebView with the login window
- Touching [`src/ytplay/audio.rs`](src/ytplay/audio.rs) except if a public prepare drop has to live on `Hub`

### Junk words reject real titles

[`is_this_song`](src/ytm/parse.rs) returns false when [`has_junk_marker`](src/ytm/parse.rs) finds `cover`, `remix`, `karaoke`, `tribute`, `instrumental`, `parody`, and the rest as whole words in the title or artist. That fires even when the query is that title. `!sr cover me` cannot match Springsteen *Cover Me*. An artist named with one of those words never passes. An official remix title is dropped before scoring.

Ignore a junk phrase when every word of it is already in the query, or only treat `cover` / `remix` as junk when they sit in a parenthetical or after `-`, not as the title itself. Karaoke stand-in artists still lose. Do not retune +15/+5/−20.

**Files:** [`src/ytm/parse.rs`](src/ytm/parse.rs) (`has_junk_marker`, `is_this_song`). Not [`search_decision`](src/ytm/parse.rs) weights. Not [`src/ytplay/audio.rs`](src/ytplay/audio.rs).

**Tests:** `cargo test` warning-clean. Beside the existing karaoke tests: query `cover me` keeps title `Cover Me`. A karaoke SESH row still loses. Do not run `hot100_mixed_search_picks_the_chart_artist`.

**Done when:** Cover Me matches, a karaoke stand-in still loses, and `cargo test` is warning-clean.

Rejected. Do not bring these back:

- Dropping the junk-word gate entirely
- Changing the score weights
- A Songs `params` search
- Touching [`src/ytplay/audio.rs`](src/ytplay/audio.rs)

### Seed enqueue skips banned video ids

[`enqueue_seed_tracks`](src/server.rs) skips a seed row on blacklist or duration via [`policy::check_content`](src/policy.rs). It never calls [`policy::video_banned`](src/policy.rs). Chat `!sr` already checks banned ids after the lookup. A banned id that sits in a seed playlist still queues.

After the id is known, skip the row when `video_banned` is true. Count it with the other skipped seed rows.

**Files:** [`src/server.rs`](src/server.rs) (`enqueue_seed_tracks`). Not the blacklist matcher. Not [`src/ytplay/audio.rs`](src/ytplay/audio.rs).

**Tests:** `cargo test` warning-clean. A seed track whose id is in `bannedVideoIds` does not land. An unbanned seed track still lands.

**Done when:** a banned id in a seed playlist is skipped, and `cargo test` is warning-clean.

Rejected. Do not bring these back:

- Reusing the substring blacklist as the video-id ban
- Touching [`src/ytplay/audio.rs`](src/ytplay/audio.rs)

### HTTP skip delete move skip queue_lock

Clear, chat skip, song request, seed enqueue, `!wrongsong`, and `GET /api/queue` hold [`queue_lock`](src/server.rs). Dock Next ([`skip_player`](src/server.rs) and the `/api/v1/next` arm), queue delete, play-from-row, and drag do not. [`read_queue_view`](src/server.rs) can copy the old rows, a skip can publish, then the read can publish the copy with a newer `rev`. That is the race Clear already fixed by holding the lock.

Hold `queue_lock` on those HTTP writes the same way `chat_skip` does. Callers that already hold it must not lock it again.

**Files:** [`src/server.rs`](src/server.rs) (`skip_player`, `handle_internal_cmd` next/previous/delete/patch/move). Not [`src/ytplay/audio.rs`](src/ytplay/audio.rs).

**Tests:** `cargo test` warning-clean. Keep `clear_queue_publishes_an_empty_list`. Add a check that skip/delete/move take the same lock path, or that a read cannot publish a stale list after those writes.

**Done when:** a concurrent `GET /api/queue` cannot republish the old list with a newer `rev` after Next, delete, play-from-row, or drag.

Rejected. Do not bring these back:

- Splitting `queue_lock` without a new race story
- Dropping the sqlite queue save
- Touching [`src/ytplay/audio.rs`](src/ytplay/audio.rs)

### maxDuration skipped when the row has no length

[`song_request`](src/server.rs) sets `require_duration = lookup.duration > 0 && !youtube_url`. [`content_block`](src/policy.rs) only returns `DurationUnknown` when `require_duration` is true. A typed or Spotify hit with duration 0 skips the gate: `0 > max_duration` is false. [`docs/md/requests.md`](docs/md/requests.md) still says a missing length is `request blocked because song duration could not be verified`. That line is dead for song request. Search prefers a timed row when one exists, so the winner with no length can be a long mix.

Meat Bag call: refuse untimed typed search with the existing unknown-duration line, or drop the dead sentence from the docs. Do not require duration on a pasted watch URL. [`docs/md/youtube.md`](docs/md/youtube.md) already says max duration applies when a length is known.

**Files:** [`src/server.rs`](src/server.rs) (`song_request`) if refusing. [`docs/md/requests.md`](docs/md/requests.md) either way. Not the watch-URL branch. Not [`src/ytplay/audio.rs`](src/ytplay/audio.rs).

**Tests:** `cargo test` warning-clean. If refusing: a typed hit with duration 0 is the unknown-duration line. A pasted URL with no length still queues when Music-only allows it.

**Done when:** docs and code agree on untimed typed search, and a pasted URL is unchanged.

Rejected. Do not bring these back:

- Requiring duration on a pasted watch URL
- Touching [`src/ytplay/audio.rs`](src/ytplay/audio.rs)

### Continuation token is untyped

[`continuation_token`](src/ytm/parse.rs) prefers `nextContinuationData.continuation`, else any `continuationCommand.token`. The test fixture includes `CONTINUATION_REQUEST_TYPE_SEARCH` and the parser never reads `request`. A chip, reload, or library command on the same blob can become page 2. Live WEB_REMIX on 2026-12-17 often had no search token; that stays a capture fact, not a missing [`typed_search`](src/server.rs) call.

Accept `continuationCommand` only when `request` is `CONTINUATION_REQUEST_TYPE_SEARCH`, or the token lives on the results shelf. Keep ignoring `reloadContinuationData`. Do not invent Songs `params`. Do not always fetch page 2.

**Files:** [`src/ytm/parse.rs`](src/ytm/parse.rs) (`continuation_token`). Not [`search_decision`](src/ytm/parse.rs) weights. Not [`src/ytplay/audio.rs`](src/ytplay/audio.rs).

**Tests:** `cargo test` warning-clean. Extend `continuation_token_is_the_next_page_not_the_library_reload`: a command token without the search request type is not page 2. The search-typed fixture still returns `page-2`.

**Done when:** a non-search continuation command is not posted as page 2, and `cargo test` is warning-clean.

Rejected. Do not bring these back:

- A Songs `params` value as the search
- Always fetching a second page
- Touching [`src/ytplay/audio.rs`](src/ytplay/audio.rs)

### Seed browse is unsigned and first page only

[`lookup_playlist_by_id`](src/ytm/mod.rs) calls [`post_innertube_browse`](src/ytm/mod.rs): fabricated `clientVersion` `1.{YYYYMMDD}.01.00`, `gl=US`, no cookies, public key only. Search posts the signed homepage context. Private and liked playlists fail. Long playlists stop at the first browse page. [`search_browse`](src/ytm/parse.rs) also caps album/playlist rows at 100. [`extract_playlist_id`](src/videoid.rs) reads `list=` on `youtube.com` and `music.youtube.com`, not on `youtu.be`.

Smallest first: accept `list=` on `youtu.be`. Then, if Meat Bag wants private lists, reuse the stored homepage client and cookies for browse. Continuation only if full long lists are wanted. Do not put this context on the player.

**Files:** [`src/videoid.rs`](src/videoid.rs) (`extract_playlist_id`). [`src/ytm/mod.rs`](src/ytm/mod.rs) (`post_innertube_browse`, `lookup_playlist_by_id`) only if cookies or paging land. [`docs/md/seed.md`](docs/md/seed.md) if the first-page limit stays. Not [`src/ytplay/audio.rs`](src/ytplay/audio.rs).

**Tests:** `cargo test` warning-clean. A `youtu.be/...?list=PL…` URL yields that playlist id. No live YouTube GET in the test.

**Done when:** a youtu.be playlist URL resolves. Private lists and full paging wait on the Meat Bag call named above.

Rejected. Do not bring these back:

- Putting `gl=US` search context onto browse without a capture
- Touching [`src/ytplay/audio.rs`](src/ytplay/audio.rs)

### Login poll rewrites cookies

After SAPISID exists, the login window loop in [`login.rs`](src/ytplay/login.rs) calls [`save_rows`](src/ytplay/session.rs) every 700ms for as long as the window stays open. `save_rows` always writes `youtube.cookies`, clears account/handle/email/photo/premium, and calls [`refresh_account`](src/ytplay/session.rs) (`account_menu`, plus a TVHTML5 search). That is a disk rewrite and two InnerTube posts on a timer. The session card can go empty while identity parse races.

Call `save_rows` only when the Cookie header changed. Refresh the account once, or when identity is still empty. Keep polling until SAPISID exists. Do not stop writing if Google rotates cookies during that window.

**Files:** [`src/ytplay/login.rs`](src/ytplay/login.rs) (poll loop). [`src/ytplay/session.rs`](src/ytplay/session.rs) (`save_rows`) if the change check lives there. Not [`src/ytplay/audio.rs`](src/ytplay/audio.rs).

**Tests:** `cargo test` warning-clean. No test that opens WebView2. A unit check that an unchanged cookie header does not clear identity, if that check can live without the window.

**Done when:** an open login window after SAPISID does not rewrite cookies and refresh the account every 700ms.

Rejected. Do not bring these back:

- Stopping the poll before SAPISID exists
- Logging cookie values
- Touching [`src/ytplay/audio.rs`](src/ytplay/audio.rs)

### Cipher logs can print job payloads

[`run_webview`](src/ytplay/sig.rs) logs `sig job op={op} prefix=` plus the first 40 characters of the job payload. Unwrap payload is `{"s":…,"n":…}`. Pot timeout logs the raw snapshot. `exec_js` with `log_raw` logs 220 characters of the exec result. Search already strips the API key. HANDOFF already forbids logging `visitorData` and the key.

Log `op=` and lengths only. The success path already logs `s_len` / `pot_len`. Truncate or omit raw bodies.

**Files:** [`src/ytplay/sig.rs`](src/ytplay/sig.rs). [`src/ytplay/innertube.rs`](src/ytplay/innertube.rs) if a mint log still prints a raw body. Not [`src/ytplay/audio.rs`](src/ytplay/audio.rs).

**Tests:** `cargo test` warning-clean. No live cipher job in the test.

**Done when:** a cipher or pot job log does not contain `s`, `n`, or a BotGuard body.

Rejected. Do not bring these back:

- Logging visitor tokens, cookies, or the API key
- Touching [`src/ytplay/audio.rs`](src/ytplay/audio.rs)

### Prepare wait is shorter than unwrap

[`wait_prepared`](src/ytplay/mod.rs) gives up after 25 seconds. [`sig.rs`](src/ytplay/sig.rs) waits up to 45s for unwrap, 60s for loadvm, 30s for pot. [`fetch_prepared`](src/ytplay/mod.rs) runs the full `audio_urls` walk and may mint pot. Play can abandon an in-flight High prepare and cold-walk while prepare still holds the cipher page. That is two player walks, a serialized WebView, and a slow Next.

Wait while `inflight` matches this `video_id` and the play generation is still current. Prefer that over a magic number. Do not start a second `audio_urls` until that job ends.

**Files:** [`src/ytplay/mod.rs`](src/ytplay/mod.rs) (`wait_prepared`). Not [`src/ytplay/audio.rs`](src/ytplay/audio.rs).

**Tests:** `cargo test` warning-clean. Existing skip / prepare tests stay. No WASAPI open.

**Done when:** a play that finds its own prepare still in flight waits for that job instead of starting a second walk at 25s.

Rejected. Do not bring these back:

- Preloading every upcoming row
- Touching [`src/ytplay/audio.rs`](src/ytplay/audio.rs)

### High preload can install a warm 140

[`high_prepare_usable`](src/ytplay/mod.rs) keeps a High preload when 141 is in the pick list. [`fetch_prepared`](src/ytplay/mod.rs) then opens the first `live_decode` that works. If 141 is in `picks` but decode fails and 140 opens, play [`install`](src/ytplay/mod.rs)s that 140 from [`finish_play`](src/ytplay/mod.rs) and never retries 141.

For High, keep `opened` only when `opened.itag == 141`. Otherwise `opened = None` and keep 141 in `picks`, or return None like a cipher miss. The existing drop of a High list with no 141 stays.

**Files:** [`src/ytplay/mod.rs`](src/ytplay/mod.rs) (`fetch_prepared`, `high_prepare_usable`). Not [`src/ytplay/audio.rs`](src/ytplay/audio.rs).

**Tests:** `cargo test` warning-clean. A High prepare whose opened itag is 140 is not installed as the warm decoder. No WASAPI open.

**Done when:** a High preload never hands play a warm 140 while 141 was in the pick list.

Rejected. Do not bring these back:

- Stopping signed-in High at the first plaintext 140
- Touching [`src/ytplay/audio.rs`](src/ytplay/audio.rs)

### SharedWorker fallback opens two event streams

With the worker, Overlay still opens two LiveSources on `/api/events`: [`openInternalEvents`](webroot/overlay/now.js) for `song`, and [`bindControls`](webroot/overlay/viz.js) for `overlay` / `audioVisualizer` / `commands`. The worker holds one HTTP stream. If `SharedWorker` is missing or [`failWorker`](webroot/live.js) runs, each LiveSource becomes its own `EventSource`. Overlay plus Stage plus Control Panel in one OBS process can fill Edge’s six connections again. Fallback must still avoid **NO SIGNAL**.

One LiveSource per page for `/api/events`. `viz.js` already rebroadcasts `jb2-overlay`, `jb2-viz`, and `jb2-commands`. `now.js` already hears `jb2-commands`. Keep `/sse/audio` separate. Confirm whether OBS CEF constructs `SharedWorker` on the owed live check.

**Files:** [`webroot/overlay/now.js`](webroot/overlay/now.js), [`webroot/overlay/viz.js`](webroot/overlay/viz.js), [`webroot/live.js`](webroot/live.js) if the share helper needs a page-level singleton. Bump `?v=`. Not [`src/ytplay/audio.rs`](src/ytplay/audio.rs).

**Tests:** `cargo test` warning-clean, including `overlay_get_works_while_events_sse_is_open`. No JS test file. Live check: Overlay with the worker dead still paints song and layout, and that page opens one `/api/events`.

**Done when:** one Overlay page uses one `/api/events` LiveSource, audio stays on `/sse/audio`, and a missing worker still paints.

Rejected. Do not bring these back:

- Mixing `/sse/audio` into `/api/events`
- Raising the SSE caps
- HTTPS or HTTP/2
- Touching [`src/ytplay/audio.rs`](src/ytplay/audio.rs)

### Worker does not replay overlay to a late tab

The server sends `event: overlay` once when the worker’s `EventSource` connects ([`serve_events`](src/server.rs)). A later Overlay tab that subscribes gets `{op:"open"}` from [`live.js`](webroot/live.js), not the last overlay frame. Layout then depends on `GET /api/overlay` in [`followOverlayLayout`](webroot/overlay/app.js). Spec says GET is the reconnect fallback. The live path is `event: overlay`. `#songInfo` starts `hidden` until a layout lands.

Keep the last overlay payload in the worker. On `sub`, send it. Overlay may also `GET /api/overlay` on LiveSource `onopen`. Do not treat GET as the live path.

**Files:** [`webroot/live.js`](webroot/live.js). [`webroot/overlay/app.js`](webroot/overlay/app.js) only if onopen GET is added. Bump `?v=`. Not [`src/ytplay/audio.rs`](src/ytplay/audio.rs).

**Tests:** `cargo test` warning-clean. Live check: Stage already open, open Overlay, and the panel is in the Stage place before the next drag.

**Done when:** a late Overlay tab gets the current layout without waiting for the next Stage PUT.

Rejected. Do not bring these back:

- Polling as the live Overlay path
- Touching [`src/ytplay/audio.rs`](src/ytplay/audio.rs)

### pagehide sleeps every live sub

[`live.js`](webroot/live.js) on `pagehide` unsubs every source and sends `bye`. `pageshow` wakes them. OBS can freeze or hide a browser source. Sleep without a matching `pageshow` leaves Overlay without events. A worker `error` makes [`now.js`](webroot/overlay/now.js) paint **NO SIGNAL** while JB2 is fine.

Confirm on the owed OBS live check before changing this. If OBS freeze drops Overlay, do not `bye` unless the document is really gone. Pair with `beforeunload` if ports must still drop on a real close.

**Files:** [`webroot/live.js`](webroot/live.js). Bump `?v=`. Not [`src/ytplay/audio.rs`](src/ytplay/audio.rs).

**Tests:** `cargo test` warning-clean. Live check: OBS Overlay still follows a Stage drag after the source has been hidden and shown.

**Done when:** the owed OBS check passes, or this item records that freeze does not drop the stream.

Rejected. Do not bring these back:

- Closing the stream when the tab is hidden as the six-connection fix
- Touching [`src/ytplay/audio.rs`](src/ytplay/audio.rs)

### Config import does not apply audio quality

[`config_save`](src/server.rs) clamps High to Normal when the session is not Premium, then calls `set_audio_quality` and `set_speaker_device` when those keys are in the patch. [`config_import`](src/server.rs) applies speaker device and skips quality. A JB2 dump with `audioQuality: high` can persist High while unsigned, and the player itag until restart may stay old.

Share one after-write helper: twitch bump, speaker, quality, overlay, viz. Import uses the same High clamp as Save.

**Files:** [`src/server.rs`](src/server.rs) (`config_save`, `config_import`). Not [`src/ytplay/audio.rs`](src/ytplay/audio.rs).

**Tests:** `cargo test` warning-clean. An import that sets `audioQuality` updates the player ceiling the same way Save does. Unsigned High still stores Normal.

**Done when:** import and Save apply the same speaker and quality side effects.

Rejected. Do not bring these back:

- Touching [`src/ytplay/audio.rs`](src/ytplay/audio.rs)

### Control Panel focus always GETs now-playing

[`isNowPlayingSocketOpen`](webroot/admin/app.js) reads `window.__jukeboksSocket`, which is never set. [`refreshPlaybackFromProxyIfNeeded`](webroot/admin/app.js) therefore always GETs `/cmd/ytmd/song/get`. Focus and unhide call [`snapshotAdminLive`](webroot/admin/app.js), which uses that helper, even while `adminEvents` is OPEN. [`docs/md/admin.md`](docs/md/admin.md) says leftover poll GETs are omitted and song comes from `event: song`.

Treat `adminEvents.readyState === OPEN` (LiveSource OPEN is 1) as live. Drop the socket helper. Keep GET for a closed stream and for reconnect.

**Files:** [`webroot/admin/app.js`](webroot/admin/app.js) (`isNowPlayingSocketOpen`, `refreshPlaybackFromProxyIfNeeded`, `snapshotAdminLive`). Bump `app.js?v=`. [`docs/md/admin.md`](docs/md/admin.md) if the poll sentence needs to match. Not [`src/ytplay/audio.rs`](src/ytplay/audio.rs).

**Tests:** `cargo test` warning-clean. No admin JS test file. Live check: focus the Control Panel with the event stream open, and the request log does not grow a song GET.

**Done when:** an open event stream does not GET now-playing on focus, and a closed stream still does.

Rejected. Do not bring these back:

- A delayed GET "just in case" while the stream is open
- Touching [`src/ytplay/audio.rs`](src/ytplay/audio.rs)

### Seek lostpointercapture always cancels

The dock seek bar calls `finishProgressScrub` on `pointerup` and `cancelScrub` on `lostpointercapture`. Usual order is up then lost-capture, and cancel no-ops because `progressPointerDown` is already false. If capture is lost first, scrub restores `scrubOrigin` and never POSTs. `seekHoldTarget` stays. Admin scrub lock stays in [`webroot/admin/app.js`](webroot/admin/app.js).

Ignore `lostpointercapture` after a successful `pointerup`, or cancel only on `pointercancel`. Retest click, drag, and cancel. Do not touch Range fill.

**Files:** [`webroot/admin/app.js`](webroot/admin/app.js) (progress pointer handlers). Bump `app.js?v=`. Not [`src/ytplay/audio.rs`](src/ytplay/audio.rs).

**Tests:** `cargo test` warning-clean. No admin JS test file. Live check: click the bar, drag and release, cancel a drag. The seek lands or restores. The bar is not yanked.

**Done when:** a completed drag still seeks, a cancel still restores, and lost-capture after up does not undo the seek.

Rejected. Do not bring these back:

- Fixing 403 by rewriting Range fill
- Touching [`src/ytplay/audio.rs`](src/ytplay/audio.rs)

### SSE mailboxes are unbounded

[`EventBus::emit`](src/events.rs) uses an unbounded `mpsc` and holds the client mutex while it sends every frame. [`bus_keeps_overlay_frames_when_slow`](src/events.rs) requires that a slow subscriber still receives all 32 overlay frames. A hung Overlay or Admin tab keeps every `overlay` / `queue` / `song` / `chat` frame in RAM, times up to 16 subscribers. Stage drag is many `PUT /api/overlay` and many `event: overlay`.

Coalesce: keep only the latest `overlay` (and maybe `song`) per subscriber. Leave `queue` and `chat` as a short bounded queue. Do not drop overlay updates on the live path without coalescing. Do not raise [`MAX_SUBSCRIBERS`](src/events.rs).

**Files:** [`src/events.rs`](src/events.rs). The slow-subscriber test changes with the coalesce rule. Not [`src/ytplay/audio.rs`](src/ytplay/audio.rs). Not `tiny_http`.

**Tests:** `cargo test` warning-clean. A slow subscriber still sees the latest overlay. Queue and chat frames are not silently dropped without a named bound.

**Done when:** a stuck tab cannot grow overlay frames without bound, and Stage still drives Overlay live.

Rejected. Do not bring these back:

- Dropping overlay frames to save RAM
- Raising the 16 / 8 caps
- Touching [`src/ytplay/audio.rs`](src/ytplay/audio.rs)

### Restart the hidden sig WebView

[`sig::boot`](src/ytplay/sig.rs) sets `JOBS` once and spawns `jb2-sig`. If `run_webview` fails, it logs and returns. Later jobs get `sig thread gone`. Installing the Runtime after a failed boot, or a later WebView crash, leaves High unwrap dead until process restart.

If send fails, let boot create a new thread, or set `JOBS` only after the environment succeeds. One environment, one job queue. Pair with **Missing WebView2 runtime**.

**Files:** [`src/ytplay/sig.rs`](src/ytplay/sig.rs) (`boot`, `run_webview`). Not [`src/ytplay/audio.rs`](src/ytplay/audio.rs).

**Tests:** `cargo test` warning-clean. No test that calls `CreateCoreWebView2Environment`.

**Done when:** a failed or dead cipher thread can start again without a process restart, and two hidden views are not left running.

Rejected. Do not bring these back:

- Merging the cipher view with the login window
- Touching [`src/ytplay/audio.rs`](src/ytplay/audio.rs)

### Prepare miss never retries that neighbor

[`PrepSlot.missed`](src/ytplay/mod.rs) remembers a neighbor that came back empty. [`next_prepare_id`](src/ytplay/mod.rs) skips that id while it stays a neighbor. Comment: no retry timer. A first High prepare before `sig.html` is ready becomes a miss, so that row is not preloaded until it leaves `wanted`. Play still cold-walks.

Clear `missed` when the cipher page logs ready, or omit a miss for "WebView2 not started". Do not add a retry timer on a working path.

**Files:** [`src/ytplay/mod.rs`](src/ytplay/mod.rs) (`PrepSlot`, `next_prepare_id`). [`src/ytplay/sig.rs`](src/ytplay/sig.rs) only if ready has to notify the hub. Not [`src/ytplay/audio.rs`](src/ytplay/audio.rs).

**Tests:** `cargo test` warning-clean. No WASAPI open.

**Done when:** a miss caused by the cipher page not being ready can try again after that page is up.

Rejected. Do not bring these back:

- A retry timer on every miss
- Preloading every upcoming row
- Touching [`src/ytplay/audio.rs`](src/ytplay/audio.rs)

### Music-id lookup searches twice

[`lookup_internal_music_id`](src/server.rs) searches the watch URL, then the bare id. Each is a full [`Hub::search`](src/ytplay/mod.rs) and JSON walk. Pasted URL, Music-only, and UGC playability pay that twice.

One search is enough: bare id, or watch URL, not both.

**Files:** [`src/server.rs`](src/server.rs) (`lookup_internal_music_id`). Not [`src/ytplay/audio.rs`](src/ytplay/audio.rs).

**Tests:** `cargo test` warning-clean. A known Music id still resolves. A UGC id that Music cannot play is still the bad-video line.

**Done when:** that lookup posts one search.

Rejected. Do not bring these back:

- A Songs `params` search
- Touching [`src/ytplay/audio.rs`](src/ytplay/audio.rs)

### Nested video id walk

[`music_video_type`](src/ytm/parse.rs) skips `contents`, `menu`, and `buttons`. [`extract_video_id_deep`](src/ytm/parse.rs) walks every nested object. A list item without its own `videoId` can inherit a menu Play-next or related id. Playlist parse can pick related-shelf videos.

Skip the same keys as `music_video_type`. For playlists, walk `musicPlaylistShelfRenderer.contents` only.

**Files:** [`src/ytm/parse.rs`](src/ytm/parse.rs) (`extract_video_id_deep`, playlist collect). Not [`src/ytplay/audio.rs`](src/ytplay/audio.rs).

**Tests:** `cargo test` warning-clean. A row whose only nested id is in `menu` does not take that id. An existing playlist fixture still yields its shelf tracks.

**Done when:** a search or playlist row cannot inherit a menu or related id.

Rejected. Do not bring these back:

- Touching [`src/ytplay/audio.rs`](src/ytplay/audio.rs)

### Blacklist substring and empty refill

[`content_block`](src/policy.rs) matches a blacklist entry with `contains` after lowercase. Entry `ice` blocks Spice Girls. Entry `a` blocks almost everything. [`normalize`](src/config.rs) refills an empty blacklist with `Rick Astley`. `bannedVideoIds` empty stays empty. Docs say the default is Rick Astley, not that wiping the list is impossible.

Meat Bag call: whole-word match using [`normalize_match_text`](src/ytm/parse.rs), or reject entries shorter than 3 characters. Empty-list refill is a product call.

**Files:** [`src/policy.rs`](src/policy.rs), [`src/config.rs`](src/config.rs) if empty-list behavior changes. [`docs/md/requests.md`](docs/md/requests.md). Not [`src/ytplay/audio.rs`](src/ytplay/audio.rs).

**Tests:** `cargo test` warning-clean. If whole-word: `ice` does not block `Spice Girls`. `Rick Astley` still blocks that artist.

**Done when:** the chosen match rule and empty-list rule are in code and docs.

Rejected. Do not bring these back:

- Touching [`src/ytplay/audio.rs`](src/ytplay/audio.rs)

### Skip staff is badges only

[`privmsg_is_mod`](src/twitch.rs) is true when IRC `badges` contains `broadcaster` or `moderator`. VIP is not enough. Twitch also sends `mod=1`. A line with `mod=1` and missing badges gets `mods only.`

Staff is `mod=1` or those two badge names.

**Files:** [`src/twitch.rs`](src/twitch.rs) (`privmsg_is_mod`). [`docs/md/twitch.md`](docs/md/twitch.md) if the skip sentence names badges only. Not [`src/ytplay/audio.rs`](src/ytplay/audio.rs).

**Tests:** `cargo test` warning-clean. A PRIVMSG with `mod=1` and no moderator badge is staff. VIP stays not staff.

**Done when:** `mod=1` can `!skip`, VIP still cannot.

Rejected. Do not bring these back:

- Letting VIP skip
- Touching [`src/ytplay/audio.rs`](src/ytplay/audio.rs)

### LAN Overlay URL

Default bind is `0.0.0.0`. Tray **Copy Overlay URL** copies [`serving_url`](src/httpctl.rs) `http://127.0.0.1:{port}/overlay/`. Same-PC OBS wants that. OBS on another PC cannot use loopback. [`docs/md/overview.md`](docs/md/overview.md) says that copy is the address OBS needs.

Keep 127.0.0.1 for same-PC OBS. In the docs, say LAN OBS must use this PC’s LAN IP. Do not guess a LAN IP in the tray.

**Files:** [`docs/md/overview.md`](docs/md/overview.md), [`docs/md/overlay.md`](docs/md/overlay.md), [`docs/md/running.md`](docs/md/running.md). Not [`src/httpctl.rs`](src/httpctl.rs) unless Meat Bag later asks the tray to copy a hostname.

**Tests:** none. Docs only.

**Done when:** the Overlay docs say LAN OBS uses this PC’s LAN IP, and the tray still copies loopback for same-PC OBS.

Rejected. Do not bring these back:

- Pointing every tray link at `localhost`
- Guessing a LAN IP in the tray

### HTTP and Twitch doc gaps

[`docs/md/twitch.md`](docs/md/twitch.md) lists `GET|POST /api/twitch/chat`. GET is the chat dump ([`twitch_chat_get`](src/server.rs)). Only POST sends. [`docs/md/http.md`](docs/md/http.md) omits `/api/internal/login`, `/api/internal/logout`, and `/api/internal/player-script`. [`docs/md/youtube.md`](docs/md/youtube.md) Playback omits the continuation page that [`docs/md/requests.md`](docs/md/requests.md) already describes. [`docs/md/internal-player.md`](docs/md/internal-player.md) says `lastError` is last play or login failure. Login env errors never reach that field.

Fix those sentences. No behavior change.

**Files:** the four docs above.

**Tests:** none.

**Done when:** those sentences match the routes and `lastError`.

Rejected. Do not bring these back:

- Adding login routes that do not exist

### Bind error and listen log

[`listen`](src/httpctl.rs) maps every bind failure to `port {port} is already in use`. A bad `-bind` looks like a taken port. The listen log always prints `http://127.0.0.1:{port}` even when bind is `0.0.0.0`.

Include the OS error from `TcpListener::bind`. Log the bind address that was requested.

**Files:** [`src/httpctl.rs`](src/httpctl.rs). [`docs/md/running.md`](docs/md/running.md) if the quit-right-away sentence should mention a bad bind.

**Tests:** `cargo test` warning-clean.

**Done when:** a bad bind is not reported as port in use, and the listen log names the bind.

Rejected. Do not bring these back:

- Changing the default bind in this unit

### Handler thread cap

[`httpctl::start`](src/httpctl.rs) spawns one OS thread per request. Song search runs InnerTube on that thread. 16 SSE plus 8 audio listeners already sit until the socket dies. A GET flood can spawn unbounded handlers. `stop` joins the accept loop, not the handlers.

A semaphore around `app.handle`, above 16+8 plus a few polls (about 32–64). SSE and audio still hold a slot until the socket dies.

**Files:** [`src/httpctl.rs`](src/httpctl.rs). Not raising [`MAX_SUBSCRIBERS`](src/events.rs). Not [`src/ytplay/audio.rs`](src/ytplay/audio.rs).

**Tests:** `cargo test` warning-clean, including `overlay_get_works_while_events_sse_is_open`.

**Done when:** handler threads cannot grow without bound, and a normal desk of Overlay, Stage, and Control Panel still loads.

Rejected. Do not bring these back:

- Raising the SSE caps as the fix
- Touching [`src/ytplay/audio.rs`](src/ytplay/audio.rs)

### Overlay app.js cache stamp

[`webroot/overlay/index.html`](webroot/overlay/index.html) loads `app.js?v=20261101a`. Live layout follow (`seq`, `sawOverlayEvent`, `jb2-overlay`) landed after that stamp. Other live scripts were bumped (`live.js` `20261221e`, `viz.js` `20261221b`, `now.js` `20261221a`). The server sends `Cache-Control: no-cache`. OBS browser sources often key on the URL.

Bump overlay `app.js?v=` (and Stage if that page loads a stale stamp). Keep `live.js` query identical to `WORKER_URL`.

**Files:** [`webroot/overlay/index.html`](webroot/overlay/index.html). [`webroot/stage/index.html`](webroot/stage/index.html) if needed.

**Tests:** none. Live check: OBS Overlay picks up the current `app.js`.

**Done when:** the overlay `app.js` query is not older than the file’s live-layout work.

Rejected. Do not bring these back:

- Dropping `Cache-Control: no-cache`

### Dock live region and chat rebuild

[`webroot/admin/index.html`](webroot/admin/index.html) wraps the dock now-playing block in `aria-live="polite"`, including `#currentTime`, which updates every animation frame while playing. Assistive tech will chatter. [`renderTwitchChat`](webroot/admin/app.js) rebuilds the whole `#twitchChatLog` with `innerHTML` on each `chat` event. That log is also `aria-live="polite"`.

Live-region only the title and artist, and maybe play/pause. Append chat lines. Queue paint already reuses nodes; do not rewrite the queue.

**Files:** [`webroot/admin/index.html`](webroot/admin/index.html), [`webroot/admin/app.js`](webroot/admin/app.js). Bump `?v=`.

**Tests:** none. Live check: a screen reader is not reading the clock every tick.

**Done when:** the clock is outside the live region, and a new chat line does not rebuild the whole log.

Rejected. Do not bring these back:

- Rebuilding the queue list on a position tick

### Overlay reduced motion

[`viz.js`](webroot/overlay/viz.js) and [`fx.js`](webroot/overlay/fx.js) read `prefers-reduced-motion`. Overlay marquee and glow in [`webroot/overlay/style.css`](webroot/overlay/style.css) do not. Stage preview keeps the 8s marquee and glow.

Disable those animations under `prefers-reduced-motion: reduce`. Leave OBS default motion as-is when the media query is off.

**Files:** [`webroot/overlay/style.css`](webroot/overlay/style.css). Bump `style.css?v=`.

**Tests:** none.

**Done when:** reduced motion stops marquee and glow on Overlay and Stage preview.

Rejected. Do not bring these back:

- Turning motion off for every OBS source

### Search thumb inline onerror

Search hits in [`webroot/admin/app.js`](webroot/admin/app.js) use `onerror="this.remove()"` on the thumb. `src` is escaped. Inline handlers are still the wrong shape.

Use `addEventListener` after the row exists, or drop the handler.

**Files:** [`webroot/admin/app.js`](webroot/admin/app.js). Bump `app.js?v=`.

**Tests:** none.

**Done when:** search thumbs have no inline `onerror`.

Rejected. Do not bring these back:

- Putting song titles into `innerHTML` without `escapeHtml`

### Search combobox a11y

The dock field has `aria-controls="songSearchPopup"`. The popup uses `role="option"`. There is no `aria-activedescendant`, and the field does not set `aria-expanded` when the popup opens. Highlight is class-only.

Toggle `aria-expanded`. Set `aria-activedescendant` to the active option id.

**Files:** [`webroot/admin/index.html`](webroot/admin/index.html), [`webroot/admin/app.js`](webroot/admin/app.js). Bump `?v=`.

**Tests:** none.

**Done when:** opening the dock suggestions sets `aria-expanded`, and the highlight is the active descendant.

Rejected. Do not bring these back:

- A second search popup

### Overlay playhead rAF never rests

[`startPlayhead`](webroot/overlay/now.js) runs `requestAnimationFrame` forever, including paused and NO SIGNAL. Viz Pixi tickers stay up; [`paintLayer`](webroot/overlay/viz.js) returns early when disabled.

Pause the now-playing rAF when `playheadHeld()`. Stop or destroy hidden viz tickers. Restart on play or viz enable.

**Files:** [`webroot/overlay/now.js`](webroot/overlay/now.js), [`webroot/overlay/viz.js`](webroot/overlay/viz.js). Bump `?v=`.

**Tests:** none. Live check: pause, and the overlay bar stays still.

**Done when:** a paused overlay is not scheduling a playhead frame every tick.

Rejected. Do not bring these back:

- Polling `/api/internal/now` faster to fake a smooth bar

### cargo test workflow

[`.github/workflows/dist.yml`](.github/workflows/dist.yml) builds the zip and MSI on a numeric tag or `workflow_dispatch`. Nothing runs `cargo test` on push.

Add a workflow that runs `cargo test` warning-clean on push and pull request. Do not run the ignored Hot 100 test.

**Files:** `.github/workflows/`. Not [`src/ytplay/audio.rs`](src/ytplay/audio.rs).

**Tests:** the workflow is the check.

**Done when:** a push runs `cargo test` and fails on a warning or a failed test.

Rejected. Do not bring these back:

- Running `hot100_mixed_search_picks_the_chart_artist` in CI

### Dead leftovers

[`route_for_path`](src/ytm/mod.rs) compares `command == "/queue/{index}"`. A real path has a number, not that literal. [`build_song_request_response`](src/ytm/parse.rs) is called from production with `{}` and `None`; place and ETA are `request_place_parts`. [`playback_idle`](src/ytm/parse.rs) and the YTMD wait helpers look like leftovers. `internalPlayer` is always true on load and save.

Delete only after a caller grep. Keep viz `vizX/Y/W/H` migration and `GET /api/ytmd` `accessToken` until a client grep says they are unused.

**Files:** [`src/ytm/mod.rs`](src/ytm/mod.rs), [`src/ytm/parse.rs`](src/ytm/parse.rs), [`src/config.rs`](src/config.rs) only for dead code that grep proves unused.

**Tests:** `cargo test` warning-clean.

**Done when:** the unused helpers named above are gone or the grep shows a live caller.

Rejected. Do not bring these back:

- Stripping `internalPlayer` from the public JSON without a client grep
- Touching [`src/ytplay/audio.rs`](src/ytplay/audio.rs)

### Owed live checks

These are Meat Bag checks. Do not treat them as picker bugs until they run.

- Restart, both video switches off, `!sr Ed Sheeran Barcelona` queues `RCu_OEquSEk` from the row that shows a play count. The bare `Song • Ed Sheeran • 3:12` card means the POST is still the four-field client. See **Search like the Music page**.
- Restart, then `!sr barbie girl` queues Aqua `za3gK5IqW1w`. See **Mixed search, then mark catalog**.
- Speaker output device: default follows Windows, pick another output and hear it there, missing name keeps playing on Windows default, two songs still log `speaker output open` once when the device did not change.
- SharedWorker: Edge with Overlay Stage and Overlay open, tray Control Panel loads on `127.0.0.1`; OBS browser source follows a Stage drag; OBS Control Panel dock still updates; Overlay from another PC on the LAN if that path is in use. See **Share live streams across tabs**.
- Chat stack: caps, `!wrongsong`, `!when`, mod `!skip`, announce, and a restart that keeps the queue paused. See **Locked behavior**.

**Done when:** Meat Bag has run those checks, or a later item records the miss.

### Itag 141 (fixed 2026-12-14)

High + Premium plays WEB_REMIX itag 141 again. The n-helper URL constructor rotated off `g.op` (this player uses `g.Xo`). `playerHooks` required `g.op`, threw `player sig site missing`, and High kept IOS plaintext 140. The n matcher accepts any `g.<name>`. The sig descramble regex already matched. A High preload with no itag 141 is dropped, so play unwraps again instead of installing that 140. Cipher jobs wait until `sig.html` has loaded.

Verified on the logged-in Premium session: `svceFKmjtuA` and `gAdkX3_Id_E` both log `speaker itag 141 · AAC 260 kbps · high (Premium) web`. `/api/internal/now` `audioItag` is 141. Snappy early-stop was not the miss: the walk reached WEB_REMIX, then the cipher page rejected the script.

Song-request pass (2026-12-07). Nine items, one queue. Do not touch [`src/ytplay/audio.rs`](src/ytplay/audio.rs). Live audio is still the play check.

### Locked behavior

1. **Shuffle button** is gone from the Control Panel dock. `/cmd/ytmd/shuffle` still returns `command not used`. Like, dislike, repeat, fullscreen, and `queue/next` stay that way. `updateHz`, catalog fonts, and `internalPlayer` stay.
2. **Requester.** `Track.requester` (JSON `requester`). Empty for seed, Control Panel Add/Now, and Streamer.bot unless `by=` is set. Chat `!sr` stores the Twitch display name. `Track.panel` (JSON `panel`) is set only for Control Panel Add/Now. A seed row shows the plant glyph and no name. A row someone asked for shows a user glyph and their name before the song (that wins if `panel` is also set). Add / Play now show the dashboard glyph and no name. Streamer.bot without `by` shows the song only. Overlay third line (the old album slot, shared with Stage via `now.js`) is `requested by Name`, hidden when empty.
3. **`!wrongsong`.** Removes that viewer's latest unplayed request (`kind == request`, after the current row, or any row when nothing is current). Does not remove the playing row. `@nick removed Artist - Title from the queue.` or `@nick you have no song waiting.` Display name, ASCII case-insensitive.
4. **Caps.** `maxQueue` and `maxPerUser`. `0` = off. Clamp to 200. Count unplayed `kind == request` only (not the current row, not previous, not seed). An empty requester (panel, Streamer.bot without `by`) skips both caps; those rows still count toward `maxQueue` for viewers. Chat always has a requester. Errors: `queue is full`, `you already have N songs waiting`.
5. **`!song`** aliases `!si` (cooldown id `si`). **`!when`** is its own id. Next unplayed request by that viewer uses the same position and ETA as accept (`request_place_sentence`) plus the label. Only row is the current one: `your song is playing now: Artist - Title.` Otherwise `you have no song waiting.`
6. **`!skip`.** IRC `badges` contains `broadcaster` or `moderator`. VIP is not enough. Others get `@nick mods only.` Same skip as dock Next (`player.skip(1)` plus queue emit). Nothing playing: `nothing is playing.`
7. **Announce.** `announceNowPlaying` default false. One chat line when a **request** track starts (`finish_play` only, not the 400ms song clock, not seek, not pause). Seed does not announce. `Now playing: Artist - Title` plus ` (requested by Name)` when the requester is set. The same video id does not announce twice in a row. Restore sets that id so pressing play on the saved row stays quiet.
8. **Queue snapshot.** sqlite kv key `queue`, not inside the config JSON. `{"index": <number or null>, "items": [{videoId, title, artist, duration, kind, requester, panel}]}`. `panel` is true for Control Panel Add/Now. A snapshot without it restores as false. Saved when the list or the current index changes. Restored on boot, paused, no audio. Playhead starts at 0 when they press play. `playWhenSilent` does not auto-start the restored row. Bad JSON: log and start empty. The save listener holds `App` until process exit.
9. **`bannedVideoIds`.** Separate from the substring blacklist. Trim, drop empty, dedupe ASCII case-insensitive, keep the first spelling. Empty list stays empty (no default refill). After the id is known: `request blocked by banned video id`.

### Commands and HTTP

`TWITCH_COMMAND_IDS`: `sr`, `q`, `si`, `jb`, `when`, `wrongsong`, `skip`. Short aliases share the cooldown id: `!song` → `si`, `!w` → `when`, `!ws` → `wrongsong`, `!sk` → `skip`. `!jb` lists every pair. The Commands page rows come from `CHAT_COMMAND_ROWS` in [`webroot/admin/app.js`](webroot/admin/app.js).

`GET /cmd/jb/songrequest` takes optional `by=` (display name). Omitted means no requester and no per-user cap.

### Files

[`src/config.rs`](src/config.rs) fields, normalize, `apply_patch`, kv `queue`. [`src/policy.rs`](src/policy.rs) `video_banned`. [`src/ytplay/mod.rs`](src/ytplay/mod.rs) track, counts, `take_latest_unplayed`, export/restore, listeners. [`src/server.rs`](src/server.rs) request gate, `when`, skip, remove, boot restore. [`src/twitch.rs`](src/twitch.rs) commands and badges. Admin settings and queue label. [`webroot/overlay/now.js`](webroot/overlay/now.js) plus the `?v=` on overlay and stage. Docs: requests, twitch, admin, http, overlay, stage.

### Done when

`cargo test` is warning-clean. Chat `!sr` stores a name. `!wrongsong`, `!when`, mod `!skip`, caps, video-id ban, the announce switch, and a restart that keeps the queue paused all behave as above. The dock has no shuffle button.

### Status

Landed in code 2026-12-07. `cargo test` is the check. Live chat and a restart are the Meat Bag check.

- [x] 1 shuffle button
- [x] 2 requester
- [x] 3 wrongsong
- [x] 4 caps
- [x] 5 song and when
- [x] 6 mod skip
- [x] 7 announce
- [x] 8 persist queue
- [x] 9 video-id ban

## Now

Internal speaker live-checked **2026-12-05**: play, overlay, `!sr`, dock seek/volume. Catalog/search walkers in [`src/ytm/`](src/ytm/). `/cmd/ytmd/*` and `/cmd/jb/*` are player routes on 42420.

Control Panel: page heads, Settings groups, in-app `<dialog>`, bottom bar is Music / Twitch / Jukeboks (narrow: group menus; wide: all page tabs, outline around groups; hashes unchanged). Lasting rules in [`.cursor/rules/admin-panel.mdc`](.cursor/rules/admin-panel.mdc).

`just screenshots` ([`scripts/docs-shots.ps1`](scripts/docs-shots.ps1)) starts JB2 on port `42420` with `dev/jb2.sqlite` and `-quiet`. It does not open a second port or a temp database. If `42420` is taken, the shoot does not start. `-quiet` skips Open on start pages and the tray toast for that launch only ([`src/tray.rs`](src/tray.rs)).

`cargo build` / `just build` / `cargo test` stay warning-clean.

## Do not

Live audio is the play check. Unit tests passing is not.

2026-12-05: seek-bar “robustness” set `want` on decoder `SeekFrom::End`, restarted googlevideo Range at EOF, 403, no music. Restore [`src/ytplay/audio.rs`](src/ytplay/audio.rs) from the last commit that actually played. Do not stack seek-coalesce / fill-loop rewrites on a working stream. Full list: [`.cursor/rules/internal-speaker.mdc`](.cursor/rules/internal-speaker.mdc).

## Speaker

Extract + rodio: InnerTube `player` → audio URL → optional `s`/`n` unwrap in a **hidden** 1×1 WebView2 → rodio (AAC in MP4 only). No YouTube UI. Viz copies the decoded playback samples.

Cipher view is not the login window. Login is a **visible** WebView2. Cookies: `youtube.cookies` beside sqlite. WEB posts send SAPISIDHASH + Origin. Play prefers plaintext AAC (IOS_PRODUCER / ANDROID_VR / ANDROID / VISIONOS), WEB_REMIX last. No preflight GET. googlevideo always sends Range.

`GET /api/internal/status` is session + Music-only + current AAC itag/bitrate. Overlay/admin take SSE `event: song` + `/api/internal/now`. Unsigned play is itag 140. Signed-in High is supposed to be WEB_REMIX itag 141 after `sig` / `n` unwrap. WEB googlevideo opens with the minted `pot`; the same URL with no `pot` is the fallback if that token is rejected. That 141 path played on 2026-12-06 (JPEGMAFIA — BALD! `QpZ-ldyJr-s`, and 1539 N. Calvert). On 2026-12-14 the n-helper constructor was `g.Xo`, not `g.op`, so the cipher page dropped 141 until `playerHooks` stopped pinning the name. See **Itag 141 (fixed 2026-12-14)** above.

## Session

Unsigned InnerTube works with no cookie file. Age-gated / `LOGIN_REQUIRED` need Login.

1. **Login** (`POST /api/internal/login`) opens a visible WebView2 on `https://www.youtube.com/channel_switcher`. Operator picks the **channel that should play music**. After SAPISID, the window loads YouTube Music, then they close it.
2. Poll cookies until `SAPISID` / `__Secure-3PAPISID`. Write Netscape `youtube.cookies`. Never git. Never `public_json`.
3. **Remove login** deletes the file, clears the in-memory header, and flags the next login window to `DeleteAllCookies`.

## Known gaps (speaker)

- Hidden sig WebView2 needs the WebView2 Runtime. Ciphered 141-class AAC fails until that helper is up; plaintext AAC can still play. The operator notice is **Missing WebView2 runtime**.
- rodio/symphonia: AAC in MP4 only. Opus/WebM skipped on purpose.
- Like, dislike, shuffle, repeat, and fullscreen are out of scope. See [AGENTS.md](AGENTS.md).

## Files

| Path | Role |
|------|------|
| [`src/ytplay/`](src/ytplay/) | speaker: `mod.rs` hub, `innertube.rs`, `audio.rs`, `sig.rs`, `session.rs`, `login.rs` |
| [`src/ytm/`](src/ytm/) | catalog: InnerTube browse/search/playlist walkers, `/cmd/ytmd` path map |
| [`webroot/sig.html`](webroot/sig.html) | cipher helper page (`window.jb2Unwrap`) |
| [`src/config.rs`](src/config.rs) | `internalPlayer` (on), `internalMusicOnly`, `internalVolume` |
| [`src/server.rs`](src/server.rs) | `/api/internal/*`; `/cmd/ytmd` mapped to the hub |
| [`src/tray.rs`](src/tray.rs) | process Restart; `-quiet`; boots hidden sig WebView2 |
| [`scripts/docs-shots.ps1`](scripts/docs-shots.ps1) | `just screenshots` → `docs/img` |
| [`webroot/admin/index.html`](webroot/admin/index.html) | Control Panel pages |
| [`webroot/admin/app.js`](webroot/admin/app.js) | SSE `song` + `/api/internal/now` |
| [`webroot/overlay/now.js`](webroot/overlay/now.js) | same SSE path |

Ship the snappy-playback items below in this order. Do not use a later item to hide an earlier wait.

## Cold player lookup

Landed.

`Innertube::audio_urls` in [`src/ytplay/innertube.rs`](src/ytplay/innertube.rs) posts IOS_PRODUCER, ANDROID_VR, ANDROID, VISIONOS, then TVHTML5 when signed in, then WEB_REMIX. Unsigned non-low stops at the first plaintext 140. Signed-in high does not stop on that 140; it stops once itag 141 resolves. Low keeps looking for itag 139. `Hub::finish_play` and `fetch_prepared` both call `audio_urls`. `kick_prepare` / `wait_prepared` cover the next row, then the previous row, or the current row when paused with no sink.

**A cold open tries the client that last succeeded, and stops once the ceiling's itag is in hand. If that client fails, the existing walk is the fallback.**

- Play, Next onto a row that was not prepared, previous, and play-from-row start after one player call when that client still works.
- Reuse `audio_urls`. Do not add a second resolver.

**Files:** [`src/ytplay/innertube.rs`](src/ytplay/innertube.rs) (`audio_urls`). [`src/ytplay/mod.rs`](src/ytplay/mod.rs) only if the remembered client has to live on `Hub`. Not [`src/ytplay/audio.rs`](src/ytplay/audio.rs).

**Tests:** `cargo test` warning-clean. New assertions in the [`src/ytplay/innertube.rs`](src/ytplay/innertube.rs) tests: signed-in high stops once itag 141 resolves; a failed unwrap keeps walking; the remembered client is tried first; a failure still falls through the existing walk; signed out does not lead with WEB or TV.

Rejected. Do not bring these back:

- Preloading every upcoming row
- Stopping a signed-in high ceiling at the first plaintext 140 (that drops Premium itag 141)
- Rewriting the Range fill in `audio.rs`

## Reuse the output device

Landed. `NativeAudio::new` opens the device once. `load` puts the next decoder on a new rodio sink on that same stream (`append` after `stop` waits on the callback). `begin_play` keeps the device and the current decoder. A cpal error sets `failed`; the next `install` drops that stream and opens again. `cargo test` is the check. Live check: two songs, prepared handoff, the log says `speaker output open` once.

`begin_play` keeps the decoder until `install` replaces the sink. A failed open unloads. `install` calls `NativeAudio::new` only when nothing is open, or the open stream has failed.

**The output stream stays open across tracks. A prepared handoff only loads the next decoder into the existing sink.**

- Skip or natural advance onto a prepared row does not open a new WASAPI device.
- Reuse `NativeAudio` for the device only. Do not change `HttpSeekBuf`, `fill_loop`, or `SeekFrom::End` handling.

**Files:** [`src/ytplay/audio.rs`](src/ytplay/audio.rs) (`NativeAudio::new`, `load`, `unload`). [`src/ytplay/mod.rs`](src/ytplay/mod.rs) (`install`, `begin_play`). Not the Range buffer.

**Tests:** `cargo test` warning-clean. No new unit test that opens WASAPI. Live check: two songs, prepared handoff, the device is not opened again between them.

Rejected. Do not bring these back:

- Seek-coalesce, fill-loop rewrite, interrupt-on-read, `share()` decoder, extra Range GET on decoder open

## Manual switch

Landed. `begin_play` keeps the current decoder, so a cold open does not go silent. `install` replaces the sink. A failed open unloads, so the old song does not resume under the new row. While a song is playing, `kick_prepare` resolves the next row, then the previous row, one job at a time. A farther row and Play now stay cold: the current song keeps playing until that decoder is ready. The rest of the queue is not preloaded. Loading reports the claimed row's playhead, not the sink that is still audible.

**Next and Previous cut over once those rows are preloaded. A farther row or Play now does not go silent. `speaker output open` still logs once.**

- Do not unload in `begin_play`.
- Do not preload every upcoming row.
- Do not change `HttpSeekBuf`, `fill_loop`, or `SeekFrom::End`.

**Files:** [`src/ytplay/mod.rs`](src/ytplay/mod.rs) (`begin_play`, `fail_play`, `kick_prepare`, `prepare_target_ids`). Not [`src/ytplay/audio.rs`](src/ytplay/audio.rs).

**Tests:** `cargo test` warning-clean. No new test that opens WASAPI. Live check: Next and Previous after `speaker preload`, then a farther row, and the device line once.

## Wake the track change

Landed 2026-12-14. The playhead thread waits on a one-shot signal armed in `NativeAudio::load` (an empty source queued after the decoder). That is not the Range buffer. `event: song` is not sent on a position tick. The dock reads `paused` from that event and from `GET /api/internal/now`. It does not treat a quiet playhead as pause.

`Hub::run_clock` waits on that signal, then `skip_delta(1, true)` when `is_ended`. It does not emit `song` for a position change. Announce stays on `maybe_announce` from `finish_play` / `install` only. The song clock must not announce.

**The swap starts when the sink ends. `event: song` goes out when the track, pause, or loading flag changes, not on a position tick.**

- After a prepared song ends, the next row is claimed in that moment.
- Reuse `is_ended`, `skip_delta`, `emit_song`. Leave `maybe_announce` on `finish_play`.

**Files:** [`src/ytplay/mod.rs`](src/ytplay/mod.rs) (`run_clock`, `emit_song`). [`src/ytplay/audio.rs`](src/ytplay/audio.rs) only arms the end signal in `load`. Not the Range buffer.

**Tests:** `cargo test` warning-clean. Existing skip / `is_ended` tests in [`src/ytplay/mod.rs`](src/ytplay/mod.rs) still pass. New assertion there: a tick that only moves position does not emit `song`. End still calls `skip_delta`.

Rejected. Do not bring these back:

- Polling faster and still treating that poll as the end detector
- Announcing from the clock

## Queue paint once

Landed. `cargo test` covers the one rev bump. Live check: a playlist add does not flash the list.

`enqueue` calls `changed`. The queue listener in `App::new` runs `save_queue_snapshot` and `emit_queue` on every `changed`. `enqueue_seed_tracks` calls `enqueue` once per track, then `emit_queue` again. `renderQueue` sets `queueList.innerHTML` for the whole list on every `applyAdminQueue`. A single add still has to save (sqlite kv `queue`, when the list or the index changes).

**A batch of adds saves and emits once. The panel updates the rows that moved instead of rebuilding the list.**

- Adding a seed playlist appends the rows in one paint. Scroll and the current row stay put when only the index changes.
- Reuse `changed`, `emit_queue`, `applyAdminQueue`. One `enqueue` (chat `!sr`, Add) still saves.

**Files:** [`src/ytplay/mod.rs`](src/ytplay/mod.rs) (`enqueue`, `changed`) and [`src/server.rs`](src/server.rs) (`enqueue_seed_tracks`, the queue listener) for the one-shot batch. [`webroot/admin/app.js`](webroot/admin/app.js) (`renderQueue`, `applyAdminQueue`). Not a second queue list.

**Tests:** `cargo test` warning-clean. New assertion beside `queue_snapshot_rev_bumps_only_when_the_list_changes` in [`src/server.rs`](src/server.rs): a multi-track seed add bumps the queue rev once. No admin JS test file. Live check: a playlist add does not flash the list.

Rejected. Do not bring these back:

- Dropping the sqlite save
- Rebuilding the list on a position tick

## Volume without a config save

Done.

Dragging the pill posts `/cmd/ytmd/volume?volume=N&save=0` (`Hub::set_volume` only). Releasing it posts the same path without `save=0`, which writes sqlite `internalVolume` after `set_volume`. A one-shot volume call still saves. The dock does not post `/api/config` on `input`.

Rejected. Do not bring these back:

- Skipping the save (the level must survive a restart)
- Waiting on the config POST before `set_volume`

## Local playhead

Landed.

The dock clock is `applyNowPlaying` / `applyPositionFromWS`. The overlay clock is `applyInternalSong`. A position tick is not a `song` event. Both pages advance the bar on their own clock between corrections.

**The dock and the overlay advance the bar on their own clock between server corrections. A `song` event corrects position, pause, and track.**

- Pause freezes the bar. Seek lands on the dragged time and stays there until the server catches up.
- Reuse `mayApplyPosition` and `seekHoldTarget` in the dock. Do not let the local clock yank the bar during a drag. The overlay has no seek drag. Advance and correct `applyInternalSong` from the same events. Do not add a seek hold there.

**Files:** [`webroot/admin/app.js`](webroot/admin/app.js) (`applyNowPlaying`, `applyPositionFromWS`). [`webroot/overlay/now.js`](webroot/overlay/now.js) (`applyInternalSong`). Not a faster server poll.

**Tests:** `cargo test` warning-clean (no JS suite). Live check: the bar moves smoothly, a seek drag is not pulled back, pause freezes it.

Rejected. Do not bring these back:

- Polling `/api/internal/now` or `event: song` faster to fake a smooth bar

## Add song from the event

Landed. `submitSongRequest` paints from `queue` and `song` while `adminEvents` is open. A closed stream still calls `refreshQueueFromProxy` and `refreshNowPlayingFromProxy`, same as `sendPlayerCommand`.

The queue listener `emit_queue`s the snapshot. Play now emits `song` from `finish_play`.

**Add and Play now paint from the queue and song events. No follow-up GET while the event stream is open.**

- When `adminEvents` is not open, keep `refreshQueueFromProxy` and `refreshNowPlayingFromProxy`, same as `sendPlayerCommand`.
- Reuse `applyAdminQueue` and `applyNowPlaying`.

**Files:** [`webroot/admin/app.js`](webroot/admin/app.js) (`submitSongRequest`). Not the server.

**Tests:** `cargo test` warning-clean (no JS suite). Live check: Add and Play now update the list and the dock without a second load.

Rejected. Do not bring these back:

- A delayed GET "just in case" while `adminEvents` is open

## Prime player JS at boot

Landed. `App::new` spawns `Innertube::prime` on `jb2-prime` after cookies are loaded and before the account refresh. `js_gate` makes boot, play, and the cipher poll share an in-flight download. A body without the cipher export is not cached. The next caller tries once more, then waits 5 seconds. `cargo test` does not spawn the thread (`cfg(not(test))`). Log is `player js: prime`, then `player js: fetch` / `player js: ready` only when a download runs. Live check: startup shows one fetch, and the first Play does not log another.

`audio_urls` calls `ensure_player_js` (Music page, then the player script) when `player_js` is empty. `Innertube::prime` is the public wrapper. `Hub::player_script` still calls it for the cipher page. Boot calls it once, off the play thread.

**Boot starts that fetch once, off the play request. A play during that fetch waits for it instead of starting a second download. After it finishes, play does not download the Music page again.**

- Reuse `Innertube::prime`. Start it from process start ([`src/server.rs`](src/server.rs) `App::new`, or [`src/tray.rs`](src/tray.rs) next to the sig WebView boot). Do not block `handle` on it.
- If prime fails, `audio_urls` still calls `ensure_player_js` as it does today.
- `cargo test` constructs players and servers. Prime must not open YouTube from a test, same idea as `fetch_prepared` (`#[cfg(not(test))]` or the test stub).

**Files:** [`src/ytplay/innertube.rs`](src/ytplay/innertube.rs) (`prime`, `ensure_player_js`) only if the boot call needs a non-blocking wrapper. [`src/server.rs`](src/server.rs) or [`src/tray.rs`](src/tray.rs) for the call. Not [`src/ytplay/audio.rs`](src/ytplay/audio.rs).

**Tests:** `cargo test` warning-clean and must not open YouTube. Live check: startup logs the prime, and the first Play does not start with a player-JS fetch.

Rejected. Do not bring these back:

- Calling `prime` inside `finish_play` on the thread that is trying to start audio

## Seed add queue

Landed. `enqueueSeedPlaylist` paints from the `queue` event. It does not wait on `loadSeedPanel` before that. A closed stream awaits `GET /api/queue` before the dock, then loads the seed panel. A `song` event whose video id is not in the painted list is held. `applyAdminQueue` releases it after that paint. `flushQueuePaint` releases it when a drag deferred the paint. Going idle drops the hold. One `queue` emit per playlist stays (`queue_batch`). The busy bar still covers the playlist lookup.

Control Panel → Seed → **Add** on a saved playlist POSTs `/cmd/jb/seed/enqueue`. `seed_enqueue` calls `ytm::lookup_playlist_by_id` (one browse, no continuation) before any row is inserted. `enqueue_seed_tracks` holds `queue_batch`, so the queue listener (sqlite `queue` plus `emit_queue`) runs once, when the last row is in. `event: song` is still not held on the hub. The panel holds that paint until the rows are in the list. The seed event still refreshes the Seed page. One emit per playlist stays; that is the landed queue-paint item.

**Add puts the playlist's tracks on the queue, and the queue list shows those rows when they are in the hub. The dock and the list stay on the same tracks.**

- Click Add. The busy bar stays up while YouTube looks the playlist up. The queue list shows the new rows from that one `queue` event. It does not stay on the old snapshot through `loadSeedPanel`.
- An empty queue that starts the first seed row shows that row in the list at the same time as the dock.
- Reuse `enqueue_seed_tracks`, `queue_batch`, `emit_queue`, `applyAdminQueue`, `lookup_playlist_by_id`. One `enqueue` (chat `!sr`, the song box) still saves and emits by itself. Do not drop the sqlite save.

**Files:** [`webroot/admin/app.js`](webroot/admin/app.js) (`enqueueSeedPlaylist`, `applyAdminQueue`). [`src/server.rs`](src/server.rs) (`seed_enqueue`, `enqueue_seed_tracks`) only if the event is still late after the panel paints it. Not [`src/ytplay/audio.rs`](src/ytplay/audio.rs). Not a second playlist walker.

**Tests:** `cargo test` warning-clean. Keep `seed_add_bumps_queue_rev_once` in [`src/server.rs`](src/server.rs): a multi-track seed add still bumps the queue rev once. No admin JS test file. Live check: Seed → Add, the queue list shows the new rows when they are in, and the dock is not on a seed row the list does not show.

Rejected. Do not bring these back:

- Emitting on every track so the list flashes
- A follow-up GET of the queue while the `queue` event already has the rows
- Preloading audio for every new seed row

## Official song first

Landed. `allowVideos` (default off) is the Playback checkbox. The byline check (`song` / `single` / `ep`) is what shipped. That check is the wrong definition of official. See **Free-text search miss**.

Free-text add is `GET /cmd/jb/songrequest` (`App::song_request`). Chat `!sr` / `!songrequest`, the dock field, and a Spotify link (oEmbed title, then the same search) all end in `Hub::search` → `lookup_from_search_payload` → `find_best_search_result`. A pasted watch URL or video id does not. A Search page row the operator clicked sends that `videoId` and does not. The reply stays `Added to queue: Artist - Title. #N in queue ~m:ss until play.` A miss stays `no close enough match on YouTube Music for "…"`.

`query_relevance_score` keeps a hit only when every significant query word is a whole word in the title plus artist (`query_requires_every_significant_token_as_whole_word`). Extra words in the title do not lower the score. If `title + artist` contains the query string, the score gains 1000. `!sr beastie boys sabotage` therefore queued `SunnyMedowz - Beastie Boys - SABOTAGE (Live, awesome!!)`: that title contains `beastie boys sabotage`, and the official row (title `Sabotage`, artist `Beastie Boys`) does not. `QueueEntrySummary` has no song-versus-video flag. `type_token` already reads the byline (`song`, `single`, `ep`, `video`) for the search list, and `find_best_search_result` never calls it.

**An official YouTube Music song wins. With the fallback off, a miss stays a miss. A video or user upload is queued only when that fallback is on and no official song matches.**

This is not **YouTube Music only** (`internalMusicOnly`). That checkbox still refuses a pasted watch URL that is not a Music song. This one only decides whether free-text search may leave the official song set.

- Control Panel → YouTube → Playback, beside **YouTube Music only**. New checkbox **Allow videos and user uploads**, default off, saved the same way (`saveYoutubeSwitch`, `POST /api/config`, a `Config` field and `apply_patch` copied from `internalMusicOnly`). Off is the default: Jukeboks queues an official song or replies with the existing miss line. On: if no official song matches, the same whole-word rule may pick a video or user upload.
- `!sr beastie boys sabotage` queues the official Beastie Boys song Sabotage, not a live or fan upload whose title happens to contain those words. Words the requester did not type (`live`, `awesome`, `SunnyMedowz`) do not raise a hit.
- Among official songs, the tighter title and artist wins. `never gonna` still matches `Never Gonna Give You Up` / Rick Astley.
- Reuse `lookup_from_search_payload`, `query_relevance_score`, and `type_token`. Copy lands in [`docs/md/youtube.md`](docs/md/youtube.md) and [`docs/md/requests.md`](docs/md/requests.md) when this ships. A typed request must search the mixed page a person sees, then mark catalog rows. The Songs-chip first step is the bug in **Mixed search, then mark catalog**. Do not follow it.

**Files:** [`src/ytm/parse.rs`](src/ytm/parse.rs) (`find_best_search_result`, `query_relevance_score`, `collect_search_results`). [`src/config.rs`](src/config.rs) (the new flag, default off). [`webroot/admin/index.html`](webroot/admin/index.html) and [`webroot/admin/app.js`](webroot/admin/app.js) (`saveYoutubeSwitch`). Not [`src/ytplay/audio.rs`](src/ytplay/audio.rs). Not the watch-URL branch in `App::song_request`. Not `internalMusicOnly`.

**Tests:** `cargo test` warning-clean. New assertion beside `query_requires_every_significant_token_as_whole_word` in [`src/ytm/parse.rs`](src/ytm/parse.rs): for `beastie boys sabotage`, title `Sabotage` / artist `Beastie Boys` beats `SunnyMedowz - Beastie Boys - SABOTAGE (Live, awesome!!)`. With the fallback off, a video-only result is the miss line. With it on, that video row wins. The whole-word test still passes. In `import_and_sqlite_roundtrip` ([`src/config.rs`](src/config.rs)), a bare config leaves the new flag off, beside `assert!(bare.internal_music_only)`.

Rejected. Do not bring these back:

- Taking the first row in walk order
- Dropping the whole-word rule
- Running this picker on a pasted video id or a Search row the operator clicked
- Falling back to a video or user upload whenever the official song misses
- Reusing `internalMusicOnly` as this switch

## Queue row marks

Landed.

Control Panel queue rows are `renderQueue` in [`webroot/admin/app.js`](webroot/admin/app.js). `buildItem` paints drag handle (`grip-vertical`), play (`player-play`), then the mark, then `.queue-meta` as `Artist - Title`. A seed row (`role == seed`) shows the plant glyph. A row with `requester` shows the user glyph and an italic `.queue-who` before the title. Add / Play now show the dashboard glyph. The reuse branch (same `data-row-key`) updates the glyph, the username, and `.queue-meta`, and does not keep ` · Name`. Duration and the delete button stay after the title. Empty lines (`.queue-no-current`, `.queue-no-next`, `.queue-append`) also use `.queue-meta` and are not songs.

`Hub::queue_items` sends `kind` as `previous` / `current` / `next`, `Track.kind` as `role` (`seed` or `request`), and `requester`. `export_queue` still stores `Track.kind` under `kind` in sqlite. `Track::as_seed` sets `kind` to `seed`. `Track::from_ids` is `request` with an empty `requester`. Chat `!sr` sets `requester` to the Twitch display name. Control Panel Add / Play now, and Streamer.bot without `by=`, stay `request` with an empty `requester`. The Seed tab icon is the vendored Tabler outline symbol `plant` in [`webroot/admin/index.html`](webroot/admin/index.html) (`icon('plant')`). The user glyph is `user`. There is no `seed-icon` id. `icon()` copies a `<symbol>` by id. `.icon` in [`webroot/admin/style.css`](webroot/admin/style.css) strokes it. The stylesheet link is `style.css?v=20261215b`.

Locked behavior 2, [`docs/md/requests.md`](docs/md/requests.md), and [`docs/md/admin.md`](docs/md/admin.md) describe the glyph and the name before the song. The overlay third line stays `requested by Name` ([`webroot/overlay/now.js`](webroot/overlay/now.js)). Chat announce stays ` (requested by Name)`.

**A seed row shows the plant glyph. A row someone asked for shows a user glyph and their name, then the song. The name is no longer after the title.**

- Seed (`Track.kind == seed`): drag handle, play, plant glyph, song name. No username.
- Someone asked (`requester` set): drag handle, play, user glyph, username, song name. Username is its own text, slightly smaller than `.queue-meta`, italic. Song name stays `Artist - Title` via `queueArtistName`. No ` · Name`.
- Add / Play now show the dashboard glyph and no name. Streamer.bot without `by=`: drag handle, play, song name. No glyph.
- Previous, current, and upcoming use the same row. The empty lines do not grow a glyph.
- `queue_items` includes `Track.kind` as `role` (`seed` or `request`). Live `kind` stays the position. `export_queue` still stores `Track.kind` under `kind` in sqlite. Do not merge those two.
- Vendor one Tabler outline user icon from tabler.io/icons into the admin sprite, same shape as `plant` (one `<symbol>`, path data, `viewBox="0 0 24 24"`). `icon()` draws it. Bump the `style.css?v=` query when the CSS changes. Both `buildItem` and the reuse branch update the glyph and the username. A reused row must not keep ` · Name` in `.queue-meta`.

**Files:** [`webroot/admin/app.js`](webroot/admin/app.js) (`renderQueue`, `buildItem`, the reuse branch). [`webroot/admin/index.html`](webroot/admin/index.html) (the user `<symbol>`). [`webroot/admin/style.css`](webroot/admin/style.css) (username size and italic). [`src/ytplay/mod.rs`](src/ytplay/mod.rs) (`queue_items`, field `role`). [`docs/md/requests.md`](docs/md/requests.md) and [`docs/md/admin.md`](docs/md/admin.md) (the suffix sentences). Locked behavior 2 in this file (the ` · Name` sentence) when it lands. Not [`webroot/overlay/now.js`](webroot/overlay/now.js). Not [`docs/icons.svg`](docs/icons.svg). Not [`src/ytplay/audio.rs`](src/ytplay/audio.rs).

**Tests:** `cargo test` warning-clean. Extend `queue_kinds_follow_index_not_row_role` in [`src/ytplay/mod.rs`](src/ytplay/mod.rs): position `kind` stays `previous` / `current`, and `role` is `request` on the first row and `seed` on the second. A row with `requester` still has that string. No admin JS test file. Live check: Queue page, a seed row has the plant glyph and no name, a chat request has the user glyph and an italic name before the title, Add has neither, and the overlay third line is unchanged.

Rejected. Do not bring these back:

- A second seed drawing, or a symbol id `seed-icon`
- The username after the song name
- A user glyph when `requester` is empty
- Putting `Track.kind` into live `kind`
- The whole Tabler set, or an icon font
- Changing the overlay line or the chat announce

## Volume popup

Landed.

The dock pill is `#volumePill`. The number is `.cmd-pill__label`, set in `setVolumeUi` from the same percent as `#volumeSlider` (`min="0"` `max="100"`). Opened, `#volumePopup` (`.volume-popup`) is a horizontal native range. The popup is `display: flex` with `min-width: 180px`. The input is only `width: 100%`. On this Windows range, the thumb is placed on the control's intrinsic width while the box is stretched, so a value of 100 sits short of the right end. The pill still reads 100. `.volume-popup` uses `border-radius: var(--radius)`, and `--radius` is 0, so the box is square. The seek bar (`.progress-bar`) already paints its own track and thumb (`appearance: none`, `--seek` fill). Mute is `POST /cmd/ytmd/toggle-mute` → `Hub::toggle_mute`. It writes sqlite `internalVolume` and, on a failed write, puts the speaker back. The reply is `volume`, `state`, and `muted`. There is no Control Panel button. The sprite already has Tabler outline `volume`. Dragging still posts `/cmd/ytmd/volume?volume=N&save=0`. Releasing posts without `save=0`. A click outside `.volume-pill-wrap` closes the popup.

**The thumb sits on the value. 100 is the top of a vertical slider. Mute is a button under that slider. The popup corners are rounded.**

- At 100 the thumb is at the top of the track. At 0 it is at the bottom. The fill meets the thumb. The pill number is that same value.
- Paint the track the way `.progress-bar` does. Give the input an explicit length so the thumb math is the painted track. A native range in the flex popup brings the short thumb back, including after it is turned vertical.
- Mute sits at the bottom of `#volumePopup`, inside `.volume-pill-wrap`, so the outside click still ignores it and does not close the popup first. `POST /cmd/ytmd/toggle-mute`. `setVolumeUi` and `volumeConfirmed` take `data.volume`. Level 0 shows Tabler outline `volume-off` (vendor one `<symbol>`, same as `volume`) and the button's name is Unmute. Any other level shows the existing `volume` symbol and the name is Mute. The button is the glyph only. Mute saves. It does not send `save=0` or `POST /api/config`.
- Round `.volume-popup` only. Leave `--radius` at 0.
- When this lands, [`docs/md/admin.md`](docs/md/admin.md) no longer says mute has no Control Panel button. [`docs/md/internal-player.md`](docs/md/internal-player.md) and [`docs/md/youtube.md`](docs/md/youtube.md) mention the vertical popup. Bump `style.css?v=` when the CSS changes.

**Files:** [`webroot/admin/index.html`](webroot/admin/index.html) (`#volumePopup`, the `volume-off` symbol). [`webroot/admin/style.css`](webroot/admin/style.css) (`.volume-popup`, the vertical track). [`webroot/admin/app.js`](webroot/admin/app.js) (`setVolumeUi`, `initVolumePill`). Not [`src/ytplay/audio.rs`](src/ytplay/audio.rs). Not `Hub::toggle_mute`. Not `--radius`. Not the seek bar's behavior.

**Tests:** `cargo test` warning-clean. `toggle_mute_restores_last_nonzero` in [`src/ytplay/mod.rs`](src/ytplay/mod.rs) still passes. No admin JS test file. Live check: open the pill at 100 and the thumb is at the top; drag still moves the speaker before the save; release still restores after a restart; Mute goes to 0 and back to the previous level; the popup corners are rounded; a click outside still closes it.

Rejected. Do not bring these back:

- Leaving the native Windows range in the flex popup
- A second mute path, or `save=0` on the mute button
- Changing `--radius` for the rest of the panel
- Putting the mute button on the dock bar
- The whole Tabler set

## Dark theme blue

Landed.

Control Panel Look stores `jb2-admin-theme` in this browser. Default is `:root` (no `data-theme`). Its blue is `--cyan: #5ad4ff`. Its border is `--border: rgba(186, 214, 236, 0.22)`. Dark is `[data-theme="dark"]` in [`webroot/admin/style.css`](webroot/admin/style.css). The main-control purple is `--cyan: #9a78d0`. The border purple is `--border: rgba(120, 90, 160, 0.2)`. The comment says purple on the main controls, pink on the second action. Pink is `--orange: #c86b98`. Theme chips paint the first dot from `--cyan` and the second from `--orange`. The Dark chip sets `data-theme="dark"` on itself, so those dots are the dark tokens. [`docs/md/admin.md`](docs/md/admin.md) says Dark is the black room: purple on the main controls, pink on the second action, a barely-there gray gradient, and no metal highlight. [`webroot/admin/metal.js`](webroot/admin/metal.js) keeps Dark's sheet black and the orbs at alpha 0 (`quiet`).

**Dark uses the default blue wherever it used that purple. The rest of Dark stays.**

- `[data-theme="dark"]` `--cyan` becomes `#5ad4ff`. `--border` becomes `rgba(186, 214, 236, 0.22)`. Controls, focus, the volume box, and the Dark chip's first dot follow those tokens. No leftover `#9a78d0` or `rgba(120, 90, 160, …)` on Dark.
- Pink `--orange: #c86b98` stays. Black page, panels, and the gray gradient stay. Glow stays off. The metal sheet stays black with no highlight.
- Default and the other rooms stay. Overlay and Stage themes stay, including Violet Glass.
- The CSS comment and the Dark sentence in [`docs/md/admin.md`](docs/md/admin.md) say blue on the main controls, pink on the second action. Bump `style.css?v=` when the CSS changes.

**Files:** [`webroot/admin/style.css`](webroot/admin/style.css) (`[data-theme="dark"]`). [`docs/md/admin.md`](docs/md/admin.md) (the Dark sentence). Not [`webroot/admin/metal.js`](webroot/admin/metal.js). Not `:root`. Not the other `[data-theme]` blocks. Not [`webroot/overlay/`](webroot/overlay/). Not [`src/ytplay/audio.rs`](src/ytplay/audio.rs).

**Tests:** `cargo test` warning-clean. No admin JS test file. Live check: Dark controls and borders are the default blue, the second action is still pink, the room is still black, and Grove, Siren, and Default are unchanged.

Rejected. Do not bring these back:

- Recoloring the pink second action
- A new theme id
- Turning Dark's metal highlight on
- Painting overlay Violet Glass or another room with this blue

## Stage controls

Landed. Six look sliders are one track (`--p` from min to max, number on the track, refresh beside it). Seek direction, visualizer style, and color direction are pressed buttons. Theme, seek style, visualizer color, and output stay dark closed selects. Glass, Mirror, and Snap share a row with their name.

Overlay Stage is the canvas: checkerboard, drag and resize, top bar (grid, Snap, 720p/1080p, Copy Overlay URL), left column (theme and look, Layers). OBS `/overlay/` still follows `event: overlay`. That page stays that page.

Look sliders (Playing, Paused, Pulse, Smoothing, Bands, Peak fall) are one track. `pairRange` in [`webroot/stage/app.js`](webroot/stage/app.js) keeps the range and the number together. `rangeNum` finds that number in the track, on the range's parent. Peak fall runs from -1 to 1. Theme, seek style, visualizer color, and output are dark closed selects. `color-scheme: light` on those selects is only so the open list stays readable. Seek direction (`#seekDirSelect`), visualizer style (`#vizStyle`), and color direction (`#vizColorDir`) are pressed buttons. Glass, Mirror, and Snap share a row with their name. Grid is five checkboxes. Icons are the vendored Tabler outline symbols in the sprite at the top of [`webroot/stage/index.html`](webroot/stage/index.html): `refresh`, `copy`, `check`, `grip-vertical`, `eye`, `eye-off`, `trash`, `plus`. Buttons use `<use href="#…">`.

The composer in `C:\Users\Mikael\src\hesh-ups\cmd\hesh-ups\web\composer\` is the reference for the control, not the page. In `app.js` and `#inspector` in `style.css`:

- `sliderRow` / `sliderPct`: one track, fill is `--p` from min to max, the typed number and unit sit on the track, the range covers the track and is not drawn (`opacity: 0`).
- `.prop-track.menu select`: the closed select matches that track (`appearance: none`, dark type, a chevron). `:focus-within` lights the border.
- `choiceRow`: a short set is pressed buttons (`aria-pressed`), not a select.
- `checkRow`: the name and the checkbox share one row.
- `icon()` is a Tabler outline glyph with `aria-hidden`. Reset is `insp-reset` plus that glyph.

**Stage controls learn that. The canvas, the layers, and the top bar stay Overlay Stage.**

- Each of those six sliders is one track. The fill is the fraction from min to max, including Peak fall below 0. The number sits on the track. Dragging the track moves the value. Typing the number does too. Reset stays the `refresh` glyph beside the control.
- Reuse `pairRange`. `rangeNum` must still find the number after the markup changes. A parent-only lookup leaves the number stuck.
- Seek direction, visualizer style, and color direction become a `choiceRow`: one pressed button, `aria-pressed`. Theme, seek style, visualizer color, and output stay selects. Their closed face matches the track. The open list must stay readable. The light-scheme comment in [`webroot/stage/style.css`](webroot/stage/style.css) is why it is light today.
- Glass, Mirror, and Snap sit on the same row as their name. Grid stays five checks. A focused track shows a border. A focused icon button stays visible. Do not drop the outline and leave nothing.
- New glyphs are Tabler outline symbols in that same stage sprite, drawn with `<use href="#…">`. Do not copy `icons.svg` or the `tabler-` id prefix from hesh-ups.
- Do not take the composer layout: no inspector, collections, slots, Fire, or OBS attach. No lock button. No color picker. Theme, seek, grid, Snap, canvas size, layers, and the live overlay stay.
- [`docs/md/stage.md`](docs/md/stage.md) still says a range has a typed number beside it. Say the number sits on the track, and that those three short lists are buttons. Bump `/stage/style.css?v=` when the CSS changes.

**Files:** [`webroot/stage/index.html`](webroot/stage/index.html) (sliders, the three short lists, Glass / Mirror / Snap, the sprite). [`webroot/stage/style.css`](webroot/stage/style.css) (track, closed select, choice, check, focus). [`webroot/stage/app.js`](webroot/stage/app.js) (`pairRange`, `rangeNum`, `--p`). [`docs/md/stage.md`](docs/md/stage.md) (the range sentence). Not [`webroot/overlay/`](webroot/overlay/). Not `overlayLayout`. Not [`src/ytplay/audio.rs`](src/ytplay/audio.rs). Not the hesh-ups tree.

**Tests:** `cargo test` warning-clean. No stage JS test file. Live check: drag and type each slider, the fill matches, Peak fall works below 0, reset restores, the three short lists press one button, the long selects still open a readable list, Glass / Mirror / Snap still toggle, `/overlay/` still follows, and the canvas, layers, and top bar are still Overlay Stage.

Rejected. Do not bring these back:

- The native 88px range with `accent-color: #0ff` and a separate number box
- A light closed select when the track is dark
- Copying the composer page
- Copying `icons.svg` or renaming stage symbols with a `tabler-` prefix
- A second icon set, a lock button, or a color picker
- Changing what a control saves

## Oxide theme

Landed. Chip `oxide` sits after Dark. Charcoal, verdigris, rust. The metal sheet is a still vertical charcoal grain: brush almost off, orbs off, sweep off.

Control Panel Look is a chip list. The id is stored in this browser (`localStorage` key `jb2-admin-theme`). Default is `:root`. Named rooms are `[data-theme]` blocks in [`webroot/admin/style.css`](webroot/admin/style.css). The boot list is `known` in [`webroot/admin/index.html`](webroot/admin/index.html). `THEME_IDS` in [`webroot/admin/app.js`](webroot/admin/app.js) drops any other id back to Default. Chip order is Default, Dark, Grove, Siren, Hearth, Harbor, Ember, Wine, Cyber, Cyber Neon. Each chip sets `data-theme` so its two dots are that room's `--cyan` and `--orange`.

The page wash is `--lamp` plus a 155° gradient of `--cyan` at `--wash-a` into `--page-bg` into `--orange` at `--wash-b`. Panels can take `--sheen`, `--coals`, `--stripe`, `--floor`. Titles can take `--title-shadow`. `--scan` is the CRT lines. Those signatures are already used: Grove's floor, Siren's stripe, Hearth's and Wine's lamps, Harbor's sheen, Ember's coals, Cyber's scan and phosphor, Cyber Neon's split title. [`webroot/admin/metal.js`](webroot/admin/metal.js) `paintTheme` gives Default a moving sweep, gives Dark a flat black sheet with brush and orbs at 0 (`quiet`), and gives every other room the same brushed sheet plus two tinted orbs. `wantTicker` runs only for Default.

**Oxide is a new room, directly after Dark. Charcoal, verdigris, and rust. The page stays dark.**

- Id `oxide`, chip label Oxide. Order in the chip list, the docs list, `known`, and nowhere else: Default, Dark, Oxide, Grove, and the rest unchanged. The chip has `data-theme="oxide"` so the dots are verdigris and rust.
- Tokens: `--page-bg: #080908`, `--panel-bg: #101210`, `--field: #060706`, `--row: #0c0e0c`, `--control: #141816`, `--text: #e4e6df`, `--muted: #868b84`, `--ink: #050605`, `--cyan: #7dbea8`, `--orange: #c46a3c`. Border is verdigris at low alpha. `--wash-a: 5%`, `--wash-b: 3%`, so the corners barely tint and the middle stays near-black. `--sheen` is a short top glint of verdigris. Panels are that solid color plus the glint. The shared accent mix is what turned the room olive. No scan, stripe, lamp, coals, floor, or title glow.
- `paintTheme` treats `oxide` as its own sheet: a still vertical charcoal grain, brush almost off, orbs off, sweep off. Reduced motion still stops the ticker. A missing WebGL context keeps the CSS wash.
- [`docs/md/admin.md`](docs/md/admin.md) lists Oxide after Dark and describes the patina room in one sentence. Bump `style.css?v=` when the CSS changes. Do not change `[data-theme="dark"]` or any other room. Not an overlay or Stage theme.

**Files:** [`webroot/admin/style.css`](webroot/admin/style.css) (`[data-theme="oxide"]`, after the Dark block). [`webroot/admin/index.html`](webroot/admin/index.html) (`known`, the chip after Dark). [`webroot/admin/app.js`](webroot/admin/app.js) (`THEME_IDS`). [`webroot/admin/metal.js`](webroot/admin/metal.js) (`paintTheme`). [`docs/md/admin.md`](docs/md/admin.md) (the Look list). Not [`webroot/overlay/`](webroot/overlay/). Not [`webroot/stage/`](webroot/stage/). Not [`src/ytplay/audio.rs`](src/ytplay/audio.rs).

**Tests:** `cargo test` warning-clean. No admin JS test file. Live check: Oxide is the chip after Dark, the room stays dark, main controls are verdigris and the second action is rust, the metal sheet is still grain without the moving highlight, reload keeps Oxide, and Default, Dark, and Grove look as they did.

Rejected. Do not bring these back:

- Recoloring Dark, Grove, Cyber, Harbor, or Ember instead of a new id
- A bright page
- Scanlines, a moving sweep, or the shared two-orb sheet
- An overlay or Stage theme
- A second theme list

## Panel queue mark

Landed.

Control Panel Add and Play now call `submitSongRequest` in [`webroot/admin/app.js`](webroot/admin/app.js), which GETs `/cmd/jb/songrequest` with `input` and, for Play now, `now=1`. That hits `App::song_request` in [`src/server.rs`](src/server.rs). Chat `!sr` calls the same method from [`src/twitch.rs`](src/twitch.rs) with the display name. Streamer.bot calls the same URL and leaves `by` off. `Track::from_ids` is `request` with an empty `requester`, then `.requested_by`. A panel add and a Streamer.bot add with no `by` are the same row today. `queueMark` paints `user` when `requester` is set, `plant` when `role` is `seed`, and nothing otherwise. `buildItem` and `syncQueueMark` draw that glyph. The sprite already has Tabler outline `plant` and `user`. There is no control-panel symbol yet. Tabler outline `layout-dashboard` is the panel (https://tabler.io/icons, `icons/outline/layout-dashboard.svg`).

**A song added from the Control Panel shows the dashboard glyph and no name. Chat still shows the user glyph and the name. Seed still shows the plant. Streamer.bot without `by` stays unmarked.**

- Add and Play now, from the dock or from Search: drag handle, play, `layout-dashboard`, song name. No username.
- Chat (`requester` set) stays the user glyph and the italic name before the song. That wins if a row somehow has both.
- Seed stays the plant glyph and no name.
- Streamer.bot with no `by` stays drag handle, play, song name. No glyph.
- `submitSongRequest` is the only caller that marks the add as the panel. `App::song_request` stores that on `Track`. `queue_items` sends it as its own field. `export_queue` saves it and `restore_queue` reads it back. Do not put it in `Track.kind`, live `kind`, `role`, or `requester`.
- Vendor that one outline symbol into the admin sprite, same shape as `plant` and `user` (one `<symbol id="layout-dashboard">`, path data, `viewBox="0 0 24 24"`). `icon()` draws it. `queueMark`, `queueMarkMarkup`, and `syncQueueMark` all know it. Bump `app.js?v=` when the script changes. Bump `style.css?v=` only if the CSS changes. Reuse `.queue-mark`. No new username style.
- When this lands, locked behavior 2, [`docs/md/requests.md`](docs/md/requests.md), and [`docs/md/admin.md`](docs/md/admin.md) stop saying Add / Play now show the song only. The overlay third line stays `requested by Name`. Chat announce stays ` (requested by Name)`.

**Files:** [`webroot/admin/app.js`](webroot/admin/app.js) (`submitSongRequest`, `queueMark`, `buildItem`, `syncQueueMark`). [`webroot/admin/index.html`](webroot/admin/index.html) (the `layout-dashboard` symbol, the `app.js?v=` query). [`src/server.rs`](src/server.rs) (`song_request`). [`src/ytplay/mod.rs`](src/ytplay/mod.rs) (`Track`, `queue_items`, `export_queue`, `restore_queue`). [`docs/md/requests.md`](docs/md/requests.md) and [`docs/md/admin.md`](docs/md/admin.md) (the Add / Play now sentence). Locked behavior 2 in this file when it lands. Not [`src/twitch.rs`](src/twitch.rs). Not [`webroot/overlay/now.js`](webroot/overlay/now.js). Not [`docs/icons.svg`](docs/icons.svg). Not [`src/ytplay/audio.rs`](src/ytplay/audio.rs).

**Tests:** `cargo test` warning-clean. Extend `queue_kinds_follow_index_not_row_role` in [`src/ytplay/mod.rs`](src/ytplay/mod.rs): a panel row keeps position `kind` and `role` `request`, `requester` stays empty, and the panel field is set. A row with `requester` does not set it. An `as_seed()` row does not set it. No admin JS test file. Live check: Queue page, Add and Play now show the dashboard glyph and no name, a chat request still has the user glyph and an italic name, a seed row still has the plant, and the overlay third line is unchanged.

Rejected. Do not bring these back:

- The `settings` gear, or a symbol id `seed-icon`
- `crown` or a second "higher power" glyph (`layout-dashboard` is the panel)
- A user glyph, or any username, on a panel add
- The plant glyph on a panel add
- Marking Streamer.bot when `by` is omitted
- Putting the panel flag into `Track.kind`, live `kind`, `role`, or `requester`
- The whole Tabler set, or an icon font
- Changing the overlay line or the chat announce

## Free-text search miss

Landed. Live WEB_REMIX search has no Songs shelf, and the artist line is not suffixed ` - Topic`. The song row carries `musicVideoType` `MUSIC_VIDEO_TYPE_ATV`. The top card is often the music video (`OMV`). Checked anonymous, client `1.20250409.01.00`: `beastie boys sabotage` → `B8CD2Rco8cQ`, `never gonna give you up` → `lYBUbBu4W08`, `daft punk get lucky` → `4D7u5KF7SP8`. Official is ATV. A row with no type still uses Song/Single/EP, or a channel ending in ` - Topic`. OMV and uploads wait for `allowVideos` unless that channel suffix is on the row.

This is every free-text request, not one title. `beastie boys sabotage` → video id `B8CD2Rco8cQ` (public oEmbed: title `Sabotage`, author `Beastie Boys - Topic`) is the live proof. Do not hardcode that id or that title.

`GET /cmd/jb/songrequest` is `App::song_request`. Chat `!sr` / `!songrequest`, the dock field, and a Spotify link (oEmbed title, then the same search) all call `Hub::search` → `Innertube::search` (`SEARCH_URL` on `music.youtube.com`, WEB_REMIX) → `lookup_from_search_payload` → `find_best_search_result`. A pasted watch URL or video id does not. A Search page row the operator clicked sends that `videoId` and does not. `allowVideos` off is the default.

`find_best_search_result` keeps the first 40 rows from `collect_search_results`. `best_scored` keeps a row only when `QueueEntrySummary.official` is set. That flag is `catalog_audio` in [`src/ytm/parse.rs`](src/ytm/parse.rs): `MUSIC_VIDEO_TYPE_ATV` on the row's own watch endpoint (title run, play button, or `onTap`; not `menu`, `buttons`, or `contents`). A music video (`OMV`) or upload (`UGC`) stays unofficial unless the channel ends with ` - Topic`. When the row has no type, Song/Single/EP or that suffix still counts. `query_relevance_score` still requires every significant query word as a whole word, and extra words lower the rank. `atv_wins_when_byline_says_video` is the live shape: an OMV card and a fan upload first, then an ATV row whose byline says Video.

**Free-text queues the official catalog track. The reply is the added-to-queue line, not the miss.**

**Files:** [`src/ytm/parse.rs`](src/ytm/parse.rs) (`catalog_audio`, `find_best_search_result`). Not [`src/ytplay/audio.rs`](src/ytplay/audio.rs). Not a second search.

**Tests:** `cargo test` warning-clean. `atv_wins_when_byline_says_video`, `card_type_ignores_nested_upload`, `timed_catalog_song_beats_shorter_cover`, and `official_song_wins_unless_videos_are_allowed`.

Rejected. Do not bring these back:

- Hardcoding `B8CD2Rco8cQ` or the Sabotage title
- Turning `allowVideos` on so a fan upload counts as the song
- Treating a Topic track as a regular video because the byline says Video
- Keeping `official_song_byline` (`song` / `single` / `ep`) as the definition of an official song
- Treating the hand-built Sabotage / Beastie Boys fixture as a live pass
- A songs-filter `params` string, or a second search on `youtube.com`
- Searching again when the first payload already has the official row
- The watch-URL branch, or `internalMusicOnly`, as this fix
- Taking the first row in walk order

## Ascii fold for song search

Landed. `normalize_match_text` folds with compatibility decomposition, drops combining marks, then `ß` `æ` `ø` `ł` `ð` `þ`. Uppercase from that decomposition is lowercased and decomposed again. A roman numeral stays its own word. A soft hyphen stays inside the word.

Free-text match is `query_relevance_score` in [`src/ytm/parse.rs`](src/ytm/parse.rs). It runs `normalize_match_text` on the query and on the title plus artist. Before the fold, that function kept ASCII letters and digits and turned every other character into a gap. A letter people type as plain ASCII was split or dropped. `många` became the words `m` and `nga`. `är` became `r`, and `significant_query_tokens` dropped a word shorter than 2 characters. The same gap hit `é`, `ñ`, `ü`, `ç`, `ß`, and the rest. A shorthand query kept the plain word (`manga`, `ar`, `cafe`). That word was not in the wrecked title, so `!sr lok hur manga grisar ar vi nu` replied `no close enough match on YouTube Music for "lok hur manga grisar ar vi nu"`. The same request with `många` and `är` queued `LOK - Hur många grisar är vi nu`, because both sides lost the same letters. After the fold, both lines queue that song. Chat `!sr`, the dock field, and a Spotify title all use this scorer. The Swedish line is the live proof, not the set of letters. A doubled `!sr !sr …` is a different miss: the second `!sr` stays in the query. Do not fold that here.

**A letter with a plain ASCII spelling matches that spelling. `lok hur manga grisar ar vi nu` matches `Hur många grisar är vi nu` / `LOK`. The whole-word rule stays.**

- Fold in `normalize_match_text`, before the ASCII keep, so the query, the title, and the artist fold together. The pattern is the letter, not three Swedish marks. A base letter plus a mark becomes the base (`é` `è` `ê` `ë` → `e`, `ñ` → `n`, `ü` → `u`, `ç` → `c`, `å` `ä` → `a`, `ö` → `o`). A letter whose ASCII spelling is more than one letter becomes that spelling (`ß` → `ss`, `æ` → `ae`). A letter that does not decompose still folds to the ASCII people type (`ø` → `o`, `ł` → `l`, `ð` → `d`, `þ` → `th`). Do this with Unicode compatibility decomposition, then drop combining marks, then that leftover map. Not a table of `å`, `ä`, and `ö`.
- Reuse `query_relevance_score`. One search. A word still has to be a whole word. `boy` does not match `boyfriend`.

**Files:** [`src/ytm/parse.rs`](src/ytm/parse.rs) (`normalize_match_text`). A decomposition crate is in bounds. Not [`src/ytplay/audio.rs`](src/ytplay/audio.rs). Not [`src/twitch.rs`](src/twitch.rs).

**Tests:** `cargo test` warning-clean. Add the assertions beside `query_requires_every_significant_token_as_whole_word` in [`src/ytm/parse.rs`](src/ytm/parse.rs). `lok hur manga grisar ar vi nu` scores against title `Hur många grisar är vi nu` and artist `LOK`. A non-Swedish mark scores too: `cafe` against title `Café`. The `boy` / `boyfriend` check in that test still passes. Three letters and a green Swedish line is not done.

Rejected. Do not bring these back:

- A map of only `å`, `ä`, and `ö`
- A second search, or a fuzzy / edit-distance match
- Deleting the mark and leaving a gap, which is what the function did before this fold
- Folding a doubled `!sr` out of the query
- Dropping the whole-word rule

## Clear queue paint

Landed. `DELETE /api/v1/queue` holds `queue_lock`, clears, and returns the stamped empty snapshot. A publisher that copied the old rows sends the list again after that publish. `handleClearQueue` passes that body to `applyAdminQueue` before the `Queue cleared` toast. A body with no `rev` waits for `refreshQueueFromProxy` before the toast. A closed stream still refreshes now playing. `clear_queue_publishes_an_empty_list` covers the empty event.

`#clearQueueButton` on the Queue page (`webroot/admin/index.html`) calls `handleClearQueue` in [`webroot/admin/app.js`](webroot/admin/app.js). The confirm is `Stop playback and clear the queue?`. The click `DELETE`s `/cmd/ytmd/queue/delete`, which [`src/ytm/mod.rs`](src/ytm/mod.rs) `route_for_path` turns into `DELETE /api/v1/queue`. [`src/ytplay/mod.rs`](src/ytplay/mod.rs) `Hub::clear_queue` clears the list, drops the current index, stops playback, emits `song`, and `changed`. The queue listener saves the sqlite `queue` snapshot and calls `emit_queue`. Success feedback is `Queue cleared`.

**After Clear is confirmed, the queue list goes empty on the open page. No reload.**

- The count goes to 0 and the list shows `Queue is empty.` Playback stays stopped. `clear_queue` already does that.
- Reuse `applyAdminQueue` and the `queue` event other edits already use. The closed-stream `refreshQueueFromProxy` is only the fallback a reload uses. An open stream must not leave the old rows up.
- The `app.js` query on [`webroot/admin/index.html`](webroot/admin/index.html) is `?v=20261217g`.

**Files:** [`webroot/admin/app.js`](webroot/admin/app.js) (`handleClearQueue`, `applyAdminQueue`, `renderQueue`). [`src/server.rs`](src/server.rs) (`emit_queue`, the `DELETE /api/v1/queue` arm) only if the empty list is not the event that ships. Not [`src/ytplay/audio.rs`](src/ytplay/audio.rs). Not the seed checkbox `#clearQueueOnRequestCheckbox` (`clearQueueOnRequest`). Not `clearQueueDropTargets` (drag).

**Tests:** `cargo test` warning-clean. `clear_queue_unloads_the_player` in [`src/ytplay/mod.rs`](src/ytplay/mod.rs) already proves the hub empties. No admin JS test file. Live check: Clear, and the list is empty before any reload.

Rejected. Do not bring these back:

- A second queue list, or a timer that polls until the rows disappear
- Changing Clear so it only pauses. It stops and unloads
- Touching [`src/ytplay/audio.rs`](src/ytplay/audio.rs)

## Next search page

Landed 2026-12-17. [`App::typed_search`](src/server.rs) fetches one continuation page when [`needs_another_page`](src/ytm/parse.rs) is true and the page has a next-page token. [`search_decision_pages`](src/ytm/parse.rs) scores each page under its own cap of 40. A video id already on an earlier page is dropped. Two rows with the same id on one page both stay. Trace `step` stays `mixed`.

The token is `nextContinuationData.continuation`, or `continuationCommand.token`. A live WEB_REMIX search on this session did not put either on the YT Music tab. The only `continuation` string was `reloadContinuationData` on the Library tab. Posting that token returned the library shelf, so it is not page 2. No token and a wrong-artist song still queues that song. No token and no song stays `no close enough match on YouTube Music for "…"`. A next-page HTTP or decode error is `next page failed: {error}` and does not queue the page-1 row. Spotify uses that line for this failure.



[`App::typed_search`](src/server.rs) calls [`Hub::search`](src/ytplay/mod.rs) → [`Innertube::search`](src/ytplay/innertube.rs). The first POST is `{ context, query }`. The search body is the homepage Innertube context (`client`, `user`, `request`) plus the fields the Music page adds on send (screen, clock, `musicAppInfo`, `adSignalsInfo`, and on a query `suggestStats` and `inlineSettingStatus`) and its API key. No page yet: `hl=en` and no `gl`. [`search_decision`](src/ytm/parse.rs) walks that payload (`collect_search_rows`, limit 40). A page is about 18 rows, so 40 is not what ends the page. [`is_this_song`](src/ytm/parse.rs) drops a karaoke, tribute, cover, remix, or other junk marker. Those rows are not a song. [`artist_only_prefix`](src/ytm/parse.rs) counts leading query words that sit in the artist and not in the title. A request that never names an artist leaves it at 0. Chat `!sr`, the dock field, and a Spotify link all use `typed_search`. A pasted watch URL does not. A Search page click uses [`App::search`](src/server.rs) and does not. The miss line is `no close enough match on YouTube Music for "…"`. A first-page POST error is `Envelope::fail` with the [`post_json`](src/ytplay/innertube.rs) error.

**One more page, only when the first page has no song or the song is the wrong artist. Then pick once from both.**

- `!sr imagine dragons believer` whose first-page song is "Believer - Imagine Dragons" by Blanks fetches the next page. The request named Imagine Dragons. That name is only in the title, and the artist field is Blanks. If the next page has the Imagine Dragons song, that row is queued. If it does not, Blanks is still queued.
- `!sr barbie girl` that already hits Aqua does not fetch. The request named the title, not an artist past it. `artist_only_prefix` is 0 on that row too. That zero is not a wrong artist.
- A song whose artist field holds the leading name (`artist_only_prefix` > 0) is queued from page 1. No second POST.
- No song means the official pass is empty. A junk row is not a song. An official music video or an upload is not a song, even when its switch is on. The next page still runs. After both pages, `search_decision` applies the two video switches as it does now.
- The next page is the same search URL, with the page API key when the homepage had one, and the same homepage context (`client`, `user`, `request`, `adSignalsInfo`, screen, clock, `musicAppInfo`). No page yet: `hl=en` and no `gl`. The body sends the continuation token from the first response instead of `query`. Read that token from a real search payload. Do not invent the key.
- Parse each page on its own. The 40 cap is per page. Join the rows, drop a repeated video id, then one `search_decision`. A single walk of both pages under one cap of 40 can drop the tail of page 2.
- No token and no song: `no close enough match on YouTube Music for "…"`. No token and a wrong-artist song: queue that song. A next-page HTTP or decode error does not queue the page-1 row. Chat, the dock, and a Spotify link all fail with `next page failed: {error}`, where `{error}` is the `post_json` error. That replaces the Spotify arm's `sound wasn't found on YouTube Music` for this failure. It is not the miss line.
- Trace `step` stays `mixed`. The +15/+5/−20 weights stay.

**Files:** [`src/ytplay/innertube.rs`](src/ytplay/innertube.rs) (`Innertube::search`, `SEARCH_URL`, `post_json`). [`src/ytplay/mod.rs`](src/ytplay/mod.rs) (`Hub::search`). [`src/server.rs`](src/server.rs) (`typed_search`, `song_request`). [`src/ytm/parse.rs`](src/ytm/parse.rs) (`search_decision`, `collect_search_rows`, `is_this_song`, `artist_only_prefix`). When this lands, [`docs/md/requests.md`](docs/md/requests.md) and [`docs/md/internal-player.md`](docs/md/internal-player.md). Not [`src/ytplay/audio.rs`](src/ytplay/audio.rs). Not [`App::search`](src/server.rs). Not the two video switches. Not `internalMusicOnly`.

**Tests:** `cargo test` warning-clean. New tests in [`src/ytm/parse.rs`](src/ytm/parse.rs) beside the `search_decision` tests. A stuffed-title row loses once the catalog artist is in the joined list, and still wins when the joined list has no catalog artist. A title-only hit (Barbie Girl / Aqua) is a finished page. Do not start `hot100_mixed_search_picks_the_chart_artist` unless asked. If it is run, delete `target/hot100-10y-results.jsonl` first, call `C:\Users\Mikael\.cargo\bin\cargo.exe`, and do not pass `--exact`.

Rejected. Do not bring these back:

- A Songs `params` value as the `!sr` search
- Always fetching a second page
- A second POST when page 1 already has the song by the right artist
- Raising the 40 cap instead of reading the next page
- Queuing the page-1 row when the next page request fails
- Changing the score math so a cover beats the catalog song that is on the pages
- Treating a labeled cover, karaoke, or remix as the song
- Touching [`src/ytplay/audio.rs`](src/ytplay/audio.rs)

## Speaker output device

Landed. Settings → Playback → **Output** (`speakerDevice`) chooses the speaker. Empty follows the Windows default, including while a song is playing. A missing named device falls back to that default and playback continues. `GET /api/audio/devices` lists `{ name, default }` for Settings. `audioVisualizer.device` still does not choose the speaker.

[`open_output`](src/ytplay/audio.rs) opens the saved name when it is present, otherwise the Windows default, then any other device if that open fails. A `jb2-speaker` thread reopens when the stream is dead, when Settings changes the name, or when Windows default changes and the saved value is empty. A loaded row keeps its playhead. Two songs on the same device still log `speaker output open` once.

**Tests:** `cargo test` is warning-clean. `first_output_name_follows_want_then_default` covers blank, present, and missing names without opening WASAPI. Live check still owed: default follows Windows, pick another output and hear it there, missing name keeps playing on Windows default, two songs still log `speaker output open` once when the device did not change.

Rejected. Do not bring these back:

- The Overlay Stage Output picker as the speaker choice
- Reusing `audioVisualizer.device` as the speaker device
- WASAPI loopback for the visualizer
- Opening a new output on every track
- Failing play because the named device is missing
- Staying on the old Windows default after Windows changes it, while Settings is still Windows default
- Touching the Range fill in [`src/ytplay/audio.rs`](src/ytplay/audio.rs)

## Share live streams across tabs

Landed 2026-12-21. [`webroot/live.js`](webroot/live.js) is the SharedWorker. Overlay, Overlay Stage, and Control Panel subscribe through it. A missing or dead worker opens the same `EventSource` URLs on the page. `cargo test` is warning-clean, including `overlay_get_works_while_events_sse_is_open`. Live check: Overlay, Overlay Stage, and two Control Panels on `127.0.0.1` opened one `GET /api/events`; showing the visualizer opened one `GET /sse/audio`; a Stage theme change reached Overlay. Meat Bag live check still owed: Edge with Overlay Stage and Overlay open, tray Control Panel loads on `127.0.0.1`; OBS browser source follows a Stage drag; OBS Control Panel dock still updates; Overlay from another PC on the LAN if that path is in use.

Edge allows six HTTP/1.1 connections per host, shared by every tab in that browser. Overlay Stage and Overlay each open three live streams while the visualizer is on: [`bindControls`](webroot/overlay/viz.js) opens `EventSource("/api/events")`, [`openInternalEvents`](webroot/overlay/now.js) opens a second `EventSource("/api/events")`, and [`connectAudio`](webroot/overlay/viz.js) opens `EventSource("/sse/audio")`. Those two windows fill the six. Tray **Control Panel** opens [`serving_url`](src/httpctl.rs) `/admin/` (`http://127.0.0.1:{port}/admin/`) and the tab stays on Loading. `localhost` is a different host pool, so the panel can load there while Stage and Overlay sit on `127.0.0.1`. That split is not the fix. Stay on HTTP/1.1. No HTTPS.

A SharedWorker holds `GET /api/events` and, while the visualizer is on, `GET /sse/audio`, and fans the frames out to Overlay, Overlay Stage, and the Control Panel in that browser. Extra copies of those pages do not open another live HTTP stream. OBS is a separate browser process, so its overlay and Control Panel dock share OBS’s pool, not Edge’s.

**Several of these pages stay open**

- Meat Bag opens Overlay Stage, Overlay, and Control Panel from the tray in Edge. Control Panel loads and paints the queue and now-playing. A second Control Panel, an OBS Custom Browser Dock of the Control Panel, and another Overlay window still load and stay live.
- Overlay in OBS still follows Stage on `event: overlay` in the same session. Song, queue, chat, and the visualizer still update. [`GET /api/internal/now`](docs/md/http.md), `GET /api/overlay`, and `GET /api/queue` stay the connect and reconnect reads. The persisted layout stays the reconnect fallback, not the live path.
- The worker owns the streams. [`bindControls`](webroot/overlay/viz.js), [`openInternalEvents`](webroot/overlay/now.js), and [`startAdminEvents`](webroot/admin/app.js) subscribe through it. `viz.js` still rebroadcasts `overlay`, `audioVisualizer`, and `commands` as `jb2-overlay`, `jb2-viz`, and `jb2-commands`. `now.js` still hears `jb2-commands`. If `SharedWorker` is missing or the worker dies, the page opens the same `EventSource` URLs itself. Overlay must not sit on **NO SIGNAL** because the worker failed.
- `/sse/audio` stays its own stream. [`setEnabled`](webroot/overlay/viz.js) still opens it only while the visualizer is on, and [`disconnectAudio`](webroot/overlay/viz.js) still closes it when the visualizer turns off. Do not mix 60 Hz audio frames into `/api/events`.
- The Control Panel stream stays open in a background tab and in an OBS dock, same as [`docs/md/admin.md`](docs/md/admin.md).
- Server caps stay: [`MAX_SUBSCRIBERS`](src/events.rs) 16 on `/api/events`, [`MAX_LISTENERS`](src/audio.rs) 8 on `/sse/audio`. Sharing streams is what keeps a normal desk under those caps. Do not raise the caps as the fix.

**Files:** a new SharedWorker script under `webroot/`, loaded by [`webroot/overlay/index.html`](webroot/overlay/index.html), [`webroot/stage/index.html`](webroot/stage/index.html), and [`webroot/admin/index.html`](webroot/admin/index.html). [`webroot/overlay/viz.js`](webroot/overlay/viz.js) (`bindControls`, `connectAudio`, `disconnectAudio`, `setEnabled`). [`webroot/overlay/now.js`](webroot/overlay/now.js) (`openInternalEvents`). [`webroot/admin/app.js`](webroot/admin/app.js) (`startAdminEvents`, `stopAdminEvents`). Bump the `?v=` on those script tags. When this lands, [`docs/md/overlay.md`](docs/md/overlay.md), [`docs/md/admin.md`](docs/md/admin.md), and [`docs/md/stage.md`](docs/md/stage.md). Not [`src/httpctl.rs`](src/httpctl.rs) `serving_url`. Not [`src/ytplay/audio.rs`](src/ytplay/audio.rs). Not [`src/server.rs`](src/server.rs) `serve_events` or `serve_audio` unless the worker cannot reuse `GET /api/events` and `GET /sse/audio`. Not `tiny_http`.

**Tests:** `cargo test` warning-clean, including [`overlay_get_works_while_events_sse_is_open`](src/server.rs). This tree has no JS test file. Call `C:\Users\Mikael\.cargo\bin\cargo.exe`. Live check: Edge with Overlay Stage and Overlay open, tray Control Panel loads on `127.0.0.1`; a second Control Panel still loads; OBS browser source follows a Stage drag; OBS Control Panel dock still updates; visualizer still moves while enabled. Also open Overlay from another PC on the LAN if that path is in use.

Rejected. Do not bring these back:

- HTTPS or HTTP/2, including a self-signed certificate
- Pointing every tray link at `localhost`
- A second host or port to split the six connections
- Polling as the live Overlay path
- A leader tab plus `BroadcastChannel` as the share
- WebSocket, including a second listener beside `tiny_http`
- Raising Edge’s six-connection cap
- Closing the stream when the tab is hidden as the fix
- Mixing `/sse/audio` into `/api/events`
- Touching the Range fill in [`src/ytplay/audio.rs`](src/ytplay/audio.rs)
