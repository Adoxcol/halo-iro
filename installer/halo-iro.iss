; halo-iro Windows Installer Script (Inno Setup 6 — 100% Free)
; Per-user installation by default; never bundles kernel drivers or packed binaries.

[Setup]
AppName=halo-iro
AppVersion=0.5.0
AppVerName=halo-iro Version 0.5 (Beta)
AppPublisher=dskun
AppPublisherURL=https://dskun.dev
AppSupportURL=https://dskun.dev
AppUpdatesURL=https://dskun.dev
DefaultDirName={autopf}\halo-iro
DefaultGroupName=halo-iro
PrivilegesRequired=lowest
PrivilegesRequiredOverridesAllowed=dialog
OutputBaseFilename=halo-iro-setup-0.5.0-x64
Compression=lzma2
SolidCompression=yes
SetupIconFile=..\ui\src-tauri\icons\icon.ico
UninstallDisplayIcon={app}\halo-iro.exe
ArchitecturesInstallIn64BitMode=x64compatible
VersionInfoCompany=dskun
VersionInfoDescription=halo-iro Version 0.5 (Beta) Windows RGB Controller Installer
VersionInfoProductName=halo-iro
VersionInfoVersion=0.5.0
VersionInfoCopyright=Copyright (C) 2026 dskun (GPL-3.0-or-later)

[Tasks]
Name: "desktopicon"; Description: "Create a desktop shortcut"; GroupDescription: "Additional icons:"
Name: "pawnio"; Description: "Enable RGB RAM Control (Install official PawnIO via winget)"; GroupDescription: "Optional Hardware Access:"; Flags: unchecked

[Files]
Source: "..\target\release\halo-iro-daemon.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\ui\src-tauri\target\release\halo-iro.exe"; DestDir: "{app}"; Flags: ignoreversion

[Icons]
Name: "{group}\halo-iro"; Filename: "{app}\halo-iro.exe"
Name: "{autodesktop}\halo-iro"; Filename: "{app}\halo-iro.exe"; Tasks: desktopicon

[Run]
; Opt-in PawnIO fetch (never bundles proprietary signed binary inside GPLv3 installer)
Filename: "winget"; Parameters: "install --id namazso.PawnIO --exact --accept-source-agreements --accept-package-agreements"; Tasks: pawnio; Flags: waituntilterminated
Filename: "{app}\halo-iro.exe"; Description: "Launch halo-iro"; Flags: nowait postinstall skipifsilent
