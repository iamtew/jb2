# YouTube

JB2 plays YouTube audio in-process. Open the Control Panel from the tray, then **Jukeboks** → **YouTube**. That page looks like **Twitch**: a speaker line, a session card, Login / Remove login, then Music-only.

![YouTube speaker](../img/admin-youtube.png)

A settings file that still had the old speaker-off flag is turned on the next time JB2 starts.

## Playback

Music-only (default on) applies as soon as you change it. On refuses watch URLs and IDs that are not YouTube Music songs. Off queues that ID as audio even if it is not a Music row. The blacklist still applies. Max duration still applies when a length is known.

The dock volume pill is JB2's own volume (0–100, default 100). It applies while you drag.

Play errors sit under the speaker line, not inside the account name.

## Login

A Google session is optional. Unsigned play still works for tracks that do not need a login. Age-gated tracks and ones that return `LOGIN_REQUIRED` fail until you sign in.

**Login** opens a window. Pick the **YouTube channel that should play music**, then close it. The session card shows that channel, `@handle`, email, and photo.

**Remove login** forgets the session so the next Login starts signed out.

You do not paste cookies or tokens.

Details for the Control Panel pages around this tab: [Control Panel](admin.md).
