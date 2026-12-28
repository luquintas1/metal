; Needs dist\metal.exe, dist\THIRD-PARTY.txt and dist\neovim, by neovim\build.ps1:
;   ISCC /DVersion=0.1.0 installer\metal.iss
#ifndef Version
  #error Say the version: /DVersion=0.1.0
#endif

; /DTrial makes one that installs beside the real one, without closing it, to try on a computer in use
#ifdef Trial
  #define Id "{{0D7A2A1B-93C5-4E0E-8E59-5B7C2F6A9D10}"
  #define Title "Metal (teste)"
  #define Output "trial"
#else
  #define Id "{{6F0B0C4E-6C1D-4B52-9B0E-3C1C7C1E5A27}"
  #define Title "Metal"
  #define Output "setup"
#endif

[Setup]
AppId={#Id}
AppName={#Title}
AppVersion={#Version}
AppVerName={#Title} {#Version}
AppPublisher=luquintas1
AppPublisherURL=https://github.com/luquintas1/metal
AppSupportURL=https://github.com/luquintas1/metal/issues
AppUpdatesURL=https://github.com/luquintas1/metal/releases
VersionInfoVersion={#Version}
VersionInfoProductName=Metal
VersionInfoProductVersion={#Version}
VersionInfoDescription=Metal
; Only for this user, and without asking for an administrator
PrivilegesRequired=lowest
DefaultDirName={autopf}\{#Title}
DisableProgramGroupPage=yes
DisableDirPage=auto
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
MinVersion=10.0.19041
OutputDir=..\dist
OutputBaseFilename=metal-{#Version}-{#Output}
SetupIconFile=..\assets\metal.ico
UninstallDisplayIcon={app}\metal.exe
UninstallDisplayName={#Title}
LicenseFile=..\LICENSE
WizardStyle=modern
Compression=lzma2/max
SolidCompression=yes
ArchiveExtraction=full
; metal --quit closes it, and puts the taskbar back
CloseApplications=no
; The one of Windows, and English when it is any other. An update stays in the one it was installed in
ShowLanguageDialog=no

[Languages]
; The first is the one for whoever has none of them
Name: "en"; MessagesFile: "compiler:Default.isl"; InfoBeforeFile: "before.txt"
Name: "ptbr"; MessagesFile: "compiler:Languages\BrazilianPortuguese.isl"; InfoBeforeFile: "antes.txt"

[CustomMessages]
ptbr.WithWindows=Abrir o metal junto com o Windows
en.WithWindows=Open metal when Windows starts
ptbr.OpenNow=Abrir o metal agora
en.OpenNow=Open metal now

[Tasks]
Name: "startup"; Description: "{cm:WithWindows}"

[Files]
Source: "..\dist\metal.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\dist\THIRD-PARTY.txt"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\LICENSE"; DestDir: "{app}"; DestName: "LICENSE.txt"; Flags: ignoreversion

[Icons]
Name: "{autoprograms}\{#Title}"; Filename: "{app}\metal.exe"
Name: "{userstartup}\{#Title}"; Filename: "{app}\metal.exe"; Tasks: startup

#include "neovim.iss"

[Run]
Filename: "{app}\metal.exe"; Description: "{cm:OpenNow}"; Flags: nowait postinstall skipifsilent

[Code]
var
  Closed: String;

procedure Leave;
var
  Code: Integer;
begin
#ifndef Trial
  if FileExists(ExpandConstant('{app}\metal.exe')) then
    Exec(ExpandConstant('{app}\metal.exe'), '--quit', '', SW_HIDE, ewWaitUntilTerminated, Code);
#endif
end;

function PrepareToInstall(var NeedsRestart: Boolean): String;
begin
  Result := '';
  if WithNeovim and NeovimIsOpen then begin
    Result := CustomMessage('NeovimOpen');
    exit;
  end;
  Closed := ExpandConstant('{app}\metal.exe');
  Leave;
end;

procedure CurStepChanged(Step: TSetupStep);
begin
  if (Step = ssPostInstall) and WithNeovim then
    PrepareNeovim;
end;

{ An update started by metal itself (src/update.rs) opens it again, also if the files could not be
  changed: nobody should be left without a taskbar and without metal }
procedure DeinitializeSetup;
var
  Code: Integer;
begin
#ifndef Trial
  if (ExpandConstant('{param:REOPEN|0}') = '1') and (Closed <> '') and FileExists(Closed) then
    Exec(Closed, '', '', SW_SHOWNORMAL, ewNoWait, Code);
#endif
end;

procedure CurUninstallStepChanged(Step: TUninstallStep);
var
  Code: Integer;
begin
  if Step = usUninstall then
  begin
    Leave;
#ifndef Trial
    { A microphone that metal muted would stay mute, with nobody left to say why }
    if FileExists(ExpandConstant('{app}\metal.exe')) then
      Exec(ExpandConstant('{app}\metal.exe'), '--unmute', '', SW_HIDE, ewWaitUntilTerminated, Code);
#endif
  end;
end;
