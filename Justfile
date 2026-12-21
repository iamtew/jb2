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

# dev server on 42420 (empty dev/jb2.sqlite if missing)
run:
    $root = (Resolve-Path .).Path; cargo run --release -- -webroot "$(Join-Path $root 'webroot')" -config "$(Join-Path (Join-Path $root 'dev') 'jb2.sqlite')"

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

# Hot 100 search. n=0|N official=0|1 user=0|1 seed=1 delay=1 fresh=0|1
hot100 *args='':
    $n = '0'; $official = ''; $user = ''; $seed = '1'; $delay = '1'; $fresh = '0'; \
    if ('{{args}}' -ne '') { \
      foreach ($arg in -split '{{args}}') { \
        if ($arg -match '^(n|official|user|seed|delay|fresh)=(.*)$') { \
          Set-Variable -Name $Matches[1] -Value $Matches[2] \
        } else { \
          Write-Error "unknown hot100 option '$arg'. use n=20 official=0|1 user=0|1 seed=1 delay=1 fresh=0|1"; \
          exit 1 \
        } \
      } \
    }; \
    if (-not (Test-Path -LiteralPath 'dev\jb2.sqlite')) { Write-Error 'missing dev/jb2.sqlite. just copy-dev or just run, then stop the server'; exit 1 }; \
    if (-not (Test-Path -LiteralPath 'dev\youtube.cookies')) { Write-Error 'dev/youtube.cookies is missing. log in with just run, then stop the server'; exit 1 }; \
    $env:HOT100_DELAY_SECS = $delay; \
    if ($official -ne '') { $env:HOT100_OFFICIAL = $official } else { Remove-Item Env:HOT100_OFFICIAL -ErrorAction SilentlyContinue }; \
    if ($user -ne '') { $env:HOT100_USER = $user } else { Remove-Item Env:HOT100_USER -ErrorAction SilentlyContinue }; \
    if ($n -eq '0') { \
      Remove-Item Env:HOT100_LIST -ErrorAction SilentlyContinue; \
      $results = 'target\hot100-10y-results.jsonl' \
    } else { \
      & .\scripts\hot100-sample.ps1 -Count $n -Seed $seed; \
      if (-not $?) { exit 1 }; \
      $env:HOT100_LIST = 'target\hot100-sample.jsonl'; \
      $results = 'target\hot100-sample-results.jsonl' \
    }; \
    $env:HOT100_RESULTS = $results; \
    if ($fresh -eq '1' -and (Test-Path -LiteralPath $results)) { Remove-Item -LiteralPath $results -Force }; \
    Write-Host "hot100 n=$n seed=$seed delay=${delay}s fresh=$fresh official=$official user=$user -> $results"; \
    cargo test --release hot100_mixed_search_picks_the_chart_artist -- --ignored --nocapture; \
    if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }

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
    $ver = ([regex]::Match((Get-Content Cargo.toml -Raw), '(?m)^version = "([^"]+)"')).Groups[1].Value; if (-not $ver) { Write-Error "no version in Cargo.toml"; exit 1 }; $payload = (Resolve-Path '{{output_dir}}').Path; wix build -wx -arch x64 -ext WixToolset.UI.wixext -b "payload=$payload" -d Version=$ver -o "{{output_dir}}\jb2-$ver-win-x64-installer.msi" packaging/jb2.wxs; if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }

# package then check dist files
verify-package:
    @just package
    if (-not (Test-Path {{output_dir}}/{{binary}})) { Write-Error "missing exe"; exit 1 }
    if (-not (Test-Path {{output_dir}}/webroot/admin/index.html)) { Write-Error "missing admin"; exit 1 }
    if (-not (Test-Path {{output_dir}}/webroot/overlay/index.html)) { Write-Error "missing overlay"; exit 1 }
