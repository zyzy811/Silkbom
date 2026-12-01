; Silkbom Windows installer (Inno Setup 7).
;
; 版本号与两个 exe 由发布脚本通过 /D 注入：
;   ISCC.exe /DAppVersion=0.6.0 /DSourceDir=<dist\release> Silkbom.iss
; 不在此文件硬编码版本，保持 workspace Cargo.toml 为唯一真值。
;
; 自动更新调用（见 dev/scripts/release.sh 与 GUI 阶段 3）：
;   Silkbom-<ver>-setup.exe /VERYSILENT /SUPPRESSMSGBOXES /NORESTART /SP- /updated
; CloseApplications 保证覆盖正在运行的 GUI/CLI 前先关闭它们；Setup 自带
; 文件占用自动重试，无需 taskkill。
; /PORTABLE=1 是 Inno Setup 7 内建参数：装到桌面、不建卸载器、不进控制面板。

#ifndef AppVersion
  #error "AppVersion must be defined via /DAppVersion=<version>"
#endif
#ifndef SourceDir
  #error "SourceDir must be defined via /DSourceDir=<path>"
#endif
#ifndef GuiFileName
  #define GuiFileName "silkbom.exe"
#endif
#ifndef CliFileName
  #define CliFileName "silkbom_cli.exe"
#endif

#define MyAppName "Silkbom"
#define MyAppPublisher "Silkbom"
#define MyAppURL "https://github.com/zyzy811/Silkbom"
#define MyAppExeName "silkbom.exe"
#define MyCliExeName "silkbom_cli.exe"
#define MyAppId "{{5F3C7A21-9E4B-4C8D-A1F6-2D0B7E93C514}"

[Setup]
AppId={#MyAppId}
AppName={#MyAppName}
AppVersion={#AppVersion}
AppVerName={#MyAppName} {#AppVersion}
VersionInfoVersion={#AppVersion}
VersionInfoProductName={#MyAppName}
VersionInfoDescription={#MyAppName} PCB bare-board to interactive BOM tool
AppPublisher={#MyAppPublisher}
AppPublisherURL={#MyAppURL}
AppSupportURL={#MyAppURL}
AppUpdatesURL={#MyAppURL}/releases
DefaultDirName={autopf}\{#MyAppName}
DefaultGroupName={#MyAppName}
; 用户级安装：CLI PATH 写 HKCU，不弹 UAC；自动更新静默安装也能写对当前用户
PrivilegesRequired=lowest
AllowNoIcons=yes
; 覆盖安装时保留用户配置（配置在 %APPDATA%\Silkbom，本安装器不触碰）
Uninstallable=yes
CreateUninstallRegKey=yes
UpdateUninstallLogAppName=no
; 静默升级：安装前关闭运行中的 GUI 与 CLI，避免 exe 被占用导致覆盖失败
CloseApplications=yes
CloseApplicationsFilter={#MyAppExeName},{#MyCliExeName}
RestartApplications=no
; Inno Setup 7 内建绿色模式：/PORTABLE=1 时不写卸载器/控制面板
; 安装器图标与两个 exe 内嵌资源同源（多尺寸 ico）；卸载器图标自动跟随。
SetupIconFile=..\..\assets\ibom\ibom.ico
OutputBaseFilename=Silkbom-{#AppVersion}-windows-x86_64-setup
OutputDir={#SourceDir}
Compression=lzma2
SolidCompression=yes
WizardStyle=modern
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
MinVersion=10.0

[Languages]
Name: "english"; MessagesFile: "compiler:Default.isl"
Name: "chinesesimplified"; MessagesFile: "compiler:Languages\ChineseSimplified.isl"

[Files]
; 源文件带版本名（发布资产），安装后统一为稳定名，便于快捷方式与自动更新覆盖。
Source: "{#SourceDir}\{#GuiFileName}"; DestDir: "{app}"; DestName: "{#MyAppExeName}"; Flags: ignoreversion
Source: "{#SourceDir}\{#CliFileName}"; DestDir: "{app}"; DestName: "{#MyCliExeName}"; Flags: ignoreversion
; 注意：用户配置在 %APPDATA%\Silkbom（eframe::storage_dir），不安装、不卸载删除。

[Icons]
Name: "{group}\{#MyAppName}"; Filename: "{app}\{#MyAppExeName}"
Name: "{group}\Uninstall {#MyAppName}"; Filename: "{uninstallexe}"
; 桌面图标由 Tasks 控制；同一 AppId 的静默覆盖安装不会重复创建
Name: "{autodesktop}\{#MyAppName}"; Filename: "{app}\{#MyAppExeName}"; Tasks: desktopicon

[Tasks]
Name: "desktopicon"; Description: "{cm:CreateDesktopIcon}"; GroupDescription: "{cm:AdditionalIcons}"; Flags: unchecked
Name: "addtopath"; Description: "Add CLI to PATH"; GroupDescription: "{cm:AdditionalIcons}"; Flags: unchecked

[Registry]
; CLI 加入 PATH 仅在安装时写用户级 Path，卸载时精确移除
Root: HKCU; Subkey: "Environment"; ValueType: expandsz; ValueName: "Path"; ValueData: "{olddata};{app}"; \
  Tasks: addtopath; Check: NeedsAddPath('{app}'); Flags: uninsdeletevalue

[Run]
; 仅在用户显式安装（非静默）时询问是否启动；自动更新不重启应用
Filename: "{app}\{#MyAppExeName}"; Description: "{cm:LaunchProgram,{#StringChange(MyAppName, '&', '&&')}}"; \
  Flags: nowait postinstall skipifsilent

[Code]
{ 精确判断 PATH 是否已含安装目录，避免重复追加 }
function NeedsAddPath(Param: String): Boolean;
var
  OrigPath: String;
begin
  if not RegQueryStringValue(HKEY_CURRENT_USER, 'Environment', 'Path', OrigPath) then
  begin
    Result := True;
    exit;
  end;
  Result := Pos(';' + Uppercase(Param) + ';', ';' + Uppercase(OrigPath) + ';') = 0;
end;

{ 静默更新完成后由 /updated 参数触发：写入标记文件，供 GUI 下次启动读取。
  自定义逻辑放 CurStepChanged 而非向导页事件，静默模式才会执行。 }
function HasUpdateParam: Boolean;
var
  I: Integer;
begin
  Result := False;
  for I := 1 to ParamCount do
  begin
    if CompareText(ParamStr(I), '/updated') = 0 then
    begin
      Result := True;
      exit;
    end;
  end;
end;

procedure CurStepChanged(CurStep: TSetupStep);
var
  FlagPath: String;
begin
  if CurStep = ssPostInstall then
  begin
    if WizardSilent and HasUpdateParam then
    begin
      FlagPath := ExpandConstant('{app}\.update-complete');
      SaveStringToFile(FlagPath, '1', False);
    end;
  end;
end;
