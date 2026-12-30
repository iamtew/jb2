# Requests

Chat `!sr` / `!songrequest`, Streamer.bot, and Control Panel **Add** / **Play now** all queue through JB2. JB2 plays from that list. Control Panel → Settings **Play when silent** (`playWhenSilent`, default on) starts a request immediately if nothing is playing (queue ended, paused, empty). Off leaves it in the queue until you press play. `now=1` on the song-request address plays the hit immediately even when something else is already playing. In the Control Panel that is **Play now** on a suggestion row.

![Control Panel, on the queue page](../img/admin-queue.png)

Requests show up on the Queue page.

`GET /cmd/jb/search?input=` returns search hits. `browse=` lists album tracks, artist top songs, or playlist tracks. `limit=` is 1–40, default 8 (Control Panel Search uses 32). Those addresses are for Streamer.bot or another tool on this PC or on your LAN.

## What gets queued

`!sr` / `!songrequest` replies `@nick Added to queue: Artist - Title. #N in queue ~m:ss until play.` `#1` is the current track. A missing song name replies `usage: !sr <song>`. Those lines, and the other chat replies, can be edited on Control Panel → Commands → Chat replies. The placeholder list is on that fold. The other chat commands are in [Twitch](twitch.md). Commands → History folds a free-text or Spotify `!sr` reply open and says which catalog row on the mixed page won, and why.

Free-text search (`!sr`, the dock field, and a Spotify title) is not a 1-to-1 match with the YouTube Music desktop client. Which row it queues is still being refined. A typed request posts an Innertube search meant to follow the Music web client's search POST: the homepage context (`client`, `user`, `request`), with that page's cold and hot hashes on `client.configInfo` and `originalUrl` left as the homepage, plus the fields the Music page adds on send (screen, clock, `musicAppInfo`, `adSignalsInfo`, and on a query `suggestStats` and `inlineSettingStatus`) and its API key, then queues a catalog song on that page. No homepage yet: `hl=en` and no `gl`. The player client still sends `gl=US`. When the page has no song or the artist name is only in the title, a next-page token fetches one continuation page and the pick is made from both. A title-only request that already hit, such as `barbie girl`, does not fetch again. No continuation token keeps the first page. A failed second page says `next page failed: …` and does not queue the first-page row. That line is also what a Spotify link gets for this failure. An official music video is used only when no song matches and **Allow official music video** is on. A YouTube upload is used only when no song and no official video matched, **Allow regular YouTube video** is on, and that upload plays on YouTube Music. The request text has to match every significant word in the YouTube Music title and artist. Accents fold to plain letters before that check, so `manga` matches `många` and `strasse` matches `Straße`. A soft hyphen stays inside the word. A roman numeral is its own word. When one row keeps the leading name in the artist field, a row that only has that name in the title is out. A karaoke, tribute, cover, remix, or other stand-in is not a match, and one of those with a length does not throw out the real song. When several rows are that song and still in the running, more plays rank higher. A live tag such as `(Live)` or `- Live` ranks below the studio row, and still wins when it is the only row. A row with a length beats a counted row that has none. A miss is `no close enough match on YouTube Music for "…"`. Words the requester did not type do not raise a hit. Both checkboxes are on Control Panel → YouTube and default off.

A song already in the list is `Song already in queue: Title — Artist.` Missing artist is `Song already in queue: Title.` Missing both is `Song already in queue.`

Spotify links are looked up for a public title (oEmbed), then run through the same strict search. A miss is `sound wasn't found on YouTube Music`, or that same line plus `: Title` or `: Title — Artist` when the lookup has them. The command-log card still shows the Spotify title, so you can see what was asked.

YouTube watch URLs queue that video only if search returns it as a YouTube Music song (**YouTube Music only** on, the default). Otherwise chat gets `bad video: not playable on YouTube Music`. A URL JB2 cannot read is `unsupported or invalid YouTube URL`. The command-log card still shows the YouTube title and channel (the same public lookup) so you can judge a deny.

Accepted commands tint cyan. Denied ones tint orange. You see those colors on Control Panel → Commands.

## Policy

Blacklist entries are matched as whole words, case-insensitive, against the request text (title, artist, and related fields). `ice` does not block Spice Girls. A hit blocks the request: `request blocked by blacklist entry "…"`. The default entry is `Rick Astley`. Clearing the list puts that default back. Edit the list under Control Panel → Settings.

`maxDuration` defaults to 600 seconds, which is 10 minutes (cap 86400, 24 hours). A longer track is `request blocked because duration N exceeds maxDuration M`. A typed or Spotify hit with no length is `request blocked because song duration could not be verified`. A pasted watch URL still queues when the length is missing; max duration then applies only when a length is known.

**Max songs waiting (0 = no cap)** (`maxQueue`) and **Max waiting per viewer (0 = no cap)** (`maxPerUser`) default to 0, which means no cap (stored cap 200). They count songs still waiting: not the one playing, not previous, not seed. Chat requests and Streamer.bot requests that pass `by=` are capped. Control Panel Add / Play now, and Streamer.bot without `by`, are not. A full queue says `queue is full`. A viewer at their cap says `you already have N songs waiting`.

**Ban a YouTube video id** is a separate list from the blacklist (`bannedVideoIds`). A match says `request blocked by banned video id`.

**Announce now playing in chat** (`announceNowPlaying`) is off by default. When on, chat gets one line when a request starts: `Now playing: Artist - Title`, plus ` (requested by Name)` when someone asked. The wording is on Commands → Chat replies. Seed filler stays quiet. The same video does not announce twice in a row, and pressing play on a row restored after restart stays quiet.

Chat stores who asked. A queue row shows that name, in italic, before the song, with a user glyph. A seed row shows the plant glyph and no name. Add / Play now show the dashboard glyph and no name. Streamer.bot without `by` shows the song only. The overlay's third line is `requested by Name`, hidden when nobody asked (Add / Play now, Streamer.bot without `by`, and seed). Add / Play now leave it blank unless `by=` is set on `GET /cmd/jb/songrequest`.

The list is saved in `jb2.sqlite` under the key `queue`, not inside the settings JSON. A restart brings that list back paused, with the playhead at 0. **Play when silent** does not start the restored row. Press play to hear it.

Chat commands also sit behind the global switch and per-command cooldowns. GCD is the cooldown for everyone. UCD is the cooldown for one viewer. See [Twitch](twitch.md). Those cooldowns do not apply to the Streamer.bot song request or Control Panel Add / Play now.

## Queue order

JB2's list of what is still coming is the queue.

Every request goes after the current track, after earlier requests that have not played yet, and before seed (the filler playlist) and radio. A request that has already been the current track stays in Previous. See [Seed](seed.md).
