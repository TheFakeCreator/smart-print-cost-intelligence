<#
.SYNOPSIS
Registers the Smart Print Local IPP Virtual Printer on Windows 10/11.
Run while `cargo run -p spci-cli -- listen` is active on 127.0.0.1:6310.
#>

param(
    [string]$PrinterName = "Smart Print",
    [string]$IppUrl = "http://127.0.0.1:6310/ipp/print"
)

Write-Host "Registering '$PrinterName' pointing to $IppUrl..."
Write-Host "Make sure 'cargo run -p spci-cli -- listen' is running in another terminal!"

# Add IPP Port & Printer using built-in Microsoft IPP Class Driver
Add-PrinterPort -Name $IppUrl -ErrorAction SilentlyContinue
Add-Printer -Name $PrinterName -DriverName "Microsoft IPP Class Driver" -PortName $IppUrl

Write-Host "Done! Open Word, Chrome, or Notepad and print to '$PrinterName'."
