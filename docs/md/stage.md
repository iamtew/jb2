# Overlay Stage

This is where you place the now-playing panel and pick how it looks. OBS follows as you drag. Open it from the tray: **Overlay Stage**.

<div class="tray-menu" data-mark="stage">
  <p>Tray menu. The marked row is Overlay Stage.</p>
</div>

![Overlay Stage, placing the panel](../img/stage.png)

This window is a picture of the stream canvas. The checkerboard is empty space. On stream that space is clear, so the scene shows through. The glass box is the now-playing panel. In this picture nothing is playing, so it reads **Jukeboks Paused**. If it reads **NO SIGNAL**, the now-playing feed is down. Restart JB2. See [Overlay](overlay.md).

Drag the box to where you want it. The handles resize it. The left column is the theme and how bright the panel is. **720p** and **1080p** at the top right set the canvas size. Match that to the canvas in OBS. If the sizes differ, the panel will not sit where Stage showed it.

OBS uses the [Overlay](overlay.md) as a browser source. **Copy Overlay URL** in the tray, and the same button on this page, copies the address. The address itself is in [Overview](overview.md) if you need to type it. `localhost` in that address means this PC. OBS on another computer uses this PC's LAN IP in place of `localhost`.

Dragging, resizing, or changing look (theme including glass, seek, opacities — how see-through the panel is — pulse, glass on or off) updates `/overlay/` live over `GET /api/events` (`event: overlay`). Overlay, Overlay Stage, and the Control Panel in the same browser share that stream. Releasing the pointer saves position and size. Look settings save immediately. The saved layout is `overlayLayout` in the settings file, `jb2.sqlite`, next to the program. The panel shows the live track (artist, title, `requested by Name` on the third line when a viewer asked, seek), same as [`/overlay/`](overlay.md): playing, paused, or no signal. That third line is hidden when nobody asked.

## Canvas

| Size | Pixels |
|---|---|
| 1080p (default) | 1920×1080 |
| 720p | 1280×720 |

The window scales that canvas to fit. The numbers you drag in stay in canvas pixels, so a browser source of the same size lands where Stage shows it.

The top bar picks 720p/1080p, the framing grid, Snap, and Copy Overlay URL. Framing grids are guides for you. They are not drawn in OBS. The left sidebar **Layers** stack is front to back. Click a row to edit that box. Overlay handles are cyan; visualizer handles are magenta. Grip reorders. Eye hides. Plus adds a visualizer, a spectrum drawn from what is playing (max 8). Trash removes a visualizer except the last one.

## Look

These are the controls in the left column and the top bar.

Theme, seek style, seek direction, playing/paused opacity, pulse, glass, and the spectrum layers. Each overlay look control has a refresh back to default, plus reset size. The number sits on the track. Seek direction, visualizer style, and color direction are buttons. Hide Overlay with the eye to grey those controls. Hide a visualizer the same way; its style controls grey out. The status line is the visualizer state. **Smoothing** is how fast the spectrum falls back down (0–1), also shared. Any unhidden visualizer reads JB2 playback (`audioVisualizer.enabled`). Other apps on the same output device do not move it. **Style** is Bands, Wave, Dots, Trail, or Warp. **Bands** is 1–32 (resampled from playback). **Color** follows the seek gradient or picks one of those gradients. **Direction** is left→right, right→left, bottom→top, or top→bottom (`colorDir`). **Mirror** reflects bands, the wave, the dots, Trail, and Warp across the midline. **Peak fall** draws a cap that snaps to a new high; 0 hides it, positive drops toward the bar, negative flies up (docs-index gravity). On Trail the absolute value is wake length (0 is the live line only). Each of those has a refresh control back to default (bands style, 16 bands, follow seek, left→right, smoothing 0.35, mirror off, peak fall 0.35). Each visualizer is its own box (`vizLayers[]` `x` `y` `w` `h`) with the same corner and edge handles as the panel. OBS follows the stack. Dragging the panel does not move them. Resize **scales** the whole panel from a 500px design width so type, padding, and the seek bar stay in proportion. Themes change look only (colors, type, fill, and a PixiJS effect behind the panel). If that effect cannot draw, the text still shows. The widget structure stays artist / title / `requested by Name` / seek bar. The third line is hidden when nobody asked. Glass off hides that halo.

| Theme | Look |
|---|---|
| LCD Glass | Translucent blue glass, Better VCR |
| Smoke Glass | Translucent gray glass, Better VCR |
| Rose Glass | Translucent rose glass, Better VCR |
| Jade Glass | Translucent teal glass, Better VCR |
| Violet Glass | Translucent purple glass, Better VCR |
| Ember Glass | Translucent amber glass, Better VCR |
| Lower Third | Opaque charcoal chyron, Geist |
| Amber Terminal | Black slab, amber Better VCR |
| Crypt | Black / blood, Flapdoodle, red bloom |
| Fraktur | Parchment, Germania One, gold ember |
| Konstrukt | Black slab, red bar, Konstruktor flash |
| Street | Asphalt, Streetmark, neon outline |
| Drop | Candy glass, Lemondrop, pastel bloom |
| Capsule | Mint pill, Pill Gothic 600mg, inner glow |
| Poster | Orange / cyan slab, Londrina Solid |

The font comes with the theme. Stage has no font dropdown. See [Typography](typography.md).

Seek styles: Sesh Sofa (yellow/red), Ice, Magenta, White, Sunset, Forest, Gold, Lava, Ocean, Candy, Ultraviolet, Acid, Copper, Cherry, Vapor, Graphite, Honey. **Seek direction** is left→right, right→left, bottom→top, or top→bottom (`seekDir`, default `lr`). White is a solid fill, so direction does nothing.

Framing grids are Stage-only (not drawn in OBS). Toggle any mix of thirds, center, golden, broadcast safe (action ~90% / title ~80%), and 4×4; uncheck all for off. With **Snap** on (default), the active box snaps to the union of the selected grid lines and to the other box’s edges and center. Uncheck Snap to drag freely. `grid` is a comma-separated list (`center,thirds` default) or `off`. `snap` is on or off (default on). An old saved value `thirds-center` still loads as thirds + center.

## Saved layout

The addresses and field names below are the saved layout. You do not need them to place the panel. They are for Streamer.bot, another tool on this PC or on your LAN, or for reading what JB2 stored.

| Path | Role |
|---|---|
| `GET /api/overlay` | live layout |
| `PUT /api/overlay` | same fields; `save: true` writes the settings file. Omit or `false` while dragging. |

Layout fields: `{ x, y, canvasW, canvasH, theme, seekStyle, seekDir, playingOpacity, pausedOpacity, panelW, panelH, pulse, glass, grid, snap, overlayHidden, layers, vizLayers }`. `grid` is a sorted comma list of `thirds`, `center`, `golden`, `safe`, `quad`, or `off`. `snap` is Stage-only (OBS ignores it). `panelW` is the visual width; the widget is always 500px internally and scaled. `panelH` is unused for paint (height follows content × scale). `layers` is front-to-back ids (`overlay` plus viz ids). `vizLayers` is 1–8 spectrum boxes. Overlay query `?pulse=` and `?bg=0` still override pulse and glass when present.
