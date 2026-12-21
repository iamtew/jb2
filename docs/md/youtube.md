# YouTube

JB2 plays YouTube audio in-process. Open the Control Panel from the tray, then **Jukeboks** → **YouTube**. That page looks like **Twitch**: a speaker line, a session card, Login / Remove login, then **YouTube Music only**, **Allow official music video**, **Allow regular YouTube video**, and audio quality on one line.

![YouTube speaker](../img/admin-youtube.png)

## Playback

**YouTube Music only** (default on) is a draft until Save on the unsaved-changes bar. On refuses watch URLs and IDs that are not YouTube Music songs. Off queues that ID as audio even if it is not a Music row. The blacklist still applies. A typed or Spotify hit with no length is refused. A pasted watch URL still queues when the length is missing, and max duration applies when a length is known.

**Allow official music video** (`allowOfficialVideo`, default off) and **Allow regular YouTube video** (`allowUserVideo`, default off) stay a draft until Save on the unsaved-changes bar. Free-text search (`!sr`, the dock field, and a Spotify title) is not a 1-to-1 match with the YouTube Music desktop client. Which row it queues is still being refined. A typed request posts an Innertube search meant to follow the Music web client's search POST: the homepage context (`client`, `user`, `request`), with that page's cold and hot hashes on `client.configInfo` and `originalUrl` left as the homepage, plus the fields the Music page adds on send (screen, clock, `musicAppInfo`, `adSignalsInfo`, and on a query `suggestStats` and `inlineSettingStatus`) and its API key, then queues a catalog song on that page. When the page has no song or the artist name is only in the title, a next-page token fetches one continuation page and the pick is made from both. No homepage yet: `hl=en` and no `gl`. The player client still sends `gl=US`. That song is an ATV row or `OFFICIAL_SOURCE_MUSIC`. A karaoke, tribute, cover, or remix is not that song. More plays rank higher among the rows still in the running. A row with a length beats a counted row that has none. With both off, that search queues the song or replies that nothing matched. Official music video on picks an official video only when no song matches. Regular YouTube video on picks an upload only when no song and no official video matched, and only when that upload plays on YouTube Music. Pasted watch URLs still follow **YouTube Music only**. A saved `allowVideos: true` turns both on.

The session card shows **Premium** or **Free** once YouTube has said which account this is. Until then it shows neither.

**Audio quality** is one control: Low, Normal, High. The line under it names the selected itag, the codec, the bitrate, and who can use it. High is marked Premium and stays disabled until the session is Premium. The three choices:

- **Low** — itag 139, AAC HE, 48 kbps. Anyone, including signed out. Least data. If 139 will not decode, play uses Normal.
- **Normal** — itag 140, AAC, 128 kbps. Anyone. This is the default when nothing is saved and the account is not Premium.
- **High** — itag 141, AAC, 256 kbps. Premium only. The segment stays visible and disabled for a free or signed-out session. If 141 will not open, play uses Normal.

The choice is a draft until Save, then applies from the next track. The speaker line keeps showing the itag that is playing now.

The dock volume pill opens a vertical slider (100 at the top, 0 at the bottom). The sound follows the drag. Mute under the slider goes to 0 and back. The level you release is what a restart restores.

Control Panel → Settings → Playback → **Output** chooses the speaker. Windows default follows the system output. A named device that is missing falls back to that default. Details are in [Control Panel](admin.md).

Play errors sit under the speaker line, not inside the account name.

## Login

A Google session is recommended. Unsigned play still works for tracks that do not need a login. Age-gated tracks and ones that return `LOGIN_REQUIRED` fail until you sign in.

The Control Panel asks you to sign in on first open if there is no Google session. **Login** opens a window; **Not now** leaves the queue usable. The same prompt comes back if a play fails because a login is required.

**Login** opens a window. Pick the **YouTube channel that should play music**, then close it. The session card shows that channel, `@handle`, email, and photo. If the WebView2 Runtime is missing, the YouTube tab says so and play still works at Normal.

**Remove login** forgets the session so the next Login starts signed out.

You do not paste cookies or tokens.

Details for the Control Panel pages around this tab: [Control Panel](admin.md).
