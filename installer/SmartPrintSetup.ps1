<#
.SYNOPSIS
    Smart Print Cost Intelligence — Native Windows GUI Installer & Uninstaller
#>
param(
    [switch]$Uninstall,
    [string]$TargetDir
)

$ErrorActionPreference = "Stop"
Add-Type -AssemblyName System.Windows.Forms
Add-Type -AssemblyName System.Drawing

$AppName = "Smart Print Cost Intelligence"
$ExeName = "SmartPrintCostIntelligence.exe"
$StartupShortcutName = "SmartPrintCostIntelligence.lnk"
$DefaultInstallDir = Join-Path $env:LOCALAPPDATA "Programs\SmartPrintCostIntelligence"
$UninstallRegPath = "HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\SmartPrintCostIntelligence"

if ($Uninstall) {
    $dir = if ($TargetDir) { $TargetDir } else { $PSScriptRoot }
    $confirm = [System.Windows.Forms.MessageBox]::Show(
        "Remove $AppName, shortcuts, and auto-startup entry?",
        "Uninstall $AppName",
        [System.Windows.Forms.MessageBoxButtons]::YesNo,
        [System.Windows.Forms.MessageBoxIcon]::Question
    )
    if ($confirm -ne [System.Windows.Forms.DialogResult]::Yes) { exit 0 }

    Get-Process -Name "SmartPrintCostIntelligence", "spci-desktop" -ErrorAction SilentlyContinue | Stop-Process -Force
    Start-Sleep -Milliseconds 400

    $startupLnk = Join-Path ([Environment]::GetFolderPath("Startup")) $StartupShortcutName
    $desktopLnk = Join-Path ([Environment]::GetFolderPath("Desktop")) "$AppName.lnk"
    $startMenuLnk = Join-Path ([Environment]::GetFolderPath("StartMenu")) "Programs\$AppName.lnk"
    Remove-Item $startupLnk, $desktopLnk, $startMenuLnk -Force -ErrorAction SilentlyContinue
    Remove-Item $UninstallRegPath -Force -ErrorAction SilentlyContinue

    if (Test-Path $dir) {
        Start-Process cmd.exe -ArgumentList "/c timeout /t 2 >nul & rmdir /s /q `"$dir`"" -WindowStyle Hidden
    }
    [System.Windows.Forms.MessageBox]::Show("$AppName has been uninstalled.", "Uninstall Complete") | Out-Null
    exit 0
}

$BundleDir = $PSScriptRoot
if (-not (Test-Path (Join-Path $BundleDir $ExeName))) {
    $distCandidate = Join-Path (Split-Path -Parent $PSScriptRoot) "dist\SmartPrintCostIntelligence-win64"
    if (Test-Path (Join-Path $distCandidate $ExeName)) {
        $BundleDir = $distCandidate
    }
}

$form = New-Object System.Windows.Forms.Form
$form.Text = "$AppName — Setup"
$form.Size = New-Object System.Drawing.Size(680, 420)
$form.StartPosition = "CenterScreen"
$form.FormBorderStyle = "FixedDialog"
$form.MaximizeBox = $false
$form.BackColor = [System.Drawing.Color]::FromArgb(11, 12, 16)
$form.ForeColor = [System.Drawing.Color]::FromArgb(246, 247, 249)
$form.Font = New-Object System.Drawing.Font("Segoe UI", 9.5)

$icoSrc = Join-Path $BundleDir "icon-1024.ico"
if (-not (Test-Path $icoSrc)) { $icoSrc = Join-Path (Split-Path -Parent $PSScriptRoot) "assets\icon-1024.ico" }
if (Test-Path $icoSrc) { $form.Icon = New-Object System.Drawing.Icon($icoSrc) }

$sidebarSrc = Join-Path $BundleDir "installer-sidebar.png"
if (-not (Test-Path $sidebarSrc)) { $sidebarSrc = Join-Path (Split-Path -Parent $PSScriptRoot) "assets\installer-sidebar.png" }
$xOff = 0
if (Test-Path $sidebarSrc) {
    $pic = New-Object System.Windows.Forms.PictureBox
    $pic.Image = [System.Drawing.Image]::FromFile($sidebarSrc)
    $pic.SizeMode = "StretchImage"
    $pic.Location = New-Object System.Drawing.Point(0, 0)
    $pic.Size = New-Object System.Drawing.Size(164, 385)
    $form.Controls.Add($pic)
    $xOff = 164
}

$title = New-Object System.Windows.Forms.Label
$title.Text = "Smart Print Cost Intelligence"
$title.Font = New-Object System.Drawing.Font("Segoe UI Semibold", 15)
$title.Location = New-Object System.Drawing.Point((24 + $xOff), 20)
$title.AutoSize = $true
$form.Controls.Add($title)

$subtitle = New-Object System.Windows.Forms.Label
$subtitle.Text = "Configure installation options for your workstation."
$subtitle.ForeColor = [System.Drawing.Color]::FromArgb(161, 161, 170)
$subtitle.Location = New-Object System.Drawing.Point((26 + $xOff), 52)
$subtitle.AutoSize = $true
$form.Controls.Add($subtitle)

$lblDir = New-Object System.Windows.Forms.Label
$lblDir.Text = "Install Location:"
$lblDir.Location = New-Object System.Drawing.Point((26 + $xOff), 92)
$lblDir.AutoSize = $true
$form.Controls.Add($lblDir)

$txtDir = New-Object System.Windows.Forms.TextBox
$txtDir.Text = $DefaultInstallDir
$txtDir.Location = New-Object System.Drawing.Point((26 + $xOff), 116)
$txtDir.Size = New-Object System.Drawing.Size(355, 25)
$txtDir.BackColor = [System.Drawing.Color]::FromArgb(9, 9, 11)
$txtDir.ForeColor = [System.Drawing.Color]::White
$txtDir.BorderStyle = "FixedSingle"
$form.Controls.Add($txtDir)

$btnBrowse = New-Object System.Windows.Forms.Button
$btnBrowse.Text = "Browse..."
$btnBrowse.Location = New-Object System.Drawing.Point((388 + $xOff), 115)
$btnBrowse.Size = New-Object System.Drawing.Size(80, 27)
$btnBrowse.FlatStyle = "Flat"
$btnBrowse.BackColor = [System.Drawing.Color]::FromArgb(32, 32, 37)
$btnBrowse.Add_Click({
    $dlg = New-Object System.Windows.Forms.FolderBrowserDialog
    $dlg.SelectedPath = $txtDir.Text
    if ($dlg.ShowDialog() -eq "OK") { $txtDir.Text = $dlg.SelectedPath }
})
$form.Controls.Add($btnBrowse)

$chkAutoStart = New-Object System.Windows.Forms.CheckBox
$chkAutoStart.Text = "Start silently on Windows login (auto-popup when Print is clicked)"
$chkAutoStart.Checked = $true
$chkAutoStart.Location = New-Object System.Drawing.Point((26 + $xOff), 160)
$chkAutoStart.Size = New-Object System.Drawing.Size(445, 24)
$form.Controls.Add($chkAutoStart)

$chkRegisterPrinter = New-Object System.Windows.Forms.CheckBox
$chkRegisterPrinter.Text = "Register 'Smart Print' IPP virtual printer in Windows"
$chkRegisterPrinter.Checked = $true
$chkRegisterPrinter.Location = New-Object System.Drawing.Point((26 + $xOff), 192)
$chkRegisterPrinter.Size = New-Object System.Drawing.Size(445, 24)
$form.Controls.Add($chkRegisterPrinter)

$chkDesktop = New-Object System.Windows.Forms.CheckBox
$chkDesktop.Text = "Create Desktop shortcut"
$chkDesktop.Checked = $true
$chkDesktop.Location = New-Object System.Drawing.Point((26 + $xOff), 224)
$chkDesktop.Size = New-Object System.Drawing.Size(445, 24)
$form.Controls.Add($chkDesktop)

$chkStartMenu = New-Object System.Windows.Forms.CheckBox
$chkStartMenu.Text = "Create Start Menu shortcut"
$chkStartMenu.Checked = $true
$chkStartMenu.Location = New-Object System.Drawing.Point((26 + $xOff), 256)
$chkStartMenu.Size = New-Object System.Drawing.Size(445, 24)
$form.Controls.Add($chkStartMenu)

$chkLaunch = New-Object System.Windows.Forms.CheckBox
$chkLaunch.Text = "Launch Smart Print immediately after installation"
$chkLaunch.Checked = $true
$chkLaunch.Location = New-Object System.Drawing.Point((26 + $xOff), 288)
$chkLaunch.Size = New-Object System.Drawing.Size(445, 24)
$form.Controls.Add($chkLaunch)

$btnInstall = New-Object System.Windows.Forms.Button
$btnInstall.Text = "Install"
$btnInstall.Location = New-Object System.Drawing.Point((286 + $xOff), 334)
$btnInstall.Size = New-Object System.Drawing.Size(90, 32)
$btnInstall.FlatStyle = "Flat"
$btnInstall.BackColor = [System.Drawing.Color]::FromArgb(0, 180, 216)
$btnInstall.ForeColor = [System.Drawing.Color]::FromArgb(11, 12, 16)
$btnInstall.Font = New-Object System.Drawing.Font("Segoe UI Semibold", 9.5)
$form.Controls.Add($btnInstall)

$btnCancel = New-Object System.Windows.Forms.Button
$btnCancel.Text = "Cancel"
$btnCancel.Location = New-Object System.Drawing.Point((384 + $xOff), 334)
$btnCancel.Size = New-Object System.Drawing.Size(84, 32)
$btnCancel.FlatStyle = "Flat"
$btnCancel.BackColor = [System.Drawing.Color]::FromArgb(32, 32, 37)
$btnCancel.Add_Click({ $form.Close() })
$form.Controls.Add($btnCancel)

$btnInstall.Add_Click({
    try {
        $btnInstall.Enabled = $false
        $dest = $txtDir.Text.Trim()
        if (-not $dest) { throw "Install location cannot be empty." }

        Get-Process -Name "SmartPrintCostIntelligence", "spci-desktop" -ErrorAction SilentlyContinue | Stop-Process -Force
        Start-Sleep -Milliseconds 300

        New-Item -ItemType Directory -Force -Path $dest | Out-Null
        $srcExe = Join-Path $BundleDir $ExeName
        if (-not (Test-Path $srcExe)) { throw "Bundle binary not found at $srcExe. Run scripts/package_windows.ps1 first." }

        Copy-Item -Force $srcExe (Join-Path $dest $ExeName)
        foreach ($extra in @("pdfium.dll", "register_ipp_printer.ps1", "spci.exe", "icon-1024.ico", "tray-icon.ico")) {
            $p = Join-Path $BundleDir $extra
            if (Test-Path $p) { Copy-Item -Force $p (Join-Path $dest $extra) }
        }
        Copy-Item -Force $PSCommandPath (Join-Path $dest "SmartPrintSetup.ps1")

        $installedExe = Join-Path $dest $ExeName
        $wsh = New-Object -ComObject WScript.Shell

        if ($chkDesktop.Checked) {
            $lnk = $wsh.CreateShortcut((Join-Path ([Environment]::GetFolderPath("Desktop")) "$AppName.lnk"))
            $lnk.TargetPath = $installedExe
            $lnk.WorkingDirectory = $dest
            $lnk.Save()
        }
        if ($chkStartMenu.Checked) {
            $lnk = $wsh.CreateShortcut((Join-Path ([Environment]::GetFolderPath("StartMenu")) "Programs\$AppName.lnk"))
            $lnk.TargetPath = $installedExe
            $lnk.WorkingDirectory = $dest
            $lnk.Save()
        }
        $startupLnkPath = Join-Path ([Environment]::GetFolderPath("Startup")) $StartupShortcutName
        if ($chkAutoStart.Checked) {
            $lnk = $wsh.CreateShortcut($startupLnkPath)
            $lnk.TargetPath = $installedExe
            $lnk.Arguments = "--background"
            $lnk.WorkingDirectory = $dest
            $lnk.Save()
        } elseif (Test-Path $startupLnkPath) {
            Remove-Item $startupLnkPath -Force -ErrorAction SilentlyContinue
        }

        New-Item -Path $UninstallRegPath -Force | Out-Null
        Set-ItemProperty -Path $UninstallRegPath -Name "DisplayName" -Value $AppName
        Set-ItemProperty -Path $UninstallRegPath -Name "DisplayVersion" -Value "0.1.0"
        Set-ItemProperty -Path $UninstallRegPath -Name "InstallLocation" -Value $dest
        Set-ItemProperty -Path $UninstallRegPath -Name "UninstallString" -Value "powershell.exe -ExecutionPolicy Bypass -File `"$dest\SmartPrintSetup.ps1`" -Uninstall -TargetDir `"$dest`""

        if ($chkLaunch.Checked) {
            $args = if ($chkAutoStart.Checked) { "--background" } else { "" }
            if ($args) { Start-Process -FilePath $installedExe -ArgumentList $args -WorkingDirectory $dest }
            else { Start-Process -FilePath $installedExe -WorkingDirectory $dest }
            Start-Sleep -Seconds 2
        }

        if ($chkRegisterPrinter.Checked) {
            $regScript = Join-Path $dest "register_ipp_printer.ps1"
            if (Test-Path $regScript) {
                Start-Process powershell.exe -ArgumentList "-ExecutionPolicy Bypass -File `"$regScript`"" -Verb RunAs -Wait
            }
        }

        [System.Windows.Forms.MessageBox]::Show("$AppName installed successfully!", "Setup Complete") | Out-Null
        $form.Close()
    } catch {
        [System.Windows.Forms.MessageBox]::Show("Installation failed: $_", "Setup Error", "OK", "Error") | Out-Null
        $btnInstall.Enabled = $true
    }
})

[void]$form.ShowDialog()
