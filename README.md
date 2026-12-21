# JB2

Viewers type `!sr` in Twitch chat, the song plays from YouTube Music, and a now-playing panel sits on stream. JB2 plays the audio itself.

Stream setup: [Quick Start](docs/md/quick-start.md). The same pages are the product site in [`docs/`](docs/index.html) (GitHub Pages from the `/docs` folder on `master`). Building from source is below.

## Run

```
just run
just build
just test
just package
just msi
just screenshots
```

Flags: `-port`, `-bind`, `-webroot`, `-config`, `-quiet`.

`just screenshots` writes Control Panel and Overlay Stage screenshots into `docs/img`. It starts JB2 on port `42420` with `dev/jb2.sqlite` and `-quiet`. If that port is already taken, it does not start.

## Release

Windows zip and per-user MSI come from GitHub Actions (`.github/workflows/dist.yml`). Run it from the Actions tab for artifacts only, or push a numeric tag such as `0.0.1` (no `v` prefix) to build and publish a GitHub Release with the zip and MSI attached. `<version>` is the `version` in `Cargo.toml`.

The `dist` artifact holds `jb2-<version>-win-x64.zip` (`jb2.exe` and `webroot/`) and `jb2-<version>-win-x64-installer.msi`. The MSI installs to `%LOCALAPPDATA%\Programs\JB2` (no admin). The Start Menu shortcut is a checkbox, on by default. `jb2.sqlite` is created next to the installed exe and is left in place on upgrade.

After a tag release, the job writes `docs/releases.json` (latest asset filenames, no source tarballs) so the site Download button can link the installer and the zip directly.

`just build-dist` on Windows writes the same zip and MSI (and the unpacked `dist/` tree). `just msi` needs WiX 5 on PATH (`dotnet tool install -g wix`).

Defender may flag unsigned `jb2.exe` with `Trojan:Win32/Sabsik.TE.A!ml` (machine-learning false positive). Restore/allow it, then submit the release files to Microsoft; see [Running](docs/md/running.md).

## License

MIT. See [LICENSE](LICENSE). Third-party software, icons, and fonts: [CREDITS.md](CREDITS.md).
