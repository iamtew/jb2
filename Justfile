set shell := ["powershell.exe", "-NoProfile", "-Command"]

binary := "jb2.exe"
output_dir := "dist"

# list recipes
default:
    just --list

# ico and tray pngs (needs magick)
icon:
    magick webroot/img/jukeboks.png -background none -define icon:auto-resize=256,48,32,16 webroot/img/jukeboks.ico
    New-Item -ItemType Directory -Force -Path docs/img/tray | Out-Null; foreach ($n in @('home','settings','artboard','device-tv','copy','info-circle','refresh','x')) { magick -background none "src/tray_icons/$n.svg" -resize 32x32 "src/tray_icons/$n.png"; Copy-Item "src/tray_icons/$n.png" "docs/img/tray/$n.png" -Force }

# release build copied to jb2.exe
build:
    cargo build --release
    Copy-Item -Path target/release/jb2.exe -Destination {{binary}} -Force

# remove target, jb2.exe, and dist
clean:
    cargo clean
    if (Test-Path {{binary}}) { Remove-Item {{binary}} -Force }
    if (Test-Path {{output_dir}}) { Remove-Item {{output_dir}} -Recurse -Force }

# dev server on 42421 (empty dev/jb2.sqlite if missing)
run:
    $root = (Resolve-Path .).Path; cargo run --release -- -webroot "$(Join-Path $root 'webroot')" -config "$(Join-Path (Join-Path $root 'dev') 'jb2.sqlite')" -port 42421 -bind 127.0.0.1

# copy live sqlite and cookies into dev/
copy-dev:
    $root = (Resolve-Path .).Path; \
    $dev = Join-Path $root 'dev'; \
    New-Item -ItemType Directory -Force -Path $dev | Out-Null; \
    $installed = Join-Path (Join-Path $env:LOCALAPPDATA 'Programs') 'JB2'; \
    $sourceDir = $null; \
    if (Test-Path -LiteralPath (Join-Path $installed 'jb2.sqlite')) { $sourceDir = $installed } \
    elseif (Test-Path -LiteralPath (Join-Path $root 'jb2.sqlite')) { $sourceDir = $root }; \
    if (-not $sourceDir) { Write-Error 'no live jb2.sqlite'; exit 1 }; \
    foreach ($n in @('jb2.sqlite','jb2.sqlite-wal','jb2.sqlite-shm','youtube.cookies')) { \
      $dst = Join-Path $dev $n; \
      if (Test-Path -LiteralPath $dst) { Remove-Item -LiteralPath $dst -Force }; \
      $src = Join-Path $sourceDir $n; \
      if (Test-Path -LiteralPath $src) { Copy-Item -LiteralPath $src -Destination $dst -Force } \
    }

# screenshots into docs/img
screenshots:
    & .\scripts\docs-shots.ps1

# cargo test
test:
    cargo test

# cargo fmt
fmt:
    cargo fmt

# dist/jb2.exe and webroot
package:
    if (Test-Path {{output_dir}}) { Remove-Item {{output_dir}} -Recurse -Force }
    New-Item -ItemType Directory -Path {{output_dir}} -Force | Out-Null
    cargo build --release
    Copy-Item -Path target/release/jb2.exe -Destination {{output_dir}}/{{binary}} -Force
    Copy-Item -Path webroot -Destination {{output_dir}}/webroot -Recurse -Force

# zip and msi from package
build-dist: package
    $ver = ([regex]::Match((Get-Content Cargo.toml -Raw), '(?m)^version = "([^"]+)"')).Groups[1].Value; if (-not $ver) { Write-Error "no version in Cargo.toml"; exit 1 }; Compress-Archive -Path '{{output_dir}}\{{binary}}','{{output_dir}}\webroot' -DestinationPath "{{output_dir}}\jb2-$ver-win-x64.zip" -Force
    @just msi-only

# per-user msi (needs wix)
msi: package
    @just msi-only

# msi from existing dist
msi-only:
    if (-not (Get-Command wix -ErrorAction SilentlyContinue)) { Write-Error "wix not on PATH. Install: dotnet tool install -g wix"; exit 1 }
    $ver = ([regex]::Match((Get-Content Cargo.toml -Raw), '(?m)^version = "([^"]+)"')).Groups[1].Value; if (-not $ver) { Write-Error "no version in Cargo.toml"; exit 1 }; $payload = (Resolve-Path '{{output_dir}}').Path; wix build -wx -arch x64 -ext WixToolset.UI.wixext -b "payload=$payload" -d Version=$ver -o "{{output_dir}}\jb2-$ver-win-x64.msi" packaging/jb2.wxs; if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }

# package then check dist files
verify-package:
    @just package
    if (-not (Test-Path {{output_dir}}/{{binary}})) { Write-Error "missing exe"; exit 1 }
    if (-not (Test-Path {{output_dir}}/webroot/admin/index.html)) { Write-Error "missing admin"; exit 1 }
    if (-not (Test-Path {{output_dir}}/webroot/overlay/index.html)) { Write-Error "missing overlay"; exit 1 }
