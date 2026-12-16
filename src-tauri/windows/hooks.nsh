; myCarlos's hooks into the Windows installer (Tauri NSIS, tauri.conf.json).
;
; The PDF helper runs in an AppContainer (#63, src-tauri/src/pdf_unlock.rs), which can start
; only a program that ALL APPLICATION PACKAGES (S-1-15-2-1) may read and run. Program Files
; allows that already; a per-user install folder does not. So the install folder allows it:
; read and run only, inherited by the files in it. Nothing in the folder is private: the
; vault is kept elsewhere.
;
; "Open with" and "Send to" for PDFs (#23, design section 1.4): myCarlos is offered as an EXTRA app
; for PDFs and is never made the default PDF viewer. So nothing here writes the default value of
; Software\Classes\.pdf (Tauri's bundle.fileAssociations would, which is why it is not used), and
; nothing touches Explorer's UserChoice. Instead:
;   - a ProgID of myCarlos's own, whose open command passes the file's path on the command line;
;   - that ProgID named under .pdf\OpenWithProgids, the documented way to appear in "Open with";
;   - a shortcut to myCarlos in the user's Send To folder (Explorer passes the selected files).
; The paths reach the received-files pipeline (src-tauri/src/received.rs): the command line at
; start, a second launch forwarded by the single-instance plugin. Every entry here is removed by the
; uninstaller below. SHCTX is HKCU: the installer is per-user (installMode currentUser).
; src-tauri/tests/windows_installer_hooks.rs checks this file. On Windows CI,
; tests/native-windows/open-with-send-to.spec.ts uses the real installed app through Windows's
; shell, and tests/native-windows/uninstall-reinstall.spec.ts uninstalls it and installs it again.
; Registers: in the installer template of the pinned Tauri CLI (2.11.4) each hook is the last
; statement of its section, and only named variables ($PassiveMode, $UpdateMode) are read after it,
; so the hooks use $0 and $R7 to $R9 without Push and Pop.
!define MYCARLOS_PDF_PROGID "ca.carlos.mycarlos.pdf"
!define MYCARLOS_PDF_PROGID_KEY "Software\Classes\${MYCARLOS_PDF_PROGID}"
!define MYCARLOS_PDF_OPEN_WITH_KEY "Software\Classes\.pdf\OpenWithProgids"

; Deletes a registry key of SHCTX only when it holds no value (the default one included) and no
; subkey: .pdf and its OpenWithProgids may also hold other apps' entries, which must stay.
!macro MYCARLOS_DELETE_KEY_IF_EMPTY KEY
  ClearErrors
  EnumRegValue $R8 SHCTX "${KEY}" 0
  ${If} ${Errors}
    ClearErrors
    EnumRegKey $R9 SHCTX "${KEY}" 0
    ${If} $R9 == ""
      DeleteRegKey SHCTX "${KEY}"
    ${EndIf}
  ${EndIf}
  ClearErrors
!macroend

!macro NSIS_HOOK_POSTINSTALL
  nsExec::ExecToLog '"$SYSDIR\icacls.exe" "$INSTDIR" /grant *S-1-15-2-1:(OI)(CI)(RX) /C /Q'
  Pop $0

  ; "Open with": the ProgID, then its name under .pdf (a value, not the key's default).
  WriteRegStr SHCTX "${MYCARLOS_PDF_PROGID_KEY}" "" "PDF document (${PRODUCTNAME})"
  WriteRegStr SHCTX "${MYCARLOS_PDF_PROGID_KEY}\DefaultIcon" "" "$\"$INSTDIR\${MAINBINARYNAME}.exe$\",0"
  WriteRegStr SHCTX "${MYCARLOS_PDF_PROGID_KEY}\shell\open" "FriendlyAppName" "${PRODUCTNAME}"
  WriteRegStr SHCTX "${MYCARLOS_PDF_PROGID_KEY}\shell\open\command" "" "$\"$INSTDIR\${MAINBINARYNAME}.exe$\" $\"%1$\""
  WriteRegStr SHCTX "${MYCARLOS_PDF_OPEN_WITH_KEY}" "${MYCARLOS_PDF_PROGID}" ""
  ; "Send to": Explorer starts the shortcut's program with the selected files' paths.
  CreateShortcut "$SENDTO\${PRODUCTNAME}.lnk" "$INSTDIR\${MAINBINARYNAME}.exe"
  ; Tell Explorer the associations changed (SHCNE_ASSOCCHANGED), so the menu shows myCarlos now.
  System::Call 'shell32::SHChangeNotify(i 0x08000000, i 0, p 0, p 0)'
!macroend

; The helpers' AppContainer profiles, each made the first time its helper runs, go with myCarlos:
; the PDF helper's and the AI helper's model process's (#72, src-tauri/src/model_helper.rs).
!macro NSIS_HOOK_POSTUNINSTALL
  System::Call 'userenv::DeleteAppContainerProfile(w "mycarlos.pdfhelper") i .r0'
  System::Call 'userenv::DeleteAppContainerProfile(w "mycarlos.modelhelper") i .r0'
  ; "Start myCarlos when I sign in" (desktop_background.rs) is a per-user Run value; it goes too.
  DeleteRegValue HKCU "Software\Microsoft\Windows\CurrentVersion\Run" "myCarlos"

  ; "Open with" and "Send to" (#23), when they are this installation's: another copy of myCarlos
  ; installed elsewhere keeps its own. An update ends with its install hook, which writes them again
  ; whether or not the old uninstaller ran first. The .pdf keys go only when nothing else is left in
  ; them.
  ReadRegStr $R7 SHCTX "${MYCARLOS_PDF_PROGID_KEY}\shell\open\command" ""
  ${If} $R7 == "$\"$INSTDIR\${MAINBINARYNAME}.exe$\" $\"%1$\""
    DeleteRegValue SHCTX "${MYCARLOS_PDF_OPEN_WITH_KEY}" "${MYCARLOS_PDF_PROGID}"
    DeleteRegKey SHCTX "${MYCARLOS_PDF_PROGID_KEY}"
    !insertmacro MYCARLOS_DELETE_KEY_IF_EMPTY "${MYCARLOS_PDF_OPEN_WITH_KEY}"
    !insertmacro MYCARLOS_DELETE_KEY_IF_EMPTY "Software\Classes\.pdf"
  ${EndIf}
  !insertmacro IsShortcutTarget "$SENDTO\${PRODUCTNAME}.lnk" "$INSTDIR\${MAINBINARYNAME}.exe"
  Pop $0
  ${If} $0 = 1
    Delete "$SENDTO\${PRODUCTNAME}.lnk"
  ${EndIf}
  System::Call 'shell32::SHChangeNotify(i 0x08000000, i 0, p 0, p 0)'
!macroend
