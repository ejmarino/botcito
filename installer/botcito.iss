; Botcito installer (Inno Setup 6). Build with installer\build.ps1 (cargo xtask
; installer), which passes the version from the git tags:
;   ISCC /DAppVersion=0.1.0-alpha.0.3 /DFileVersion=0.1.0.3 installer\botcito.iss
;
; - Per-user install (no admin): %LOCALAPPDATA%\Programs\Botcito, Start menu
;   shortcut, entry in "Installed apps".
; - Running it again over an existing install upgrades in place (same AppId):
;   it says which version is installed, closes the running app, replaces the
;   files and keeps the user's settings.
; - /RELAUNCH (Botcito passes it when it updates itself, with /SILENT): when
;   setup ends, it starts Botcito again, whether it installed or failed.
; - The uninstaller closes the app, removes the program folder, the "Start with
;   Windows" entry, and optionally the settings in %APPDATA%\botcito.

#ifndef AppVersion
  #define AppVersion "0.0.0"
#endif
; Windows wants four numbers here, without "-alpha".
#ifndef FileVersion
  #define FileVersion "0.0.0.0"
#endif
; Where cargo left the release build.
#ifndef BuildDir
  #define BuildDir "..\target\release"
#endif
#define AppName "Botcito"
#define AppExe "botcito.exe"
#define AppPublisher "Botcito"

[Setup]
; Never change AppId: upgrades and uninstall rely on it.
AppId={{A4970F8A-8AF8-4C9E-ABCB-F1648AA40C1B}
AppName={#AppName}
AppVersion={#AppVersion}
AppVerName={#AppName} {#AppVersion}
AppPublisher={#AppPublisher}
VersionInfoVersion={#FileVersion}
PrivilegesRequired=lowest
PrivilegesRequiredOverridesAllowed=
DefaultDirName={autopf}\{#AppName}
DefaultGroupName={#AppName}
DisableProgramGroupPage=yes
DisableDirPage=auto
UsePreviousAppDir=yes
DisableReadyPage=no
; We close the app ourselves (it has no regular window for Restart Manager).
CloseApplications=no
RestartApplications=no
OutputDir=..\dist
OutputBaseFilename=botcito-setup-{#AppVersion}
SetupIconFile=botcito.ico
UninstallDisplayIcon={app}\botcito.ico
UninstallDisplayName={#AppName}
WizardStyle=modern
WizardSmallImageFile=wizard-small.bmp
Compression=lzma2/max
SolidCompression=yes
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
MinVersion=10.0

[Languages]
Name: "es"; MessagesFile: "compiler:Languages\Spanish.isl"
Name: "en"; MessagesFile: "compiler:Default.isl"

[CustomMessages]
es.LaunchApp=Iniciar Botcito
en.LaunchApp=Launch Botcito
es.DesktopIcon=Crear un acceso directo en el escritorio
en.DesktopIcon=Create a desktop shortcut
es.UpgradeFrom=Botcito %1 ya está instalado. Se actualizará a la versión %2 y se conservará tu configuración.%n%n¿Continuar?
en.UpgradeFrom=Botcito %1 is already installed. It will be updated to version %2 and your settings will be kept.%n%nContinue?
es.SameVersion=Botcito %1 ya está instalado. ¿Querés reinstalarlo?
en.SameVersion=Botcito %1 is already installed. Do you want to reinstall it?
es.Downgrade=Hay una versión más nueva de Botcito instalada (%1). ¿Querés reemplazarla por la %2?
en.Downgrade=A newer version of Botcito is installed (%1). Do you want to replace it with %2?
es.DeleteSettings=¿Borrar también tu configuración de Botcito?%n%n%1%n%nSi elegís No, se conservará para una futura instalación.
en.DeleteSettings=Also delete your Botcito settings?%n%n%1%n%nIf you choose No, they are kept for a future install.

[Tasks]
Name: "desktopicon"; Description: "{cm:DesktopIcon}"; Flags: unchecked

[InstallDelete]
; The bundled assistants are installed from scratch, so one that a newer version
; no longer has does not stay. The user's are in another folder.
Type: filesandordirs; Name: "{app}\pets"
; The same for the bundled interactions.
Type: filesandordirs; Name: "{app}\action-plugins"

[Files]
Source: "{#BuildDir}\{#AppExe}"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\assets\pets\*"; DestDir: "{app}\pets"; Flags: ignoreversion recursesubdirs
Source: "{#BuildDir}\action-plugins\*"; DestDir: "{app}\action-plugins"; Flags: ignoreversion recursesubdirs
Source: "botcito.ico"; DestDir: "{app}"; Flags: ignoreversion

[Icons]
Name: "{autoprograms}\{#AppName}"; Filename: "{app}\{#AppExe}"; IconFilename: "{app}\botcito.ico"
Name: "{autodesktop}\{#AppName}"; Filename: "{app}\{#AppExe}"; IconFilename: "{app}\botcito.ico"; Tasks: desktopicon

[Run]
Filename: "{app}\{#AppExe}"; Description: "{cm:LaunchApp}"; Flags: nowait postinstall skipifsilent

[UninstallDelete]
; Anything left in the program folder (it only ever holds our files).
Type: filesandordirs; Name: "{app}"

[Code]
const
  UninstallKey = 'Software\Microsoft\Windows\CurrentVersion\Uninstall\{A4970F8A-8AF8-4C9E-ABCB-F1648AA40C1B}_is1';
  RunKey = 'Software\Microsoft\Windows\CurrentVersion\Run';

function InstalledVersion(): String;
begin
  Result := '';
  RegQueryStringValue(HKCU, UninstallKey, 'DisplayVersion', Result);
end;

{ Compares dotted numbers like 0.1.10 and 0.1.9. Returns -1, 0 or 1. }
function CompareNumbers(A, B: String): Integer;
var
  PA, PB, NA, NB: Integer;
begin
  Result := 0;
  while (Result = 0) and ((A <> '') or (B <> '')) do
  begin
    PA := Pos('.', A); PB := Pos('.', B);
    if PA = 0 then begin NA := StrToIntDef(A, 0); A := ''; end
    else begin NA := StrToIntDef(Copy(A, 1, PA - 1), 0); A := Copy(A, PA + 1, Length(A)); end;
    if PB = 0 then begin NB := StrToIntDef(B, 0); B := ''; end
    else begin NB := StrToIntDef(Copy(B, 1, PB - 1), 0); B := Copy(B, PB + 1, Length(B)); end;
    if NA < NB then Result := -1
    else if NA > NB then Result := 1;
  end;
end;

{ Compares versions like 1.2.3, 1.2.4-alpha.0.5 and 1.2.4. A version with
  something after "-" comes before the same one without it. Returns -1, 0 or 1. }
function CompareVersions(A, B: String): Integer;
var
  PA, PB: Integer;
  PreA, PreB, WordA, WordB: String;
begin
  PA := Pos('-', A); PB := Pos('-', B);
  PreA := ''; PreB := '';
  if PA > 0 then begin PreA := Copy(A, PA + 1, Length(A)); A := Copy(A, 1, PA - 1); end;
  if PB > 0 then begin PreB := Copy(B, PB + 1, Length(B)); B := Copy(B, 1, PB - 1); end;
  Result := CompareNumbers(A, B);
  if Result <> 0 then Exit;
  if (PreA = '') and (PreB <> '') then Result := 1
  else if (PreA <> '') and (PreB = '') then Result := -1
  else if PreA <> PreB then
  begin
    { alpha.0.5 and alpha.0.12: the same word, and then numbers. }
    WordA := PreA; WordB := PreB;
    if Pos('.', WordA) > 0 then WordA := Copy(WordA, 1, Pos('.', WordA) - 1);
    if Pos('.', WordB) > 0 then WordB := Copy(WordB, 1, Pos('.', WordB) - 1);
    if WordA = WordB then
      Result := CompareNumbers(Copy(PreA, Length(WordA) + 2, Length(PreA)),
        Copy(PreB, Length(WordB) + 2, Length(PreB)));
    if Result = 0 then
      if PreA < PreB then Result := -1 else Result := 1;
  end;
end;

procedure CloseBotcito();
var
  Code: Integer;
begin
  { Botcito lives in the tray with no regular window, so stop it directly. }
  Exec(ExpandConstant('{sys}\taskkill.exe'), '/F /IM {#AppExe}', '', SW_HIDE,
    ewWaitUntilTerminated, Code);
  Sleep(300);
end;

{ Botcito started this setup to update itself: start it again at the end. }
function Relaunch(): Boolean;
var
  I: Integer;
begin
  Result := False;
  for I := 1 to ParamCount do
    if CompareText(ParamStr(I), '/RELAUNCH') = 0 then
      Result := True;
end;

{ Where Botcito is installed: what the last install recorded, or the default. }
function InstalledExe(): String;
var
  Dir: String;
begin
  if not RegQueryStringValue(HKCU, UninstallKey, 'InstallLocation', Dir) then
    Dir := ExpandConstant('{userpf}\{#AppName}');
  Result := AddBackslash(Dir) + '{#AppExe}';
end;

{ Called last, after a good install and also after a failure or a cancel. }
procedure DeinitializeSetup();
var
  Code: Integer;
begin
  if Relaunch() and FileExists(InstalledExe()) then
    Exec(InstalledExe(), '', '', SW_SHOWNORMAL, ewNoWait, Code);
end;

function InitializeSetup(): Boolean;
var
  Installed, Msg: String;
  Cmp: Integer;
begin
  Result := True;
  Installed := InstalledVersion();
  if (Installed = '') or WizardSilent() then
    Exit;
  Cmp := CompareVersions(Installed, '{#AppVersion}');
  if Cmp < 0 then
    Msg := FmtMessage(CustomMessage('UpgradeFrom'), [Installed, '{#AppVersion}'])
  else if Cmp = 0 then
    Msg := FmtMessage(CustomMessage('SameVersion'), [Installed])
  else
    Msg := FmtMessage(CustomMessage('Downgrade'), [Installed, '{#AppVersion}']);
  Result := MsgBox(Msg, mbConfirmation, MB_YESNO) = IDYES;
end;

function PrepareToInstall(var NeedsRestart: Boolean): String;
begin
  { Upgrading while it runs would fail to replace the exe. }
  CloseBotcito();
  Result := '';
end;

function InitializeUninstall(): Boolean;
begin
  CloseBotcito();
  Result := True;
end;

procedure CurUninstallStepChanged(CurUninstallStep: TUninstallStep);
var
  Settings: String;
begin
  if CurUninstallStep = usUninstall then
  begin
    { "Start with Windows" entry written by the app itself. }
    RegDeleteValue(HKCU, RunKey, 'Botcito');
  end;
  if CurUninstallStep = usPostUninstall then
  begin
    Settings := ExpandConstant('{userappdata}\botcito');
    if DirExists(Settings) and not UninstallSilent() then
      if MsgBox(FmtMessage(CustomMessage('DeleteSettings'), [Settings]),
          mbConfirmation, MB_YESNO or MB_DEFBUTTON2) = IDYES then
        DelTree(Settings, True, True, True);
    { Make sure the program folder is gone even if something was left behind. }
    DelTree(ExpandConstant('{app}'), True, True, True);
  end;
end;
