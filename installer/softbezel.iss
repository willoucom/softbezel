; SoftBezel installer (Inno Setup 6).
;
; Per-user install, no administrator rights: %LOCALAPPDATA%\Programs\SoftBezel.
; Build it with installer\build.ps1, which passes the version from Cargo.toml.

; AppVersion: "dev" for local builds, X.Y.Z for releases.
; VersionInfo: numeric X.Y.Z for the setup file's version resource.
#ifndef AppVersion
  #define AppVersion "dev"
#endif
#ifndef VersionInfo
  #define VersionInfo "0.0.0"
#endif
#ifndef ExePath
  #define ExePath "..\target\release\softbezel.exe"
#endif

#define RunKey "Software\Microsoft\Windows\CurrentVersion\Run"

[Setup]
; Never change AppId: it identifies the app for upgrades and uninstall.
AppId={{A864DC81-AF61-426A-84E2-4003E6808ECA}
AppName=SoftBezel
AppVersion={#AppVersion}
AppVerName=SoftBezel {#AppVersion}
VersionInfoVersion={#VersionInfo}
AppPublisher=SoftBezel contributors
AppPublisherURL=https://github.com/willoucom/softbezel
AppSupportURL=https://github.com/willoucom/softbezel/issues
PrivilegesRequired=lowest
DefaultDirName={autopf}\SoftBezel
DisableDirPage=auto
DisableProgramGroupPage=yes
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
OutputDir=..\target\installer
OutputBaseFilename=softbezel-setup-{#AppVersion}
Compression=lzma2
SolidCompression=yes
WizardStyle=modern
SetupIconFile=..\assets\logo\softbezel.ico
UninstallDisplayName=SoftBezel
UninstallDisplayIcon={app}\softbezel.exe
; SoftBezel is stopped by the [Code] section below.
CloseApplications=no

[Tasks]
Name: autostart; Description: "Start SoftBezel at sign-in"

[Files]
Source: "{#ExePath}"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\README.md"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\LICENSE"; DestDir: "{app}"; DestName: "LICENSE.txt"; Flags: ignoreversion

[Icons]
Name: "{autoprograms}\SoftBezel"; Filename: "{app}\softbezel.exe"

[Registry]
; Same value and format as the "Start at sign-in" option of the tray menu, so
; both stay in sync.
Root: HKCU; Subkey: "{#RunKey}"; ValueType: string; ValueName: "SoftBezel"; \
  ValueData: """{app}\softbezel.exe"""; Tasks: autostart

[Run]
Filename: "{app}\softbezel.exe"; Description: "Start SoftBezel now"; \
  Flags: nowait postinstall skipifsilent

[Code]
const
  WM_CLOSE = $0010;

// Stops SoftBezel for the current user so its executable can be replaced or
// removed. Graceful first: WM_CLOSE to its hidden control window makes it
// quit and remove its tray icon (taskkill without /f doesn't reach hidden
// windows). Forced only as a last resort.
procedure StopSoftBezel;
var
  Wnd: HWND;
  I, Code: Integer;
begin
  Wnd := FindWindowByClassName('SoftBezelCtl');
  if Wnd <> 0 then
  begin
    PostMessage(Wnd, WM_CLOSE, 0, 0);
    I := 0;
    while (FindWindowByClassName('SoftBezelCtl') <> 0) and (I < 30) do
    begin
      Sleep(100);
      I := I + 1;
    end;
  end;
  Exec(ExpandConstant('{sys}\taskkill.exe'),
    '/f /fi "USERNAME eq ' + GetUserNameString + '" /im softbezel.exe',
    '', SW_HIDE, ewWaitUntilTerminated, Code);
end;

function PrepareToInstall(var NeedsRestart: Boolean): String;
begin
  StopSoftBezel;
  Result := '';
end;

procedure CurUninstallStepChanged(CurUninstallStep: TUninstallStep);
begin
  if CurUninstallStep = usUninstall then
  begin
    StopSoftBezel;
    // The value may have been added by the tray menu rather than the
    // installer: always remove it.
    RegDeleteValue(HKCU, '{#RunKey}', 'SoftBezel');
  end;
  if CurUninstallStep = usPostUninstall then
  begin
    if DirExists(ExpandConstant('{userappdata}\SoftBezel')) and not UninstallSilent and
       (MsgBox('Also delete your SoftBezel settings?', mbConfirmation, MB_YESNO or MB_DEFBUTTON2) = IDYES) then
      DelTree(ExpandConstant('{userappdata}\SoftBezel'), True, True, True);
  end;
end;
