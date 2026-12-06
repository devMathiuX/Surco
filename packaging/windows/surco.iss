; Instalador de Surco para Windows (Inno Setup 6).
; Uso: ISCC.exe /DAppVersion=0.1.0 /DSourceExe=C:\ruta\surco.exe /OC:\ruta\dist packaging\windows\surco.iss
;
; Se instala por usuario (no pide permisos de administrador), en
; %LOCALAPPDATA%\Programs\Surco, con acceso directo en el menú Inicio.

#ifndef AppVersion
  #define AppVersion "0.0.0"
#endif
#ifndef SourceExe
  #define SourceExe "..\..\target\release\surco.exe"
#endif

[Setup]
AppId={{6B0C7A52-3E0B-4C55-9C7E-5C1F2D8A9B31}
AppName=Surco
AppVersion={#AppVersion}
AppPublisher=mathiux
AppPublisherURL=https://github.com/devMathiuX/Surco
DefaultDirName={autopf}\Surco
DefaultGroupName=Surco
AppCopyright=© 2026 mathiux. Licencia MIT.
DisableProgramGroupPage=yes
PrivilegesRequired=lowest
PrivilegesRequiredOverridesAllowed=dialog
OutputBaseFilename=Surco-{#AppVersion}-windows-x64-setup
SetupIconFile=..\icons\surco.ico
UninstallDisplayIcon={app}\surco.exe
Compression=lzma2/max
SolidCompression=yes
WizardStyle=modern
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
; Con la X, Surco se esconde en la bandeja y sigue abierto: el pedido de
; cierre del Restart Manager no lo cierra y el instalador se quedaba en
; "Cerrando aplicaciones...". Lo cerramos nosotros antes (ver [Code]) y, si
; igual queda algo, el Restart Manager lo cierra a la fuerza.
CloseApplications=force
RestartApplications=no
; Avisa a Windows que cambiaron íconos y asociaciones (el link surco://), así
; los accesos directos y la barra de tareas muestran el ícono nuevo al
; actualizar en vez del que tenía guardado.
ChangesAssociations=yes

[Languages]
Name: "spanish"; MessagesFile: "compiler:Languages\Spanish.isl"
Name: "english"; MessagesFile: "compiler:Default.isl"

[Tasks]
Name: "desktopicon"; Description: "{cm:CreateDesktopIcon}"; GroupDescription: "{cm:AdditionalIcons}"; Flags: unchecked

[Files]
Source: "{#SourceExe}"; DestDir: "{app}"; DestName: "surco.exe"; Flags: ignoreversion
Source: "..\..\README.md"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\..\LICENSE"; DestDir: "{app}"; DestName: "LICENSE.txt"; Flags: ignoreversion
Source: "..\..\THIRD_PARTY_LICENSES.html"; DestDir: "{app}"; Flags: ignoreversion

[Icons]
Name: "{autoprograms}\Surco"; Filename: "{app}\surco.exe"
Name: "{autodesktop}\Surco"; Filename: "{app}\surco.exe"; Tasks: desktopicon

[Registry]
; Links surco://p/<código> (playlists compartidas) abren Surco.
Root: HKA; Subkey: "Software\Classes\surco"; ValueType: string; ValueData: "URL:Surco"; Flags: uninsdeletekey
Root: HKA; Subkey: "Software\Classes\surco"; ValueType: string; ValueName: "URL Protocol"; ValueData: ""
Root: HKA; Subkey: "Software\Classes\surco\DefaultIcon"; ValueType: string; ValueData: "{app}\surco.exe,0"
Root: HKA; Subkey: "Software\Classes\surco\shell\open\command"; ValueType: string; ValueData: """{app}\surco.exe"" ""%1"""

[Run]
Filename: "{app}\surco.exe"; Description: "{cm:LaunchProgram,Surco}"; Flags: nowait postinstall skipifsilent

[Code]
// Cierra Surco si está abierto (también escondido en la bandeja). Sin /T:
// el actualizador corre este instalador como nieto de Surco y no hay que
// matarlo con él.
procedure CloseSurco();
var
  Code: Integer;
begin
  Exec(ExpandConstant('{sys}\taskkill.exe'), '/F /IM surco.exe', '', SW_HIDE,
    ewWaitUntilTerminated, Code);
  // Que Windows suelte el archivo antes de reemplazarlo.
  Sleep(500);
end;

function PrepareToInstall(var NeedsRestart: Boolean): String;
begin
  CloseSurco();
  Result := '';
end;

function InitializeUninstall(): Boolean;
begin
  CloseSurco();
  Result := True;
end;

// Al terminar de instalar, que Windows vuelva a leer los íconos: si no,
// los accesos directos siguen con el ícono viejo guardado en su caché.
procedure CurStepChanged(CurStep: TSetupStep);
var
  Code: Integer;
begin
  if CurStep = ssPostInstall then
    Exec(ExpandConstant('{sys}\ie4uinit.exe'), '-show', '', SW_HIDE,
      ewWaitUntilTerminated, Code);
end;
