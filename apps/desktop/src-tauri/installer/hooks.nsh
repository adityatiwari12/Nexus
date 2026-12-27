; Runs inside the installer that Tauri generates.

; By default a silent update skips a file that Windows still holds, and then
; reports success with the old program in place. Now it stops with an error.
AllowSkipFiles off

!macro NSIS_HOOK_PREUNINSTALL
  ; Folders would otherwise open with a program that is gone.
  ${If} $UpdateMode <> 1
    ExecWait '"$INSTDIR\${MAINBINARYNAME}.exe" --release-folders'
  ${EndIf}
!macroend

!macro NSIS_HOOK_POSTUNINSTALL
  ; An update keeps what the user set up.
  ${If} $UpdateMode <> 1
    ; Browsers would otherwise look for a program that is gone.
    DeleteRegKey HKCU "Software\Google\Chrome\NativeMessagingHosts\${BUNDLEID}"
    DeleteRegKey HKCU "Software\Microsoft\Edge\NativeMessagingHosts\${BUNDLEID}"
  ${EndIf}
!macroend
