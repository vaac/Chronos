#define AppName "Chronos Chapters"
#define ExeName "Chronos-Chapters.exe"
#define ProgId "vaac.ChronosChapters.Video"
#define AppPath "Software\Microsoft\Windows\CurrentVersion\App Paths\" + ExeName
#define Capabilities "Software\vaac\ChronosChapters\Capabilities"
#ifndef PayloadDir
  #define PayloadDir "..\target\windows-package\payload"
#endif
#ifndef OutputPath
  #define OutputPath "..\target\windows-package"
#endif
#ifndef AppVersion
  #define AppVersion "0.1.9"
#endif

[Setup]
AppId=vaac.ChronosChapters
AppName={#AppName}
AppVersion={#AppVersion}
AppPublisher=vaac
AppPublisherURL=https://github.com/vaac/Chronos/tree/fix/chapter-based-seek
DefaultDirName={code:InstalledDirectory}
DefaultGroupName={#AppName}
DisableProgramGroupPage=yes
PrivilegesRequired=lowest
PrivilegesRequiredOverridesAllowed=dialog
UsePreviousPrivileges=no
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
UsePreviousAppDir=no
UninstallDisplayIcon={app}\{#ExeName}
ChangesAssociations=yes
SetupIconFile=..\icon.ico
OutputDir={#OutputPath}
OutputBaseFilename=Chronos-Chapters-Setup-x64
Compression=lzma2/normal
SolidCompression=yes

[Files]
Source: "{#PayloadDir}\*"; DestDir: "{app}"; Flags: ignoreversion recursesubdirs createallsubdirs

[Icons]
Name: "{autoprograms}\{#AppName}"; Filename: "{app}\{#ExeName}"; WorkingDir: "{app}"

[Registry]
Root: HKA; Subkey: "{#AppPath}"; ValueType: string; ValueData: "{app}\{#ExeName}"; Flags: uninsdeletekey
Root: HKA; Subkey: "Software\Classes\Applications\{#ExeName}"; ValueType: string; ValueName: "FriendlyAppName"; ValueData: "{#AppName}"; Flags: uninsdeletekey
Root: HKA; Subkey: "Software\Classes\Applications\{#ExeName}\shell\open\command"; ValueType: string; ValueData: """{app}\{#ExeName}"" ""%1"""
Root: HKA; Subkey: "Software\Classes\{#ProgId}"; ValueType: string; ValueData: "{#AppName} Video"; Flags: uninsdeletekey
Root: HKA; Subkey: "Software\Classes\{#ProgId}\DefaultIcon"; ValueType: string; ValueData: "{app}\{#ExeName},0"
Root: HKA; Subkey: "Software\Classes\{#ProgId}\shell\open\command"; ValueType: string; ValueData: """{app}\{#ExeName}"" ""%1"""
Root: HKA; Subkey: "{#Capabilities}"; ValueType: string; ValueName: "ApplicationName"; ValueData: "{#AppName}"; Flags: uninsdeletekey
Root: HKA; Subkey: "{#Capabilities}"; ValueType: string; ValueName: "ApplicationDescription"; ValueData: "Video player with chapter management and chapter-based seeking."
Root: HKA; Subkey: "Software\RegisteredApplications"; ValueType: string; ValueName: "{#AppName}"; ValueData: "{#Capabilities}"; Flags: uninsdeletevalue
Root: HKA; Subkey: "Software\Classes\.mp4\OpenWithProgids"; ValueType: string; ValueData: ""; ValueName: "{#ProgId}"; Flags: uninsdeletevalue
Root: HKA; Subkey: "{#Capabilities}\FileAssociations"; ValueType: string; ValueName: ".mp4"; ValueData: "{#ProgId}"
Root: HKA; Subkey: "Software\Classes\.mkv\OpenWithProgids"; ValueType: string; ValueData: ""; ValueName: "{#ProgId}"; Flags: uninsdeletevalue
Root: HKA; Subkey: "{#Capabilities}\FileAssociations"; ValueType: string; ValueName: ".mkv"; ValueData: "{#ProgId}"
Root: HKA; Subkey: "Software\Classes\.ts\OpenWithProgids"; ValueType: string; ValueData: ""; ValueName: "{#ProgId}"; Flags: uninsdeletevalue
Root: HKA; Subkey: "{#Capabilities}\FileAssociations"; ValueType: string; ValueName: ".ts"; ValueData: "{#ProgId}"
Root: HKA; Subkey: "Software\Classes\.avi\OpenWithProgids"; ValueType: string; ValueData: ""; ValueName: "{#ProgId}"; Flags: uninsdeletevalue
Root: HKA; Subkey: "{#Capabilities}\FileAssociations"; ValueType: string; ValueName: ".avi"; ValueData: "{#ProgId}"
Root: HKA; Subkey: "Software\Classes\.mov\OpenWithProgids"; ValueType: string; ValueData: ""; ValueName: "{#ProgId}"; Flags: uninsdeletevalue
Root: HKA; Subkey: "{#Capabilities}\FileAssociations"; ValueType: string; ValueName: ".mov"; ValueData: "{#ProgId}"
Root: HKA; Subkey: "Software\Classes\.wmv\OpenWithProgids"; ValueType: string; ValueData: ""; ValueName: "{#ProgId}"; Flags: uninsdeletevalue
Root: HKA; Subkey: "{#Capabilities}\FileAssociations"; ValueType: string; ValueName: ".wmv"; ValueData: "{#ProgId}"
Root: HKA; Subkey: "Software\Classes\.flv\OpenWithProgids"; ValueType: string; ValueData: ""; ValueName: "{#ProgId}"; Flags: uninsdeletevalue
Root: HKA; Subkey: "{#Capabilities}\FileAssociations"; ValueType: string; ValueName: ".flv"; ValueData: "{#ProgId}"
Root: HKA; Subkey: "Software\Classes\.webm\OpenWithProgids"; ValueType: string; ValueData: ""; ValueName: "{#ProgId}"; Flags: uninsdeletevalue
Root: HKA; Subkey: "{#Capabilities}\FileAssociations"; ValueType: string; ValueName: ".webm"; ValueData: "{#ProgId}"
Root: HKA; Subkey: "Software\Classes\.m4v\OpenWithProgids"; ValueType: string; ValueData: ""; ValueName: "{#ProgId}"; Flags: uninsdeletevalue
Root: HKA; Subkey: "{#Capabilities}\FileAssociations"; ValueType: string; ValueName: ".m4v"; ValueData: "{#ProgId}"
Root: HKA; Subkey: "Software\Classes\.mpeg\OpenWithProgids"; ValueType: string; ValueData: ""; ValueName: "{#ProgId}"; Flags: uninsdeletevalue
Root: HKA; Subkey: "{#Capabilities}\FileAssociations"; ValueType: string; ValueName: ".mpeg"; ValueData: "{#ProgId}"
Root: HKA; Subkey: "Software\Classes\.mpg\OpenWithProgids"; ValueType: string; ValueData: ""; ValueName: "{#ProgId}"; Flags: uninsdeletevalue
Root: HKA; Subkey: "{#Capabilities}\FileAssociations"; ValueType: string; ValueName: ".mpg"; ValueData: "{#ProgId}"
Root: HKA; Subkey: "Software\Classes\.m2ts\OpenWithProgids"; ValueType: string; ValueData: ""; ValueName: "{#ProgId}"; Flags: uninsdeletevalue
Root: HKA; Subkey: "{#Capabilities}\FileAssociations"; ValueType: string; ValueName: ".m2ts"; ValueData: "{#ProgId}"
Root: HKA; Subkey: "Software\Classes\.mxf\OpenWithProgids"; ValueType: string; ValueData: ""; ValueName: "{#ProgId}"; Flags: uninsdeletevalue
Root: HKA; Subkey: "{#Capabilities}\FileAssociations"; ValueType: string; ValueName: ".mxf"; ValueData: "{#ProgId}"

[Code]
function InstalledExe(ForAllUsers: Boolean; var ExePath: String): Boolean;
begin
  if ForAllUsers then
    Result := RegQueryStringValue(HKLM, '{#AppPath}', '', ExePath)
  else
    Result := RegQueryStringValue(HKCU, '{#AppPath}', '', ExePath);
end;

function InstalledDirectory(Param: String): String;
var
  RegisteredExe: String;
begin
  if IsAdminInstallMode then
    Result := ExpandConstant('{autopf}\{#AppName}')
  else
    Result := ExpandConstant('{localappdata}\Programs\{#AppName}');

  if InstalledExe(IsAdminInstallMode, RegisteredExe) and FileExists(RegisteredExe) then
    Result := ExtractFileDir(RegisteredExe);
end;

function PrepareToInstall(var NeedsRestart: Boolean): String;
var
  Target, OtherExe: String;
begin
  Result := '';
  Target := AddBackslash(WizardDirValue);
  if FileExists(Target + 'portable.ini') then
    Result := 'Choose a different folder. This folder contains a portable copy of Chronos Chapters.'
  else if InstalledExe(not IsAdminInstallMode, OtherExe) and FileExists(OtherExe) and
          (CompareText(Target, AddBackslash(ExtractFileDir(OtherExe))) = 0) then
    Result := 'Choose a different folder. Chronos Chapters is already installed there for the other user scope.';
end;
