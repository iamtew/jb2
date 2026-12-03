# Dump Control Panel tabs, Overlay Stage, and Overlay into docs/img.
# Reuses JB2 when :42420 already answers. Kills only the process this script started.
param(
    [int]$Port = 42420
)

$ErrorActionPreference = 'Stop'
$root = Split-Path $PSScriptRoot -Parent
$outDir = Join-Path $root 'docs\img'
$base = "http://127.0.0.1:$Port"
$edgeDir = Join-Path $env:TEMP 'jb2-shots-edge'

function Test-Health {
    # curl fails fast when the port is closed. Invoke-WebRequest can sit until its timeout.
    # Local Continue: pwsh turns curl's stderr into a terminating error under Stop.
    $ErrorActionPreference = 'Continue'
    $PSNativeCommandUseErrorActionPreference = $false
    & curl.exe -fsS -m 3 -o NUL "$base/health" *> $null
    return $LASTEXITCODE -eq 0
}

function Find-Browser {
    $candidates = @(
        "$env:ProgramFiles\Microsoft\Edge\Application\msedge.exe",
        "${env:ProgramFiles(x86)}\Microsoft\Edge\Application\msedge.exe",
        "$env:ProgramFiles\Google\Chrome\Application\chrome.exe",
        "${env:ProgramFiles(x86)}\Google\Chrome\Application\chrome.exe"
    )
    foreach ($p in $candidates) {
        if ($p -and (Test-Path -LiteralPath $p)) { return $p }
    }
    throw 'msedge.exe or chrome.exe not found'
}

function Start-Jb2 {
    # cwd must be the repo: webroot is relative when the exe has none beside it.
    $exe = @(
        (Join-Path $root 'target\release\jb2.exe'),
        (Join-Path $root 'jb2.exe')
    ) | Where-Object { Test-Path -LiteralPath $_ } | Select-Object -First 1
    if ($exe) {
        return Start-Process -FilePath $exe -WorkingDirectory $root -PassThru -WindowStyle Hidden
    }
    $cargo = Get-Command cargo -ErrorAction SilentlyContinue
    if (-not $cargo) { throw 'jb2.exe not built and cargo is not on PATH' }
    return Start-Process -FilePath $cargo.Source -ArgumentList @('run', '--release') -WorkingDirectory $root -PassThru -NoNewWindow
}

function Wait-Health {
    $deadline = (Get-Date).AddMinutes(3)
    while ((Get-Date) -lt $deadline) {
        if (Test-Health) { return }
        Start-Sleep -Seconds 1
    }
    throw "JB2 did not answer $base/health"
}

function Save-Shot {
    param($Browser, $Size, $Name, $Url)
    $path = Join-Path $outDir $Name
    if (Test-Path -LiteralPath $path) { Remove-Item -LiteralPath $path -Force }
    # Classic headless, not headless=new: that build's msedge.exe exits before the shot is written.
    # Own profile so a running Edge does not lock the default one.
    $proc = Start-Process -FilePath $Browser -Wait -PassThru -WindowStyle Hidden -ArgumentList @(
        '--headless', '--disable-gpu', '--hide-scrollbars', '--no-first-run', '--disable-extensions',
        '--force-device-scale-factor=1', "--user-data-dir=$edgeDir", "--window-size=$Size",
        "--screenshot=$path", $Url
    )
    if ($proc.ExitCode -ne 0 -or -not (Test-Path -LiteralPath $path) -or (Get-Item -LiteralPath $path).Length -lt 1000) {
        throw "empty screenshot: $Name (exit $($proc.ExitCode))"
    }
    Write-Host $Name
}

if (-not (Test-Path -LiteralPath $outDir)) {
    throw "missing $outDir"
}

$started = $null
try {
    if (Test-Health) {
        Write-Host "JB2 already up on $base"
    } else {
        Write-Host "starting JB2 on $base"
        $started = Start-Jb2
        Wait-Health
    }
    $browser = Find-Browser
    # Half of 1440: a side dock, not a full window. Stage stays wide.
    $dock = '720,900'
    $stage = '1440,900'
    $shots = @(
        @{ Name = 'admin-queue.png'; Url = "$base/admin/#queue"; Size = $dock },
        @{ Name = 'admin-search.png'; Url = "$base/admin/#search"; Size = $dock },
        @{ Name = 'admin-seed.png'; Url = "$base/admin/#seed"; Size = $dock },
        @{ Name = 'admin-chat.png'; Url = "$base/admin/#chat"; Size = $dock },
        @{ Name = 'admin-commands.png'; Url = "$base/admin/#commands"; Size = $dock },
        @{ Name = 'admin-twitch.png'; Url = "$base/admin/#twitch"; Size = $dock },
        @{ Name = 'admin-settings.png'; Url = "$base/admin/#settings"; Size = $dock },
        @{ Name = 'admin-api.png'; Url = "$base/admin/#api"; Size = $dock },
        @{ Name = 'admin-about.png'; Url = "$base/admin/#about"; Size = $dock },
        @{ Name = 'stage.png'; Url = "$base/stage/"; Size = $stage },
        @{ Name = 'overlay.png'; Url = "$base/overlay/"; Size = '1920,1080' }
    )
    foreach ($shot in $shots) {
        Save-Shot $browser $shot.Size $shot.Name $shot.Url
    }
} finally {
    if ($started) {
        & taskkill.exe /PID $started.Id /T /F | Out-Null
    }
    if (Test-Path -LiteralPath $edgeDir) {
        Remove-Item -LiteralPath $edgeDir -Recurse -Force -ErrorAction SilentlyContinue
    }
}
