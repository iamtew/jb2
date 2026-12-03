# Dump Control Panel tabs, Overlay Stage, and Overlay into docs/img.
# Reuses JB2 when :42420 already answers. Kills only the process this script started.
param(
    [int]$Port = 42420,
    # File name in docs/img, for example admin-search.png. Empty shoots every page.
    [string]$Only = ''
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

function Wait-Queue {
    # First shots otherwise land on "Waiting for pear-desktop" and Queue (0).
    # ponytail: 60s then shoot anyway. Pear-desktop Allow can take longer than this.
    $deadline = (Get-Date).AddSeconds(60)
    while ((Get-Date) -lt $deadline) {
        $ErrorActionPreference = 'Continue'
        $PSNativeCommandUseErrorActionPreference = $false
        $raw = & curl.exe -fsS -m 3 "$base/api/queue" 2>$null
        if ($LASTEXITCODE -eq 0 -and $raw) {
            try {
                $data = ($raw | ConvertFrom-Json).data
                $n = @($data.items | Where-Object { $_ }).Count
                if ($data.status -eq 'ok' -and $n -gt 0) {
                    Write-Host "pear-desktop queue ready ($n)"
                    return
                }
            } catch {
                # Body was not the queue envelope yet.
            }
        }
        Start-Sleep -Seconds 1
    }
    Write-Host 'pear-desktop queue not ready; shooting anyway'
}

function Send-Cdp($ws, $id, $method, $params, $ct) {
    $payload = @{ id = $id; method = $method }
    if ($null -ne $params) { $payload.params = $params }
    $bytes = [Text.Encoding]::UTF8.GetBytes(($payload | ConvertTo-Json -Compress -Depth 8))
    $task = $ws.SendAsync([ArraySegment[byte]]::new($bytes), [Net.WebSockets.WebSocketMessageType]::Text, $true, $ct)
    if (-not $task.Wait(10000)) { throw "devtools send timed out: $method" }
}

function Read-Cdp($ws, $ct) {
    $ms = New-Object System.IO.MemoryStream
    do {
        $buf = New-Object byte[] 65536
        $task = $ws.ReceiveAsync([ArraySegment[byte]]::new($buf), $ct)
        if (-not $task.Wait(10000)) { throw 'devtools read timed out' }
        $got = $task.Result
        $ms.Write($buf, 0, $got.Count)
        $end = $got.EndOfMessage
    } while (-not $end)
    [Text.Encoding]::UTF8.GetString($ms.ToArray())
}

function Wait-Cdp($ws, $id, $ct) {
    $deadline = (Get-Date).AddSeconds(20)
    while ((Get-Date) -lt $deadline) {
        $msg = (Read-Cdp $ws $ct) | ConvertFrom-Json
        if ($msg.id -eq $id) { return $msg }
    }
    throw "devtools reply $id timed out"
}

function Get-DevtoolsSocket($port) {
    # Assign the cmdlet result. Wrapping it in @() nests the array and every url gets joined.
    $deadline = (Get-Date).AddSeconds(15)
    while ((Get-Date) -lt $deadline) {
        try {
            $raw = Invoke-RestMethod "http://127.0.0.1:$port/json/list" -TimeoutSec 1
            if ($raw -isnot [System.Array]) { $raw = @($raw) }
            for ($i = 0; $i -lt $raw.Count; $i++) {
                $item = $raw[$i]
                if ($item -is [System.Array]) { continue }
                $pageUrl = [string]$item.url
                $socket = [string]$item.webSocketDebuggerUrl
                if ($item.type -eq 'page' -and $pageUrl -notlike 'chrome-extension://*' -and $pageUrl -notlike 'edge://*' -and $socket.StartsWith('ws://') -and $socket -notmatch '\s') {
                    return $socket
                }
            }
        } catch {
            # Devtools is not up yet.
        }
        Start-Sleep -Milliseconds 200
    }
    throw 'devtools page did not open'
}

function Save-AdminShot($Browser, $Size, $Url, $path) {
    # --screenshot fires on load, before /api/queue paints. Ask the page instead.
    # Fresh port and profile. Reusing either makes the next Edge miss its page target.
    $port = 20000 + (Get-Random -Maximum 20000)
    $shotDir = Join-Path $env:TEMP "jb2-shot-$port"
    $width, $height = $Size.Split(',') | ForEach-Object { [int]$_ }
    $proc = Start-Process -FilePath $Browser -PassThru -WindowStyle Hidden -ArgumentList @(
        '--headless', '--disable-gpu', '--hide-scrollbars', '--no-first-run', '--disable-extensions',
        '--force-device-scale-factor=1', "--user-data-dir=$shotDir", "--window-size=$Size",
        "--remote-debugging-port=$port", '--remote-allow-origins=*', 'about:blank'
    )
    $ws = $null
    try {
        $wsUrl = Get-DevtoolsSocket $port
        $ws = [System.Net.WebSockets.ClientWebSocket]::new()
        $ct = [System.Threading.CancellationToken]::None
        $connect = $ws.ConnectAsync([Uri]$wsUrl, $ct)
        try {
            if (-not $connect.Wait(10000)) { throw 'devtools connect timed out' }
        } catch {
            $why = $_.Exception.GetBaseException().Message
            throw "devtools connect failed ($wsUrl): $why"
        }
        Send-Cdp $ws 1 'Emulation.setDeviceMetricsOverride' @{
            width = $width; height = $height; deviceScaleFactor = 1; mobile = $false
        } $ct
        $null = Wait-Cdp $ws 1 $ct
        Send-Cdp $ws 2 'Page.navigate' @{ url = $Url } $ct
        $null = Wait-Cdp $ws 2 $ct
        # Rows plus a real track. Placeholder is "Waiting for pear-desktop" and Queue (0).
        $ready = @'
(function () {
  var rows = document.querySelectorAll('.queue-item').length;
  var meta = document.getElementById('currentMeta');
  var text = meta ? meta.textContent : '';
  return rows > 0 && text.indexOf('Waiting') === -1;
})()
'@
        $painted = $false
        $until = (Get-Date).AddSeconds(15)
        $id = 3
        while ((Get-Date) -lt $until) {
            Send-Cdp $ws $id 'Runtime.evaluate' @{ expression = $ready; returnByValue = $true } $ct
            $reply = Wait-Cdp $ws $id $ct
            if ($reply.result.result.value -eq $true) { $painted = $true; break }
            $id++
            Start-Sleep -Milliseconds 300
        }
        if (-not $painted) { Write-Host "queue rows not painted; shooting $([IO.Path]::GetFileName($path)) anyway" }
        if ($Url -like '*/admin/#search') {
            $id++
            # Show a real lookup. Setting the value does not fire input, so call the search directly.
            $query = @'
(function () {
  var input = document.getElementById('pageSearchInput');
  if (input) input.value = 'JPEGMAFIA';
  runPageSearch('JPEGMAFIA');
})()
'@
            Send-Cdp $ws $id 'Runtime.evaluate' @{ expression = $query } $ct
            $null = Wait-Cdp $ws $id $ct
            $hitsReady = @'
(function () {
  var hits = document.querySelectorAll('#pageSearchList .search-hit').length;
  var status = document.getElementById('pageSearchStatus');
  var text = status ? status.textContent : '';
  return hits > 0 && text.indexOf('Searching') === -1;
})()
'@
            $found = $false
            $searchUntil = (Get-Date).AddSeconds(20)
            while ((Get-Date) -lt $searchUntil) {
                $id++
                Send-Cdp $ws $id 'Runtime.evaluate' @{ expression = $hitsReady; returnByValue = $true } $ct
                $reply = Wait-Cdp $ws $id $ct
                if ($reply.result.result.value -eq $true) { $found = $true; break }
                Start-Sleep -Milliseconds 300
            }
            if (-not $found) { Write-Host 'search results not painted; shooting anyway' }
        }
        $id++
        Send-Cdp $ws $id 'Page.captureScreenshot' @{ format = 'png' } $ct
        $shot = Wait-Cdp $ws $id $ct
        [IO.File]::WriteAllBytes($path, [Convert]::FromBase64String($shot.result.data))
    } finally {
        if ($ws) { $ws.Dispose() }
        if ($proc -and -not $proc.HasExited) { & taskkill.exe /PID $proc.Id /T /F 2>&1 | Out-Null }
        if ($shotDir -and (Test-Path -LiteralPath $shotDir)) {
            Remove-Item -LiteralPath $shotDir -Recurse -Force -ErrorAction SilentlyContinue
        }
    }
}

function Save-Shot {
    param($Browser, $Size, $Name, $Url)
    $path = Join-Path $outDir $Name
    if (Test-Path -LiteralPath $path) { Remove-Item -LiteralPath $path -Force }
    if ($Url -like '*/admin/*') {
        Save-AdminShot $Browser $Size $Url $path
    } else {
        # Classic headless, not headless=new: that build's msedge.exe exits before the shot is written.
        # Own profile so a running Edge does not lock the default one.
        $proc = Start-Process -FilePath $Browser -Wait -PassThru -WindowStyle Hidden -ArgumentList @(
            '--headless', '--disable-gpu', '--hide-scrollbars', '--no-first-run', '--disable-extensions',
            '--force-device-scale-factor=1', "--user-data-dir=$edgeDir", "--window-size=$Size",
            "--screenshot=$path", $Url
        )
        if ($proc.ExitCode -ne 0) { throw "empty screenshot: $Name (exit $($proc.ExitCode))" }
    }
    if (-not (Test-Path -LiteralPath $path) -or (Get-Item -LiteralPath $path).Length -lt 1000) {
        throw "empty screenshot: $Name"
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
    Wait-Queue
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
        if ($Only -and $shot.Name -ne $Only) { continue }
        Save-Shot $browser $shot.Size $shot.Name $shot.Url
    }
} finally {
    if ($started) {
        & taskkill.exe /PID $started.Id /T /F 2>&1 | Out-Null
    }
    if (Test-Path -LiteralPath $edgeDir) {
        Remove-Item -LiteralPath $edgeDir -Recurse -Force -ErrorAction SilentlyContinue
    }
}
