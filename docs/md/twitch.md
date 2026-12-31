# Twitch

Open the Control Panel from the tray, then click the **Twitch** logo on the bottom row. The speech bubble next to it is Chat, the live messages. Login and connect are on the Twitch page, not in Chat.

Log in as the **bot** account. Join channel and the bot session are separate so the bot can sit in someone else's chat. Most people use a second Twitch account, so chat shows the bot's name. Logging in as yourself also works: leave Join channel empty. Lines you type on Twitch as that same account still show in Chat and still run commands.

A Twitch login wears out after a few hours (the access token). JB2 stores a refresh token and signs in again before connecting. You do not paste tokens by hand.

Leave channel and token empty to skip chat. If channel and token are already in the settings file (`jb2.sqlite`, next to the program) when JB2 starts, chat connects on its own. Disconnect lasts until Connect or the next time JB2 starts. **Remove login** disconnects, revokes the access token, and clears the bot nick and tokens. Join channel stays. Clear that field and Save on the unsaved-changes bar to let the next login fill it.

![Twitch page after login](../img/admin-twitch.png)

This is the Twitch page after login. Before login, the status line says **IRC: disconnected** and the Session card says **Not signed in**.

## Bot login

1. Have a Twitch account for the bot. In the browser, log out of the streamer account first. If you stay logged in as the streamer, Twitch will approve that account and the bot will be you.
2. Control Panel → Twitch: **Login with Twitch**. Approve as the **bot**. This tab comes back to the Twitch page. The session card shows that account's name, `@login`, and profile picture. Join channel defaults to the same login if you left it empty. Chat connects after a successful login. The status line says IRC. Here that means Twitch chat.
3. **Connect** / **Disconnect** from Control Panel if you need to drop or rejoin without logging in again. **Remove login** forgets the account so you can log in as someone else. Twitch still uses whichever account is signed in in this browser; switch accounts on that page.

You do not need a Twitch developer app for that button. The app is built in (the login uses PKCE, S256). The redirect is always `http://localhost:<port>/api/twitch/callback` (default port `42420`). `localhost` means this PC. Register that URL on the app at [dev.twitch.tv/console/apps](https://dev.twitch.tv/console/apps) only if you own the Client ID and replaced the built-in app. A leftover `twitchClientSecret` in `jb2.sqlite` is sent on token exchange if present (Confidential apps).

In Control Panel → Twitch, or in `jb2.sqlite`:

- `twitchChannel` — channel to JOIN (without `#`). This is the chat to sit in, not the bot.
- `twitchNick` — bot login (set by login; defaults to the channel name if empty)
- `twitchRefreshToken` / `twitchOAuth` — filled by Login with Twitch (do not paste by hand)

Connect and disconnect from Control Panel without restarting JB2. Control Panel → Chat is the live chat window (send as the bot nick; nicks follow Twitch `display-name` casing). Control Panel → Twitch is login and connect only.

![Chat](../img/admin-chat.png)

This is Control Panel → Chat, the live messages.

## Reconnect

Retries wait before trying again: 10s after a network drop, 30s after a token refresh failure or a repeated chat login failure. If Twitch rejects the refresh token (you removed the app, or the login was revoked), JB2 clears the stored login, stops reconnecting, and shows `Twitch login expired; log in again`. Use **Login with Twitch**.

## Chat commands

The word after `!` ignores case. Aliases of one command share its cooldown. A command on cooldown, or while chat commands are off, gets no reply.

Control Panel → Commands → **Chat replies** holds every canned line the bot speaks. The placeholder list is on that fold. Each field has Reset, which puts that line back to the shipped default. Save on the unsaved-changes bar writes `chatMessages` in `jb2.sqlite`. Until you edit a line, chat hears the defaults below.

`!jb` / `!jukeboks` replies `@nick Jukeboks, request a song! !sr / !songrequest <song>, !q / !queue, !si / !song / !songinfo, !w / !when, !ws / !wrongsong, !jb / !jukeboks. Mods: !sk / !skip`.

`!sr` / `!songrequest <song>` queues a song and stores that viewer's display name. A missing song name replies `usage: !sr <song>`. A hit replies `@nick Added to queue: Artist - Title. #N in queue ~m:ss until play.` What the text can be, and the caps and blocks, are in [Requests](requests.md).

`!q` / `!queue` replies `N in queue`, counting every row in the list. An empty list replies `Queue unavailable. No queue items were returned by the player.`

`!si` / `!song` / `!songinfo` asks what is playing. With a track loaded, chat gets `Song: Title — Artist. Playback state: playing.` (or `paused`). With nothing loaded, `Song unavailable. No current track information was returned by the player.`

`!w` / `!when` says when that viewer's next waiting song plays: `@nick #N in queue ~m:ss until play. Artist - Title`. If that song is waiting but JB2 cannot name a place, `@nick Artist - Title is still in the queue.` If that song is the one playing, `@nick your song is playing now: Artist - Title.` Otherwise `@nick you have no song waiting.`

`!ws` / `!wrongsong` removes that viewer's latest request that has not started. It does not remove the song that is playing. `@nick removed Artist - Title from the queue.` or `@nick you have no song waiting.` That empty line is the same Chat replies field as `!when`. The name match ignores case.

`!sk` / `!skip` is the same as Next on the dock. Mods and the broadcaster only. VIP is not enough. `@nick skipped.`, `@nick mods only.`, or `@nick nothing is playing.`

Announce now playing is a setting, not a command. It stays off until Settings turns it on. One chat line when a request starts: `Now playing: Artist - Title`, plus ` (requested by Name)` when someone asked. The wording is on Commands → Chat replies. Seed filler does not announce. The queue is saved in `jb2.sqlite` and comes back paused after a restart.

![Commands](../img/admin-commands.png)

This is Control Panel → Commands: cooldowns, chat replies, and the log of commands accepted since JB2 started.

They run one at a time, so a busy chat cannot stall the connection. Each viewer may have 4 commands waiting. 32 commands may wait in total. The next waiting viewer goes round-robin. A dropped command hears `@nick chat is busy. Try that command again.` That line is the **Chat busy** field in Chat replies, under Busy. Control Panel → Commands sets per-command GCD and UCD seconds (default 0, counted from accept) and a global on/off (`twitchCommandsEnabled`, default on). GCD is the cooldown for everyone. UCD is the cooldown for one viewer. Those fields and the Commands checkbox stay a draft until Save on the unsaved-changes bar. The dock pill still turns chat commands on or off at once. Off still logs chat. The dock pill shows **Needs Twitch** until chat is connected; the saved on/off is unchanged. **Chat replies** on the same page edits the canned lines, with the placeholder list on that fold. Song requests from Streamer.bot (`/cmd/jb/songrequest`) and Control Panel Add/Now stay live. Accepted commands this process sit under the reply fields until restart. When a song is added, the History card shows that song's thumbnail. YouTube and Spotify links keep their link cards. A free-text or Spotify `!sr` folds open and says which catalog row on the mixed page won, and why. That fold stays title, artist, and id.

## Streamer.bot

These addresses are for Streamer.bot or another tool on this PC or on your LAN. You can skip them if chat commands are enough.

- `GET /cmd/jb/commands`
- `GET /cmd/jb/commands/on`
- `GET /cmd/jb/commands/off`

## HTTP

Login, connect, and chat addresses. Skip this list unless you are wiring a tool. The rest of the surface is in [HTTP](http.md).

`GET /api/twitch`, `POST /api/twitch/connect`, `POST /api/twitch/disconnect`, `POST /api/twitch/logout`, `GET /api/twitch/chat` (the dump), `POST /api/twitch/chat` (sends as the bot), `GET /api/twitch/history`, `POST /api/twitch/oauth/start`, `GET /api/twitch/callback`.
