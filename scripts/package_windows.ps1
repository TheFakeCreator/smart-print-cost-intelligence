<#
.SYNOPSIS
Builds a standalone Windows x64 release bundle + GUI installer in dist/SmartPrintCostIntelligence-win64/
#>

$ErrorActionPreference = "Stop"
$Root = Split-Path -Parent $PSScriptRoot
Set-Location $Root

Write-Host "Building release binaries (spci-desktop, spci-cli)..."
cargo build --release -p spci-desktop -p spci-cli

$OutDir = Join-Path $Root "dist\SmartPrintCostIntelligence-win64"
New-Item -ItemType Directory -Force -Path $OutDir | Out-Null

Copy-Item -Force "target\release\spci-desktop.exe" "$OutDir\SmartPrintCostIntelligence.exe"
Copy-Item -Force "target\release\spci-cli.exe" "$OutDir\spci.exe"
if (Test-Path "pdfium.dll") {
    Copy-Item -Force "pdfium.dll" "$OutDir\pdfium.dll"
} else {
    Write-Warning "pdfium.dll not found in project root; copy pdfium.dll alongside the exe before distributing."
}
Copy-Item -Force "scripts\register_ipp_printer.ps1" "$OutDir\register_ipp_printer.ps1"
Copy-Item -Force "scripts\enable_auto_popup.ps1" "$OutDir\enable_auto_popup.ps1"
Copy-Item -Force "installer\SmartPrintSetup.ps1" "$OutDir\SmartPrintSetup.ps1"
Copy-Item -Force "installer\Setup.bat" "$OutDir\Setup.bat"
foreach ($asset in @("icon-1024.ico", "tray-icon.ico", "installer-sidebar.png")) {
    $srcAsset = Join-Path $Root "assets\$asset"
    if (Test-Path $srcAsset) { Copy-Item -Force $srcAsset "$OutDir\$asset" }
}

$iscc = Get-Command iscc -ErrorAction SilentlyContinue
if ($iscc) {
    Write-Host "Compiling single-file SmartPrintSetup.exe with Inno Setup..."
    & $iscc.Source (Join-Path $Root "installer\SmartPrint.iss")
}

Write-Host "Standalone bundle + GUI installer ready at: $OutDir"
Write-Host "Run $OutDir\Setup.bat to launch the interactive Setup Wizard."
