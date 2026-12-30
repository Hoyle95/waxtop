#define Version GetVersionNumbersString("..\target\release\waxtop.exe")
#define Short Copy(Version, 1, RPos(".", Version) - 1)

[Setup]
AppId={{6D1B0C52-3E0B-4B57-9C1E-7A54A6F0E9D3}
AppName=Waxtop
AppVersion={#Short}
AppVerName=Waxtop {#Short}
VersionInfoVersion={#Version}
DefaultDirName={autopf}\Waxtop
DisableProgramGroupPage=yes
DisableDirPage=auto
PrivilegesRequired=lowest
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
MinVersion=10.0.17134
OutputDir=..\dist
OutputBaseFilename=Waxtop-Setup-{#Short}
SetupIconFile=..\assets\waxtop.ico
UninstallDisplayIcon={app}\Waxtop.exe
WizardStyle=modern
Compression=lzma2/max
SolidCompression=yes
CloseApplications=no

[Messages]
WinVersionTooLowError=Waxtop needs Windows 10 version 1803 or later.

[Files]
Source: "..\target\release\waxtop.exe"; DestDir: "{app}"; DestName: "Waxtop.exe"; Flags: ignoreversion

[Icons]
Name: "{autoprograms}\Waxtop"; Filename: "{app}\Waxtop.exe"

[Registry]
Root: HKCU; Subkey: "Software\Waxtop"; Flags: dontcreatekey uninsdeletekey
Root: HKCU; Subkey: "Software\Microsoft\Windows\CurrentVersion\Run"; ValueType: none; ValueName: "Waxtop"; Flags: dontcreatekey uninsdeletevalue
Root: HKCU; Subkey: "Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\Run"; ValueType: none; ValueName: "Waxtop"; Flags: dontcreatekey uninsdeletevalue

[Run]
Filename: "{app}\Waxtop.exe"; Parameters: "--startup on"; Description: "Start Waxtop when Windows starts"; Flags: postinstall skipifsilent; Check: IsNew
Filename: "{app}\Waxtop.exe"; Description: "Launch Waxtop now"; Flags: postinstall nowait skipifsilent

[UninstallRun]
Filename: "{app}\Waxtop.exe"; Parameters: "--stop"; RunOnceId: "Stop"

[Code]
var
  Fresh: Boolean;

function InitializeSetup: Boolean;
begin
  Fresh := not RegKeyExists(HKCU, 'Software\Microsoft\Windows\CurrentVersion\Uninstall\{6D1B0C52-3E0B-4B57-9C1E-7A54A6F0E9D3}_is1');
  Result := True;
end;

function IsNew: Boolean;
begin
  Result := Fresh;
end;

function PrepareToInstall(var NeedsRestart: Boolean): String;
var
  Code: Integer;
begin
  ExtractTemporaryFile('waxtop.exe');
  Exec(ExpandConstant('{tmp}\waxtop.exe'), '--stop', '', SW_HIDE, ewWaitUntilTerminated, Code);
  Result := '';
end;
