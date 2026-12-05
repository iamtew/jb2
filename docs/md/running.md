# Running

If you installed JB2 from the MSI or the zip, start JB2. The jukebox by the clock is the menu. You can skip [Building it yourself](#building-it-yourself). Setup is in [Quick Start](quick-start.md).

The MSI installs for your Windows user only, under `%LOCALAPPDATA%\Programs\JB2` (that is `C:\Users\<you>\AppData\Local\Programs\JB2`). It does not ask for an admin login. The Start Menu shortcut is a checkbox, on by default. Settings live in `jb2.sqlite` next to that program and stay when you install a newer version.

## Windows Defender

Windows Defender can flag an unsigned `jb2.exe` with the machine-learning guess `Trojan:Win32/Sabsik.TE.A!ml`. That is a false positive. JB2 does not download or run attacker commands. A copy you just downloaded is more likely to trip it than one built on this PC.

If Defender quarantined the program: open Windows Security → Virus & threat protection → Protection history → restore / allow `jb2.exe`.

## If JB2 quits right away

JB2 stops if its port is already taken, or if `webroot` is not a folder.

The port is the number in addresses like `http://localhost:42420/`. `localhost` means this PC. The usual cause is a second copy of JB2 already running. Quit that copy from the tray, then start JB2 again.

`webroot` is the folder of pages that shipped with JB2 (Control Panel, Overlay, and the rest). It has to sit next to `jb2.exe`. If you moved only the program, move the folder back beside it.

Page addresses, if the tray menu will not open them, are in [Overview](overview.md).

## Flags

You only need these if you start `jb2.exe` yourself and want a different default. The installed app does not need them.

| Flag | Default | What it is |
|---|---|---|
| `-port` | `42420` | The number in JB2's addresses on this PC |
| `-bind` | `0.0.0.0` | Which network interfaces accept connections. `0.0.0.0` means all of them on this PC, so another computer on your network can open the pages |
| `-ytmd_host` | `localhost` | Pear fallback only: the computer where pear-desktop is running. `localhost` means this PC |
| `-ytmd_port` | `26538` | Pear fallback only: pear-desktop's port |
| `-webroot` | `webroot` next to the exe when that folder exists, otherwise `webroot` in the working directory | The pages folder |
| `-config` | `jb2.sqlite` in that same directory | The settings file |

`-ytmd_host` and `-ytmd_port` are only for the [pear-desktop](https://github.com/pear-devs/pear-desktop) fallback, not the older app named [YouTube Music Desktop](https://github.com/th-ch/youtube-music). New stores skip pear. If you turn the YouTube speaker off, the first time JB2 talks to pear-desktop the player asks you to **Allow** a program named `jb2`. Click Allow. After that, JB2 sends `Authorization: Bearer` on the player's `/api`. Overlay and Control Panel then open a live connection (`ws://…/api/v1/ws?token=`) using the token from `GET /api/ytmd`. The token stays in memory. It is not written to the settings file.

With the internal speaker on, overlay and Control Panel take now-playing from JB2 (`GET /api/events` `event: song` and `GET /api/internal/now`). `GET /api/ytmd` reports `internalPlayer: true` and no JWT.

On Windows, after the tray icon is up, JB2 opens the pages checked under Control Panel → Settings → Open on start (Home by default) and shows a tray toast unless that checkbox is off.

If you started JB2 from a command window, log lines are `YYYY-MM-DD HH:MM:SS` (local time on Windows, UTC elsewhere). Request lines are `METHOD path status` (200, 404, and so on). Routine poll GETs stay omitted.

## Settings file

`jb2.sqlite` is created if it is missing. If a `jb2.json` sits next to it and the database is empty, that JSON is imported once. The JSON file is left in place.

Control Panel → Settings can import an old JB1 `jukeboks.json` or a JB2 `jb2.json` later. See [Control Panel](admin.md).

## Version

`GET /health` is a small "is JB2 running" check on this PC. `data.version` is `{git tag}-{git hash short}`, plus `-dirty` if the build tree was dirty. Control Panel → About and the tray **About** item show that string.

## Building it yourself

This section is for compiling JB2. Stream setup does not need it.

```
just run
just build
just test
just package
just msi
just screenshots
```

`just run` is `cargo run --release`. `just screenshots` writes Control Panel and Overlay Stage screenshots into `docs/img` (starts JB2 if port 42420 is down). `just build` copies `target/release/jb2.exe` to `jb2.exe` in the repo. `just package` writes `dist/jb2.exe` and a copy of `webroot/`. `just build-dist` does that, zips `dist/jb2-<version>-win-x64.zip`, and builds `dist/jb2-<version>-win-x64.msi` using the `version` in `Cargo.toml`. `just msi` is package plus the MSI only; both need WiX 5 on PATH (`dotnet tool install -g wix`). `just icon` rebuilds `webroot/img/jukeboks.ico` from the PNG and the tray menu PNGs from `src/tray_icons/` (needs ImageMagick).

### Release

Windows zip and MSI come from GitHub Actions (`.github/workflows/dist.yml`). Run it from the Actions tab for artifacts only, or push a numeric tag such as `0.0.1` (no `v` prefix) to build and publish a GitHub Release with the zip and MSI attached.

The `dist` artifact is `jb2-<version>-win-x64.zip` and `jb2-<version>-win-x64.msi`.

After each zip and MSI, submit those exact files at [Microsoft Security Intelligence](https://www.microsoft.com/en-us/wdsi/filesubmission) as a software developer, “I believe this file is incorrectly detected,” with source `https://github.com/iamtew/jb2`. Cloud definitions usually catch up in 1–5 days for that hash only. A freshly downloaded Actions zip is more likely to trip Defender than a local `just build` / `cargo run --release`.
