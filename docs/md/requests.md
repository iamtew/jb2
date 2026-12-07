# Requests

Chat `!sr` / `!songrequest`, Streamer.bot, and Control Panel **Add** / **Now** all queue through JB2. JB2 plays from that list. Control Panel → Settings **Play when silent** (`playWhenSilent`, default on) starts a request immediately if nothing is playing (queue ended, paused, empty). Off leaves it in the queue until you press play. `now=1` on the song-request address plays the hit immediately even when something else is already playing. In the Control Panel that is **Now**.

`GET /cmd/jb/search?input=` returns search hits. `browse=` lists album tracks, artist top songs, or playlist tracks. `limit=` is 1–40, default 8 (Control Panel Search uses 32). Those addresses are for Streamer.bot or another tool on this PC.

## What gets queued

`!sr` / `!songrequest` replies `@nick Added to queue: Artist - Title. #N in queue ~m:ss until play.` `#1` is the current track. A missing song name replies `usage: !sr <song>`. The other chat commands are in [Twitch](twitch.md).

The request text has to match every significant word in the YouTube Music title and artist, or it is refused.

Spotify links are looked up for a public title (oEmbed), then run through the same strict search. A miss is `sound wasn't found on YouTube Music`. The command-log card still shows the Spotify title, so you can see what was asked.

YouTube watch URLs queue that video only if search returns it as a YouTube Music song (Music-only on, the default). Otherwise chat gets `bad video: not playable on YouTube Music`. The command-log card still shows the YouTube title and channel (the same public lookup) so you can judge a deny.

Accepted commands tint cyan. Denied ones tint orange. You see those colors on Control Panel → Commands.

## Policy

Blacklist entries are matched case-insensitively against the request text (title, artist, and related fields). A substring hit blocks the request: `request blocked by blacklist entry "…"`. The default entry is `Rick Astley`. Edit the list under Control Panel → Settings.

`maxDuration` defaults to 600 seconds, which is 10 minutes (cap 86400, 24 hours). A longer track is refused. If a duration is required and search does not report one, the request is blocked because the duration could not be verified.

`maxQueue` and `maxPerUser` default to 0, which means no cap (stored cap 200). They count songs still waiting: not the one playing, not previous, not seed. Chat requests and Streamer.bot requests that pass `by=` are capped. Control Panel Add/Now, and Streamer.bot without `by`, are not. A full queue says `queue is full`. A viewer at their cap says `you already have N songs waiting`.

Banned video ids are a separate list from the blacklist. A match says `request blocked by banned video id`.

Chat stores who asked. The queue row and the overlay show that name. Add/Now leave it blank unless `by=` is set on `GET /cmd/jb/songrequest`.

Chat commands also sit behind the global switch and per-command cooldowns. GCD is the cooldown for everyone. UCD is the cooldown for one viewer. See [Twitch](twitch.md). Those cooldowns do not apply to the Streamer.bot song request or Control Panel Add/Now.

## Queue order

JB2's list of what is still coming is the queue.

Every request goes after the current track, after earlier requests that have not played yet, and before seed (the filler playlist) and radio. A request that has already been the current track stays in Previous. See [Seed](seed.md).
