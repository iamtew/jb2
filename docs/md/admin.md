# Control Panel

This is where you see the queue, connect Twitch chat, and change settings. Open it from the jukebox in the system tray: **Control Panel**.

<div class="tray-menu" data-mark="admin">
  <p>Tray menu. The marked row is Control Panel.</p>
</div>

The bottom bar is three groups: **Music** (Queue, Search, Seed), **Twitch** (Chat, Commands, login), and **Jukeboks** (Settings, YouTube, API, About). On a narrow window, click a group for the page list. On a wide window, every page is in the bar, with an outline around each group. Login is on the Twitch page, not in Chat. YouTube is the in-process speaker (see [YouTube](youtube.md)).

![Control Panel, on the queue page](../img/admin-queue.png)

This is the Queue page. The bar across the top stays up while you switch pages. It shows the time, the current track, a seek bar, play and skip, and a box to request a song. The list under it is the songs still to come. The pill in the corner reads **Needs Twitch** until chat is connected.

The address, if the tray will not open it, is in [Overview](overview.md). `localhost` in that address means this PC. Each page is `/admin/#` plus its id: `#queue`, `#search`, `#seed`, `#chat`, `#commands`, `#twitch`, `#youtube`, `#settings`, `#api`, `#about`.

The current song comes from JB2 (`GET /api/events` `event: song`, plus `GET /api/internal/now` on connect). JB2 also pushes its own changes over that live update stream: `twitch`, `chat`, `seed`, `commands`, `cmdHistory`, `queue`, `overlay`. That stream stays open in a background tab and in an OBS dock. Overlay, Overlay Stage, and Control Panel in the same browser share it, so a second Control Panel still loads. `queue` is the current rows (`rev`, `items`, `status`). The panel paints a newer `rev` and ignores an older one, so a slow `GET /api/queue` cannot put the old list back. Focusing the Control Panel GETs now-playing only when the event stream is closed. Opening a page still does a one-shot GET for that page. Leftover poll GETs are omitted from the request log (`METHOD path status` plus a timestamp; see [Running](running.md)).

The dock pill **Chat cmds ON/OFF** turns chat commands on or off (`twitchCommandsEnabled`). Off still logs chat. Song requests from Streamer.bot (`/cmd/jb/songrequest`) and Control Panel Add / Play now stay live. Those addresses work on this PC and from another computer on your network. See [HTTP](http.md).

## Player

Previous, back 10 seconds, play, pause, forward 10 seconds, and next. The seek bar scrubs the current track and keeps moving while the song plays. Pause holds it. While a row is opening, the dock seek row says **Opening this song…** and shows a moving busy bar until that row is audible, including on the folded dock. Play, Play now, Next, Previous, and a queue row do not put **Started queue item** or **Playing now** on the queue list. Next, previous, and playing a queue row keep that song audible until the new one is ready. The queue and the overlay move as soon as that row is claimed. A drag stays put until the player catches up. The folded dock keeps previous, play/pause, and next. Like, dislike, shuffle, repeat, and fullscreen on the API page stay unused. The volume pill opens a vertical slider (100 at the top) with Mute under it (`POST /cmd/ytmd/toggle-mute`). A queue row someone asked for shows a user glyph and their name before the song. A seed row shows the plant glyph. Add / Play now show the dashboard glyph and no name. A request with no name shows the song only.

The dock field is **Request song…**. **Add** and **Play now** are icon buttons on each suggestion row (the dock popup and the Search page), not buttons beside the field. **Play now** is `now=1` on the song-request call. The field suggests YouTube Music hits, including album, artist, and playlist browses. Matching rules are in [Requests](requests.md).

## Search

![Search](../img/admin-search.png)

Control Panel → Search is the full YouTube Music lookup: more hits than the dock, thumbs, duration, kind chips (All, Songs, Albums, Artists, Playlists), and per-row Add / Play now. Albums, artists, and playlists still drill into a track list. The dock field stays as the quick path.

## Queue

The Queue page lists what is still coming up. It updates when JB2 sends `event: queue`. A bad read keeps the rows already on screen and tries once more. **Previous** expands tracks already played and stays on the toolbar while the list scrolls. Opening it puts the current song in the middle. A later track change leaves the scroll where it is, and a playlist add updates the new rows in place. Drag a row by its handle to reorder. **Clear** asks in the Control Panel, then stops playback and empties the queue. The dock and the overlay go idle. Pause still holds the current song. The list survives a restart. See [Requests](requests.md).

JB2's list is the queue. Song requests go after the current track, after earlier requests, and before seed (the filler playlist) and radio. See [Seed](seed.md) and [Requests](requests.md).

## Seed

![Seed](../img/admin-seed.png)

Playlists that fill idle time, so the player does not run dry between requests. Each saved playlist has **Add** (YouTube order) and **Shuffle** (a new random order for that playlist's upcoming seed). **Clear queue on new request** is a draft until Save on the unsaved-changes bar. Adding or removing a playlist still writes at once. Details: [Seed](seed.md).

## Chat

![Chat](../img/admin-chat.png)

Control Panel → Chat is the live Twitch chat window. The page calls that connection IRC. Messages send as the bot nick. Nicks follow Twitch `display-name` casing, the spelling Twitch shows in chat. Login and connect live on the Twitch page, not here.

## Commands

![Commands](../img/admin-commands.png)

Control Panel → Commands lists the chat commands accepted since JB2 started, until restart. When a song is added, the History card shows that song's thumbnail. YouTube and Spotify links keep their link cards. A free-text or Spotify `!sr` folds open and says which catalog row on the mixed page won, and why. That fold stays title, artist, and id. Accepted commands tint cyan. Denied ones tint orange. The names, aliases, and what chat hears are in [Twitch](twitch.md).

Per-command GCD and UCD are seconds, default 0, counted from accept, capped at 86400 (24 hours). GCD is the cooldown for everyone. UCD is the cooldown for one viewer. The unsaved-changes bar writes them to the settings file, `jb2.sqlite`, next to the program. The Commands checkbox for chat commands is a draft until that Save. The dock pill still turns chat commands on or off at once.

**Chat replies** is the fold under Cooldowns. It lists every canned line the bot speaks, grouped by command, Announce, and Busy. The placeholder list sits on that fold, and each group names the tokens it fills. Reset puts one field back to the shipped default. Save on the unsaved-changes bar writes `chatMessages`. A blank field saves as the default.

## Twitch

![Twitch page after login](../img/admin-twitch.png)

This picture is the page after login. The status line says chat is connected. The **Session** card shows the bot's name, `@login`, and profile picture, with Login and Remove login under it. **Channel** is one row: join channel and your Twitch name with no `#`. Connect and Disconnect sit under that row. Before login, the status line says **IRC: disconnected** and the Session card says **Not signed in**. Open this page from the **Twitch** group at the bottom (Chat and Commands live in that same list). Join channel stays a draft until Save on the unsaved-changes bar. Login and Connect still write the typed channel first.

Join channel and the bot account are separate, so the bot can sit in someone else's chat. **Login with Twitch** is the normal Twitch login. You do not create a developer app for it. **Connect** and **Disconnect** drop or rejoin without logging in again. **Remove login** forgets the saved bot; the join channel stays. A Twitch login wears out after a few hours, and JB2 signs in again on its own. Details are in [Twitch](twitch.md).

## YouTube

![YouTube speaker](../img/admin-youtube.png)

Control Panel → YouTube is the in-process speaker. The page matches Twitch: speaker line, session card (including Premium or Free), Login / Remove login, then **YouTube Music only**, **Allow official music video**, and **Allow regular YouTube video** as rows. Audio quality is Low, Normal, or High on one line. The selected itag, codec, bitrate, and who can use it sit under that line. High is marked Premium and stays off until the account is Premium. Those playback rows stay a draft until Save on the unsaved-changes bar. Login and Remove login still act at once. On first open with no Google session, a dialog asks you to sign in. Details are in [YouTube](youtube.md).

## Settings

![Settings](../img/admin-settings.png)

Settings is grouped: **Look**, **Queue**, **Open on start**, **Playback**, **Song limits**, and **Import**.

Look is a chip list (two dots per theme). The choice is stored in this browser (`localStorage` key `jb2-admin-theme`), not in the settings file `jb2.sqlite`. Choices: Default, Dark, Gold, Oxide, Grove, Siren, Hearth, Harbor, Ember, Wine, Cyber, Neon. Default is the chrome room. Named rooms other than Dark keep a glow plus one signature. Dark is the black room: blue on the main controls, pink on the second action, a barely-there gray gradient, and no metal highlight. Gold is the black room with muted gold on the main controls, gray on the second action, a light glow, and a still gold sheen on the panel tops. Oxide is the patina room: a charcoal page, verdigris on the main controls, rust on the second action, and a still charcoal grain with no moving highlight. The Look sits on a brushed-metal sheet drawn with Pixi. Default adds a moving highlight. Reduced motion leaves that highlight still, and a missing WebGL context falls back to the CSS wash. A stored high-contrast id, or one of the old solid ids (Amber, Crimson, Forest, Violet, Teal, Rose, Steel, Lime), falls back to Default.

**Show previous** is stored in this browser (`localStorage` key `jb2-admin-previous-open`), not in `jb2.sqlite`, and it is not part of the save bar. Off (the default) folds played songs under **Previous** on the Queue page. On leaves that list open and keeps the current song on screen. The Queue **Previous** button writes the same choice.

**Open on start** is stored in `jb2.sqlite`. Home and the tray notification are on by default; Control Panel, Overlay Stage, and Overlay are off. On Windows, JB2 opens the checked pages and shows the tray toast after the icon is up. `-quiet` on the command line skips that for this launch only.

**Output** (`speakerDevice`) is stored in `jb2.sqlite`. The first choice is Windows default, which follows the system speaker, including while a song is playing. Any other choice is a host output name. A missing name falls back to the Windows default and playback continues. Opening Settings refreshes that list. Save writes it with the other Settings fields.

**Play when silent** (`playWhenSilent`) is stored in `jb2.sqlite`, default on. On starts a song request if nothing is playing. Off leaves it in the queue until you press play. **Play now** on a suggestion row still starts it right away. It does not start a queue restored after restart. See [Requests](requests.md).

**Announce now playing in chat** (`announceNowPlaying`) is off by default. When on, chat gets one line when a request starts. The wording is on Commands → Chat replies. Seed filler stays quiet. The same video does not announce twice, and pressing play on a restored row stays quiet.

Settings, Commands, Twitch, YouTube, and Seed share one unsaved-changes bar that floats over the page under the player dock, with an accent border. Nothing on that page is written until Save. Reset puts the form back. Trying to leave a dirty page opens that bar as a dialog over a dimmed page. Save and Reset still apply and then follow the tab you clicked. Escape, or a click on the dim layer, stays and keeps the draft. On Settings the bar covers max song duration, queue caps, the blacklist, banned video ids, output, play-when-silent, announce-now-playing, and open-on-start. The theme picker and **Show previous** are not part of that bar. Login, Connect, playlist add and remove, Import, volume, and the dock Chat cmds pill still act at once.

`maxDuration` defaults to 600 seconds (10 minutes). Requests longer than that are refused. See [Requests](requests.md).

The blacklist is a list of artist or title words, matched as whole words, case-insensitive. `ice` does not block Spice Girls. The default entry is `Rick Astley`. Clearing the list puts that default back. A hit on the title, artist, or other checked text blocks the request. **Ban a YouTube video id** blocks that upload even when the title does not match. **Max songs waiting (0 = no cap)** and **Max waiting per viewer (0 = no cap)** count songs still waiting. `0` means no cap. Add and Play now on this panel are not capped.

Import a JB1 `jukeboks.json` or a JB2 `jb2.json`. Present fields overwrite current settings. Empty and `***` secrets are skipped, so a JB1 dump cannot wipe Twitch. JB1 files do not touch Twitch.

## API

![API](../img/admin-api.png)

Control Panel → API runs a built-in command with optional query params (extra bits on the address, for example `seconds=10`) and shows the URL and the JSON body. Copy the URL for Streamer.bot, or for curl if you are trying an address by hand. These addresses work on this PC and from another computer on your network. The route list is in [HTTP](http.md).

## About

![About](../img/admin-about.png)

Product page: name, logo, the build version from `GET /health` (a small "is JB2 running" check on this PC), a short description, and links to GitHub, releases, docs, and credits. MIT, copyright, and the player (JB2 YouTube Music) are listed there too. The Windows tray **About** item still shows the version string. When `GET /api/update` finds a newer GitHub tag, an **Update available** link sits next to Releases and opens the latest release.
