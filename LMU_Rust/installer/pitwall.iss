; Installateur de Pitwall LMU (Inno Setup 6).
; Ne pas compiler à la main : lancer ..\build-installer.ps1, qui prépare
; target\release\pitwall.exe et installer\cloudflared.exe avant.

#define Nom "Pitwall LMU"
; Version : donnée par build-installer.ps1 (celle de Cargo.toml)
#ifndef Version
  #define Version "3.0.0"
#endif

[Setup]
AppId={{6E3B1C52-8F4A-4D27-9B61-2C7A9E0F4D13}
AppName={#Nom}
AppVersion={#Version}
AppPublisher=Pitwall LMU
DefaultDirName={localappdata}\Programs\Pitwall
DefaultGroupName={#Nom}
DisableProgramGroupPage=yes
DisableDirPage=yes
DisableReadyPage=yes
; Installation pour l'utilisateur seul : pas de droits administrateur
PrivilegesRequired=lowest
OutputDir=..\dist
OutputBaseFilename=PitwallSetup
Compression=lzma2
SolidCompression=yes
WizardStyle=modern
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
UninstallDisplayIcon={app}\pitwall.exe

[Languages]
Name: "en"; MessagesFile: "compiler:Default.isl"

[Files]
Source: "..\target\release\pitwall.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "cloudflared.exe"; DestDir: "{app}"; Flags: ignoreversion
; Copié dans le jeu par pitwall.exe au premier lancement, si le jeu ne l'a pas
Source: "rFactor2SharedMemoryMapPlugin64.dll"; DestDir: "{app}"; Flags: ignoreversion

[Icons]
Name: "{autodesktop}\{#Nom}"; Filename: "{app}\pitwall.exe"; WorkingDir: "{app}"
Name: "{group}\{#Nom}"; Filename: "{app}\pitwall.exe"; WorkingDir: "{app}"
Name: "{group}\{#Nom} - set up the fixed link"; Filename: "{app}\pitwall.exe"; Parameters: "--setup-tunnel"; WorkingDir: "{app}"
Name: "{group}\Uninstall {#Nom}"; Filename: "{uninstallexe}"

[Run]
Filename: "{app}\pitwall.exe"; Description: "Launch {#Nom} now"; Flags: postinstall nowait skipifsilent
