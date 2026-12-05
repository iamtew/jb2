# Overlay

This is the page OBS shows: artist, title, album, play or pause, and a progress bar. In the tray, **Copy Overlay URL** copies its address. **Overlay** opens the page itself, so you can check it before it goes on stream.

<div class="tray-menu" data-mark="copy">
  <p>Tray menu. The marked row is Copy Overlay URL.</p>
</div>

Add it as an OBS browser source. Long lines scroll. After pause, the last track holds for about 2s, then Paused shows centered `Jukeboks Paused` and, when Twitch chat commands are on, `Add song with !sr <song / URL>`.

**NO SIGNAL** means the now-playing feed is down. With the internal speaker, Restart JB2. With the pear fallback, [pear-desktop](https://github.com/pear-devs/pear-desktop) is closed or you have not clicked **Allow**. See [Quick Start](quick-start.md).

Theme, seek style, seek direction, brightness, size, pulse, and glass come from the layout JB2 saved (`overlayLayout`), same as position. You change those in Overlay Stage. This page picks them up live. Do not refresh the OBS source to see a new theme. Set the browser source to the same canvas size you picked in Stage: 1920×1080 or 1280×720. If the sizes differ, the panel will not sit where Stage showed it. See [Overlay Stage](stage.md).

## Saved look and addresses

The rest of this page is how that look is stored and which addresses the page uses. You do not need it to put the panel on stream. If a fancy background cannot draw, the text still shows.

Each theme paints a small PixiJS effect behind the widget (scan, motes, neon, and so on). Type and the seek bar stay HTML. Text-only (`glass` off, or `?bg=0` on the address) hides the effect. If WebGL fails, the effect canvas is removed and the CSS look still works.

Each visualizer is a Pixi `.viz-layer` box from `overlayLayout.vizLayers` (position, look, hide). They share `GET /sse/audio`, a live stream of the audio levels on this PC. Style is `bands`, `wave`, `dots`, `trail`, or `warp`, colored by that layer’s `color` (or the live seek when empty). `colorDir` is `lr`, `rl`, `tb`, or `bt`. Overlay Stage shows those as left to right, right to left, bottom to top, and top to bottom. Peak caps follow `peakFall` (0 off, positive drops, negative flies up); on Trail the absolute value is wake length. Overlay Stage owns the stack. This page follows `event: overlay` on `GET /api/events` for look and boxes, and `event: audioVisualizer` for capture on/off. Capture errors and a hidden layer skip drawing. `overlayHidden` hides the now-playing panel. The panel does not move the drawing.

Playback comes from JB2 when the internal speaker is on: `GET /api/ytmd` reports `internalPlayer: true`, then the page uses `GET /api/events` (`event: song`) and `GET /api/internal/now`. The pear fallback still opens a WebSocket:

`ws://<host>:26538/api/v1/ws?token=` (token from JB2 `GET /api/ytmd`)

`<host>` is the page hostname, unless you override it. `localhost` means this PC. `host` and `port` on the overlay address apply only to that fallback.

LCD Glass, Smoke Glass, Rose Glass, Jade Glass, Violet Glass, Ember Glass, and Amber Terminal use Better VCR. Lower Third uses Geist. Crypt, Fraktur, Konstrukt, Street, Drop, Capsule, and Poster each pick a catalog face. Faces are local; see [Typography](typography.md) and [Credits](credits.md). There is no font dropdown. The theme brings the font.

## Query

Optional bits you can add to the overlay address. A normal OBS source does not need them. Stage already saves pulse and glass.

| Param | Default | Effect |
|---|---|---|
| `host` | page hostname, or `localhost` | Pear fallback host. `localhost` is this PC |
| `port` | `26538` | Pear fallback port |
| `pulse` | from layout (`3`) | progress pulse, clamped to 0–10; set this to override Stage |
| `bg` | from layout | `0` or `false` is text only; set this to override Stage |
| `dev` | off | `true` shows a checkerboard and the raw event log under the panel |

Example: `http://localhost:42420/overlay/?bg=0&pulse=0`
