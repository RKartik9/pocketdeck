; Windows installer for Pocketdeck (Inno Setup 6).
; Build the web app and `cargo build --release` first, then from the repo folder:
;   iscc /DAppVersion=0.1.0 packaging\windows\pocketdeck.iss
; The result is target\installer\Pocketdeck-Setup-<version>.exe.

#ifndef AppVersion
  #define AppVersion "0.1.0"
#endif

[Setup]
; Never change AppId: Windows uses it to recognise upgrades and uninstalls.
AppId={{0ED0DE95-231B-4E69-B5BA-5F9658316CA1}
AppName=Pocketdeck
AppVersion={#AppVersion}
AppVerName=Pocketdeck {#AppVersion}
AppPublisher=Pocketdeck
AppPublisherURL=https://github.com/RKartik9/pocketdeck
DefaultDirName={autopf}\Pocketdeck
DisableProgramGroupPage=yes
DisableDirPage=auto
PrivilegesRequired=admin
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
MinVersion=10.0
OutputDir=..\..\target\installer
OutputBaseFilename=Pocketdeck-Setup-{#AppVersion}
SetupIconFile=pocketdeck.ico
UninstallDisplayIcon={app}\pocketdeckw.exe
UninstallDisplayName=Pocketdeck
Compression=lzma2
SolidCompression=yes
WizardStyle=modern

[Files]
Source: "..\..\target\release\pocketdeck.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\..\target\release\pocketdeckw.exe"; DestDir: "{app}"; Flags: ignoreversion

[Icons]
; Start menu: starts the server if needed and shows the pairing QR code.
Name: "{autoprograms}\Pocketdeck"; Filename: "{app}\pocketdeckw.exe"; Parameters: "--open"; Comment: "Show the QR code to pair your phone"
; Sign-in: runs the server in the background.
Name: "{autostartup}\Pocketdeck"; Filename: "{app}\pocketdeckw.exe"; Comment: "Pocketdeck server"

[Run]
; Let phones on Private (home) networks connect. Delete first so upgrades don't add duplicates.
Filename: "{sys}\netsh.exe"; Parameters: "advfirewall firewall delete rule name=""Pocketdeck"""; Flags: runhidden
Filename: "{sys}\netsh.exe"; Parameters: "advfirewall firewall add rule name=""Pocketdeck"" dir=in action=allow protocol=TCP localport=7878 profile=private"; Flags: runhidden; StatusMsg: "Allowing phones on your home network to connect..."
Filename: "{app}\pocketdeckw.exe"; Parameters: "--open"; Description: "Start Pocketdeck and show the code to pair your phone"; Flags: postinstall nowait skipifsilent runasoriginaluser

[UninstallRun]
Filename: "{sys}\taskkill.exe"; Parameters: "/F /IM pocketdeckw.exe"; Flags: runhidden; RunOnceId: "StopLauncher"
Filename: "{sys}\taskkill.exe"; Parameters: "/F /IM pocketdeck.exe"; Flags: runhidden; RunOnceId: "StopServer"
Filename: "{sys}\netsh.exe"; Parameters: "advfirewall firewall delete rule name=""Pocketdeck"""; Flags: runhidden; RunOnceId: "RemoveFirewallRule"

[Code]
// Stop a running copy so its files can be replaced.
function PrepareToInstall(var NeedsRestart: Boolean): String;
var
  Code: Integer;
begin
  Exec(ExpandConstant('{sys}\taskkill.exe'), '/F /IM pocketdeckw.exe', '', SW_HIDE, ewWaitUntilTerminated, Code);
  Exec(ExpandConstant('{sys}\taskkill.exe'), '/F /IM pocketdeck.exe', '', SW_HIDE, ewWaitUntilTerminated, Code);
  Sleep(500);
  Result := '';
end;
