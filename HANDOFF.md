# Handoff

This file is the project todo. Meat Bag **todo** means add or update items here with enough context for the next Clanker (what, where, why, done-when). Do not create a separate TODO.md.

Spec: [docs/md/internal-player.md](docs/md/internal-player.md). Agents: [AGENTS.md](AGENTS.md). Audio: [`.cursor/rules/internal-speaker.mdc`](.cursor/rules/internal-speaker.mdc). Admin chrome: [`.cursor/rules/admin-panel.mdc`](.cursor/rules/admin-panel.mdc). Clean compile: [`.cursor/rules/clean-build.mdc`](.cursor/rules/clean-build.mdc).

## What's happening

Read this file from the top. Implement the open items one at a time, in the order below. Landed sections stay as history: keep their rejected lists, and do not redo those units.

**Open, in implement order**

1. [Chat command queues per viewer](#chat-command-queues-per-viewer) — decided, not built. One shared FIFO of 32 currently drops the newest command when full, so a raid can starve later viewers. Each viewer gets a wait list of 4, 32 waiting in total, round-robin across viewers, and a dropped command tells that viewer in chat.

**Then Meat Bag live checks.** [Owed live checks](#owed-live-checks) lists every check still owed. Do not treat a landed search note as a picker bug until those search checks run.

**Notes, not work, unless Meat Bag asks:** `GET /api/internal/status` email on the LAN, `GET /api/internal/player-script` on the LAN, default bind `0.0.0.0`. Meat Bag will not implement overlay album art.

Standing rules ([Do not](#do-not), [Speaker](#speaker), [Session](#session), [Locked behavior](#locked-behavior)) sit after the live checks. Landed history is last.

## Open

Implement these in this order, one item at a time.

### Chat command queues per viewer

**Status:** Open. Decided, not built. Next to implement.

Decided. Not built.

Twitch chat commands (`!sr`, `!q`, `!si`, `!jb`, `!when`, `!wrongsong`, `!skip`, and their aliases) run one at a time on the `twitch-cmd` thread. [`cmd_worker`](src/twitch.rs) calls [`wait_job`](src/twitch.rs), which today `pop_front`s one shared [`jobs`](src/twitch.rs) `VecDeque`. [`try_enqueue_cmd`](src/twitch.rs) refuses a new job when `jobs.len() >= MAX_CMD_JOBS` (32). The IRC reader in [`handle_privmsg`](src/twitch.rs) ignores that `false`, so the viewer hears nothing. [`docs/md/twitch.md`](docs/md/twitch.md) says the same: a queue capped at 32; newer ones past that are dropped, so a busy chat cannot stall the connection. The `ponytail:` on `MAX_CMD_JOBS` names the ceiling: one FIFO, drop newest past this; per-user queues if a raid starves others. Meat Bag asked for that upgrade.

A command on cooldown, a duplicate of the same nick/command/args within 1500ms, or chat commands off, still gets no reply. GCD and UCD still count from accept. Caps are checked before the duplicate window and before cooldown stamp, same as the 32 check today, so a dropped command does not start GCD or UCD. Disconnect still clears unstarted jobs ([`disconnect_drops_unstarted_jobs`](src/twitch.rs)). Outbound IRC lines stay on their own 32 cap in [`enqueue_send`](src/twitch.rs). Streamer.bot `GET /cmd/jb/songrequest` and Control Panel Add/Now do not use this wait list.

**Each viewer has a wait list of 4. 32 commands may wait in total. The worker takes the next viewer round-robin. A dropped command tells that viewer.**

- Meat Bag, or a viewer, sends a chat command. It waits on that viewer's list. The worker still runs one command at a time. After a viewer's command runs, the next waiting viewer goes, then the next, and a viewer who still has commands waiting goes to the back of that ready list. One viewer's commands stay in the order that viewer sent them. Alice, Alice, Bob runs Alice, Bob, Alice.
- Viewer key is the display nick, ASCII case-insensitive, same fold as `last_cmd` in [`try_enqueue_cmd`](src/twitch.rs).
- A fifth waiting command from the same viewer is dropped. A 33rd waiting command in total is dropped even if that viewer has fewer than 4. Chat then hears [`fill_chat`](src/config.rs) `cmdBusy`, default `{mention}chat is busy. Try that command again.` Send it with [`enqueue_send`](src/twitch.rs). If outbound is already full, that send may fail; do not raise the outbound 32. `{mention}` is [`chat_mention`](src/config.rs).
- Add `cmdBusy` to [`CHAT_MESSAGE_DEFAULTS`](src/config.rs) and a Chat replies field on Commands in [`webroot/admin/app.js`](webroot/admin/app.js) (`CHAT_REPLY_GROUPS`). Bump the admin `app.js?v=` tag. Missing or blank still fills from the default, same as the other `chatMessages` keys.
- Mod and broadcaster `!skip` waits its round-robin turn like every other command.
- When this lands, rewrite the twitch.md sentence that says one queue capped at 32 in arrival order. Keep one-at-a-time, and name the per-viewer 4, the total 32, round-robin, and the busy line.

**Files:** [`src/twitch.rs`](src/twitch.rs) (`MAX_CMD_JOBS`, `jobs`, `try_enqueue_cmd`, `wait_job`, `handle_privmsg`, `cmd_worker`, the FIFO tests). [`src/config.rs`](src/config.rs) (`CHAT_MESSAGE_DEFAULTS`, `chat_messages_fill_defaults_blank_and_unknown`). [`webroot/admin/app.js`](webroot/admin/app.js) (`CHAT_REPLY_GROUPS`). [`webroot/admin/index.html`](webroot/admin/index.html) (`app.js?v=`). When this lands, [`docs/md/twitch.md`](docs/md/twitch.md). Not [`src/ytplay/audio.rs`](src/ytplay/audio.rs). Not outbound `enqueue_send` except sending `cmdBusy`. Not GCD/UCD defaults. Not Streamer.bot songrequest.

**Tests:** `cargo test` warning-clean. Call `C:\Users\Mikael\.cargo\bin\cargo.exe`. Keep [`cmd_jobs_are_fifo`](src/twitch.rs) for one viewer. Replace [`cmd_queue_drops_newest_at_cap`](src/twitch.rs): one viewer stops at 4 waiting; a second viewer still enqueues while the first has 4; 32 waiting in total still refuses the next. Add a round-robin assertion beside those tests: Alice, Alice, Bob pops Alice, Bob, Alice. `chat_messages_fill_defaults_blank_and_unknown` still matches `CHAT_MESSAGE_DEFAULTS.len()`, and `cmdBusy` fills when missing. This tree has no JS test file. Live check: one viewer sends more than 4 commands while they are still waiting, chat hears the busy line, and another viewer's `!sr` still runs.

Rejected. Do not bring these back:

- One shared FIFO that drops the newest command past 32, with no chat reply
- Dropping the oldest waiting command
- Raising 32 and keeping one shared list
- A per-viewer list with no total cap
- Letting `!skip` jump the wait list
- Changing the outbound IRC 32
- Touching the Range fill in [`src/ytplay/audio.rs`](src/ytplay/audio.rs)


## Owed live checks

These are Meat Bag checks. Do not treat them as picker bugs until they run.

- Restart, both video switches off, `!sr Ed Sheeran Barcelona` queues `RCu_OEquSEk` from the row that shows a play count. The bare `Song • Ed Sheeran • 3:12` card means the POST is still the four-field client. See **Search like the Music page**.
- Restart, then `!sr barbie girl` queues Aqua `za3gK5IqW1w`. See **Mixed search, then mark catalog**.
- Speaker output device: default follows Windows, pick another output and hear it there, missing name keeps playing on Windows default, two songs still log `speaker output open` once when the device did not change.
- SharedWorker: Edge with Overlay Stage and Overlay open, tray Control Panel loads on `127.0.0.1`; OBS browser source follows a Stage drag; OBS Control Panel dock still updates; Overlay from another PC on the LAN if that path is in use. See **Share live streams across tabs**.
- Chat stack: caps, `!wrongsong`, `!when`, mod `!skip`, announce, and a restart that keeps the queue paused. See **Locked behavior**.

**Done when:** Meat Bag has run those checks, or a later item records the miss.

### Also still owed

These checks are still owed on the landed items. Run them with the list above.

**Search**

- A known Music id still resolves, and a UGC id Music cannot play is still the bad-video line. See **Music-id lookup searches twice**.

**Queue and seed**

- Seed → Shuffle on a saved playlist: queue order is not the YouTube order, a second Shuffle changes it again, Add on another playlist is still YouTube order, and the current song does not jump. See **Seed Shuffle add**.
- A private or liked list, and a playlist longer than one browse page. See **Seed browse is unsigned and first page only**.

**Play and session**

- Play signed-in High, Remove login, Next. See **Remove login leaves prepared streams**.
- Install the Runtime after a failed boot, or recover High unwrap after a cipher crash, without Restart. See **Restart the hidden sig WebView**.
- Missing WebView2 runtime, on a PC without the Runtime. See **Missing WebView2 runtime**.

**Overlay and live streams**

- Overlay with the worker dead still paints song and layout, and that page opens one `/api/events`. See **SharedWorker fallback opens two event streams**.
- Stage already open, Overlay opened after a layout PUT, panel in that place before the next drag. See **Worker does not replay overlay to a late tab**.
- OBS hide/show of the browser source. See **pagehide sleeps every live sub**.
- OBS Overlay picks up the current `app.js`. See **Overlay app.js cache stamp**.
- Pause, and the overlay bar stays still. See **Overlay playhead rAF never rests**.

**Control Panel**

- Focus the Control Panel with the event stream open, and the request log does not grow a song GET. See **Control Panel focus always GETs now-playing**.
- Click the seek bar, drag and release, cancel a drag. See **Seek lostpointercapture always cancels**.
- A screen reader is not reading the clock every tick. See **Dock live region and chat rebuild**.

## Standing

Rules that stay true while the open items are built.

### Now

Internal speaker live-checked **2026-12-05**: play, overlay, `!sr`, dock seek/volume. Catalog/search walkers in [`src/ytm/`](src/ytm/). `/cmd/ytmd/*` and `/cmd/jb/*` are player routes on 42420.

Control Panel: page heads, Settings groups, in-app `<dialog>`, bottom bar is Music / Twitch / Jukeboks (narrow: group menus; wide: all page tabs, outline around groups; hashes unchanged). Lasting rules in [`.cursor/rules/admin-panel.mdc`](.cursor/rules/admin-panel.mdc).

`just screenshots` ([`scripts/docs-shots.ps1`](scripts/docs-shots.ps1)) starts JB2 on port `42420` with `dev/jb2.sqlite` and `-quiet`. It does not open a second port or a temp database. If `42420` is taken, the shoot does not start. `-quiet` skips Open on start pages and the tray toast for that launch only ([`src/tray.rs`](src/tray.rs)).

`cargo build` / `just build` / `cargo test` stay warning-clean.


### Do not

Live audio is the play check. Unit tests passing is not.

2026-12-05: seek-bar “robustness” set `want` on decoder `SeekFrom::End`, restarted googlevideo Range at EOF, 403, no music. Restore [`src/ytplay/audio.rs`](src/ytplay/audio.rs) from the last commit that actually played. Do not stack seek-coalesce / fill-loop rewrites on a working stream. Full list: [`.cursor/rules/internal-speaker.mdc`](.cursor/rules/internal-speaker.mdc).


### Speaker

Extract + rodio: InnerTube `player` → audio URL → optional `s`/`n` unwrap in a **hidden** 1×1 WebView2 → rodio (AAC in MP4 only). No YouTube UI. Viz copies the decoded playback samples.

Cipher view is not the login window. Login is a **visible** WebView2. Cookies: `youtube.cookies` beside sqlite. WEB posts send SAPISIDHASH + Origin. Play prefers plaintext AAC (IOS_PRODUCER / ANDROID_VR / ANDROID / VISIONOS), WEB_REMIX last. No preflight GET. googlevideo always sends Range.

`GET /api/internal/status` is session + Music-only + current AAC itag/bitrate. Overlay/admin take SSE `event: song` + `/api/internal/now`. Unsigned play is itag 140. Signed-in High is supposed to be WEB_REMIX itag 141 after `sig` / `n` unwrap. WEB googlevideo opens with the minted `pot`; the same URL with no `pot` is the fallback if that token is rejected. That 141 path played on 2026-12-06 (JPEGMAFIA — BALD! `QpZ-ldyJr-s`, and 1539 N. Calvert). On 2026-12-14 the n-helper constructor was `g.Xo`, not `g.op`, so the cipher page dropped 141 until `playerHooks` stopped pinning the name. See **Itag 141 (fixed 2026-12-14)** above.


### Session

Unsigned InnerTube works with no cookie file. Age-gated / `LOGIN_REQUIRED` need Login.

1. **Login** (`POST /api/internal/login`) opens a visible WebView2 on `https://www.youtube.com/channel_switcher`. Operator picks the **channel that should play music**. After SAPISID, the window loads YouTube Music, then they close it.
2. Poll cookies until `SAPISID` / `__Secure-3PAPISID`. Write Netscape `youtube.cookies`. Never git. Never `public_json`.
3. **Remove login** deletes the file, clears the in-memory header, and flags the next login window to `DeleteAllCookies`.


### Known gaps (speaker)

- Hidden sig WebView2 needs the WebView2 Runtime. Ciphered 141-class AAC fails until that helper is up; plaintext AAC can still play. The operator notice is **Missing WebView2 runtime**.
- rodio/symphonia: AAC in MP4 only. Opus/WebM skipped on purpose.
- Like, dislike, shuffle, repeat, and fullscreen are out of scope. See [AGENTS.md](AGENTS.md).


### Files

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


## Landed

History. Each unit already shipped. Keep the rejected lists. A live check still owed on one of these is also listed under [Owed live checks](#owed-live-checks).

### Search

#### Search like the Music page

**Status:** Landed. Live check still owed. Do not redo this unit.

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


#### Logged-in Music search

**Status:** Landed. Live check still owed. Do not redo this unit.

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


#### Mixed search, then mark catalog

**Status:** Landed. Live check still owed. Do not redo this unit.

Landed 2026-12-17. [`App::typed_search`](src/server.rs) posts one mixed search ([`Hub::search`](src/ytplay/mod.rs), no Songs `params`). [`search_decision`](src/ytm/parse.rs) marks catalog rows on that page. Trace `step` is `mixed`. Search posts the homepage Innertube context (`client`, `user`, `request`) plus the fields the Music page adds on send (screen, clock, `musicAppInfo`, `adSignalsInfo`, and on a query `suggestStats` and `inlineSettingStatus`) and its API key. No homepage yet: `hl=en` and no `gl`. The player context still sends `gl=US`. `hot100_mixed_search_picks_the_chart_artist` is ignored. It calls `typed_search` with `dev/jb2.sqlite`, the same session as `just run`. Songs are [`tests/hot100-monthly.jsonl`](tests/hot100-monthly.jsonl): one Hot 100 a month, January 2017 through December 2026, read from `https://www.billboard.com/charts/hot-100/YYYY-MM-DD/`. Each month is the last Saturday, except December 2026, which is 2026-12-19 because 2026-12-26 was not published. Duplicate headliner and title rows are removed, and the earliest chart date is kept: 3,870 songs. Where the rows came from, and that this run stays out of `cargo test`, is [`tests/hot100-monthly.md`](tests/hot100-monthly.md). Full run 2026-12-17, both video switches off, 3,870 songs in 2549 seconds: 1492 passed (38.6%), 104 wrong artist, 2274 no catalog song, 0 search failed. By year, passed out of that year's songs: 2017 132/407, 2018 134/385, 2019 126/341, 2020 149/383, 2021 154/403, 2022 172/413, 2023 155/386, 2024 154/406, 2025 143/363, 2026 173/383. The song pass is ATV plus OFFICIAL_SOURCE_MUSIC. An official video was not counted, because that switch was off. A cover whose title contains the artist can still win, such as Believer by Blanks. Run it with `--ignored` when the picker changes. 2026-12-17 run on that session, all 1,200, before the tighter gate: 732 passed, 468 missed, in 613 seconds. A karaoke, tribute, cover, remix, or other stand-in cannot win now, so a stand-in with a length no longer throws out the real song. A parenthetical subtitle on the catalog title, such as a soundtrack credit, is still that song. Words that are the title itself still have to be in the query, so `never gonna` is not Never Gonna Give You Up. Among rows still in the running, a shown play count ranks higher. A row with a length beats a counted row that has none. 238 misses queued a different row (karaoke, tribute, remix). 230 returned no catalog song. By month: Jan 50, Feb 54, Mar 39, Apr 40, May 44, Jun 43, Jul 42, Aug 40, Sep 39, Oct 27, Nov 24, Dec 26. A pass is a catalog row whose artist contains every significant word of the headliner. The misses are karaoke and covers that the catalog mark accepted (Sing2Guitar, karaoke SESH, Vox Freaks, Glee, Straight No Chaser, and the same shape), or no catalog row (Sue Me, Painted You Pretty, Ahi, Classic, I'm Spent, Anytime Soon, Okayyy, Thin Ice, Medicine, Mr. Do Something, Merry Christmas, 2 Much $, Dai Dai). A finished run prints the year summary and exits 0. Misses stay in the results file. Each row is appended to `target/hot100-10y-results.jsonl`, and a row already in that file is not searched again. The +15/+5/−20 weights were not changed. Live check still owed: restart, then `!sr barbie girl` queues Aqua `za3gK5IqW1w`.

**Do not bring back:**

- A Songs `params` value as the `!sr` search, including “update the chip to today’s value”
- A second search when the first page already has the song by the right artist. One next page when it has no song, or the song is the wrong artist, is **Next search page**
- Picking the first row with no score
- Changing the score math so a cover beats the catalog song that is on the page
- Treating `gl=US` as the page the operator is looking at
- Stripping the Music homepage's country off the search client


#### Two video toggles

Landed 2026-12-17. Two Playback checkboxes replace `allowVideos`. Both default off. **Allow official music video** (`allowOfficialVideo`) may pick an `OMV` row only when no song matched. **Allow regular YouTube video** (`allowUserVideo`) may pick a `UGC` row only when no song and no official music video matched. Podcasts stay out of both. A saved `allowVideos: true` with neither new key turns both on and is written back without the old field.

The song pass is `MUSIC_VIDEO_TYPE_ATV` plus `MUSIC_VIDEO_TYPE_OFFICIAL_SOURCE_MUSIC`. Shape of You by Ed Sheeran came back as `OFFICIAL_SOURCE_MUSIC` and was skipped. That type is the recording, not a video toggle. A row with no type still counts on Song/Single/EP, or a channel ending in ` - Topic`.

**YouTube Music only** (`internalMusicOnly`) stays the pasted watch-URL check. Do not reuse it as either search switch. A regular upload that [`lookup_internal_music_id`](src/server.rs) cannot resolve is `bad video: not playable on YouTube Music` and is not queued. An official music video does not take that extra hop.

**Files:** [`src/ytm/parse.rs`](src/ytm/parse.rs) `catalog_audio` and `search_decision`. [`src/config.rs`](src/config.rs) the two fields, `apply_patch`, and the bare-config test. [`src/server.rs`](src/server.rs) `typed_search`. [`webroot/admin/index.html`](webroot/admin/index.html) and [`webroot/admin/app.js`](webroot/admin/app.js), replacing `allowVideos`. Docs: [`docs/md/youtube.md`](docs/md/youtube.md), [`docs/md/http.md`](docs/md/http.md), [`docs/md/internal-player.md`](docs/md/internal-player.md). Not [`src/ytplay/audio.rs`](src/ytplay/audio.rs).

**Checked:** `cargo test` is warning-clean. With both switches off, an OMV-only page and a UGC-only page miss. Official-video on, the OMV wins and the upload does not. Regular-video on and official-video off, the upload wins only when no song and no OMV matched. A UGC id that [`lookup_internal_music_id`](src/server.rs) cannot resolve is the bad-video line and is not queued. A pasted URL still follows `internalMusicOnly`. Karaoke and cover rows still cannot beat the song.


### Audit 2026-12-21

**Status:** Items 1–38 landed. Item 39 is Owed live checks, still open. The original paragraph below is the audit's starting note.

Whole-app check. These items are the todo. Do not treat them as landed. Existing search items above stay. **Missing WebView2 runtime** is moved here from later in this file. Live audio is still the play check. Do not touch [`src/ytplay/audio.rs`](src/ytplay/audio.rs) Range fill.

Fix order:

1. [GET mutations skip Origin](#get-mutations-skip-origin) (landed)
2. [Missing WebView2 runtime](#missing-webview2-runtime) (landed)
3. [Remove login leaves prepared streams](#remove-login-leaves-prepared-streams) (landed)
4. [Junk words reject real titles](#junk-words-reject-real-titles) (landed)
5. [Seed enqueue skips banned video ids](#seed-enqueue-skips-banned-video-ids) (landed)
6. [HTTP skip delete move skip queue_lock](#http-skip-delete-move-skip-queue_lock) (landed)
7. [maxDuration skipped when the row has no length](#maxduration-skipped-when-the-row-has-no-length) (landed)
8. [Continuation token is untyped](#continuation-token-is-untyped) (landed)
9. [Seed browse is unsigned and first page only](#seed-browse-is-unsigned-and-first-page-only) (landed)
10. [Login poll rewrites cookies](#login-poll-rewrites-cookies) (landed)
11. [Cipher logs can print job payloads](#cipher-logs-can-print-job-payloads) (landed)
12. [Prepare wait is shorter than unwrap](#prepare-wait-is-shorter-than-unwrap) (landed)
13. [High preload can install a warm 140](#high-preload-can-install-a-warm-140) (landed)
14. [SharedWorker fallback opens two event streams](#sharedworker-fallback-opens-two-event-streams) (landed)
15. [Worker does not replay overlay to a late tab](#worker-does-not-replay-overlay-to-a-late-tab) (landed)
16. [pagehide sleeps every live sub](#pagehide-sleeps-every-live-sub) (landed)
17. [Config import does not apply audio quality](#config-import-does-not-apply-audio-quality) (landed)
18. [Control Panel focus always GETs now-playing](#control-panel-focus-always-gets-now-playing) (landed)
19. [Seek lostpointercapture always cancels](#seek-lostpointercapture-always-cancels) (landed)
20. [SSE mailboxes are unbounded](#sse-mailboxes-are-unbounded) (landed)
21. [Restart the hidden sig WebView](#restart-the-hidden-sig-webview) (landed)
22. [Prepare miss never retries that neighbor](#prepare-miss-never-retries-that-neighbor) (landed)
23. [Music-id lookup searches twice](#music-id-lookup-searches-twice) (landed)
24. [Nested video id walk](#nested-video-id-walk) (landed)
25. [Blacklist substring and empty refill](#blacklist-substring-and-empty-refill) (landed)
26. [Skip staff is badges only](#skip-staff-is-badges-only) (landed)
27. [LAN Overlay URL](#lan-overlay-url) (landed)
28. [HTTP and Twitch doc gaps](#http-and-twitch-doc-gaps) (landed)
29. [Bind error and listen log](#bind-error-and-listen-log) (landed)
30. [Handler thread cap](#handler-thread-cap) (landed)
31. [Overlay app.js cache stamp](#overlay-appjs-cache-stamp) (landed)
32. [Dock live region and chat rebuild](#dock-live-region-and-chat-rebuild) (landed)
33. [Overlay reduced motion](#overlay-reduced-motion) (landed)
34. [Search thumb inline onerror](#search-thumb-inline-onerror) (landed)
35. [Search combobox a11y](#search-combobox-a11y) (landed)
36. [Overlay playhead rAF never rests](#overlay-playhead-raf-never-rests) (landed)
37. [cargo test workflow](#cargo-test-workflow) (landed)
38. [Dead leftovers](#dead-leftovers) (landed)
39. [Owed live checks](#owed-live-checks)

Notes, not work, unless Meat Bag asks: `GET /api/internal/status` email on the LAN, `GET /api/internal/player-script` on the LAN, default bind `0.0.0.0`. Meat Bag will not implement overlay album art.



#### GET mutations skip Origin

**Status:** Landed 2026-12-21.

Landed 2026-12-21. [`App::handle`](src/server.rs) treats a mutating GET as a write. When `Origin` is present it must match `Host`. A mutating GET with `Sec-Fetch-Site: cross-site` is 403 even with no `Origin`. Streamer.bot GET with no Origin still runs. Read-only GETs stay open. [`docs/md/http.md`](docs/md/http.md) names the GET rule.

**Checked:** `mutating_get_blocks_cross_site` and `cargo test` warning-clean.


#### Missing WebView2 runtime

**Status:** Landed 2026-12-21. Live check still owed.

Landed 2026-12-21. A missing Runtime writes `webviewRuntime` on `GET /api/internal/status`. The YouTube tab paints that sentence on `#youtubeFormFeedback`. Login waits for the environment and does not claim the window opened. `lastError` stays the play line. Play at Normal is unchanged. The installer is unchanged.

**Checked:** `missing_runtime_is_the_env_file_miss` and `cargo test` warning-clean. Live check still owed on a PC without the Runtime.

Rejected. Do not bring these back:

- Blocking the MSI, or chaining Microsoft's Evergreen bootstrapper
- A startup `confirmInApp` on every launch
- Treating a `sig.html` load error as a missing runtime
- Putting the sentence in `lastError` or on `#youtubePlayError`
- Changing the AAC walk or [`src/ytplay/audio.rs`](src/ytplay/audio.rs)


#### Remove login leaves prepared streams

**Status:** Landed 2026-12-21. Live check still owed.

Landed 2026-12-21. [`POST /api/internal/logout`](src/server.rs) calls [`Hub::drop_prepare`](src/ytplay/mod.rs), which drops the ready neighbor and kicks prepare again when a row is loaded. The next skip does not install the old signed-in stream. Range fill is unchanged.

**Checked:** `invalidate_prepare_drops_the_ready_row`, `drop_prepare_clears_the_ready_neighbor`, and `cargo test` warning-clean. Live check still owed: play signed-in High, Remove login, Next.

Rejected. Do not bring these back:

- Rewriting Range fill to "drop the cookie mid-stream"
- Merging the hidden cipher WebView with the login window
- Touching [`src/ytplay/audio.rs`](src/ytplay/audio.rs) except if a public prepare drop has to live on `Hub`


#### Junk words reject real titles

**Status:** Landed 2026-12-21.

Landed 2026-12-21. [`is_this_song`](src/ytm/parse.rs) ignores a junk phrase when every word of it is already in the query. `cover me` keeps *Cover Me*. A karaoke SESH row still loses. Score weights are unchanged.

**Checked:** `cover_me_keeps_the_real_title`, `karaoke_does_not_beat_the_song`, and `cargo test` warning-clean.

Rejected. Do not bring these back:

- Dropping the junk-word gate entirely
- Changing the score weights
- A Songs `params` search
- Touching [`src/ytplay/audio.rs`](src/ytplay/audio.rs)


#### Seed enqueue skips banned video ids

**Status:** Landed 2026-12-21.

Landed 2026-12-21. [`enqueue_seed_tracks`](src/server.rs) skips a seed row when [`policy::video_banned`](src/policy.rs) is true, and counts it with the other skipped rows. An unbanned seed track still lands.

**Checked:** `seed_skips_a_banned_video_id` and `cargo test` warning-clean.

Rejected. Do not bring these back:

- Reusing the substring blacklist as the video-id ban
- Touching [`src/ytplay/audio.rs`](src/ytplay/audio.rs)


#### HTTP skip delete move skip queue_lock

**Status:** Landed 2026-12-21.

Landed 2026-12-21. Dock Next, `/api/v1/next` and `previous`, queue delete, play-from-row, and drag hold [`queue_lock`](src/server.rs) the same way Clear and chat skip do. A concurrent `GET /api/queue` cannot republish the old list with a newer `rev`.

**Checked:** `clear_queue_publishes_an_empty_list`, `queue_read_keeps_the_list_after_skip_delete_move`, and `cargo test` warning-clean.

Rejected. Do not bring these back:

- Splitting `queue_lock` without a new race story
- Dropping the sqlite queue save
- Touching [`src/ytplay/audio.rs`](src/ytplay/audio.rs)


#### maxDuration skipped when the row has no length

**Status:** Landed 2026-12-21.

Landed 2026-12-21. [`song_request`](src/server.rs) requires a length on typed and Spotify hits. Duration 0 is `request blocked because song duration could not be verified`. A pasted watch URL still queues when the length is missing. Max duration on that URL applies when a length is known.

**Checked:** `typed_search_requires_a_duration` and `cargo test` warning-clean.

Rejected. Do not bring these back:

- Requiring duration on a pasted watch URL
- Touching [`src/ytplay/audio.rs`](src/ytplay/audio.rs)


#### Continuation token is untyped

**Status:** Landed 2026-12-21.

Landed 2026-12-21. [`continuation_token`](src/ytm/parse.rs) still prefers `nextContinuationData.continuation`. A `continuationCommand` token counts when `request` is `CONTINUATION_REQUEST_TYPE_SEARCH`, or when the command sits on `musicShelfRenderer` or `itemSectionRenderer` with no request type. A chip or library command is not page 2. `reloadContinuationData` stays ignored.

**Checked:** `continuation_token_is_the_next_page_not_the_library_reload` and `cargo test` warning-clean.

Rejected. Do not bring these back:

- A Songs `params` value as the search
- Always fetching a second page
- Touching [`src/ytplay/audio.rs`](src/ytplay/audio.rs)


#### Seed browse is unsigned and first page only

**Status:** Landed 2026-12-21. Live check still owed.

Landed 2026-12-21. [`extract_playlist_id`](src/videoid.rs) reads `list=` on `youtu.be`. Browse posts stored cookies and SAPISIDHASH, and the homepage `client` when that parse stored one. [`lookup_playlist_by_id`](src/ytm/mod.rs) follows the playlist-shelf continuation until the last page. A continuation POST that fails is an error, not a short list. Search browse keeps its 100-song cap. The player client is unchanged.

**Checked:** `playlist_continuation_is_the_shelf_token`, `youtu_be_list_is_the_playlist_id`, and `cargo test` warning-clean. Live check still owed: a private or liked list, and a playlist longer than one browse page.

Rejected. Do not bring these back:

- Putting `gl=US` search context onto browse without a capture
- Touching [`src/ytplay/audio.rs`](src/ytplay/audio.rs)


#### Login poll rewrites cookies

**Status:** Landed 2026-12-21.

Landed 2026-12-21. [`save_rows`](src/ytplay/session.rs) writes `youtube.cookies` and clears the session card only when the Cookie header changed. An unchanged header leaves identity in place, and refreshes the account only when that card is still empty. The login loop still polls until SAPISID exists, and a rotated cookie still saves.

**Checked:** `logout_deletes_cookie_file` keeps the session card when the Cookie header is unchanged, and `cargo test` is warning-clean.

Rejected. Do not bring these back:

- Stopping the poll before SAPISID exists
- Logging cookie values
- Touching [`src/ytplay/audio.rs`](src/ytplay/audio.rs)


#### Cipher logs can print job payloads

**Status:** Landed 2026-12-21.

Landed 2026-12-21. Cipher and pot logs name `op=` and lengths only. Job payloads, pot snapshots, and exec bodies stay out of the log.

**Checked:** `cargo test` warning-clean.

Rejected. Do not bring these back:

- Logging visitor tokens, cookies, or the API key
- Touching [`src/ytplay/audio.rs`](src/ytplay/audio.rs)


#### Prepare wait is shorter than unwrap

**Status:** Landed 2026-12-21.

Landed 2026-12-21. [`wait_prepared`](src/ytplay/mod.rs) waits while `inflight` matches this `video_id` and the play generation is still current. It does not give up at 25s and start a second walk.

**Checked:** `wait_prepared_holds_until_this_job_ends`, `moved_generation_skips_the_cold_walk`, and `cargo test` warning-clean.

Rejected. Do not bring these back:

- Preloading every upcoming row
- Touching [`src/ytplay/audio.rs`](src/ytplay/audio.rs)


#### High preload can install a warm 140

**Status:** Landed 2026-12-21.

Landed 2026-12-21. For High, [`fetch_prepared`](src/ytplay/mod.rs) keeps `opened` only when `opened.itag == 141`. A warm 140 is dropped and 141 stays in `picks`, so play can retry 141. A High list with no 141 still drops.

**Checked:** `high_prepare_needs_itag_141` and `cargo test` warning-clean.

Rejected. Do not bring these back:

- Stopping signed-in High at the first plaintext 140
- Touching [`src/ytplay/audio.rs`](src/ytplay/audio.rs)


#### SharedWorker fallback opens two event streams

**Status:** Landed 2026-12-21. Live check still owed.

Landed 2026-12-21. [`JB2Live.open`](webroot/live.js) returns one `/api/events` LiveSource per page. Overlay `now.js` and `viz.js` share it. `/sse/audio` stays separate. A missing worker still falls back to one EventSource on that page. If that source is already OPEN when `now.js` attaches, it still GETs `/api/internal/now`.

**Checked:** `overlay_get_works_while_events_sse_is_open` and `cargo test` warning-clean. Live check still owed: Overlay with the worker dead still paints song and layout, and that page opens one `/api/events`. OBS SharedWorker stays on **Owed live checks**.

Rejected. Do not bring these back:

- Mixing `/sse/audio` into `/api/events`
- Raising the SSE caps
- HTTPS or HTTP/2
- Touching [`src/ytplay/audio.rs`](src/ytplay/audio.rs)


#### Worker does not replay overlay to a late tab

**Status:** Landed 2026-12-21. Live check still owed.

Landed 2026-12-21. The SharedWorker keeps the last `overlay` payload and sends it on `sub`. GET `/api/overlay` stays the reconnect fallback.

**Checked:** `cargo test` warning-clean. Live check: Stage already open, Overlay opened after a layout PUT, panel in that place before the next drag.

Rejected. Do not bring these back:

- Polling as the live Overlay path
- Touching [`src/ytplay/audio.rs`](src/ytplay/audio.rs)


#### pagehide sleeps every live sub

**Status:** Landed 2026-12-21. Live check still owed.

Landed 2026-12-21. A synthetic `pagehide` on Overlay dropped the event source to CONNECTING and a following `pageshow` did not bring it back. [`live.js`](webroot/live.js) no longer sleeps or `bye`s on `pagehide` or `beforeunload`. A cancelled navigation must not drop the stream. A dead worker port drops on the next fan. OBS hide/show of the browser source is still an owed Meat Bag check.

**Checked:** `cargo test` warning-clean. Overlay `pagehide` left `/api/events` open after the change.

Rejected. Do not bring these back:

- Closing the stream when the tab is hidden as the six-connection fix
- Touching [`src/ytplay/audio.rs`](src/ytplay/audio.rs)


#### Config import does not apply audio quality

**Status:** Landed 2026-12-21.

Landed 2026-12-21. Import uses the same High clamp as Save, then `set_audio_quality` and `set_speaker_device` when those keys are in the dump. Unsigned High still stores Normal.

**Checked:** `import_applies_audio_quality_like_save` and `cargo test` warning-clean.

Rejected. Do not bring these back:

- Touching [`src/ytplay/audio.rs`](src/ytplay/audio.rs)


#### Control Panel focus always GETs now-playing

**Status:** Landed 2026-12-21. Live check still owed.

Landed 2026-12-21. [`refreshPlaybackFromProxyIfNeeded`](webroot/admin/app.js) treats `adminEvents.readyState === 1` as live and skips the song GET. A closed stream still GETs. The unused `__jukeboksSocket` helper is gone.

**Checked:** `cargo test` warning-clean. Live check: focus the Control Panel with the event stream open, and the request log does not grow a song GET.

Rejected. Do not bring these back:

- A delayed GET "just in case" while the stream is open
- Touching [`src/ytplay/audio.rs`](src/ytplay/audio.rs)


#### Seek lostpointercapture always cancels

**Status:** Landed 2026-12-21. Live check still owed.

Landed 2026-12-21. The dock seek bar finishes on `pointerup` and cancels on `pointercancel`. `lostpointercapture` no longer restores the origin. Admin scrub lock stays in [`webroot/admin/app.js`](webroot/admin/app.js).

**Checked:** `cargo test` warning-clean. Live check: click the bar, drag and release, cancel a drag.

Rejected. Do not bring these back:

- Fixing 403 by rewriting Range fill
- Touching [`src/ytplay/audio.rs`](src/ytplay/audio.rs)


#### SSE mailboxes are unbounded

**Status:** Landed 2026-12-21.

Landed 2026-12-21. Each `/api/events` subscriber keeps the latest `overlay` and `song`. Other frames stay in a named queue of 32; the oldest of those drops when the queue is full. [`MAX_SUBSCRIBERS`](src/events.rs) stays 16.

**Checked:** `bus_keeps_overlay_frames_when_slow`, `bus_caps_queue_frames_when_slow`, and `cargo test` warning-clean.

Rejected. Do not bring these back:

- Dropping overlay frames to save RAM
- Raising the 16 / 8 caps
- Touching [`src/ytplay/audio.rs`](src/ytplay/audio.rs)


#### Restart the hidden sig WebView

**Status:** Landed 2026-12-21. Live check still owed.

Landed 2026-12-21. [`JOBS`](src/ytplay/sig.rs) is a replaceable sender. When `run_webview` fails or the thread dies, the slot clears. The next unwrap starts one new `jb2-sig` with the origin from [`boot`](src/ytplay/sig.rs). A live thread is not spawned twice. A job whose reply channel dies with the thread retries once after that restart.

**Checked:** `unwrap_without_boot_is_not_started` and `cargo test` warning-clean. No test that calls `CreateCoreWebView2Environment`. Live check still owed: install the Runtime after a failed boot, or recover High unwrap after a cipher crash, without Restart.

Rejected. Do not bring these back:

- Merging the cipher view with the login window
- Touching [`src/ytplay/audio.rs`](src/ytplay/audio.rs)


#### Prepare miss never retries that neighbor

**Status:** Landed 2026-12-21.

Landed 2026-12-21. A miss still stays on [`PrepSlot.missed`](src/ytplay/mod.rs) while that id is a neighbor, so prepare does not spin. When `sig.html` loads, [`sig`](src/ytplay/sig.rs) tells the hub, which clears `missed` and kicks prepare again. No retry timer. [`Hub::new`](src/ytplay/mod.rs) installs that hook in tests too, so `cargo test` with `-D warnings` does not treat [`set_ready_hook`](src/ytplay/sig.rs) as unused. A job that started while the page was down does not re-record that miss if the page is ready when the job ends.

**Checked:** `cipher_ready_retries_a_missed_neighbor` and `cargo test` warning-clean.

Rejected. Do not bring these back:

- A retry timer on every miss
- Preloading every upcoming row
- Touching [`src/ytplay/audio.rs`](src/ytplay/audio.rs)


#### Music-id lookup searches twice

**Status:** Landed 2026-12-21. Live check still owed.

Landed 2026-12-21. [`lookup_internal_music_id`](src/server.rs) posts one mixed search of the bare video id. The watch-URL search is gone. A transport miss retries that same id once.

**Checked:** `cargo test` warning-clean. Live check still owed: a known Music id still resolves, and a UGC id Music cannot play is still the bad-video line.

Rejected. Do not bring these back:

- A Songs `params` search
- Touching [`src/ytplay/audio.rs`](src/ytplay/audio.rs)


#### Nested video id walk

**Status:** Landed 2026-12-21.

Landed 2026-12-21. [`extract_video_id_deep`](src/ytm/parse.rs) skips `contents`, `menu`, and `buttons`, same as [`music_video_type`](src/ytm/parse.rs). A row still reads `playlistItemData.videoId`. Playlist parse walks `musicPlaylistShelfRenderer.contents` only, so a related shelf is not a seed track.

**Checked:** `menu_id_is_not_the_row`, `playlist_shelf_ignores_a_related_row`, `parse_playlist_from_innertube_shelf`, and `cargo test` warning-clean.

Rejected. Do not bring these back:

- Touching [`src/ytplay/audio.rs`](src/ytplay/audio.rs)


#### Blacklist substring and empty refill

**Status:** Landed 2026-12-21.

Landed 2026-12-21. [`content_block`](src/policy.rs) matches whole words after [`normalize_match_text`](src/ytm/parse.rs). `ice` does not block Spice Girls. `Rick Astley` still blocks that artist. [`normalize`](src/config.rs) still refills an empty list with `Rick Astley`. [`docs/md/requests.md`](docs/md/requests.md) and [`docs/md/admin.md`](docs/md/admin.md) say whole-word, and that clearing the list puts the default back.

**Checked:** `ice_does_not_block_spice_girls`, `blocks_blacklisted_song`, and `cargo test` warning-clean.

Rejected. Do not bring these back:

- Touching [`src/ytplay/audio.rs`](src/ytplay/audio.rs)


#### Skip staff is badges only

**Status:** Landed 2026-12-21.

Landed 2026-12-21. [`privmsg_is_mod`](src/twitch.rs) is true for `mod=1` or badges `broadcaster` / `moderator`. VIP stays not staff. The skip sentence in [`docs/md/twitch.md`](docs/md/twitch.md) already says mods and the broadcaster.

**Checked:** `mod=1` with no moderator badge is staff, VIP is not, and `cargo test` warning-clean.

Rejected. Do not bring these back:

- Letting VIP skip
- Touching [`src/ytplay/audio.rs`](src/ytplay/audio.rs)


#### LAN Overlay URL

**Status:** Landed 2026-12-21.

Landed 2026-12-21. Tray **Copy Overlay URL** still copies `http://127.0.0.1:{port}/overlay/`. [`docs/md/overview.md`](docs/md/overview.md), [`docs/md/overlay.md`](docs/md/overlay.md), and [`docs/md/running.md`](docs/md/running.md) say LAN OBS uses this PC’s LAN IP in place of `127.0.0.1`. The tray does not guess a LAN IP.

**Checked:** docs only.

Rejected. Do not bring these back:

- Pointing every tray link at `localhost`
- Guessing a LAN IP in the tray


#### HTTP and Twitch doc gaps

**Status:** Landed 2026-12-21.

Landed 2026-12-21. [`docs/md/twitch.md`](docs/md/twitch.md) says `GET /api/twitch/chat` is the dump and only POST sends. [`docs/md/http.md`](docs/md/http.md) lists `/api/internal/login`, `/api/internal/logout`, and `/api/internal/player-script`. [`docs/md/youtube.md`](docs/md/youtube.md) Playback names the continuation page. `lastError` is last play failure; login env errors stay on `webviewRuntime`.

**Checked:** docs only.

Rejected. Do not bring these back:

- Adding login routes that do not exist


#### Bind error and listen log

**Status:** Landed 2026-12-21.

Landed 2026-12-21. [`listen`](src/httpctl.rs) reports `cannot bind {bind}:{port}` plus the OS error. The listen log names the requested bind. [`docs/md/running.md`](docs/md/running.md) says a bad `-bind` is not a taken port. Default bind stays `0.0.0.0`. Tray URLs stay `127.0.0.1`.

**Checked:** `bad_bind_is_not_port_in_use` and `cargo test` warning-clean.

Rejected. Do not bring these back:

- Changing the default bind in this unit


#### Handler thread cap

**Status:** Landed 2026-12-21.

Landed 2026-12-21. [`httpctl::start`](src/httpctl.rs) holds at most 64 handler slots. SSE and audio keep a slot until the socket dies. A request past the cap gets 503. [`MAX_SUBSCRIBERS`](src/events.rs) stays 16.

**Checked:** `handler_slots_stop_at_the_cap`, `overlay_get_works_while_events_sse_is_open`, and `cargo test` warning-clean.

Rejected. Do not bring these back:

- Raising the SSE caps as the fix
- Touching [`src/ytplay/audio.rs`](src/ytplay/audio.rs)


#### Overlay app.js cache stamp

**Status:** Landed 2026-12-21. Live check still owed.

Landed 2026-12-21. Overlay loads `app.js?v=20261221a`. Stage does not load that file. `live.js` query stays identical to `WORKER_URL`. Live check still owed: OBS Overlay picks up the current `app.js`.

Rejected. Do not bring these back:

- Dropping `Cache-Control: no-cache`


#### Dock live region and chat rebuild

**Status:** Landed 2026-12-21. Live check still owed.

Landed 2026-12-21. `#currentTime` is outside the live region. Title and play state stay polite. [`renderTwitchChat`](webroot/admin/app.js) appends new lines when the earlier ids are unchanged. Live check still owed: a screen reader is not reading the clock every tick.

Rejected. Do not bring these back:

- Rebuilding the queue list on a position tick


#### Overlay reduced motion

**Status:** Landed 2026-12-21.

Landed 2026-12-21. Under `prefers-reduced-motion: reduce`, overlay marquee and glow stop. OBS default motion stays when that query is off. Overlay and Stage load `style.css?v=20261221a`.

Rejected. Do not bring these back:

- Turning motion off for every OBS source


#### Search thumb inline onerror

**Status:** Landed 2026-12-21.

Landed 2026-12-21. Search hit thumbs drop a failed image with `addEventListener('error')`. No inline `onerror`.

Rejected. Do not bring these back:

- Putting song titles into `innerHTML` without `escapeHtml`


#### Search combobox a11y

**Status:** Landed 2026-12-21.

Landed 2026-12-21. The dock field sets `aria-expanded` when suggestions open, and `aria-activedescendant` follows the highlighted option.

Rejected. Do not bring these back:

- A second search popup


#### Overlay playhead rAF never rests

**Status:** Landed 2026-12-21. Live check still owed.

Landed 2026-12-21. [`startPlayhead`](webroot/overlay/now.js) stops when `playheadHeld()` and starts again on a song event. Hidden or disabled viz tickers stop. A later reduced-motion change stops those tickers too. Live check still owed: pause, and the overlay bar stays still.

Rejected. Do not bring these back:

- Polling `/api/internal/now` faster to fake a smooth bar


#### cargo test workflow

**Status:** Landed 2026-12-21.

Landed 2026-12-21. [`.github/workflows/test.yml`](.github/workflows/test.yml) runs `cargo test` on push and pull request with `RUSTFLAGS=-D warnings`. The ignored Hot 100 test stays off. [`.github/workflows/dist.yml`](.github/workflows/dist.yml) is still the tag job.

**Checked:** local `cargo test` warning-clean. The workflow file is the CI check.

Rejected. Do not bring these back:

- Running `hot100_mixed_search_picks_the_chart_artist` in CI


#### Dead leftovers

**Status:** Landed 2026-12-21.

Landed 2026-12-21. Grep showed [`playback_idle`](src/ytm/parse.rs) and the test-only helpers it used (`song_clock_at_zero`, `parse_current_song`, `song_elapsed_seconds`, `queue_item_video_ids`) had no production caller. Those and their tests are gone. [`resolve_upstream_method`](src/ytm/mod.rs) no longer matches the literal `/queue/{index}`; live paths are `/cmd/ytmd/queue/{n}/patch` and `/delete`. [`build_song_request_response`](src/ytm/parse.rs) stays. `internalPlayer` stays on load, save, and `GET /api/ytmd`. Stage still reads `vizX`. No YTMD wait helpers were left to delete.

**Checked:** `cargo test` warning-clean, 234 passed, 1 ignored.

Rejected. Do not bring these back:

- Stripping `internalPlayer` from the public JSON without a client grep
- Touching [`src/ytplay/audio.rs`](src/ytplay/audio.rs)


### Song-request pass

Song-request pass (2026-12-07). Nine items, one queue. Do not touch [`src/ytplay/audio.rs`](src/ytplay/audio.rs). Live audio is still the play check.

#### Locked behavior

1. **Shuffle button** is gone from the Control Panel dock. `/cmd/ytmd/shuffle` still returns `command not used`. Like, dislike, repeat, fullscreen, and `queue/next` stay that way. `updateHz`, catalog fonts, and `internalPlayer` stay.
2. **Requester.** `Track.requester` (JSON `requester`). Empty for seed, Control Panel Add/Now, and Streamer.bot unless `by=` is set. Chat `!sr` stores the Twitch display name. `Track.panel` (JSON `panel`) is set only for Control Panel Add/Now. A seed row shows the plant glyph and no name. A row someone asked for shows a user glyph and their name before the song (that wins if `panel` is also set). Add / Play now show the dashboard glyph and no name. Streamer.bot without `by` shows the song only. Overlay third line (the old album slot, shared with Stage via `now.js`) is `requested by Name`, hidden when empty.
3. **`!wrongsong`.** Removes that viewer's latest unplayed request (`kind == request`, after the current row, or any row when nothing is current). Does not remove the playing row. `@nick removed Artist - Title from the queue.` or `@nick you have no song waiting.` Display name, ASCII case-insensitive.
4. **Caps.** `maxQueue` and `maxPerUser`. `0` = off. Clamp to 200. Count unplayed `kind == request` only (not the current row, not previous, not seed). An empty requester (panel, Streamer.bot without `by`) skips both caps; those rows still count toward `maxQueue` for viewers. Chat always has a requester. Errors: `queue is full`, `you already have N songs waiting`.
5. **`!song`** aliases `!si` (cooldown id `si`). **`!when`** is its own id. Next unplayed request by that viewer uses the same position and ETA as accept (`request_place_sentence`) plus the label. Only row is the current one: `your song is playing now: Artist - Title.` Otherwise `you have no song waiting.`
6. **`!skip`.** IRC `badges` contains `broadcaster` or `moderator`. VIP is not enough. Others get `@nick mods only.` Same skip as dock Next (`player.skip(1)` plus queue emit). Nothing playing: `nothing is playing.`
7. **Announce.** `announceNowPlaying` default false. One chat line when a **request** track starts (`finish_play` only, not the 400ms song clock, not seek, not pause). Seed does not announce. `Now playing: Artist - Title` plus ` (requested by Name)` when the requester is set. The same video id does not announce twice in a row. Restore sets that id so pressing play on the saved row stays quiet.
8. **Queue snapshot.** sqlite kv key `queue`, not inside the config JSON. `{"index": <number or null>, "items": [{videoId, title, artist, duration, kind, requester, panel}]}`. `panel` is true for Control Panel Add/Now. A snapshot without it restores as false. Saved when the list or the current index changes. Restored on boot, paused, no audio. Playhead starts at 0 when they press play. `playWhenSilent` does not auto-start the restored row. Bad JSON: log and start empty. The save listener holds `App` until process exit.
9. **`bannedVideoIds`.** Separate from the substring blacklist. Trim, drop empty, dedupe ASCII case-insensitive, keep the first spelling. Empty list stays empty (no default refill). After the id is known: `request blocked by banned video id`.


#### Commands and HTTP

`TWITCH_COMMAND_IDS`: `sr`, `q`, `si`, `jb`, `when`, `wrongsong`, `skip`. Short aliases share the cooldown id: `!song` → `si`, `!w` → `when`, `!ws` → `wrongsong`, `!sk` → `skip`. `!jb` lists every pair. The Commands page rows come from `CHAT_COMMAND_ROWS` in [`webroot/admin/app.js`](webroot/admin/app.js).

`GET /cmd/jb/songrequest` takes optional `by=` (display name). Omitted means no requester and no per-user cap.


#### Files

[`src/config.rs`](src/config.rs) fields, normalize, `apply_patch`, kv `queue`. [`src/policy.rs`](src/policy.rs) `video_banned`. [`src/ytplay/mod.rs`](src/ytplay/mod.rs) track, counts, `take_latest_unplayed`, export/restore, listeners. [`src/server.rs`](src/server.rs) request gate, `when`, skip, remove, boot restore. [`src/twitch.rs`](src/twitch.rs) commands and badges. Admin settings and queue label. [`webroot/overlay/now.js`](webroot/overlay/now.js) plus the `?v=` on overlay and stage. Docs: requests, twitch, admin, http, overlay, stage.


#### Done when

`cargo test` is warning-clean. Chat `!sr` stores a name. `!wrongsong`, `!when`, mod `!skip`, caps, video-id ban, the announce switch, and a restart that keeps the queue paused all behave as above. The dock has no shuffle button.


#### Status

**Status:** Landed in code 2026-12-07. Live chat and a restart are still the Meat Bag check.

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


### Recent landed

#### Itag 141 (fixed 2026-12-14)

**Status:** Landed. High + Premium itag 141 verified 2026-12-14.

High + Premium plays WEB_REMIX itag 141 again. The n-helper URL constructor rotated off `g.op` (this player uses `g.Xo`). `playerHooks` required `g.op`, threw `player sig site missing`, and High kept IOS plaintext 140. The n matcher accepts any `g.<name>`. The sig descramble regex already matched. A High preload with no itag 141 is dropped, so play unwraps again instead of installing that 140. Cipher jobs wait until `sig.html` has loaded.

Verified on the logged-in Premium session: `svceFKmjtuA` and `gAdkX3_Id_E` both log `speaker itag 141 · AAC 260 kbps · high (Premium) web`. `/api/internal/now` `audioItag` is 141. Snappy early-stop was not the miss: the walk reached WEB_REMIX, then the cipher page rejected the script.

Song-request pass (2026-12-07). Nine items, one queue. Do not touch [`src/ytplay/audio.rs`](src/ytplay/audio.rs). Live audio is still the play check.


#### Seed Shuffle add

**Status:** Landed 2026-12-29. Live check still owed.

Landed 2026-12-29. Each saved seed playlist has **Add** and **Shuffle**. **Add** still POSTs `/cmd/jb/seed/enqueue?playlistId=` and appends missing tracks in YouTube order. **Shuffle** is the same command with `shuffle=1` or `shuffle=true`. Missing tracks land with the same skip rules, then that playlist's upcoming seed rows are shuffled among the slots they already occupy. Current, Previous, song requests, and another playlist's seed stay. Idle start draws a random landable track before playback begins. A reshuffle with nothing new reports `Shuffled N tracks from …` and still bumps queue `rev` once ([`shuffle_upcoming_seed`](src/ytplay/mod.rs), one player lock with the playhead). `/cmd/ytmd/shuffle` stays `command not used`.

**Checked:** `seed_add_bumps_queue_rev_once`, `seed_enqueue_appends_in_order`, `seed_shuffle_reorders_upcoming_seed`, and `cargo test` warning-clean. Meat Bag live check still owed: Seed → Shuffle on a saved playlist, queue order is not the YouTube order, a second Shuffle changes it again, Add on another playlist is still YouTube order, and the current song does not jump.

Rejected. Do not bring these back:

- Dock shuffle, or making `/cmd/ytmd/shuffle` live
- Shuffling song requests, or the whole upcoming queue
- Replaying tracks that are already in Previous
- Restoring YouTube order when Add is clicked after Shuffle
- A stored shuffle seed, or a new `rand` dependency
- Touching [`src/ytplay/audio.rs`](src/ytplay/audio.rs)


### Speaker and playback

Ship the snappy-playback items below in this order. Do not use a later item to hide an earlier wait.

#### Cold player lookup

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


#### Reuse the output device

Landed. `NativeAudio::new` opens the device once. `load` puts the next decoder on a new rodio sink on that same stream (`append` after `stop` waits on the callback). `begin_play` keeps the device and the current decoder. A cpal error sets `failed`; the next `install` drops that stream and opens again. `cargo test` is the check. Live check: two songs, prepared handoff, the log says `speaker output open` once.

`begin_play` keeps the decoder until `install` replaces the sink. A failed open unloads. `install` calls `NativeAudio::new` only when nothing is open, or the open stream has failed.

**The output stream stays open across tracks. A prepared handoff only loads the next decoder into the existing sink.**

- Skip or natural advance onto a prepared row does not open a new WASAPI device.
- Reuse `NativeAudio` for the device only. Do not change `HttpSeekBuf`, `fill_loop`, or `SeekFrom::End` handling.

**Files:** [`src/ytplay/audio.rs`](src/ytplay/audio.rs) (`NativeAudio::new`, `load`, `unload`). [`src/ytplay/mod.rs`](src/ytplay/mod.rs) (`install`, `begin_play`). Not the Range buffer.

**Tests:** `cargo test` warning-clean. No new unit test that opens WASAPI. Live check: two songs, prepared handoff, the device is not opened again between them.

Rejected. Do not bring these back:

- Seek-coalesce, fill-loop rewrite, interrupt-on-read, `share()` decoder, extra Range GET on decoder open


#### Manual switch

Landed. `begin_play` keeps the current decoder, so a cold open does not go silent. `install` replaces the sink. A failed open unloads, so the old song does not resume under the new row. While a song is playing, `kick_prepare` resolves the next row, then the previous row, one job at a time. A farther row and Play now stay cold: the current song keeps playing until that decoder is ready. The rest of the queue is not preloaded. Loading reports the claimed row's playhead, not the sink that is still audible.

**Next and Previous cut over once those rows are preloaded. A farther row or Play now does not go silent. `speaker output open` still logs once.**

- Do not unload in `begin_play`.
- Do not preload every upcoming row.
- Do not change `HttpSeekBuf`, `fill_loop`, or `SeekFrom::End`.

**Files:** [`src/ytplay/mod.rs`](src/ytplay/mod.rs) (`begin_play`, `fail_play`, `kick_prepare`, `prepare_target_ids`). Not [`src/ytplay/audio.rs`](src/ytplay/audio.rs).

**Tests:** `cargo test` warning-clean. No new test that opens WASAPI. Live check: Next and Previous after `speaker preload`, then a farther row, and the device line once.


#### Wake the track change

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


#### Queue paint once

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


#### Volume without a config save

Done.

Dragging the pill posts `/cmd/ytmd/volume?volume=N&save=0` (`Hub::set_volume` only). Releasing it posts the same path without `save=0`, which writes sqlite `internalVolume` after `set_volume`. A one-shot volume call still saves. The dock does not post `/api/config` on `input`.

Rejected. Do not bring these back:

- Skipping the save (the level must survive a restart)
- Waiting on the config POST before `set_volume`


#### Local playhead

Landed.

The dock clock is `applyNowPlaying` / `applyPositionFromWS`. The overlay clock is `applyInternalSong`. A position tick is not a `song` event. Both pages advance the bar on their own clock between corrections.

**The dock and the overlay advance the bar on their own clock between server corrections. A `song` event corrects position, pause, and track.**

- Pause freezes the bar. Seek lands on the dragged time and stays there until the server catches up.
- Reuse `mayApplyPosition` and `seekHoldTarget` in the dock. Do not let the local clock yank the bar during a drag. The overlay has no seek drag. Advance and correct `applyInternalSong` from the same events. Do not add a seek hold there.

**Files:** [`webroot/admin/app.js`](webroot/admin/app.js) (`applyNowPlaying`, `applyPositionFromWS`). [`webroot/overlay/now.js`](webroot/overlay/now.js) (`applyInternalSong`). Not a faster server poll.

**Tests:** `cargo test` warning-clean (no JS suite). Live check: the bar moves smoothly, a seek drag is not pulled back, pause freezes it.

Rejected. Do not bring these back:

- Polling `/api/internal/now` or `event: song` faster to fake a smooth bar


#### Add song from the event

Landed. `submitSongRequest` paints from `queue` and `song` while `adminEvents` is open. A closed stream still calls `refreshQueueFromProxy` and `refreshNowPlayingFromProxy`, same as `sendPlayerCommand`.

The queue listener `emit_queue`s the snapshot. Play now emits `song` from `finish_play`.

**Add and Play now paint from the queue and song events. No follow-up GET while the event stream is open.**

- When `adminEvents` is not open, keep `refreshQueueFromProxy` and `refreshNowPlayingFromProxy`, same as `sendPlayerCommand`.
- Reuse `applyAdminQueue` and `applyNowPlaying`.

**Files:** [`webroot/admin/app.js`](webroot/admin/app.js) (`submitSongRequest`). Not the server.

**Tests:** `cargo test` warning-clean (no JS suite). Live check: Add and Play now update the list and the dock without a second load.

Rejected. Do not bring these back:

- A delayed GET "just in case" while `adminEvents` is open


#### Prime player JS at boot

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


#### Seed add queue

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


#### Official song first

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


#### Queue row marks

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


#### Volume popup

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


#### Dark theme blue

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


#### Stage controls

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


#### Oxide theme

Landed. Chip `oxide` sits after Dark. Charcoal, verdigris, rust. The metal sheet is a still vertical charcoal grain: brush almost off, orbs off, sweep off.

Control Panel Look is a chip list. The id is stored in this browser (`localStorage` key `jb2-admin-theme`). Default is `:root`. Named rooms are `[data-theme]` blocks in [`webroot/admin/style.css`](webroot/admin/style.css). The boot list is `known` in [`webroot/admin/index.html`](webroot/admin/index.html). `THEME_IDS` in [`webroot/admin/app.js`](webroot/admin/app.js) drops any other id back to Default. Chip order is Default, Dark, Gold, Oxide, Grove, Siren, Hearth, Harbor, Ember, Wine, Cyber, Neon. Each chip sets `data-theme` so its two dots are that room's `--cyan` and `--orange`.

The page wash is `--lamp` plus a 155° gradient of `--cyan` at `--wash-a` into `--page-bg` into `--orange` at `--wash-b`. Panels can take `--sheen`, `--coals`, `--stripe`, `--floor`. Titles can take `--title-shadow`. `--scan` is the CRT lines. Those signatures are already used: Grove's floor, Siren's stripe, Hearth's and Wine's lamps, Harbor's sheen, Gold's still gold sheen, Ember's coals, Cyber's scan and phosphor, Neon's split title. [`webroot/admin/metal.js`](webroot/admin/metal.js) `paintTheme` gives Default a moving sweep, gives Dark and Gold a flat black sheet with brush and orbs at 0 (`quiet`), and gives every other room the same brushed sheet plus two tinted orbs. `wantTicker` runs only for Default.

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


#### Gold theme

Landed. Chip `gold` sits after Dark and before Oxide. Black page, muted gold on the main controls, gray on the second action. The Pixi sheet stays off, same quiet path as Dark. Panel tops take a still gold sheen. Meat Bag asked for this as BW, then a yellow accent, then the name Gold. Nothing shipped as `bw`.

**Gold is a new room, directly after Dark. Black, muted gold, gray. The page stays black.**

- Id `gold`, chip label Gold. Order in the chip list, the docs list, `known`, and `THEME_IDS`: Default, Dark, Gold, Oxide, and the rest unchanged. The chip has `data-theme="gold"` so the dots are gold and gray.
- Tokens: `--page-bg: #000000`, `--panel-bg: #0a0a0a`, `--field: #0c0c0c`, `--row: #121212`, `--control: #1c1c1c`, `--text: #f2f2f2`, `--muted: #8c8c8c`, `--ink: #000000`, `--cyan: #d4b24e`, `--orange: #9a9a9a`. Border is gold at low alpha. `--wash-a` and `--wash-b` stay 0. `--glow: 8px`, `--glow-a: 18%`. `--sheen` is a short gold fade on the panel tops. `--edge` is a gold rim. The shared save bar stays gray. The shared success flash stays gray.
- `paintTheme` treats `gold` as quiet, same as Dark: flat black sheet, brush off, orbs off, sweep off. Reduced motion still stops the ticker. A missing WebGL context keeps the CSS wash.
- [`docs/md/admin.md`](docs/md/admin.md) lists Gold after Dark and describes the black room with muted gold in one sentence. Bump `style.css?v=` when the CSS changes. Do not change `[data-theme="dark"]` or any other room. Not an overlay or Stage theme.

**Files:** [`webroot/admin/style.css`](webroot/admin/style.css) (`[data-theme="gold"]`, after the Dark block). [`webroot/admin/index.html`](webroot/admin/index.html) (`known`, the chip after Dark). [`webroot/admin/app.js`](webroot/admin/app.js) (`THEME_IDS`). [`webroot/admin/metal.js`](webroot/admin/metal.js) (`paintTheme`). [`docs/md/admin.md`](docs/md/admin.md) (the Look list). Not [`webroot/overlay/`](webroot/overlay/). Not [`webroot/stage/`](webroot/stage/). Not [`src/ytplay/audio.rs`](src/ytplay/audio.rs).

**Tests:** `cargo test` warning-clean. No admin JS test file. Live check: Gold is the chip after Dark, the room stays black, main controls are muted gold and the second action is gray, the metal sheet is off, the panel tops have a quiet gold sheen, reload keeps Gold, and Default, Dark, and Oxide look as they did.

Rejected. Do not bring these back:

- Recoloring Dark instead of a new id
- Keeping the id `bw` after the rename
- A bright page, a moving sweep, or the shared two-orb sheet
- An overlay or Stage theme
- A second theme list


#### Panel queue mark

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


#### Free-text search miss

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


#### Ascii fold for song search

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


#### Clear queue paint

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


#### Next search page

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


#### Speaker output device

**Status:** Landed. Live check still owed.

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


#### Share live streams across tabs

**Status:** Landed 2026-12-21. Live check still owed.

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


#### Cold play loading bar

**Status:** Landed 2026-12-30. Live-checked on this session.

Landed 2026-12-30. While `loading` is true, the Control Panel dock seek track shows [`#playBusy`](webroot/admin/index.html) with the Seed busy motion. [`updateProgressBar`](webroot/admin/app.js) hides and disables `#progressBar` for that wait, then restores the seek fill. Folded dock still shows that row. Overlay and Overlay Stage still hold their bars.

Cold path on this session, High / Premium: restore prepare walked IOS 140, then bot-check misses, then WEB_REMIX 141. Cipher `loadvm` took about 5–9s. Play before that preload finished waited about 11s and logged `speaker itag 141`. Play after preload was under 0.5s. Next onto a row whose prepare was already running waited about 1.6s. Play now onto a row that was not ready stayed on the busy bar until 141 installed. The wait is lookup, cipher, and landing 141. No speed cut.

**Checked:** `now_includes_loading` and `cargo test` warning-clean. Live: restart, Play on the restored row, the folded dock seek track moved until sound; Play now and a queue row did the same unfolded; Overlay and Overlay Stage held at 00:00 with no busy chrome; High reported itag 141.

Rejected. Do not bring these back:

- Overlay or Overlay Stage loading chrome
- A spinner on Play, or Loading on the title line, as the indicator
- Stage text (looking up, then opening) with no moving bar
- A real percent, or new speaker progress events
- Showing the busy bar only when nothing is audible, or only on the first Play after restart
- Opening the speaker at boot so the first Play skips WASAPI
- Dropping High to itag 140 so a cold Play starts sooner
- Preloading every upcoming row
- Touching the Range fill in [`src/ytplay/audio.rs`](src/ytplay/audio.rs)

#### Dock loading status

**Status:** Landed 2026-12-30. Live-checked on this session.

Landed 2026-12-30. While `loading` is true, the Control Panel dock seek row shows **Opening this song…** and the moving busy bar until that row is audible, including on the folded dock. [`updateProgressBar`](webroot/admin/app.js) paints both from `playbackState.loading`. Queue-row play and Play now no longer toast **Started queue item** / **Playing now** on [`#queueList`](webroot/admin/index.html). Delete, move, clear, and Add still toast there. Overlay and Overlay Stage stay as they are.

**Checked:** `now_includes_loading` and `cargo test` warning-clean. Live: queue-row play of Around the World, dock said Opening this song… and the busy bar moved until itag 141; Play now of Get Lucky did the same on the folded dock; neither put a queue toast on the list; after sound the seek track came back.

Rejected. Do not bring these back:

- Play-start status as a toast on the queue list
- A 1400ms flash as the loading indicator
- A frozen grey seek bar while the song is still opening
- Overlay or Overlay Stage loading chrome
- A real percent, or new speaker progress events
- Touching the Range fill in [`src/ytplay/audio.rs`](src/ytplay/audio.rs)

