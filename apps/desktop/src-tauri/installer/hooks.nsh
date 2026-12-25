; Runs inside the installer that Tauri generates.

!macro NSIS_HOOK_POSTUNINSTALL
  ; An update keeps what the user set up.
  ${If} $UpdateMode <> 1
    ; Browsers would otherwise look for a program that is gone.
    DeleteRegKey HKCU "Software\Google\Chrome\NativeMessagingHosts\${BUNDLEID}"
    DeleteRegKey HKCU "Software\Microsoft\Edge\NativeMessagingHosts\${BUNDLEID}"
  ${EndIf}
!macroend
