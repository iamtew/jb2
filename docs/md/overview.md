# Overview

JB2 gives you Twitch song requests, an on-stream now-playing panel, and a Control Panel. It plays YouTube Music itself. Setup is in [Quick Start](quick-start.md). 

Click the jukebox icon by the clock. That menu is how you open JB2. If you do not see the icon, click the `^` arrow in that corner.

<div class="tray-menu">
  <p>The JB2 system tray menu: Home, Control Panel, Overlay Stage, Overlay, Copy Overlay URL, About, Restart, and Quit.</p>
</div>

- **Home** is a page of cards for the other windows, with a **Copy URL** button on each card.
- **Control Panel** is the queue, Twitch, seed playlists, and settings. See [Control Panel](admin.md).
- **Overlay Stage** is where you place the now-playing panel. OBS follows as you drag. See [Overlay Stage](stage.md).
- **Overlay** opens that panel by itself, the way a browser source shows it. See [Overlay](overlay.md).
- **Copy Overlay URL** copies the address OBS needs. That address is `http://127.0.0.1:{port}/overlay/` on this PC. OBS on another computer on the LAN uses this PC's LAN IP in place of `127.0.0.1`.
- **About**, **Restart**, and **Quit** show the version, start JB2 again, and close it.

Twitch `!sr` and Streamer.bot use the same song-request path as the Control Panel. See [Twitch](twitch.md), [Requests](requests.md), and [HTTP](http.md).

![Control Panel, on the queue page](../img/admin-queue.png)

The Control Panel opens on the queue. The top bar is the player: time, current track, seek, play and skip, and a box to request a song. The list under it is what is still to come. **Music**, **Twitch**, and **Jukeboks** along the bottom open the other pages. Twitch login is under **Twitch**; live chat is **Chat** in that same list. The pill in the corner reads **Needs Twitch** until chat is connected.

![Overlay Stage, placing the panel](../img/stage.png)

Overlay Stage is a picture of the stream canvas. The checkerboard is empty space, and on stream that space is clear. The glass box is the now-playing panel. In this picture nothing is playing, so it reads **Jukeboks Paused**. Drag the box. The left column is the look. **720p** and **1080p** at the top right set the canvas size. Pick the same size as the canvas in OBS.

JB2 plays the audio on this PC. Age-gated tracks need Login on Control Panel → YouTube. JB2 remembers settings in a file named `jb2.sqlite`, next to the program. The pages (Home, Control Panel, Overlay Stage, Overlay) are served on this computer and on your LAN, not on the internet. Default bind is `0.0.0.0`. There is no password. Ports, startup flags, and the raw addresses are in [Running](running.md) and [HTTP](http.md).

## If a page will not open

The tray menu is the normal way in. If a menu item does nothing, or another program needs the address, type it into a browser. `localhost` means this PC. Another computer on the LAN uses this PC's LAN IP in place of `localhost`. The number is the port, `42420` unless you changed it:

- Home: `http://localhost:42420/`
- Control Panel: `http://localhost:42420/admin/`
- Overlay Stage: `http://localhost:42420/stage/`
- Overlay: `http://localhost:42420/overlay/`

`/overlay`, `/stage`, and `/admin` without a trailing slash redirect to the slash form so the page can load its files.

If Windows Defender quarantines `jb2.exe`, or JB2 exits because that port is already in use, see [Running](running.md).

## Website

The markdown in this folder is the operator manual. `docs/index.html` is the product landing page. `docs/docs.html` renders these files. GitHub Pages serves the `docs/` folder as-is (branch `master`, folder `/docs`). `docs/.nojekyll` is there so Jekyll does not rewrite the markdown.
