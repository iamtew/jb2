# YouTube

JB2 plays YouTube audio in-process. Open the Control Panel from the tray, then **Jukeboks** → **YouTube**. That page looks like **Twitch**: a speaker line, a session card, Login / Remove login, then **YouTube Music only**, **Allow videos and user uploads**, and audio quality on one line.

![YouTube speaker](../img/admin-youtube.png)

## Playback

**YouTube Music only** (default on) applies as soon as you change it. On refuses watch URLs and IDs that are not YouTube Music songs. Off queues that ID as audio even if it is not a Music row. The blacklist still applies. Max duration still applies when a length is known.

**Allow videos and user uploads** (`allowVideos`, default off) applies as soon as you change it. A typed request searches the mixed page, then queues a catalog song on that page. A karaoke, tribute, cover, or remix is not that song. More plays rank higher among the rows still in the running. A row with a length beats a counted row that has none. Off, that search queues the Music audio track or replies that nothing matched. On, a video or user upload is used only when no catalog song matches. Pasted watch URLs still follow **YouTube Music only**.

The session card shows **Premium** or **Free** once YouTube has said which account this is. Until then it shows neither.

**Audio quality** is one control: Low, Normal, High. The line under it names the selected itag, the codec, the bitrate, and who can use it. High is marked Premium and stays disabled until the session is Premium. The three choices:

- **Low** — itag 139, AAC HE, 48 kbps. Anyone, including signed out. Least data. If 139 will not decode, play uses Normal.
- **Normal** — itag 140, AAC, 128 kbps. Anyone. This is the default when nothing is saved and the account is not Premium.
- **High** — itag 141, AAC, 256 kbps. Premium only. The segment stays visible and disabled for a free or signed-out session. If 141 will not open, play uses Normal.

The choice applies from the next track. The speaker line keeps showing the itag that is playing now.

The dock volume pill opens a vertical slider (100 at the top, 0 at the bottom). The sound follows the drag. Mute under the slider goes to 0 and back. The level you release is what a restart restores.

Play errors sit under the speaker line, not inside the account name.

## Login

A Google session is recommended. Unsigned play still works for tracks that do not need a login. Age-gated tracks and ones that return `LOGIN_REQUIRED` fail until you sign in.

The Control Panel asks you to sign in on first open if there is no Google session. **Login** opens a window; **Not now** leaves the queue usable. The same prompt comes back if a play fails because a login is required.

**Login** opens a window. Pick the **YouTube channel that should play music**, then close it. The session card shows that channel, `@handle`, email, and photo.

**Remove login** forgets the session so the next Login starts signed out.

You do not paste cookies or tokens.

Details for the Control Panel pages around this tab: [Control Panel](admin.md).
