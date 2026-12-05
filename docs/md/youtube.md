# YouTube

JB2 plays YouTube audio in-process. New installs have this speaker on. An existing settings file that already stored it off is left alone until you turn it on here and Restart.

Open the Control Panel from the tray, then click the **YouTube** logo on the bottom row. That page looks like **Twitch**: a speaker line, a session card, Login / Remove login, then the speaker switch and Music-only.

[pear-desktop](https://github.com/pear-devs/pear-desktop) is an optional fallback if you turn this speaker off. Setup for that path is the appendix on [Quick Start](quick-start.md).

## Speaker

The switch is `internalPlayer` in the settings file (`jb2.sqlite`, next to the program). Default on for new / empty stores.

- **On:** JB2 plays the audio itself. It does not wait for pear Allow and does not write pear's queue.
- **Off:** pear-desktop plays the audio. Allow, queue slave, and overlay WebSocket stay as they were.

The checkbox saves immediately, but search, song request, queue, and the on-stream panel follow the speaker from when JB2 last started. Use tray **Restart** after you flip it. Until then the page will tell you a restart is needed.

Music-only (default on) applies as soon as you change it. On refuses watch URLs and IDs that are not YouTube Music songs. Off queues that ID as audio even if it is not a Music row. The blacklist still applies. Max duration still applies when a length is known.

While this speaker is on, the dock volume pill is JB2's own volume (0–100, default 100). It applies while you drag.

Play errors sit under the speaker line, not inside the account name.

## Login

A Google session is optional. Unsigned play still works for tracks that do not need a login. Age-gated tracks and ones that return `LOGIN_REQUIRED` fail until you sign in.

**Login** opens a window. Pick the **YouTube channel that should play music**, then close it. The session card shows that channel, `@handle`, email, and photo.

**Remove login** forgets the session so the next Login starts signed out. It does not turn the speaker off.

You do not paste cookies or tokens.

## Control Panel

Session and Music-only stay grayed while the speaker checkbox is off. Turn the speaker on, Restart, then log in if you need it.

Details for the Control Panel pages around this tab: [Control Panel](admin.md).
