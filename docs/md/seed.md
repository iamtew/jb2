# Seed

A seed playlist is filler. It keeps playback from running dry when nobody is requesting songs. Open Control Panel → Seed and paste a playlist URL or ID. JB2 stores the id, name, and track count on that playlist (`seedPlaylists` in the settings file, `jb2.sqlite`).

Song requests go after the current track, then after earlier requests, whether or not seed is playing. Leftover seed and radio stay after those requests. JB2 owns that order. On the pear fallback it corrects pear-desktop until a read-back matches. A successful reply from the player is not the order. See [Requests](requests.md).

**Clear queue on request** (`clearQueueOnRequest`, default off) drops upcoming seed tracks when a request lands, so the request is not stuck behind the filler. Turn this on when viewers should not wait through a stretch of playlist.

The status line reports whether seed mode is active. Adding a playlist, enqueue, and purge show a busy bar while YouTube looks up the playlist. Removing a playlist from the list deletes it from settings.

## HTTP

For Streamer.bot or another tool on this PC. Skip this list if you only use the Seed page.

- `GET /api/seed/status`
- `POST /api/seed/resolve` — resolve a playlist URL or id
- `POST /api/seed/playlists` — add one
- `POST /api/seed/settings` — body `{ "clearQueueOnRequest": true|false }`
- `DELETE /api/seed/playlists/<id>`
- `POST /cmd/jb/seed/enqueue`
- `DELETE /cmd/jb/seed/queue`

`GET /health` reports `data.features` including `seed`. That address is a small "is JB2 running" check on this PC.
