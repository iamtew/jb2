# Overlay

This is the page OBS shows. In the tray, **Copy Overlay URL** copies its address. **Overlay** opens the page itself.

<div class="tray-menu" data-mark="copy">
  <p>Tray menu. The marked row is Copy Overlay URL.</p>
</div>

Use it as an OBS browser source. It shows play/pause state, artist, title, album, and a progress bar. Long lines scroll. After pause, the last track holds for about 2s, then Paused shows centered `Jukeboks Paused` and, when Twitch chat commands are on, `Add song with !sr <song / URL>`. A down pear-desktop WebSocket shows **NO SIGNAL**.

Look (theme including glass themes, seek style, seek direction, opacities, size, pulse, glass) comes from JB2 `overlayLayout`, same as position. Overlay Stage writes it; this page applies `GET /api/overlay` then `event: overlay` on `GET /api/events`. Look changes follow live; do not refresh OBS to pick up a theme. Set the OBS browser source to the same canvas size (1920×1080 or 1280×720). See [Overlay Stage](stage.md).

Each theme paints a small PixiJS FX layer behind the widget (scan, motes, neon, and so on). Type and the seek bar stay HTML. Text-only (`glass` off or `?bg=0`) hides the FX. If WebGL fails, the canvas is removed and CSS look still works.

Each visualizer is a Pixi `.viz-layer` box from `overlayLayout.vizLayers` (position, look, hide). They share `GET /sse/audio`. Style is `bands`, `wave`, `dots`, `trail`, or `warp`, colored by that layer’s `color` (or the live seek when empty). `colorDir` is `lr`, `rl`, `tb`, or `bt`. Peak caps follow `peakFall` (0 off, positive drops, negative flies up); on Trail the absolute value is wake length. Overlay Stage owns the stack. This page follows `event: overlay` for look and boxes, and `event: audioVisualizer` for capture on/off. Capture errors and a hidden layer skip drawing. `overlayHidden` hides the now-playing panel. The panel does not move the drawing.

Playback does not come from JB2. The page opens a WebSocket to [pear-desktop](https://github.com/pear-devs/pear-desktop):

`ws://<host>:26538/api/v1/ws?token=` (token from JB2 `GET /api/ytmd`)

`<host>` is the page hostname, unless you override it. JB2 only serves the HTML.

LCD Glass, Smoke Glass, Rose Glass, Jade Glass, Violet Glass, Ember Glass, and Amber Terminal use Better VCR. Lower Third uses Geist. Crypt, Fraktur, Konstrukt, Street, Drop, Capsule, and Poster each pick a catalog face. Faces are local; see [Typography](typography.md) and [Credits](credits.md).

## Query

| Param | Default | Effect |
|---|---|---|
| `host` | page hostname, or `localhost` | pear-desktop host |
| `port` | `26538` | pear-desktop port |
| `pulse` | from layout (`3`) | progress pulse, clamped to 0–10; set this to override Stage |
| `bg` | from layout | `0` or `false` is text only; set this to override Stage |
| `dev` | off | `true` shows a checkerboard and the raw event log under the panel |

Example: `http://localhost:42420/overlay/?bg=0&pulse=0`
