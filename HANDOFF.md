# Internal player handoff

Experiment branch `internal-yt`. Do not merge or push until Meat Bag says ship it.

Pear stays the default speaker. Public README / Quick Start stay pear-only.

Spec: [docs/md/internal-player.md](docs/md/internal-player.md).

## Current

Levels 0–7 landed, plus a foot-gun pass. Switch lives on Control Panel **YouTube**. Login is a visible WebView2; cookies are `youtube.cookies` beside sqlite.

Speaker routing follows `applied` (boot snapshot). sqlite `internalPlayer` is the tab checkbox until restart. Seed add/remove stay on the local hub. Seek is the original Range GET + rodio `try_seek`. Admin seek bar ignores SSE ticks while the thumb is down. `n` unwraps even without `s`. `lastError` is real.

Tray **Restart** stops HTTP, drops the single-instance mutex, spawns this exe, then quits. Internal queue is JB2’s list: play by index, previous/current/next on the panel, new rodio sink per track, `event: queue` refresh on auto-advance. Volume pill next to Chat cmds; `internalVolume` 0–100 on config, rodio `set_volume`; pear only gets existing `POST /api/v1/volume`.

Cookie-only InnerTube failed the bot-check live-check. WEB posts send **SAPISIDHASH** + Origin. Login window opens YouTube Music after SAPISID so Music cookies exist. YouTube tab shows a session card (channel, @handle, email, photo). Play errors stay off the speaker line.

**Stream rejected** was the googlevideo Range probe plus Music Origin on ANDROID/TV (player 400). Play now takes plaintext AAC from IOS_PRODUCER / ANDROID_VR / ANDROID / VISIONOS first, WEB_REMIX last. No preflight GET. googlevideo always sends Range.

**Next (code):** none from this slice.

**Next (Meat Bag):** Restart JB2, play a few queued tracks. Also still: tray Restart, volume pill.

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
| 7 session | done | Netscape cookies + SAPISIDHASH. Login dumps SAPISID then Music. Card from `account_menu`. |

128 unit tests green at last land. Live stream check: Login → card shows channel → play without LOGIN_REQUIRED.

## Speaker (chosen)

Extract + rodio: InnerTube `player` → audio URL → optional `s`/`n` unwrap in a **hidden** 1×1 WebView2 → rodio (AAC in MP4 only). No YouTube UI. Viz is WASAPI loopback on the default device.

Not this branch: IFrame as decoder, mpv/yt-dlp sidecar, plugin loader, replacing pear on master.

Cipher WebView2 is **not** the login window. Login (level 7) is a **visible** WebView2. Two jobs, two views.

## Control Panel tab (level 6)

`#youtube` mirrors Twitch. Switch is `POST /api/config` `{internalPlayer}`. Status is `GET /api/internal/status` (`internalPlayer`, `applied`, `signedIn`, `account`, `handle`, `email`, `photo`, `lastError`). “Restart to apply” when sqlite ≠ process snapshot. Do not scrape `/api/ytmd`.

## Session (level 7)

Unsigned InnerTube still works with no file. Age-gated / `LOGIN_REQUIRED` need Login.

1. **Login** (`POST /api/internal/login`) opens a visible WebView2 on `https://www.youtube.com/channel_switcher`. Operator picks the **channel that should play music**. After SAPISID, the window loads YouTube Music, then they close it.
2. Poll cookies (`music.youtube.com`, `youtube.com`, `www.youtube.com`, `google.com`, `accounts.google.com`) until `SAPISID` / `__Secure-3PAPISID`.
3. Write Netscape `youtube.cookies` beside `jb2.sqlite`. Never git. Never `public_json`.
4. InnerTube WEB posts send `Cookie` plus `Authorization: SAPISIDHASH …` and Origin. Cipher unwrap stays the hidden `sig` view.
5. Channel name, handle, email, photo from InnerTube `account/account_menu`.
6. **Remove login** (`POST /api/internal/logout`) deletes the file, clears the in-memory header, and flags the next login window to `DeleteAllCookies` on the WebView2 profile. The netscape file is not the login WebView store; without that wipe, Login opens already signed in. Does not flip `internalPlayer`.

No pasted cookies. No Google OAuth client in JB2. One cookie file. Cookie-only failed LOGIN_REQUIRED; SAPISIDHASH is required.

## Known gaps (code already landed)

- Restart required after toggling `internalPlayer`. Routing follows `applied`. Live switch is YAGNI until someone hates the restart.
- Hidden sig WebView2 needs the WebView2 Runtime. Ciphered 141-class AAC fails until that helper is up; plaintext AAC can still play.
- rodio/symphonia: AAC in MP4 only. Opus/WebM is skipped on purpose.
- `GET /api/internal/player-script` is `204` until InnerTube has fetched player JS (`prime` on first play or first script poll).
- `event: song` only after the internal hub has actually played (`generation > 0`) so pear mode is not spammed.
- Overlay/admin: internal uses SSE `song` + `GET /api/internal/now`. Pear still uses 26538 WS. Overlay/admin still pick the feed from `/api/ytmd` (the YouTube tab does not).
- Live check still needed: Restart from the tray, two-plus queued tracks with audio, volume pill.
- **Do not "harden" googlevideo Range / rodio seek** without a live play. 2026-12-05: seek-bar robustness set `want` on `SeekFrom::End`, restarted Range at EOF, 403, no audio. Restore is `git checkout <last-playing> -- src/ytplay/audio.rs`. Rule: [`.cursor/rules/internal-speaker.mdc`](.cursor/rules/internal-speaker.mdc).

## Files

| Path | Role |
|------|------|
| [`src/ytplay/`](src/ytplay/) | speaker: `mod.rs` hub, `innertube.rs`, `audio.rs`, `sig.rs`, `session.rs`, `login.rs` |
| [`webroot/sig.html`](webroot/sig.html) | cipher helper page (`window.jb2Unwrap`) |
| [`src/config.rs`](src/config.rs) | `internalPlayer`, `internalMusicOnly`, `internalVolume` |
| [`src/server.rs`](src/server.rs) | skip pear when on; `/api/internal/*`; `/cmd/ytmd` mapped locally |
| [`src/tray.rs`](src/tray.rs) | process Restart; boots hidden sig WebView2 if the flag is on at start |
| [`webroot/admin/index.html`](webroot/admin/index.html) | YouTube tab (`#page-youtube`) |
| [`webroot/admin/app.js`](webroot/admin/app.js) | flag save; SSE `song` when `/api/ytmd` says internal |
| [`webroot/overlay/now.js`](webroot/overlay/now.js) | same SSE path |

## Out of scope until a later line says otherwise

Likes, shuffle, fullscreen, gapless, video on stream, library/liked playlists as a product, plugin loader, documenting this in Quick Start.
