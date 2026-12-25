; Needs dist\metal.exe and dist\THIRD-PARTY.txt:
;   ISCC /DVersion=0.1.0 installer\metal.iss
#ifndef Version
  #error Say the version: /DVersion=0.1.0
#endif

[Setup]
AppId={{6F0B0C4E-6C1D-4B52-9B0E-3C1C7C1E5A27}
AppName=Metal
AppVersion={#Version}
AppVerName=Metal {#Version}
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
DefaultDirName={autopf}\Metal
DisableProgramGroupPage=yes
DisableDirPage=auto
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
MinVersion=10.0.19041
OutputDir=..\dist
OutputBaseFilename=metal-{#Version}-setup
SetupIconFile=..\assets\metal.ico
UninstallDisplayIcon={app}\metal.exe
UninstallDisplayName=Metal
InfoBeforeFile=antes.txt
LicenseFile=..\LICENSE
WizardStyle=modern
Compression=lzma2/max
SolidCompression=yes
; metal --quit closes it, and puts the taskbar back
CloseApplications=no

[Languages]
Name: "ptbr"; MessagesFile: "compiler:Languages\BrazilianPortuguese.isl"

[Tasks]
Name: "startup"; Description: "Abrir o metal junto com o Windows"

[Files]
Source: "..\dist\metal.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\dist\THIRD-PARTY.txt"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\LICENSE"; DestDir: "{app}"; DestName: "LICENSE.txt"; Flags: ignoreversion

[Icons]
Name: "{autoprograms}\Metal"; Filename: "{app}\metal.exe"
Name: "{userstartup}\Metal"; Filename: "{app}\metal.exe"; Tasks: startup

[Run]
Filename: "{app}\metal.exe"; Description: "Abrir o metal agora"; Flags: nowait postinstall skipifsilent

[Code]
procedure Leave;
var
  Code: Integer;
begin
  if FileExists(ExpandConstant('{app}\metal.exe')) then
    Exec(ExpandConstant('{app}\metal.exe'), '--quit', '', SW_HIDE, ewWaitUntilTerminated, Code);
end;

function PrepareToInstall(var NeedsRestart: Boolean): String;
begin
  Leave;
  Result := '';
end;

procedure CurUninstallStepChanged(Step: TUninstallStep);
begin
  if Step = usUninstall then
    Leave;
end;
