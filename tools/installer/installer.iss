; Inno Setup 6 script for the Windows x64 installer. Build it with tools/installer.ps1,
; which passes every product name, file name and path below as a /D define taken from
; crates/ct-brand and the finished portable package. Nothing here names the product.
;
; Installs per user by default (no administrator rights); the setup dialog may switch
; to an all-users install. User settings, autosaves and recordings stay on uninstall.

#ifndef AppName
  #error AppName is required (use tools/installer.ps1)
#endif
#ifndef AppVersion
  #error AppVersion is required
#endif
#ifndef NumericVersion
  #error NumericVersion is required (four numbers, for the file version resource)
#endif
#ifndef AppPublisher
  #error AppPublisher is required
#endif
#ifndef AppExe
  #error AppExe is required
#endif
#ifndef ProjectExt
  #error ProjectExt is required
#endif
#ifndef SourceDir
  #error SourceDir is required
#endif
#ifndef OutputDir
  #error OutputDir is required
#endif
#ifndef OutputBase
  #error OutputBase is required
#endif

; ProgIDs of the two document types. Scene Packages are a brand-neutral format.
#define ProjectProgId AppName + ".Project"
#define ScenePkgProgId AppName + ".ScenePackage"

[Setup]
; A fixed identity: later versions replace an earlier installation in place.
AppId={{88B938E7-C347-4E29-8A3F-AD7924C41CCF}
AppName={#AppName}
AppVersion={#AppVersion}
AppVerName={#AppName} {#AppVersion}
VersionInfoVersion={#NumericVersion}
AppPublisher={#AppPublisher}
DefaultDirName={autopf}\{#AppName}
DefaultGroupName={#AppName}
DisableProgramGroupPage=yes
PrivilegesRequired=lowest
PrivilegesRequiredOverridesAllowed=dialog
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
MinVersion=10.0.17763
WizardStyle=modern
#ifdef SetupIcon
SetupIconFile={#SetupIcon}
#endif
Compression=lzma2/max
SolidCompression=yes
OutputDir={#OutputDir}
OutputBaseFilename={#OutputBase}
UninstallDisplayIcon={app}\{#AppExe}
UninstallDisplayName={#AppName}
ChangesAssociations=yes
CloseApplications=yes
RestartApplications=no
ShowLanguageDialog=auto
#ifdef SignTool
SignTool=release
SignedUninstaller=yes
#endif

[Languages]
Name: "en"; MessagesFile: "compiler:Default.isl"
#ifexist AddBackslash(CompilerPath) + "Languages\German.isl"
Name: "de"; MessagesFile: "compiler:Languages\German.isl"
#endif
#ifexist AddBackslash(CompilerPath) + "Languages\Russian.isl"
Name: "ru"; MessagesFile: "compiler:Languages\Russian.isl"
#endif
#ifexist AddBackslash(CompilerPath) + "Languages\Spanish.isl"
Name: "es"; MessagesFile: "compiler:Languages\Spanish.isl"
#endif
#ifexist AddBackslash(CompilerPath) + "Languages\French.isl"
Name: "fr"; MessagesFile: "compiler:Languages\French.isl"
#endif
#ifexist AddBackslash(CompilerPath) + "Languages\Italian.isl"
Name: "it"; MessagesFile: "compiler:Languages\Italian.isl"
#endif
#ifexist AddBackslash(CompilerPath) + "Languages\Japanese.isl"
Name: "ja"; MessagesFile: "compiler:Languages\Japanese.isl"
#endif
#ifexist AddBackslash(CompilerPath) + "Languages\Korean.isl"
Name: "ko"; MessagesFile: "compiler:Languages\Korean.isl"
#endif
#ifexist AddBackslash(CompilerPath) + "Languages\Dutch.isl"
Name: "nl"; MessagesFile: "compiler:Languages\Dutch.isl"
#endif
#ifexist AddBackslash(CompilerPath) + "Languages\Polish.isl"
Name: "pl"; MessagesFile: "compiler:Languages\Polish.isl"
#endif
#ifexist AddBackslash(CompilerPath) + "Languages\BrazilianPortuguese.isl"
Name: "ptBR"; MessagesFile: "compiler:Languages\BrazilianPortuguese.isl"
#endif
#ifexist AddBackslash(CompilerPath) + "Languages\Turkish.isl"
Name: "tr"; MessagesFile: "compiler:Languages\Turkish.isl"
#endif
#ifexist AddBackslash(CompilerPath) + "Languages\Ukrainian.isl"
Name: "uk"; MessagesFile: "compiler:Languages\Ukrainian.isl"
#endif

[CustomMessages]
; Unprefixed messages are the English default for every language without its own.
AssocGroup=File associations:
AssocProject=Open project files (.%1) with %2
AssocScenePkg=Open Scene Packages (.scenepkg) with %1
ProjectType=%1 project
ScenePkgType=Scene Package
#ifexist AddBackslash(CompilerPath) + "Languages\German.isl"
de.AssocGroup=Dateizuordnungen:
de.AssocProject=Projektdateien (.%1) mit %2 öffnen
de.AssocScenePkg=Scene Packages (.scenepkg) mit %1 öffnen
de.ProjectType=%1-Projekt
de.ScenePkgType=Scene Package
#endif
#ifexist AddBackslash(CompilerPath) + "Languages\Russian.isl"
ru.AssocGroup=Сопоставления файлов:
ru.AssocProject=Открывать файлы проектов (.%1) в %2
ru.AssocScenePkg=Открывать Scene Packages (.scenepkg) в %1
ru.ProjectType=Проект %1
ru.ScenePkgType=Scene Package
#endif
#ifexist AddBackslash(CompilerPath) + "Languages\Spanish.isl"
es.AssocGroup=Asociaciones de archivos:
es.AssocProject=Abrir archivos de proyecto (.%1) con %2
es.AssocScenePkg=Abrir Scene Packages (.scenepkg) con %1
es.ProjectType=Proyecto de %1
#endif
#ifexist AddBackslash(CompilerPath) + "Languages\French.isl"
fr.AssocGroup=Associations de fichiers :
fr.AssocProject=Ouvrir les fichiers de projet (.%1) avec %2
fr.AssocScenePkg=Ouvrir les Scene Packages (.scenepkg) avec %1
fr.ProjectType=Projet %1
#endif
#ifexist AddBackslash(CompilerPath) + "Languages\Italian.isl"
it.AssocGroup=Associazioni dei file:
it.AssocProject=Apri i file di progetto (.%1) con %2
it.AssocScenePkg=Apri gli Scene Package (.scenepkg) con %1
it.ProjectType=Progetto %1
#endif
#ifexist AddBackslash(CompilerPath) + "Languages\Japanese.isl"
ja.AssocGroup=ファイルの関連付け:
ja.AssocProject=プロジェクト ファイル (.%1) を %2 で開く
ja.AssocScenePkg=Scene Package (.scenepkg) を %1 で開く
ja.ProjectType=%1 プロジェクト
#endif
#ifexist AddBackslash(CompilerPath) + "Languages\Korean.isl"
ko.AssocGroup=파일 연결:
ko.AssocProject=프로젝트 파일(.%1)을 %2(으)로 열기
ko.AssocScenePkg=Scene Package(.scenepkg)를 %1(으)로 열기
ko.ProjectType=%1 프로젝트
#endif
#ifexist AddBackslash(CompilerPath) + "Languages\Dutch.isl"
nl.AssocGroup=Bestandskoppelingen:
nl.AssocProject=Projectbestanden (.%1) openen met %2
nl.AssocScenePkg=Scene Packages (.scenepkg) openen met %1
nl.ProjectType=%1-project
#endif
#ifexist AddBackslash(CompilerPath) + "Languages\Polish.isl"
pl.AssocGroup=Skojarzenia plików:
pl.AssocProject=Otwieraj pliki projektów (.%1) w %2
pl.AssocScenePkg=Otwieraj pakiety Scene Package (.scenepkg) w %1
pl.ProjectType=Projekt %1
#endif
#ifexist AddBackslash(CompilerPath) + "Languages\BrazilianPortuguese.isl"
ptBR.AssocGroup=Associações de arquivos:
ptBR.AssocProject=Abrir arquivos de projeto (.%1) com o %2
ptBR.AssocScenePkg=Abrir Scene Packages (.scenepkg) com o %1
ptBR.ProjectType=Projeto do %1
#endif
#ifexist AddBackslash(CompilerPath) + "Languages\Turkish.isl"
tr.AssocGroup=Dosya ilişkilendirmeleri:
tr.AssocProject=Proje dosyalarını (.%1) %2 ile aç
tr.AssocScenePkg=Scene Package dosyalarını (.scenepkg) %1 ile aç
tr.ProjectType=%1 projesi
#endif
#ifexist AddBackslash(CompilerPath) + "Languages\Ukrainian.isl"
uk.AssocGroup=Асоціації файлів:
uk.AssocProject=Відкривати файли проєктів (.%1) у %2
uk.AssocScenePkg=Відкривати Scene Packages (.scenepkg) у %1
uk.ProjectType=Проєкт %1
#endif

[Tasks]
Name: "desktopicon"; Description: "{cm:CreateDesktopIcon}"; GroupDescription: "{cm:AdditionalIcons}"; Flags: unchecked
Name: "assocproject"; Description: "{cm:AssocProject,{#ProjectExt},{#AppName}}"; GroupDescription: "{cm:AssocGroup}"
Name: "assocscenepkg"; Description: "{cm:AssocScenePkg,{#AppName}}"; GroupDescription: "{cm:AssocGroup}"

[Files]
Source: "{#SourceDir}\*"; DestDir: "{app}"; Flags: ignoreversion recursesubdirs createallsubdirs

[Icons]
Name: "{autoprograms}\{#AppName}"; Filename: "{app}\{#AppExe}"
Name: "{autodesktop}\{#AppName}"; Filename: "{app}\{#AppExe}"; Tasks: desktopicon

[Registry]
; HKA is HKCU for a per-user install and HKLM for an all-users install.
; Project files.
Root: HKA; Subkey: "Software\Classes\.{#ProjectExt}\OpenWithProgids"; ValueType: string; ValueName: "{#ProjectProgId}"; ValueData: ""; Flags: uninsdeletevalue; Tasks: assocproject
Root: HKA; Subkey: "Software\Classes\{#ProjectProgId}"; ValueType: string; ValueName: ""; ValueData: "{cm:ProjectType,{#AppName}}"; Flags: uninsdeletekey; Tasks: assocproject
Root: HKA; Subkey: "Software\Classes\{#ProjectProgId}\DefaultIcon"; ValueType: string; ValueName: ""; ValueData: "{app}\{#AppExe},0"; Tasks: assocproject
Root: HKA; Subkey: "Software\Classes\{#ProjectProgId}\shell\open\command"; ValueType: string; ValueName: ""; ValueData: """{app}\{#AppExe}"" ""%1"""; Tasks: assocproject
; Scene Packages.
Root: HKA; Subkey: "Software\Classes\.scenepkg\OpenWithProgids"; ValueType: string; ValueName: "{#ScenePkgProgId}"; ValueData: ""; Flags: uninsdeletevalue; Tasks: assocscenepkg
Root: HKA; Subkey: "Software\Classes\{#ScenePkgProgId}"; ValueType: string; ValueName: ""; ValueData: "{cm:ScenePkgType}"; Flags: uninsdeletekey; Tasks: assocscenepkg
Root: HKA; Subkey: "Software\Classes\{#ScenePkgProgId}\DefaultIcon"; ValueType: string; ValueName: ""; ValueData: "{app}\{#AppExe},0"; Tasks: assocscenepkg
Root: HKA; Subkey: "Software\Classes\{#ScenePkgProgId}\shell\open\command"; ValueType: string; ValueName: ""; ValueData: """{app}\{#AppExe}"" ""%1"""; Tasks: assocscenepkg
; "Open with" lists the application for both types.
Root: HKA; Subkey: "Software\Classes\Applications\{#AppExe}"; ValueType: string; ValueName: "FriendlyAppName"; ValueData: "{#AppName}"; Flags: uninsdeletekey
Root: HKA; Subkey: "Software\Classes\Applications\{#AppExe}\SupportedTypes"; ValueType: string; ValueName: ".{#ProjectExt}"; ValueData: ""
Root: HKA; Subkey: "Software\Classes\Applications\{#AppExe}\SupportedTypes"; ValueType: string; ValueName: ".scenepkg"; ValueData: ""

[Run]
Filename: "{app}\{#AppExe}"; Description: "{cm:LaunchProgram,{#AppName}}"; Flags: nowait postinstall skipifsilent
