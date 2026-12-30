; Installeur Windows de Schennky Atlas (Inno Setup 6).
; Compilation : ISCC.exe /DAppVersion=<version> installer\atlas.iss
; Résultat : target\installer\SchennkyAtlas-Setup-<version>.exe

#define AppName "Schennky Atlas"
#define AppExe "schennky-atlas.exe"
#define RepoUrl "https://github.com/Schennky/Schennky-Atlas"
#ifndef AppVersion
  #error Passe la version avec /DAppVersion=x.y.z
#endif

[Setup]
; Ne jamais changer AppId : il relie les mises à jour à l'installation existante.
AppId={{4596453A-E2B2-4AA6-B501-264740A45B1E}
AppName={#AppName}
AppVersion={#AppVersion}
AppVerName={#AppName} {#AppVersion}
AppPublisher=Schennky
AppPublisherURL={#RepoUrl}
AppSupportURL={#RepoUrl}/issues
AppUpdatesURL={#RepoUrl}/releases
AppCopyright=Copyright (C) 2026 Schennky
VersionInfoVersion={#AppVersion}
DefaultDirName={autopf}\Schennky\Atlas
DisableProgramGroupPage=yes
PrivilegesRequired=admin
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
MinVersion=10.0
LicenseFile=..\LICENSE
SetupIconFile=..\assets\atlas.ico
UninstallDisplayIcon={app}\{#AppExe}
UninstallDisplayName={#AppName}
OutputDir=..\target\installer
OutputBaseFilename=SchennkyAtlas-Setup-{#AppVersion}
Compression=lzma2/max
SolidCompression=yes
WizardStyle=modern
; Ferme l'application si elle tourne encore pendant une mise à jour.
CloseApplications=force
RestartApplications=no

[Languages]
Name: "french"; MessagesFile: "compiler:Languages\French.isl"
Name: "english"; MessagesFile: "compiler:Default.isl"

[Tasks]
Name: "desktopicon"; Description: "{cm:CreateDesktopIcon}"; GroupDescription: "{cm:AdditionalIcons}"; Flags: unchecked

[Files]
Source: "..\target\release\{#AppExe}"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\LICENSE"; DestDir: "{app}"; DestName: "LICENSE.txt"; Flags: ignoreversion

[Icons]
Name: "{autoprograms}\{#AppName}"; Filename: "{app}\{#AppExe}"
Name: "{autodesktop}\{#AppName}"; Filename: "{app}\{#AppExe}"; Tasks: desktopicon

[Run]
; Installation manuelle : case « Lancer Schennky Atlas » à la fin de l'assistant.
Filename: "{app}\{#AppExe}"; Description: "{cm:LaunchProgram,{#AppName}}"; Flags: nowait postinstall skipifsilent runasoriginaluser
; Mise à jour depuis l'application (/SILENT /UPDATE) : relance automatique.
Filename: "{app}\{#AppExe}"; Flags: nowait runasoriginaluser; Check: IsUpdate

[Code]
function IsUpdate: Boolean;
var
  I: Integer;
begin
  Result := False;
  for I := 1 to ParamCount do
    if CompareText(ParamStr(I), '/UPDATE') = 0 then
      Result := True;
end;
