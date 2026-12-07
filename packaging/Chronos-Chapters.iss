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
DefaultDirName={localappdata}\Programs\{#AppName}
DefaultGroupName={#AppName}
DisableProgramGroupPage=yes
PrivilegesRequired=lowest
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
UsePreviousAppDir=no
Uninstallable=InstalledMode
UninstallDisplayIcon={app}\{#ExeName}
ChangesAssociations=InstalledMode
SetupIconFile=..\icon.ico
OutputDir={#OutputPath}
OutputBaseFilename=Chronos-Chapters-Setup-x64
Compression=lzma2/normal
SolidCompression=yes

[Files]
Source: "{#PayloadDir}\*"; DestDir: "{app}"; Flags: ignoreversion recursesubdirs createallsubdirs

[Icons]
Name: "{autoprograms}\{#AppName}"; Filename: "{app}\{#ExeName}"; WorkingDir: "{app}"; Check: InstalledMode

[INI]
Filename: "{app}\portable.ini"; Section: "ChronosChapters"; Key: "Mode"; String: "Portable"; Check: PortableMode

[Registry]
Root: HKCU; Subkey: "{#AppPath}"; ValueType: string; ValueData: "{app}\{#ExeName}"; Flags: uninsdeletekey; Check: InstalledMode
Root: HKCU; Subkey: "Software\Classes\Applications\{#ExeName}"; ValueType: string; ValueName: "FriendlyAppName"; ValueData: "{#AppName}"; Flags: uninsdeletekey; Check: InstalledMode
Root: HKCU; Subkey: "Software\Classes\Applications\{#ExeName}\shell\open\command"; ValueType: string; ValueData: """{app}\{#ExeName}"" ""%1"""; Check: InstalledMode
Root: HKCU; Subkey: "Software\Classes\{#ProgId}"; ValueType: string; ValueData: "{#AppName} Video"; Flags: uninsdeletekey; Check: InstalledMode
Root: HKCU; Subkey: "Software\Classes\{#ProgId}\DefaultIcon"; ValueType: string; ValueData: "{app}\{#ExeName},0"; Check: InstalledMode
Root: HKCU; Subkey: "Software\Classes\{#ProgId}\shell\open\command"; ValueType: string; ValueData: """{app}\{#ExeName}"" ""%1"""; Check: InstalledMode
Root: HKCU; Subkey: "{#Capabilities}"; ValueType: string; ValueName: "ApplicationName"; ValueData: "{#AppName}"; Flags: uninsdeletekey; Check: InstalledMode
Root: HKCU; Subkey: "{#Capabilities}"; ValueType: string; ValueName: "ApplicationDescription"; ValueData: "Video player with chapter management and chapter-based seeking."; Check: InstalledMode
Root: HKCU; Subkey: "Software\RegisteredApplications"; ValueType: string; ValueName: "{#AppName}"; ValueData: "{#Capabilities}"; Flags: uninsdeletevalue; Check: InstalledMode
Root: HKCU; Subkey: "Software\Classes\.mp4\OpenWithProgids"; ValueType: string; ValueData: ""; ValueName: "{#ProgId}"; Flags: uninsdeletevalue; Check: InstalledMode
Root: HKCU; Subkey: "{#Capabilities}\FileAssociations"; ValueType: string; ValueName: ".mp4"; ValueData: "{#ProgId}"; Check: InstalledMode
Root: HKCU; Subkey: "Software\Classes\.mkv\OpenWithProgids"; ValueType: string; ValueData: ""; ValueName: "{#ProgId}"; Flags: uninsdeletevalue; Check: InstalledMode
Root: HKCU; Subkey: "{#Capabilities}\FileAssociations"; ValueType: string; ValueName: ".mkv"; ValueData: "{#ProgId}"; Check: InstalledMode
Root: HKCU; Subkey: "Software\Classes\.ts\OpenWithProgids"; ValueType: string; ValueData: ""; ValueName: "{#ProgId}"; Flags: uninsdeletevalue; Check: InstalledMode
Root: HKCU; Subkey: "{#Capabilities}\FileAssociations"; ValueType: string; ValueName: ".ts"; ValueData: "{#ProgId}"; Check: InstalledMode
Root: HKCU; Subkey: "Software\Classes\.avi\OpenWithProgids"; ValueType: string; ValueData: ""; ValueName: "{#ProgId}"; Flags: uninsdeletevalue; Check: InstalledMode
Root: HKCU; Subkey: "{#Capabilities}\FileAssociations"; ValueType: string; ValueName: ".avi"; ValueData: "{#ProgId}"; Check: InstalledMode
Root: HKCU; Subkey: "Software\Classes\.mov\OpenWithProgids"; ValueType: string; ValueData: ""; ValueName: "{#ProgId}"; Flags: uninsdeletevalue; Check: InstalledMode
Root: HKCU; Subkey: "{#Capabilities}\FileAssociations"; ValueType: string; ValueName: ".mov"; ValueData: "{#ProgId}"; Check: InstalledMode
Root: HKCU; Subkey: "Software\Classes\.wmv\OpenWithProgids"; ValueType: string; ValueData: ""; ValueName: "{#ProgId}"; Flags: uninsdeletevalue; Check: InstalledMode
Root: HKCU; Subkey: "{#Capabilities}\FileAssociations"; ValueType: string; ValueName: ".wmv"; ValueData: "{#ProgId}"; Check: InstalledMode
Root: HKCU; Subkey: "Software\Classes\.flv\OpenWithProgids"; ValueType: string; ValueData: ""; ValueName: "{#ProgId}"; Flags: uninsdeletevalue; Check: InstalledMode
Root: HKCU; Subkey: "{#Capabilities}\FileAssociations"; ValueType: string; ValueName: ".flv"; ValueData: "{#ProgId}"; Check: InstalledMode
Root: HKCU; Subkey: "Software\Classes\.webm\OpenWithProgids"; ValueType: string; ValueData: ""; ValueName: "{#ProgId}"; Flags: uninsdeletevalue; Check: InstalledMode
Root: HKCU; Subkey: "{#Capabilities}\FileAssociations"; ValueType: string; ValueName: ".webm"; ValueData: "{#ProgId}"; Check: InstalledMode
Root: HKCU; Subkey: "Software\Classes\.m4v\OpenWithProgids"; ValueType: string; ValueData: ""; ValueName: "{#ProgId}"; Flags: uninsdeletevalue; Check: InstalledMode
Root: HKCU; Subkey: "{#Capabilities}\FileAssociations"; ValueType: string; ValueName: ".m4v"; ValueData: "{#ProgId}"; Check: InstalledMode
Root: HKCU; Subkey: "Software\Classes\.mpeg\OpenWithProgids"; ValueType: string; ValueData: ""; ValueName: "{#ProgId}"; Flags: uninsdeletevalue; Check: InstalledMode
Root: HKCU; Subkey: "{#Capabilities}\FileAssociations"; ValueType: string; ValueName: ".mpeg"; ValueData: "{#ProgId}"; Check: InstalledMode
Root: HKCU; Subkey: "Software\Classes\.mpg\OpenWithProgids"; ValueType: string; ValueData: ""; ValueName: "{#ProgId}"; Flags: uninsdeletevalue; Check: InstalledMode
Root: HKCU; Subkey: "{#Capabilities}\FileAssociations"; ValueType: string; ValueName: ".mpg"; ValueData: "{#ProgId}"; Check: InstalledMode
Root: HKCU; Subkey: "Software\Classes\.m2ts\OpenWithProgids"; ValueType: string; ValueData: ""; ValueName: "{#ProgId}"; Flags: uninsdeletevalue; Check: InstalledMode
Root: HKCU; Subkey: "{#Capabilities}\FileAssociations"; ValueType: string; ValueName: ".m2ts"; ValueData: "{#ProgId}"; Check: InstalledMode
Root: HKCU; Subkey: "Software\Classes\.mxf\OpenWithProgids"; ValueType: string; ValueData: ""; ValueName: "{#ProgId}"; Flags: uninsdeletevalue; Check: InstalledMode
Root: HKCU; Subkey: "{#Capabilities}\FileAssociations"; ValueType: string; ValueName: ".mxf"; ValueData: "{#ProgId}"; Check: InstalledMode

[Code]
var
  ModePage: TInputOptionWizardPage;
  DirectoryIsPortable: Boolean;

function PortableMode: Boolean;
begin
  Result := ExpandConstant('{param:PORTABLE|0}') = '1';
  if ModePage <> nil then
    Result := ModePage.SelectedValueIndex = 1;
end;

function InstalledMode: Boolean;
begin
  Result := not PortableMode;
end;

function InstalledDirectory: String;
var
  RegisteredExe: String;
begin
  Result := ExpandConstant('{localappdata}\Programs\{#AppName}');
  if RegQueryStringValue(HKCU, '{#AppPath}', '', RegisteredExe) and
     FileExists(RegisteredExe) then
    Result := ExtractFileDir(RegisteredExe);
end;

procedure SetModeDirectory;
begin
  DirectoryIsPortable := PortableMode;
  if DirectoryIsPortable then
    WizardForm.DirEdit.Text := ExpandConstant('{userdocs}\Chronos Chapters Portable')
  else
    WizardForm.DirEdit.Text := InstalledDirectory;
end;

procedure InitializeWizard;
begin
  ModePage := CreateInputOptionPage(wpWelcome, 'Setup mode',
    'Choose how to use Chronos Chapters', 'Select one option.', True, False);
  ModePage.Add('Install for this Windows user');
  ModePage.Add('Portable (extract files and keep settings in the selected folder)');
  if ExpandConstant('{param:PORTABLE|0}') = '1' then
    ModePage.SelectedValueIndex := 1
  else
    ModePage.SelectedValueIndex := 0;

  DirectoryIsPortable := PortableMode;
  if ExpandConstant('{param:DIR|}') = '' then
    SetModeDirectory;
end;

function NextButtonClick(CurPageID: Integer): Boolean;
var
  Target: String;
begin
  Result := True;
  if (CurPageID = ModePage.ID) and (DirectoryIsPortable <> PortableMode) then
    SetModeDirectory;
  if CurPageID = wpSelectDir then
  begin
    Target := AddBackslash(WizardDirValue);
    if FileExists(Target + '{#ExeName}') and
       (FileExists(Target + 'portable.ini') <> PortableMode) then
    begin
      MsgBox('Choose a different folder. It already contains Chronos Chapters in the other setup mode.', mbError, MB_OK);
      Result := False;
    end;
  end;
end;
