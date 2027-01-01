[Setup]
AppId=org.lattide.desktop
AppName=Lattide
AppVersion={#Version}
AppPublisher=ybakiame
AppPublisherURL=https://github.com/ybakiame/Lattide
AppSupportURL=https://github.com/ybakiame/Lattide/issues
AppUpdatesURL=https://github.com/ybakiame/Lattide/releases
VersionInfoVersion={#NumericVersion}
VersionInfoProductVersion={#NumericVersion}
VersionInfoTextVersion={#Version}
VersionInfoProductTextVersion={#Version}
MinVersion=10.0.22000
ArchitecturesAllowed=x64os
ArchitecturesInstallIn64BitMode=x64os
PrivilegesRequired=lowest
DefaultDirName={localappdata}\Programs\Lattide
DisableDirPage=no
DisableProgramGroupPage=yes
DefaultGroupName=Lattide
SetupIconFile=lattide.ico
UninstallDisplayIcon={app}\lattide.exe
OutputBaseFilename=Lattide-{#Version}-windows-x64-setup
Compression=lzma2
SolidCompression=yes
WizardStyle=modern
CloseApplications=no
RestartApplications=no

[Languages]
Name: "en"; MessagesFile: "compiler:Default.isl"
Name: "zh"; MessagesFile: "ChineseSimplified.isl"

[Files]
Source: "app\*"; DestDir: "{app}"; Flags: ignoreversion recursesubdirs

[Icons]
Name: "{group}\Lattide"; Filename: "{app}\lattide.exe"
Name: "{group}\{cm:Demo}"; Filename: "{app}\lattide.exe"; Parameters: "demo"
Name: "{group}\{cm:Settings}"; Filename: "{app}\lattide.exe"; Parameters: "settings"

[CustomMessages]
en.Demo=Lattide Demo
zh.Demo=Lattide 演示
en.Settings=Lattide Settings
zh.Settings=Lattide 设置
en.CloseFirst=Save your work, quit Lattide and close all its panels before continuing.
zh.CloseFirst=请先保存草稿，正常退出 Lattide 并关闭独立面板，然后重试。
en.OtherCopy=This folder contains another copy of Lattide. Choose a different folder.
zh.OtherCopy=此目录包含其他 Lattide 副本，请选择另一个目录。

[Code]
function OpenFileForWrite(Name: String; Access, Share, Security, Creation, Flags, Template: Cardinal): Integer;
  external 'CreateFileW@kernel32.dll stdcall';
function CloseFileHandle(Handle: Integer): Boolean;
  external 'CloseHandle@kernel32.dll stdcall';

function InUse(FileName: String): Boolean;
var
  Handle: Integer;
begin
  Result := False;
  if not FileExists(FileName) then Exit;
  { OPEN_EXISTING, no writes. Never ask Restart Manager to stop the window manager. }
  Handle := OpenFileForWrite(FileName, $40000000, 0, 0, 3, 0, 0);
  Result := Handle = -1;
  if not Result then CloseFileHandle(Handle);
end;

function Busy(Dir: String): Boolean;
begin
  Result := InUse(Dir + '\lattide.exe') or InUse(Dir + '\lattide-settings.exe') or
    InUse(Dir + '\lattidectl.exe') or InUse(Dir + '\lattide-ext.exe') or
    InUse(Dir + '\lattide-tsx.exe');
end;

function PrepareToInstall(var NeedsRestart: Boolean): String;
var
  Dir: String;
begin
  Dir := WizardDirValue;
  Result := '';
  if FileExists(Dir + '\lattide.exe') and not FileExists(Dir + '\unins000.exe') then
    Result := CustomMessage('OtherCopy')
  else if Busy(Dir) then
    Result := CustomMessage('CloseFirst');
end;

function InitializeUninstall(): Boolean;
begin
  Result := not Busy(ExpandConstant('{app}'));
  if not Result then
    SuppressibleMsgBox(CustomMessage('CloseFirst'), mbError, MB_OK, IDOK);
end;
