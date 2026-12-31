; Built by package.py with Inno Setup 7. Do not copy a user's profile into the package.
#ifndef ReleaseVersion
  #error Run package.py to read the version and verify the release binary.
#endif

[Setup]
AppId={{40CECEA0-5496-4D18-9ADC-77411485D99B}
AppName=InsightCraft
AppVersion={#ReleaseVersion}
VersionInfoVersion={#ReleaseVersion}.0
VersionInfoDescription=InsightCraft Setup
VersionInfoProductName=InsightCraft
AppPublisher=InsightCraft
DefaultDirName={autopf}\InsightCraft
UsePreviousAppDir=no
DisableDirPage=yes
DisableProgramGroupPage=yes
DefaultGroupName=InsightCraft
; A new install defaults to the current account. Existing installs retain their scope.
PrivilegesRequired=lowest
PrivilegesRequiredOverridesAllowed=dialog
UsePreviousPrivileges=yes
SetupArchitecture=x64
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
MinVersion=10.0
WizardStyle=modern dynamic
DisableWelcomePage=no
SetupIconFile=InsightCraft.ico
UninstallDisplayIcon={app}\InsightCraft.exe
CloseApplications=no
RestartApplications=no
ChangesAssociations=yes
Compression=lzma2
SolidCompression=yes
OutputDir=dist
OutputBaseFilename=InsightCraft-Setup-x64

[Languages]
Name: "german"; MessagesFile: "compiler:Languages\German.isl"
Name: "english"; MessagesFile: "compiler:Default.isl"

[Messages]
english.WelcomeLabel2=This will install [name/ver] on this computer.%n%nSave your work and close InsightCraft before continuing. Setup works offline.
english.FinishedLabel=You can now open [name] from the Start menu. Uninstalling will leave your reports in place.
german.WelcomeLabel2=Dieser Assistent installiert [name/ver] auf diesem Computer.%n%nBitte sichern Sie offene Berichte und schließen Sie InsightCraft vor der Installation.%n%nDie Installation benötigt keine Internetverbindung.
german.FinishedLabel=Sie können [name] jetzt im Startmenü öffnen. Ihre persönlichen Daten bleiben bei einer Deinstallation erhalten.

[Tasks]
Name: "desktopicon"; Description: "{cm:CreateDesktopIcon}"; GroupDescription: "{cm:AdditionalIcons}"; Flags: unchecked

[Files]
Source: "{#AppExecutable}"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\DATENSCHUTZ.md"; DestDir: "{app}"; DestName: "Datenschutz.txt"; Flags: ignoreversion
Source: "..\LICENSE"; DestDir: "{app}"; DestName: "LICENSE.txt"; Flags: ignoreversion
Source: "..\THIRD_PARTY.txt"; DestDir: "{app}"; Flags: ignoreversion

Source: "..\bridge\export_pbix.py"; DestDir: "{app}\Tools\PBIX"; Flags: ignoreversion
Source: "..\bridge\requirements-export.txt"; DestDir: "{app}\Tools\PBIX"; Flags: ignoreversion
Source: "..\bridge\import_pbix.py"; DestDir: "{app}\Tools\PBIX"; Flags: ignoreversion
Source: "..\bridge\requirements.txt"; DestDir: "{app}\Tools\PBIX"; Flags: ignoreversion
Source: "..\bridge\local_formats.py"; DestDir: "{app}\Tools\PBIX"; Flags: ignoreversion
Source: "..\bridge\requirements-local.txt"; DestDir: "{app}\Tools\PBIX"; Flags: ignoreversion
Source: "..\bridge\README.md"; DestDir: "{app}\Tools\PBIX"; Flags: ignoreversion

[Registry]
Root: HKA; Subkey: "Software\Classes\InsightCraft.Report"; ValueType: string; ValueName: ""; ValueData: "InsightCraft Report"; Flags: uninsdeletekey
Root: HKA; Subkey: "Software\Classes\InsightCraft.Report\DefaultIcon"; ValueType: string; ValueName: ""; ValueData: """{app}\InsightCraft.exe"",0"
Root: HKA; Subkey: "Software\Classes\InsightCraft.Report\shell\open\command"; ValueType: string; ValueName: ""; ValueData: """{app}\InsightCraft.exe"" ""%1"""
Root: HKA; Subkey: "Software\Classes\.icraft\OpenWithProgids"; ValueType: string; ValueName: "InsightCraft.Report"; ValueData: ""; Flags: uninsdeletevalue
Root: HKA; Subkey: "Software\Classes\InsightCraft.Template"; ValueType: string; ValueName: ""; ValueData: "InsightCraft Template"; Flags: uninsdeletekey
Root: HKA; Subkey: "Software\Classes\InsightCraft.Template\DefaultIcon"; ValueType: string; ValueName: ""; ValueData: """{app}\InsightCraft.exe"",0"
Root: HKA; Subkey: "Software\Classes\InsightCraft.Template\shell\open\command"; ValueType: string; ValueName: ""; ValueData: """{app}\InsightCraft.exe"" ""%1"""
Root: HKA; Subkey: "Software\Classes\.ictemplate\OpenWithProgids"; ValueType: string; ValueName: "InsightCraft.Template"; ValueData: ""; Flags: uninsdeletevalue

[InstallDelete]
; Only retired copies shipped by 1.6.0. Preserve modified scripts and user data.
Type: files; Name: "{app}\Tools\Cloud\insightcraft_cloud.py"; Check: RetiredCopy('Tools\Cloud\insightcraft_cloud.py', '0028fd211035ae70dc7267035d269df688751bb36169b831456027d6323531b1')
Type: files; Name: "{app}\Tools\Cloud\README.md"; Check: RetiredCopy('Tools\Cloud\README.md', '2bb2c779b2caa5509ee969ab70fa13b4c00ec4e7e5f59320661dcf8f21b4e290')
Type: files; Name: "{app}\Tools\Portal\portal.py"; Check: RetiredCopy('Tools\Portal\portal.py', '87d9708faffb24103df34746d0c18f980f3bd9b9592a7b689e4ae1b0acd00658')
Type: files; Name: "{app}\Tools\Portal\README.md"; Check: RetiredCopy('Tools\Portal\README.md', '20b78b1c7a8ef33561c637e65f5c23fdb2dde98dee7af6b07af9666d56597b8d')

[Icons]
Name: "{autoprograms}\InsightCraft"; Filename: "{app}\InsightCraft.exe"; WorkingDir: "{app}"
Name: "{autoprograms}\InsightCraft Viewer"; Filename: "{app}\InsightCraft.exe"; Parameters: "--viewer"; WorkingDir: "{app}"; AppUserModelID: "InsightCraft.Viewer"
Name: "{autodesktop}\InsightCraft"; Filename: "{app}\InsightCraft.exe"; WorkingDir: "{app}"; Tasks: desktopicon

[Code]
function RetiredCopy(const Name, Digest: String): Boolean;
var
  Target: String;
begin
  Target := ExpandConstant('{app}') + '\' + Name;
  Result := False;
  if FileExists(Target) then
    try
      Result := CompareText(GetSHA256OfFile(Target), Digest) = 0;
    except
      Result := False;
    end;
end;

function PrepareToInstall(var NeedsRestart: Boolean): String;
begin
  Result := '';
  if IsAdminInstallMode and not IsAdmin then
    Result := 'Die Installation für alle Benutzer erfordert Administratorrechte. Installing for all users requires administrator privileges.'
  else if CompareText(ExpandConstant('{app}'), ExpandConstant('{autopf}\InsightCraft')) <> 0 then
    Result := 'Bitte das vorgegebene Ziel verwenden. Please use the default installation folder.'
  else if not (FileExists(ExpandConstant('{sys}\winsqlite3.dll')) and FileExists(ExpandConstant('{sys}\odbc32.dll'))) then
    Result := 'Windows SQLite oder ODBC fehlt. Bitte Windows aktualisieren. Windows SQLite or ODBC is missing. Please update Windows.';
end;
