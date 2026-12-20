; The installer for Windows. Inno Setup 6 makes it. `scripts/package.py` gives
; the version, the folder with the files, and the folder for the result.

#define Name "Imperator"
#define Page "https://github.com/Stiven-Gjekaj/Imperator"

[Setup]
; This number names the application for each later version. Do not change it.
AppId={{7B0D2C1E-5B7A-4A0C-9C4B-2F1D6E8A3C55}
AppName={#Name}
AppVersion={#Version}
AppPublisher=Stiven Gjekaj
AppPublisherURL={#Page}
AppSupportURL={#Page}/issues
DefaultDirName={autopf}\{#Name}
DisableProgramGroupPage=yes
LicenseFile={#Files}\LICENSE.txt
; No administrator is necessary. The program goes into the folder of the user.
PrivilegesRequired=lowest
PrivilegesRequiredOverridesAllowed=dialog
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
MinVersion=10.0.18362
OutputDir={#Out}
OutputBaseFilename={#BaseName}
SetupIconFile={#Icon}
UninstallDisplayIcon={app}\imperator.exe
Compression=lzma2/max
SolidCompression=yes
WizardStyle=modern
; Windows closes the program before it changes the files.
CloseApplications=yes

[Tasks]
Name: "desktopicon"; Description: "{cm:CreateDesktopIcon}"; GroupDescription: "{cm:AdditionalIcons}"; Flags: unchecked

[Files]
Source: "{#Files}\*"; DestDir: "{app}"; Flags: ignoreversion recursesubdirs

; The games of the person are in a different folder, and they stay there after
; the program is gone.
[Icons]
Name: "{autoprograms}\{#Name}"; Filename: "{app}\imperator.exe"
Name: "{autodesktop}\{#Name}"; Filename: "{app}\imperator.exe"; Tasks: desktopicon

[Run]
Filename: "{app}\imperator.exe"; Description: "{cm:LaunchProgram,{#Name}}"; Flags: nowait postinstall skipifsilent
