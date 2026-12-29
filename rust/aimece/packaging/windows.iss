; Inno Setup: iscc /DSurum=0.1.0 packaging\windows.iss
#ifndef Surum
  #define Surum "0.0.0"
#endif

[Setup]
AppId={{7B0E3C52-5B0C-4C0B-9A57-2F6D1C8E4A10}
AppName=AImece
AppVersion={#Surum}
AppPublisher=tezcansarizeybek
DefaultDirName={autopf}\AImece
DefaultGroupName=AImece
DisableProgramGroupPage=yes
UsePreviousGroup=no
PrivilegesRequired=lowest
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
OutputDir=..\dist
OutputBaseFilename=aimece-{#Surum}-windows-x64-kurulum
SetupIconFile=..\assets\icon.ico
UninstallDisplayIcon={app}\aimece.exe
Compression=lzma2
SolidCompression=yes
WizardStyle=modern
CloseApplications=yes

[Tasks]
Name: masaustu; Description: "Masaüstüne kısayol ekle"; Flags: unchecked

; Önceki adıyla kurulmuş sürümün dosyası ve kısayolları kalmasın.
[InstallDelete]
Type: files; Name: "{app}\dusunme-ofisi.exe"
Type: files; Name: "{autoprograms}\Düşünme Ofisi\Düşünme Ofisi.lnk"
Type: dirifempty; Name: "{autoprograms}\Düşünme Ofisi"
Type: files; Name: "{autodesktop}\Düşünme Ofisi.lnk"

[Files]
Source: "..\target\release\aimece.exe"; DestDir: "{app}"; Flags: ignoreversion

[Icons]
Name: "{group}\AImece"; Filename: "{app}\aimece.exe"
Name: "{autodesktop}\AImece"; Filename: "{app}\aimece.exe"; Tasks: masaustu

[Run]
Filename: "{app}\aimece.exe"; Description: "Uygulamayı aç"; Flags: nowait postinstall skipifsilent
