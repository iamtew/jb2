# Seed

A seed playlist is filler. It keeps playback from running dry when nobody is requesting songs. Open Control Panel → Seed and paste a playlist URL or ID, including a `youtu.be` link with `list=`. JB2 stores the id, name, and track count on that playlist (`seedPlaylists` in the settings file, `jb2.sqlite`). Lookup uses the signed-in Music session when Login is stored, so a private or liked list can load. Long lists follow the playlist continuation until the last page.

![Seed](../img/admin-seed.png)

This is Control Panel → Seed.

Song requests go after the current track, then after earlier requests, whether or not seed is playing. Leftover seed and radio stay after those requests. JB2 owns that order. See [Requests](requests.md).

**Clear queue on new request** (`clearQueueOnRequest`, default off) drops upcoming seed tracks when a request lands, so the request is not stuck behind the filler. Turn this on when viewers should not wait through a stretch of playlist. The checkbox is a draft until Save on the unsaved-changes bar. Adding or removing a playlist still writes at once.

The status line reports whether seed mode is active. Adding a playlist, enqueue, and purge show a busy bar while YouTube looks up the playlist.

Each saved playlist has **Add**, **Shuffle**, **Purge**, and a remove button. **Add** appends tracks that are not already in the queue, in YouTube order. **Shuffle** lands those same missing tracks, then draws a new random order for that playlist's upcoming seed rows. Current, Previous, song requests, and another playlist's seed stay where they are. A later **Add** on the same playlist leaves that shuffled order and only fills tracks that are still missing. **Purge** takes that playlist's tracks out of the queue and leaves the playlist on the Seed page. The remove button deletes the playlist from settings.

## HTTP

For Streamer.bot or another tool on this PC or on your LAN. Skip this list if you only use the Seed page.

- `GET /api/seed/status`
- `POST /api/seed/resolve` — resolve a playlist URL or id
- `POST /api/seed/playlists` — add one
- `POST /api/seed/settings` — body `{ "clearQueueOnRequest": true|false }`
- `DELETE /api/seed/playlists/<id>`
- `POST /cmd/jb/seed/enqueue?playlistId=` — append that saved playlist in YouTube order
- `POST /cmd/jb/seed/enqueue?playlistId=…&shuffle=1` — same skip rules, then shuffle that playlist's upcoming seed rows (`shuffle=true` works too)
- `DELETE /cmd/jb/seed/queue`

`GET /health` reports `data.features` including `seed`. That address is a small "is JB2 running" check on this PC.
