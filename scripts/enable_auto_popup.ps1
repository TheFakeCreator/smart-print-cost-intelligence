<#
.SYNOPSIS
    Enables or disables Smart Print Cost Intelligence background auto-popup on Windows login.
.DESCRIPTION
    Creates a Windows Startup shortcut launching spci-desktop.exe --background so the
    IPP virtual printer (127.0.0.1:6310) stays ready and pops open the UI whenever you print.
#>
param(
    [switch]$Disable
)

$ErrorActionPreference = "Stop"
$startupDir = [Environment]::GetFolderPath("Startup")
$shortcutPath = Join-Path $startupDir "SmartPrintCostIntelligence.lnk"

if ($Disable) {
    if (Test-Path $shortcutPath) {
        Remove-Item $shortcutPath -Force
        Write-Host "Removed Startup shortcut: $shortcutPath"
    } else {
        Write-Host "Startup shortcut not present."
    }
    exit 0
}

$repoRoot = Split-Path -Parent $PSScriptRoot
$releaseExe = Join-Path $repoRoot "target\release\spci-desktop.exe"
$debugExe = Join-Path $repoRoot "target\debug\spci-desktop.exe"

if (Test-Path $releaseExe) {
    $exePath = $releaseExe
} elseif (Test-Path $debugExe) {
    $exePath = $debugExe
} else {
    Write-Host "Building spci-desktop..."
    cargo build --manifest-path (Join-Path $repoRoot "Cargo.toml") -p spci-desktop
    $exePath = $debugExe
}

$wsh = New-Object -ComObject WScript.Shell
$shortcut = $wsh.CreateShortcut($shortcutPath)
$shortcut.TargetPath = $exePath
$shortcut.Arguments = "--background"
$shortcut.WorkingDirectory = $repoRoot
$shortcut.Description = "Smart Print Cost Intelligence (IPP Auto-Popup Listener)"
$shortcut.Save()

Write-Host "Auto-popup enabled on Windows login -> $shortcutPath"
Write-Host "Starting background listener now..."
Start-Process -FilePath $exePath -ArgumentList "--background"
