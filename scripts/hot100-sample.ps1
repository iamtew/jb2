# Draw Count rows from tests/hot100-monthly.jsonl into target/hot100-sample.jsonl.
# Same Seed and Count repeat the same songs. The file is not committed.
param(
    [Parameter(Mandatory)][int]$Count,
    [int]$Seed = 1
)

$ErrorActionPreference = 'Stop'
if ($Count -lt 1) {
    [Console]::Error.WriteLine('Count must be at least 1')
    exit 1
}

$root = Split-Path $PSScriptRoot -Parent
$listPath = Join-Path $root 'tests\hot100-monthly.jsonl'
$utf8 = New-Object System.Text.UTF8Encoding $false
$lines = @([System.IO.File]::ReadAllLines($listPath, $utf8) | Where-Object { $_ -ne '' })
if ($Count -gt $lines.Count) {
    [Console]::Error.WriteLine("Count $Count is larger than the list ($($lines.Count))")
    exit 1
}

# SetSeed applies to the next Get-Random, not to this call.
Get-Random -SetSeed $Seed | Out-Null
$sample = @($lines | Get-Random -Count $Count)

$outDir = Join-Path $root 'target'
New-Item -ItemType Directory -Force -Path $outDir | Out-Null
$outPath = Join-Path $outDir 'hot100-sample.jsonl'
[System.IO.File]::WriteAllLines($outPath, $sample, $utf8)
Write-Output "wrote $($sample.Count) songs to target/hot100-sample.jsonl"
