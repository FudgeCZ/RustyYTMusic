#ifndef MyAppVersion
  #define MyAppVersion "0.7.0"
#endif

#define MyAppName "RustyYTMusic"
#define MyAppDisplayName "Rusty YouTube Music"
#define MyAppPublisher "FudgeCZ"
#define MyAppURL "https://github.com/FudgeCZ/RustyYTMusic"
#define MyAppExeName "rusty-ytmusic.exe"
#define WebView2ClientKey "SOFTWARE\Microsoft\EdgeUpdate\Clients\{F3017226-FE2A-4295-8BDF-00C3A9A7E4C5}"
#define WebView2DownloadURL "https://go.microsoft.com/fwlink/p/?LinkId=2124703"

[Setup]
AppId={{9F4E3A21-7D5B-4C8E-9A12-3B6D4E5F8A01}
AppName={#MyAppDisplayName}
AppVersion={#MyAppVersion}
AppVerName={#MyAppDisplayName} {#MyAppVersion}
AppPublisher={#MyAppPublisher}
AppPublisherURL={#MyAppURL}
AppSupportURL={#MyAppURL}/issues
AppUpdatesURL={#MyAppURL}/releases
DefaultDirName={autopf}\{#MyAppName}
DefaultGroupName={#MyAppDisplayName}
AllowNoIcons=yes
LicenseFile=..\LICENSE
OutputDir=..\dist
OutputBaseFilename=RustyYTMusic-Setup-v{#MyAppVersion}
Compression=lzma2/max
SolidCompression=yes
WizardStyle=modern
MinVersion=10.0.17763
PrivilegesRequired=lowest
PrivilegesRequiredOverridesAllowed=dialog
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
CloseApplications=force
; Disabled to avoid a double-relaunch race with [Run] ShouldRelaunch (/relaunch=1) during silent auto-updates.
RestartApplications=no
UninstallDisplayIcon={app}\{#MyAppExeName}
UninstallDisplayName={#MyAppDisplayName}

[Languages]
Name: "english"; MessagesFile: "compiler:Default.isl"
Name: "czech"; MessagesFile: "compiler:Languages\Czech.isl"

[CustomMessages]
english.WebView2Missing=Microsoft Edge WebView2 Runtime was not detected on this PC.%n%nRustyYTMusic has been installed and works normally, including sign-in via Cookie header paste or YouTube Music Desktop import. To use the interactive Google Sign-In popup, install the Evergreen WebView2 Runtime from:%n{#WebView2DownloadURL}
czech.WebView2Missing=Na tomto počítači nebyl nalezen Microsoft Edge WebView2 Runtime.%n%nRustyYTMusic byl úspěšně nainstalován a funguje normálně, včetně přihlášení vložením hlavičky Cookie nebo importem z YouTube Music Desktop. Pro interaktivní přihlašovací okno Google nainstalujte Evergreen WebView2 Runtime z adresy:%n{#WebView2DownloadURL}
english.RemoveUserDataPrompt=Do you also want to delete your RustyYTMusic user data (database, settings, saved sign-in, cache, offline downloads, and downloaded tools) in:%n%1%n%nChoose No to keep your library and settings for a future reinstall.
czech.RemoveUserDataPrompt=Chcete také smazat uživatelská data RustyYTMusic (databázi, nastavení, uložené přihlášení, mezipaměť, offline stažení a stažené nástroje) ve složce:%n%1%n%nZvolte Ne pro zachování knihovny a nastavení pro příští instalaci.

[Tasks]
Name: "desktopicon"; Description: "{cm:CreateDesktopIcon}"; GroupDescription: "{cm:AdditionalIcons}"; Flags: unchecked

[Files]
Source: "..\target\release\{#MyAppExeName}"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\LICENSE"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\README.md"; DestDir: "{app}"; Flags: ignoreversion

[Icons]
Name: "{group}\{#MyAppDisplayName}"; Filename: "{app}\{#MyAppExeName}"
Name: "{group}\{cm:UninstallProgram,{#MyAppDisplayName}}"; Filename: "{uninstallexe}"
Name: "{autodesktop}\{#MyAppDisplayName}"; Filename: "{app}\{#MyAppExeName}"; Tasks: desktopicon

[Run]
Filename: "{app}\{#MyAppExeName}"; Description: "{cm:LaunchProgram,{#StringChange(MyAppDisplayName, '&', '&&')}}"; Flags: nowait postinstall skipifsilent
Filename: "{app}\{#MyAppExeName}"; Flags: nowait skipifnotsilent; Check: ShouldRelaunch

[Code]
function ShouldRelaunch(): Boolean;
begin
  Result := ExpandConstant('{param:relaunch|0}') = '1';
end;

function HasValidWebView2Version(RootKey: Integer; const SubKey: String): Boolean;
var
  Version: String;
begin
  Result := RegQueryStringValue(RootKey, SubKey, 'pv', Version)
    and (Version <> '')
    and (Version <> '0.0.0.0');
end;

function IsWebView2Installed(): Boolean;
begin
  Result := HasValidWebView2Version(HKLM32, '{#WebView2ClientKey}')
    or (IsWin64 and HasValidWebView2Version(HKLM64, '{#WebView2ClientKey}'))
    or HasValidWebView2Version(HKCU, '{#WebView2ClientKey}');
end;

procedure CurStepChanged(CurStep: TSetupStep);
begin
  if (CurStep = ssPostInstall) and (not WizardSilent()) and (not IsWebView2Installed()) then
  begin
    SuppressibleMsgBox(
      CustomMessage('WebView2Missing'),
      mbInformation,
      MB_OK,
      IDOK
    );
  end;
end;

procedure CurUninstallStepChanged(CurUninstallStep: TUninstallStep);
var
  DataDir: String;
begin
  if (CurUninstallStep = usPostUninstall) and (not UninstallSilent()) then
  begin
    DataDir := ExpandConstant('{localappdata}\{#MyAppName}');
    if DirExists(DataDir) then
    begin
      if SuppressibleMsgBox(
        FmtMessage(CustomMessage('RemoveUserDataPrompt'), [DataDir]),
        mbConfirmation,
        MB_YESNO or MB_DEFBUTTON2,
        IDNO
      ) = IDYES then
      begin
        DelTree(DataDir, True, True, True);
      end;
    end;
  end;
end;
