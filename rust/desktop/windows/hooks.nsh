; Versions up to 2.2 were built with Electron and have their own uninstaller. It is run first, so
; two copies of Reminote do not stay side by side. It leaves %APPDATA%\Reminote as it is.
!macro RemoveElectron ROOT
  ReadRegStr $0 ${ROOT} "Software\Microsoft\Windows\CurrentVersion\Uninstall\27a1cfad-33ad-5abc-b079-d1a5bb1627b3" "QuietUninstallString"
  ${If} $0 != ""
    DetailPrint "Removing the previous version"
    ReadRegStr $1 ${ROOT} "Software\27a1cfad-33ad-5abc-b079-d1a5bb1627b3" "InstallLocation"
    ${If} $1 != ""
      ExecWait '$0 _?=$1'
      RMDir /r "$1"
    ${Else}
      ExecWait '$0'
    ${EndIf}
  ${EndIf}
!macroend

; AImece and the native windows are programs of their own and would keep their files in use.
!macro NSIS_HOOK_PREINSTALL
  !insertmacro CheckIfAppIsRunning "$INSTDIR\reminote-native.exe" "Reminote"
  !insertmacro CheckIfAppIsRunning "$INSTDIR\reminote-aimece.exe" "AImece"
  !insertmacro RemoveElectron HKCU
  DeleteRegValue HKCU "Software\Microsoft\Windows\CurrentVersion\Run" "dev.reminote.desktop"
  DeleteRegValue HKCU "Software\Microsoft\Windows\CurrentVersion\Run" "electron.app.Reminote"
!macroend

!macro NSIS_HOOK_PREUNINSTALL
  !insertmacro CheckIfAppIsRunning "$INSTDIR\reminote-native.exe" "Reminote"
  !insertmacro CheckIfAppIsRunning "$INSTDIR\reminote-aimece.exe" "AImece"
!macroend
