# Quick Start

Viewers type `!sr` and a song name in your Twitch chat. The song plays from YouTube Music, and a now-playing panel sits on stream. This page is the Windows setup. You do not need to build anything.

JB2 does not play audio itself. It tells a music player what to queue, and it draws the panel OBS shows.

You need a Twitch account, OBS, and a Google account that can play YouTube Music.

## 1. Install the music player

YouTube Music in the browser cannot talk to other programs, and there is no official desktop app that can. JB2 uses [pear-desktop](https://github.com/pear-devs/pear-desktop), a free Windows app that plays YouTube Music and lets JB2 see the current song. The older app named [YouTube Music Desktop](https://github.com/th-ch/youtube-music) looks similar and will not connect. Do not install that one.

1. Open the [pear-desktop latest release](https://github.com/pear-devs/pear-desktop/releases/latest).
2. Download the Windows installer. Its name looks like `YouTube-Music-Web-Setup-….exe`. Run it. Skip the Linux and Mac files, and skip the Source code zip at the bottom of the page. The much larger `YouTube-Music-….exe` (no `Web-Setup` in the name) is a portable copy if you would rather not run an installer.
3. Start pear-desktop and sign in to YouTube Music with the Google account that can play music.
4. Turn on the API so JB2 can see the song. At the top of the pear-desktop window, open **Plugins**, then **API Server [Beta]**, and check it. That item starts off. Checking it opens a submenu. You do not need to restart the player.
5. Leave that submenu as it is. **Hostname** stays `0.0.0.0`. **Port** stays `26538`, which is the port JB2 already uses. **Authorization strategy** stays **Authorize at first request**. Leave **HTTPS & Certificates** off.
6. Play a song. If you can hear it, the player is ready.

Leave pear-desktop open and signed in whenever you stream. Start it before you start JB2. If you close it, song requests and the on-stream panel stop.

## 2. Install JB2

1. Open the [JB2 latest release](https://github.com/iamtew/jb2/releases/latest).
2. Download the Windows MSI and run it. It does not ask for a Windows admin login. It can add a Start menu shortcut, and your settings stay when you install a newer version.
3. If you would rather unpack a folder than run an installer, download the zip instead. Unpack it somewhere you can find, then run `jb2.exe`. The `webroot` folder next to that file is the pages JB2 shows (Control Panel, Overlay, and the rest). Leave it there. If you move only `jb2.exe`, those pages will not open.
4. Start pear-desktop first, then start JB2. Do that in this order every stream.

A jukebox icon appears next to the clock, in the system tray. If you do not see it, click the small arrow (`^`) in that corner. Hidden icons sit in that box.

Click the jukebox. This menu is how you open JB2.

<div class="tray-menu">
  <p>The JB2 system tray menu: Home, Control Panel, Overlay Stage, Overlay, Copy Overlay URL, About, Restart, and Quit.</p>
</div>

- **Home** opens a small page of cards for the other windows. Each card has a **Copy URL** button.
- **Control Panel** is where you see the queue and connect Twitch chat.
- **Overlay Stage** is where you place the now-playing panel on a picture of your stream.
- **Overlay** opens that panel by itself, the way OBS will show it.
- **Copy Overlay URL** copies the address OBS needs. Use this when OBS asks for a URL.
- **About** shows which version is running.
- **Restart** starts JB2 again.
- **Quit** closes it.

## Let JB2 control the player

The first time JB2 talks to pear-desktop, the player asks permission for a program named `jb2` to control playback. That dialog says **Allow**. Click Allow.

If you miss it, song requests do nothing and the on-stream panel cannot see the song. Bring pear-desktop to the front and look for the dialog, or restart JB2 so it asks again.

## 3. Connect Twitch

Open the tray menu and click **Control Panel**.

<div class="tray-menu" data-mark="admin">
  <p>Tray menu. The marked row is Control Panel.</p>
</div>

The Control Panel opens. A row of icons along the bottom switches pages. Click the **Twitch** icon, the Twitch logo. The speech bubble beside it is Chat, the live messages. That is a different page. Login is on the Twitch page.

![Twitch page before login](../img/admin-twitch.png)

This is the Twitch page before anyone has logged in. The line at the top says **IRC: disconnected** (that means Twitch chat is not connected). The **Session** card says **Not signed in**. The pill in the corner says **Needs Twitch** until chat is connected. **Join channel** is the chat JB2 should sit in: your Twitch name, with no `#` in front. After login the card shows the bot name and picture. **Login** starts that login.

Most people use a second Twitch account as the bot, so chat shows the bot's name instead of the streamer talking to themselves. Logging in as yourself also works.

**The bot is you.** Leave Join channel empty. Click **Login** and approve on Twitch with the account you stream on. JB2 fills the bot name from that account and joins your own chat.

**The bot is a different account.** Type your Twitch name in Join channel and click **Save**. The line under the box says this is the chat to sit in, not the bot account. In the browser, log out of the streamer on Twitch so the next login is the bot. If you skip that, Twitch will approve the streamer again and the bot will be you. Then click **Login** and approve as the bot.

When it works, that status line shows the chat is connected, and the **Needs Twitch** pill goes away. **Connect** and **Disconnect** drop or rejoin later without logging in again. **Remove login** forgets the bot so you can log in as someone else. Join channel stays until you clear it and save.

In your Twitch chat, type `!sr` and a song name. Click **Queue**, the list icon at the left of that bottom row. The track should be in the list. What that command accepts, and the cooldowns, are in [Twitch](twitch.md) and [Requests](requests.md).

## 4. Show the song in OBS

Do this after a song plays and chat can request one.

Open the tray menu and click **Overlay Stage**.

<div class="tray-menu" data-mark="stage">
  <p>Tray menu. The marked row is Overlay Stage.</p>
</div>

![Overlay Stage, placing the panel](../img/stage.png)

This window is a picture of your stream canvas. The checkerboard is empty space. On stream that space is clear, so the game or camera shows through. The glass box is the now-playing panel. In this picture nothing is playing, so it reads **Jukeboks Paused** and tells chat how to use `!sr`. Drag the box to where you want it on stream. The little handles around it resize it. The column on the left picks the theme and how bright the panel is while a song is playing or paused. At the top right, **720p** and **1080p** set the canvas size. Pick the same size as the canvas in OBS. If those sizes differ, the panel will not sit where Stage showed it.

Then copy the address OBS needs. Open the tray menu and click **Copy Overlay URL**.

<div class="tray-menu" data-mark="copy">
  <p>Tray menu. The marked row is Copy Overlay URL.</p>
</div>

In OBS, add a **Browser** source. Paste the address you just copied. Set Width and Height to the canvas you picked: 1920×1080 for 1080p, or 1280×720 for 720p. When you move the panel in Overlay Stage, OBS follows. You do not have to refresh the source.

More on look and placement: [Overlay](overlay.md) and [Overlay Stage](stage.md).

## Optional: Control Panel inside OBS

You can keep the Control Panel beside the preview, in OBS, instead of in its own window.

Open the tray menu and click **Home**.

<div class="tray-menu" data-mark="home">
  <p>Tray menu. The marked row is Home.</p>
</div>

On the Home page, the Control Panel card has a **Copy URL** button. Click it.

In OBS, open **Docks**, then **Custom Browser Docks**. Paste the address, name the dock Control Panel, and apply. That dock is the same Control Panel the tray opens.

## If it looks wrong

- **No Allow dialog, and nothing queues.** Bring pear-desktop to the front. It has to be running and signed in before JB2, and **Plugins** → **API Server [Beta]** has to be checked. **Authorization strategy** has to stay **Authorize at first request**. Restart JB2 if the dialog never appeared.
- **The corner pill still says Needs Twitch.** Chat is not connected. Finish Login on the Twitch page. If you meant to use a bot account, log the browser out of the streamer first. More is in [Twitch](twitch.md).
- **The panel says NO SIGNAL.** The live connection to pear-desktop is down. The player is closed, **API Server [Beta]** is unchecked, authorization was changed away from **Authorize at first request**, or you have not clicked Allow. See [Overlay](overlay.md).
- **The panel is in the wrong place on stream.** The browser source width and height do not match the 720p or 1080p you picked in Overlay Stage.
- **Windows says the program is a virus, or JB2 quits as soon as it starts.** That is covered in [Running](running.md).
