; FXdisk Inno Setup Script
#define MyAppName "FXdisk"
#define MyAppVersion "1.1.0"
#define MyAppPublisher "FXdesignz FZC"
#define MyAppURL "https://github.com/FXcodez/FXdisk"
#define MyAppExeName "fxdisk.exe"

[Setup]
AppId={{8E9B7D12-5C2A-4F81-9F6A-2D8B7E1A4C01}
AppName={#MyAppName}
AppVersion={#MyAppVersion}
AppPublisher={#MyAppPublisher}
AppPublisherURL={#MyAppURL}
AppSupportURL={#MyAppURL}
DefaultDirName={autopf}\FXdesignz\FXdisk
DefaultGroupName={#MyAppName}
AllowNoIcons=yes
LicenseFile=..\LICENSE
OutputDir=..\dist
OutputBaseFilename=FXdisk-{#MyAppVersion}-win64-setup
SetupIconFile=..\app\assets\icons\FXdisk_icon.ico
Compression=lzma2/ultra64
SolidCompression=yes
WizardStyle=modern
PrivilegesRequired=admin
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible

[Languages]
Name: "english"; MessagesFile: "compiler:Default.isl"

[Tasks]
Name: "desktopicon"; Description: "{cm:CreateDesktopIcon}"; GroupDescription: "{cm:AdditionalIcons}"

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

[Run]
Filename: "{app}\{#MyAppExeName}"; Description: "{cm:LaunchProgram,{#StringChange(MyAppName, '&', '&&')}}"; Flags: nowait postinstall skipifsilent
