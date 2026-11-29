; Smart Print Cost Intelligence — Inno Setup Installer Script
#define MyAppName "Smart Print Cost Intelligence"
#define MyAppVersion "0.1.0"
#define MyAppExeName "SmartPrintCostIntelligence.exe"

[Setup]
AppId={{7E8E6E4A-21B9-4D8C-9F3A-2A7E1C4B8810}
AppName={#MyAppName}
AppVersion={#MyAppVersion}
DefaultDirName={localappdata}\Programs\SmartPrintCostIntelligence
DefaultGroupName={#MyAppName}
PrivilegesRequired=lowest
OutputDir=..\dist
OutputBaseFilename=SmartPrintSetup
SetupIconFile=..\assets\icon-1024.ico
WizardImageFile=..\assets\installer-sidebar.png
Compression=lzma2
SolidCompression=yes
WizardStyle=modern

[Tasks]
Name: "autostart"; Description: "Start silently on Windows login (auto-popup when Print is clicked)"; GroupDescription: "Startup & Integration:"
Name: "registerprinter"; Description: "Register 'Smart Print' IPP virtual printer in Windows"; GroupDescription: "Startup & Integration:"
Name: "desktopicon"; Description: "Create a &Desktop shortcut"; GroupDescription: "Shortcuts:"

[Files]
Source: "..\dist\SmartPrintCostIntelligence-win64\SmartPrintCostIntelligence.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\dist\SmartPrintCostIntelligence-win64\spci.exe"; DestDir: "{app}"; Flags: ignoreversion skipifsourcedoesntexist
Source: "..\dist\SmartPrintCostIntelligence-win64\pdfium.dll"; DestDir: "{app}"; Flags: ignoreversion skipifsourcedoesntexist
Source: "..\dist\SmartPrintCostIntelligence-win64\register_ipp_printer.ps1"; DestDir: "{app}"; Flags: ignoreversion

[Icons]
Name: "{group}\{#MyAppName}"; Filename: "{app}\{#MyAppExeName}"
Name: "{userdesktop}\{#MyAppName}"; Filename: "{app}\{#MyAppExeName}"; Tasks: desktopicon
Name: "{userstartup}\SmartPrintCostIntelligence"; Filename: "{app}\{#MyAppExeName}"; Parameters: "--background"; Tasks: autostart

[Run]
Filename: "{app}\{#MyAppExeName}"; Parameters: "--background"; Description: "Start background print listener"; Flags: nowait postinstall skipifsilent; Tasks: autostart
Filename: "{app}\{#MyAppExeName}"; Description: "Launch {#MyAppName}"; Flags: nowait postinstall skipifsilent; Tasks: not autostart
Filename: "powershell.exe"; Parameters: "-ExecutionPolicy Bypass -File ""{app}\register_ipp_printer.ps1"""; Flags: runhidden; Tasks: registerprinter
