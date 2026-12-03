# JB2

Local control plane for [YouTube Music Desktop (pear-desktop)](https://github.com/pear-devs/pear-desktop): Twitch song requests, an OBS overlay, Overlay Stage, a canvas spectrum layer, and a Control Panel. For [pear-desktop](https://github.com/pear-devs/pear-desktop), not the original [YouTube Music Desktop](https://github.com/th-ch/youtube-music).

Documentation: [docs/md/overview.md](docs/md/overview.md). The same pages are the product site in [`docs/`](docs/index.html) (GitHub Pages from the `/docs` folder on `master`).

## Run

```
just run
just build
just test
just package
just msi
just screenshots
```

Flags: `-port`, `-bind`, `-ytmd_host`, `-ytmd_port`, `-webroot`, `-config`. pear-desktop API auth: first run pops Allow (`id=jb2`).

`just screenshots` writes Control Panel, Overlay Stage, and Overlay screenshots into `docs/img` (starts JB2 if port 42420 is down).

## Release

Windows zip and per-user MSI come from GitHub Actions (`.github/workflows/dist.yml`). Run it from the Actions tab for artifacts only, or push a numeric tag such as `0.0.1` (no `v` prefix) to build and publish a GitHub Release with the zip and MSI attached. `<version>` is the `version` in `Cargo.toml`.

The `dist` artifact holds `jb2-<version>-win-x64.zip` (`jb2.exe` and `webroot/`) and `jb2-<version>-win-x64.msi`. The MSI installs to `%LOCALAPPDATA%\Programs\JB2` (no admin). The Start Menu shortcut is a checkbox, on by default. `jb2.sqlite` is created next to the installed exe and is left in place on upgrade.

`just build-dist` on Windows writes the same zip and MSI (and the unpacked `dist/` tree). `just msi` needs WiX 5 on PATH (`dotnet tool install -g wix`).

Defender may flag unsigned `jb2.exe` with `Trojan:Win32/Sabsik.TE.A!ml` (machine-learning false positive). Restore/allow it, then submit the release files to Microsoft; see [Running](docs/md/running.md).

## License

MIT. See [LICENSE](LICENSE). Third-party software, icons, and fonts: [CREDITS.md](CREDITS.md).
