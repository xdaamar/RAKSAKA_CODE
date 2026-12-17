#ifndef AppVersion
  #define AppVersion "1.0.0"
#endif

[Setup]
AppId={{8D6B4F3E-4F2A-4D2C-9E3B-6A7B8C9D0E1F}
AppName=Raksaka Code
AppVersion={#AppVersion}
AppVerName=Raksaka Code {#AppVersion}
AppPublisher=Raksaka Code
AppPublisherURL=https://github.com/xdaamar/RAKSAKA_CODE
AppSupportURL=https://github.com/xdaamar/RAKSAKA_CODE/issues
AppUpdatesURL=https://github.com/xdaamar/RAKSAKA_CODE/releases
DefaultDirName={autopf}\RaksakaCode
DefaultGroupName=Raksaka Code
AllowNoIcons=yes
PrivilegesRequired=lowest
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
LicenseFile=..\LICENSE
SetupIconFile=..\assets\icon.ico
UninstallDisplayIcon={app}\raksaka.exe
OutputDir=..\dist
OutputBaseFilename=RaksakaCode-Setup-{#AppVersion}-x64
Compression=lzma2/max
SolidCompression=yes
WizardStyle=modern

[Languages]
Name: "english"; MessagesFile: "compiler:Default.isl"

[Tasks]
Name: "desktopicon"; Description: "{cm:CreateDesktopIcon}"; GroupDescription: "{cm:AdditionalIcons}"

[Files]
Source: "..\target\release\raksaka.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\README.md"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\LICENSE"; DestDir: "{app}"; Flags: ignoreversion

[Icons]
Name: "{group}\Raksaka Code"; Filename: "{app}\raksaka.exe"
Name: "{group}\Uninstall Raksaka Code"; Filename: "{uninstallexe}"
Name: "{autodesktop}\Raksaka Code"; Filename: "{app}\raksaka.exe"; Tasks: desktopicon

[Run]
Filename: "{app}\raksaka.exe"; Description: "{cm:LaunchProgram,Raksaka Code}"; Flags: nowait postinstall skipifsilent

[Code]
procedure CurUninstallStepChanged(CurUninstallStep: TUninstallStep);
var
  DataDir: string;
begin
  if CurUninstallStep = usPostUninstall then
  begin
    DataDir := ExpandConstant('{localappdata}\RaksakaCode');
    if DirExists(DataDir) and not UninstallSilent then
    begin
      if MsgBox('Do you also want to remove Raksaka Code local database, settings, and logs in:' + #13#10 + DataDir, mbConfirmation, MB_YESNO or MB_DEFBUTTON2) = IDYES then
      begin
        DelTree(DataDir, True, True, True);
      end;
    end;
  end;
end;
