; Tauri NSIS customisation: register/unregister the background Windows service.
; The service binary is bundled as `printermagazijn-service.exe` (the CI workflow
; uploads it alongside the installer; the installer expects it next to its own exe).

!macro customInstall
  ; Copy service binary if it was placed in $EXEDIR (next to installer)
  ${If} ${FileExists} "$EXEDIR\printermagazijn-service.exe"
    CopyFiles "$EXEDIR\printermagazijn-service.exe" "$INSTDIR\printermagazijn-service.exe"
  ${EndIf}

  ; Register the service (idempotent; ignores "already exists" failures)
  nsExec::ExecToLog 'sc.exe create PrinterMagazijnService binPath= "\"$INSTDIR\printermagazijn-service.exe\" --service" start= auto DisplayName= "PrinterMagazijn Service"'
  nsExec::ExecToLog 'sc.exe description PrinterMagazijnService "Listens for werkorder emails and prints them automatically."'
  nsExec::ExecToLog 'sc.exe failure PrinterMagazijnService reset= 86400 actions= restart/30000/restart/60000/restart/120000'
  nsExec::ExecToLog 'sc.exe start PrinterMagazijnService'

  ; Tray UI auto-start at user login (run with --hidden so it starts minimised)
  WriteRegStr HKCU "Software\Microsoft\Windows\CurrentVersion\Run" "PrinterMagazijn" '"$INSTDIR\PrinterMagazijn.exe" --hidden'
!macroend

!macro customUnInstall
  ; Stop & delete service (best-effort; ignore failures)
  nsExec::ExecToLog 'sc.exe stop   PrinterMagazijnService'
  nsExec::ExecToLog 'sc.exe delete PrinterMagazijnService'

  ; Remove autostart registry
  DeleteRegValue HKCU "Software\Microsoft\Windows\CurrentVersion\Run" "PrinterMagazijn"
!macroend
