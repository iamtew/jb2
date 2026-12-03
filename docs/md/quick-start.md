# Quick Start

Set up song requests and the on-stream now-playing panel on Windows. You do not need to build anything.

You need a Twitch account, OBS, and a Google account that can play YouTube Music.

## 1. Install the music player

JB2 does not play music itself. It asks [pear-desktop](https://github.com/pear-devs/pear-desktop) to play it. That is the YouTube Music desktop app this project uses. The older app named [YouTube Music Desktop](https://github.com/th-ch/youtube-music) will not connect.

1. Open the [pear-desktop releases](https://github.com/pear-devs/pear-desktop/releases) page.
2. Download the Windows installer for the latest release and run it.
3. Start pear-desktop and sign in to YouTube Music.
4. Play a song. If you can hear it, the player is ready.

## 2. Install JB2

1. Open the [JB2 releases](https://github.com/iamtew/jb2/releases) page.
2. Download the latest Windows MSI and run it. It does not ask for a Windows admin login. It can add a Start menu shortcut, and your settings stay when you install a newer version.
3. If you would rather unpack a folder than run an installer, download the zip instead. Unpack it somewhere you can find, then run `jb2.exe`. Leave the `webroot` folder next to that file. JB2 needs it.
4. Start pear-desktop first, then start JB2.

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

The first time JB2 talks to pear-desktop, the player asks you to **Allow** a client named `jb2`. Click Allow.

## 3. Connect Twitch

Open the tray menu and click **Control Panel**.

<div class="tray-menu" data-mark="admin">
  <p>Tray menu. The marked row is Control Panel.</p>
</div>

The window that opens is the Control Panel. The picture below is that window on the queue page.

![Control Panel, on the queue page](../img/admin-queue.png)

The bar across the top is the player. It shows the time, the current track, a seek bar, play and skip buttons, and a box where you can request a song yourself. Under that is the queue: the songs still to come. Each row has the length, a play button, and a remove button. The icons along the bottom switch pages. The speech-bubble icon is Twitch. The pill in the top corner says **Needs Twitch** until chat is connected.

Click the speech bubble.

![Twitch page before login](../img/admin-twitch.png)

This is the Twitch page before anyone has logged in. The line at the top says **IRC: disconnected** and **Account: Not logged in**. **Join channel** is the chat JB2 should sit in: your streamer's Twitch name, with no `#` in front. **Bot nick** fills in after login. **Login** starts that login.

**The bot is you.** Leave Join channel empty. Click **Login** and approve on Twitch with the account you stream on. JB2 fills the bot name from that account and joins your own chat.

**The bot is a different account.** Type your streamer's login in Join channel and click **Save**. The line under the box says this is the chat to sit in, not the bot account. In the browser, log out of the streamer on Twitch so the next login is the bot. Then click **Login** and approve as the bot.

When it works, that status line shows the chat is connected, and the **Needs Twitch** pill goes away. **Connect** and **Disconnect** drop or rejoin later without logging in again. **Remove login** forgets the bot so you can log in as someone else. Join channel stays until you clear it and save.

In your Twitch chat, type `!sr` and a song name. The track should show up in the queue, the list in the first picture. What that command accepts, and the cooldowns, are in [Twitch](twitch.md) and [Requests](requests.md).

## 4. Show the song in OBS

Do this after a song plays and chat can request one.

Open the tray menu and click **Overlay Stage**.

<div class="tray-menu" data-mark="stage">
  <p>Tray menu. The marked row is Overlay Stage.</p>
</div>

![Overlay Stage, placing the panel](../img/stage.png)

This window is a mock of your stream canvas. The checkerboard is empty space. On stream that space is clear, so the game or camera shows through. The glass box is the now-playing panel. In this picture nothing is playing, so it reads **Jukeboks Paused** and tells chat how to use `!sr`. Drag the box to where you want it on stream. The little handles around it resize it. The column on the left picks the theme and how bright the panel is while a song is playing or paused. At the top right, **720p** and **1080p** set the canvas size. Pick the same size as the canvas in OBS.

Then copy the address OBS needs. Open the tray menu and click **Copy Overlay URL**.

<div class="tray-menu" data-mark="copy">
  <p>Tray menu. The marked row is Copy Overlay URL.</p>
</div>

In OBS, add a **Browser** source. Paste the address you just copied. Set Width and Height to the canvas you picked: 1920×1080 for 1080p, or 1280×720 for 720p. When you move the panel in Overlay Stage, OBS follows. You do not have to refresh the source.

The browser source looks like this:

![Now-playing panel on a clear background](../img/overlay.png)

Same panel, on a clear background, sitting where you placed it. The rest of that page is empty so your scene shows through.

More on look and placement: [Overlay](overlay.md) and [Overlay Stage](stage.md).

## Optional: Control Panel inside OBS

You can keep the Control Panel beside the preview, in OBS, instead of in its own window.

Open the tray menu and click **Home**.

<div class="tray-menu" data-mark="home">
  <p>Tray menu. The marked row is Home.</p>
</div>

On the Home page, the Control Panel card has a **Copy URL** button. Click it.

In OBS, open **Docks**, then **Custom Browser Docks**. Paste the address, name the dock Control Panel, and apply. That dock is the same Control Panel the tray opens.

## If a page will not open

The tray menu is the normal way in. If a menu item does nothing, or another program on this PC needs the address, the pages are served at port 42420:

- Home: `http://localhost:42420/`
- Control Panel: `http://localhost:42420/admin/`
- Overlay Stage: `http://localhost:42420/stage/`
- Overlay: `http://localhost:42420/overlay/`

If Windows Defender quarantines `jb2.exe`, or the program exits because that port is already in use, see [Running](running.md).
