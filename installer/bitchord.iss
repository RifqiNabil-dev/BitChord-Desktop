#define MyAppName "BitChord"
#ifndef MyAppVersion
  #define MyAppVersion "0.1.2"
#endif
#define MyAppPublisher "RifqiNabil-dev"
#define MyAppURL "https://github.com/RifqiNabil-dev"
#define MyAppExeName "bitchord-desktop.exe"

[Setup]
; ID unik aplikasi — jangan diubah setelah rilis agar update menimpa instalasi lama
AppId={{8F3B9C1A-4D2E-4A7B-9E15-6C0A2F8B1D44}
AppName={#MyAppName}
AppVersion={#MyAppVersion}
AppPublisher={#MyAppPublisher}
AppPublisherURL={#MyAppURL}
AppSupportURL={#MyAppURL}
AppUpdatesURL={#MyAppURL}
DefaultDirName={autopf}\{#MyAppName}
DefaultGroupName={#MyAppName}
DisableProgramGroupPage=yes
LicenseFile=..\LICENSE
; Install per-user (tanpa popup Admin/UAC), sama seperti currentUser di NSIS
PrivilegesRequired=lowest
CloseApplications=yes
PrivilegesRequiredOverridesAllowed=dialog
OutputDir=..\target\release\bundle\inno
OutputBaseFilename=BitChord_{#MyAppVersion}_x64-setup
SetupIconFile=..\src-tauri\icons\icon.ico
; Tampilan modern & dukungan DPI tajam
WizardStyle=modern
WizardImageFile=assets\wizard-sidebar-100.bmp,assets\wizard-sidebar-125.bmp,assets\wizard-sidebar-150.bmp,assets\wizard-sidebar-200.bmp
WizardSmallImageFile=assets\wizard-small-100.bmp,assets\wizard-small-125.bmp,assets\wizard-small-150.bmp,assets\wizard-small-200.bmp
Compression=lzma2/max
SolidCompression=yes
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
UninstallDisplayIcon={app}\{#MyAppExeName}

[Languages]
Name: "english"; MessagesFile: "compiler:Default.isl"

[Tasks]
Name: "desktopicon"; Description: "{cm:CreateDesktopIcon}"; GroupDescription: "{cm:AdditionalIcons}"; Flags: unchecked

[Files]
Source: "..\target\release\{#MyAppExeName}"; DestDir: "{app}"; Flags: ignoreversion

[Icons]
Name: "{autoprograms}\{#MyAppName}"; Filename: "{app}\{#MyAppExeName}"
Name: "{autodesktop}\{#MyAppName}"; Filename: "{app}\{#MyAppExeName}"; Tasks: desktopicon

[Run]
Filename: "{app}\{#MyAppExeName}"; Description: "{cm:LaunchProgram,{#StringChange(MyAppName, '&', '&&')}}"; Flags: nowait postinstall skipifsilent
Filename: "{app}\{#MyAppExeName}"; Flags: nowait postinstall skipifnotsilent

[UninstallRun]
Filename: "{sys}\taskkill.exe"; Parameters: "/F /IM {#MyAppExeName}"; Flags: runhidden; RunOnceId: "KillBitChord"

[UninstallDelete]
Type: filesandordirs; Name: "{app}"

[Code]
procedure CurUninstallStepChanged(CurUninstallStep: TUninstallStep);
begin
  if (CurUninstallStep = usPostUninstall) and (not UninstallSilent) then
  begin
    if MsgBox('Do you also want to remove all BitChord user data (database, playback history, sign-in sessions, and cache)?',
              mbConfirmation, MB_YESNO or MB_DEFBUTTON2) = IDYES then
    begin
      DelTree(ExpandConstant('{localappdata}\com.bitchord.desktop'), True, True, True);
      DelTree(ExpandConstant('{localappdata}\BitChord'), True, True, True);
    end;
  end;
end;