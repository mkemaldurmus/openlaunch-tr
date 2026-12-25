#!/usr/bin/env pwsh
# OpenLaunch-TR launcher (PowerShell) - keeps the window open after the
# command finishes unless OPENLAUNCH_NO_PAUSE=1.
#
# Usage:
#   ./openlaunch.ps1                  start the web GUI on 127.0.0.1:8080
#   ./openlaunch.ps1 repl             interactive terminal
#   ./openlaunch.ps1 <command> ...    run one CLI command
#
# Looks for target\release\openlaunch-cli.exe then target\debug.

$ErrorActionPreference = "Stop"

$Root = Split-Path -Parent $MyInvocation.MyCommand.Path
$Exe = Join-Path $Root "target\release\openlaunch-cli.exe"
if (-not (Test-Path -LiteralPath $Exe -PathType Leaf)) {
    $Exe = Join-Path $Root "target\debug\openlaunch-cli.exe"
}

function Pause-OpenLaunch {
    if ($env:OPENLAUNCH_NO_PAUSE -eq "1") { return }
    if ([Console]::IsInputRedirected) { return }
    [void](Read-Host "`nPress Enter to close...")
}

if (-not (Test-Path -LiteralPath $Exe -PathType Leaf)) {
    [Console]::Error.WriteLine("openlaunch-cli.exe not built yet; run: cargo build --release --offline --locked")
    Pause-OpenLaunch
    exit 1
}

if ($args.Count -eq 0) {
    & $Exe web 127.0.0.1:8080
    $rc = $LASTEXITCODE
    Pause-OpenLaunch
    exit $rc
}

& $Exe @args
$rc = $LASTEXITCODE
Pause-OpenLaunch
exit $rc
