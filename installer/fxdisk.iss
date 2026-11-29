; FXdisk Inno Setup 6 Production Script
#define MyAppName "FXdisk"
#define MyAppVersion "1.1.0"
#define MyAppPublisher "FXdesignz FZC"
#define MyAppURL "https://fxcodez.com"
#define MyAppSupportURL "https://github.com/FXcodez/FXdisk"
#define MyAppExeName "fxdisk.exe"

[Setup]
AppId={{8E9B7D12-5C2A-4F81-9F6A-2D8B7E1A4C01}
AppName={#MyAppName}
AppVersion={#MyAppVersion}
AppPublisher={#MyAppPublisher}
AppPublisherURL={#MyAppURL}
AppSupportURL={#MyAppSupportURL}
AppUpdatesURL={#MyAppSupportURL}
DefaultDirName={autopf}\FXdesignz\FXdisk
DefaultGroupName=FXdesignz\FXdisk
AllowNoIcons=yes
LicenseFile=..\LICENSE
OutputDir=..\dist
OutputBaseFilename=FXdisk_Setup_{#MyAppVersion}_x64
SetupIconFile=..\app\assets\icons\FXdisk_icon.ico
UninstallDisplayIcon={app}\{#MyAppExeName}
Compression=lzma2/ultra64
SolidCompression=yes
WizardStyle=modern
PrivilegesRequired=admin
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible

[Languages]
Name: "english"; MessagesFile: "compiler:Default.isl"

[Tasks]
Name: "desktopicon"; Description: "{cm:CreateDesktopIcon}"; GroupDescription: "{cm:AdditionalIcons}"; Flags: unchecked
Name: "contextmenu"; Description: "Add 'Scan with FXdisk' to Windows Explorer folder and drive context menus"; GroupDescription: "Windows Explorer Integration:"

[Files]
Source: "..\app\target\release\fxdisk.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\docs\help.html"; DestDir: "{app}\docs"; Flags: ignoreversion
Source: "..\docs\assets\*"; DestDir: "{app}\docs\assets"; Flags: ignoreversion recursesubdirs createallsubdirs
Source: "..\README.md"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\LICENSE"; DestDir: "{app}"; Flags: ignoreversion

[Icons]
Name: "{group}\{#MyAppName}"; Filename: "{app}\{#MyAppExeName}"
Name: "{group}\{#MyAppName} User Guide"; Filename: "{app}\docs\help.html"
Name: "{group}\{cm:UninstallProgram,{#MyAppName}}"; Filename: "{uninstallexe}"
Name: "{autodesktop}\{#MyAppName}"; Filename: "{app}\{#MyAppExeName}"; Tasks: desktopicon

[Registry]
; Windows Explorer Folder Context Menu ("Scan with FXdisk")
Root: HKCR; Subkey: "Directory\shell\FXdisk"; ValueType: string; ValueName: ""; ValueData: "Scan with FXdisk"; Flags: uninsdeletekey; Tasks: contextmenu
Root: HKCR; Subkey: "Directory\shell\FXdisk"; ValueType: string; ValueName: "Icon"; ValueData: """{app}\{#MyAppExeName}"",0"; Tasks: contextmenu
Root: HKCR; Subkey: "Directory\shell\FXdisk\command"; ValueType: string; ValueName: ""; ValueData: """{app}\{#MyAppExeName}"" ""%1"""; Tasks: contextmenu

; Windows Explorer Drive Context Menu ("Scan with FXdisk")
Root: HKCR; Subkey: "Drive\shell\FXdisk"; ValueType: string; ValueName: ""; ValueData: "Scan with FXdisk"; Flags: uninsdeletekey; Tasks: contextmenu
Root: HKCR; Subkey: "Drive\shell\FXdisk"; ValueType: string; ValueName: "Icon"; ValueData: """{app}\{#MyAppExeName}"",0"; Tasks: contextmenu
Root: HKCR; Subkey: "Drive\shell\FXdisk\command"; ValueType: string; ValueName: ""; ValueData: """{app}\{#MyAppExeName}"" ""%1"""; Tasks: contextmenu

[Run]
Filename: "{app}\{#MyAppExeName}"; Description: "{cm:LaunchProgram,{#StringChange(MyAppName, '&', '&&')}}"; Flags: nowait postinstall skipifsilent
