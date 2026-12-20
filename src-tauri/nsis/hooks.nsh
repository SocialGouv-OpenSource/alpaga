; Crochets de l'installateur NSIS de Windows (#713).
;
; Mise a jour automatique : le greffon de mise a jour lance l'installateur
; (`/P /UPDATE /R`), puis l'app se termine. Windows met pres de 2 s a la
; fermer (WebView2). Sans attendre, la verification de l'installateur
; (`CheckIfAppIsRunning`, juste apres ce crochet) voyait encore `alpaga.exe`,
; renoncait (« Failed to kill Alpaga ») et l'agent restait sans Alpaga.
;
; - Avant l'installation : attendre la fin de l'app. Elle donne son numero de
;   processus (`/ALPAGAPID=`, `updates.rs`) ; 15 s au plus, puis elle est
;   arretee de force. Une app d'avant #713 ne le donne pas : 3 s d'attente.
; - Si l'installation echoue malgre tout : l'ancienne version est relancee,
;   l'agent n'est jamais laisse sans Alpaga.
;
; Hors mise a jour (installation a la main), rien ne change.

!macro NSIS_HOOK_PREINSTALL
  Push $0
  Push $1
  Push $2
  ClearErrors
  ${GetOptions} $CMDLINE "/UPDATE" $0
  ${IfNot} ${Errors}
    ClearErrors
    ${GetOptions} $CMDLINE "/ALPAGAPID=" $0
    ${If} ${Errors}
    ${OrIf} $0 == ""
      Sleep 3000
    ${Else}
      ; SYNCHRONIZE (0x00100000) : le droit d'attendre la fin du processus.
      System::Call 'kernel32::OpenProcess(i 0x00100000, i 0, i r0) p .r1'
      ${If} $1 != 0
        ; 0 : processus termine ; 258 (WAIT_TIMEOUT) : toujours la.
        System::Call 'kernel32::WaitForSingleObject(p r1, i 15000) i .r2'
        System::Call 'kernel32::CloseHandle(p r1)'
        ${If} $2 != 0
          nsExec::Exec '"$SYSDIR\taskkill.exe" /F /PID $0'
          Pop $2
          Sleep 1000
        ${EndIf}
      ${EndIf}
    ${EndIf}
  ${EndIf}
  ClearErrors
  Pop $2
  Pop $1
  Pop $0
!macroend

; Installation abandonnee pendant une mise a jour : l'ancienne version, encore
; en place, repart. `alpaga.exe` : le binaire de `src-tauri/Cargo.toml`.
Function .onInstFailed
  ClearErrors
  ${GetOptions} $CMDLINE "/UPDATE" $0
  ${IfNot} ${Errors}
  ${AndIf} ${FileExists} "$INSTDIR\alpaga.exe"
    nsis_tauri_utils::RunAsUser "$INSTDIR\alpaga.exe" ""
  ${EndIf}
FunctionEnd
