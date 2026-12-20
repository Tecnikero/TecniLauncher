; Ganchos del instalador NSIS de Next (bundle.windows.nsis.installerHooks).
;
; Hasta la 0.1.7 la app se llamaba «KeroLauncher Next» y se instalaba en
; %LOCALAPPDATA%\KeroLauncher Next. Desde que se llama «KeroLauncher», el instalador usa otra carpeta
; y otra entrada en «Aplicaciones». Aquí se quita la instalación vieja para que no queden dos:
; - Su desinstalador va en silencio y sin /DELETEAPPDATA, así que NO borra datos: la carpeta
;   .TecniLauncher no es suya y los ajustes de la app van por identificador
;   (online.tecnistudio.kerolauncher.next), que no cambia.
; - Con /UPDATE (actualización desde la app) Tauri no crea accesos directos: se crean aquí con el
;   nombre nuevo, y el del escritorio solo si el usuario lo tenía.

!macro NSIS_HOOK_POSTINSTALL
  ReadRegStr $R0 SHCTX "Software\Microsoft\Windows\CurrentVersion\Uninstall\KeroLauncher Next" "InstallLocation"
  ; InstallLocation va entre comillas.
  StrCpy $R1 $R0 1
  ${If} $R1 == '"'
    StrCpy $R0 $R0 "" 1
    StrCpy $R0 $R0 -1
  ${EndIf}
  ${If} $R0 != ""
  ${AndIf} $R0 != $INSTDIR
  ${AndIf} ${FileExists} "$R0\uninstall.exe"
    DetailPrint "Quitando la instalación anterior (KeroLauncher Next) en $R0"
    StrCpy $R2 0
    ${If} ${FileExists} "$DESKTOP\KeroLauncher Next.lnk"
      StrCpy $R2 1
    ${EndIf}
    ExecWait '"$R0\uninstall.exe" /S _?=$R0'
    Delete "$R0\uninstall.exe"
    RMDir "$R0"
    ; Su carpeta de instalación guardada (no son datos).
    DeleteRegKey SHCTX "Software\TecniStudio\KeroLauncher Next"
    CreateShortcut "$SMPROGRAMS\${PRODUCTNAME}.lnk" "$INSTDIR\${MAINBINARYNAME}.exe"
    !insertmacro SetLnkAppUserModelId "$SMPROGRAMS\${PRODUCTNAME}.lnk"
    ${If} $R2 = 1
      CreateShortcut "$DESKTOP\${PRODUCTNAME}.lnk" "$INSTDIR\${MAINBINARYNAME}.exe"
      !insertmacro SetLnkAppUserModelId "$DESKTOP\${PRODUCTNAME}.lnk"
    ${EndIf}
  ${EndIf}
!macroend
