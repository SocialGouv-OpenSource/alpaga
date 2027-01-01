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
;   arretee de force, seulement si ce processus est bien `alpaga.exe` de ce
;   dossier. Une app d'avant #713 ne le donne pas : 3 s d'attente.
; - Si l'installation echoue malgre tout : l'ancienne version est relancee,
;   l'agent n'est jamais laisse sans Alpaga.
;
; Hors mise a jour (installation a la main), rien ne change.

; Le programme de l'app. « Alpaga Essai » a le sien (hooks-essai.nsh) : ces crochets sont inclus
; avant que l'installateur de Tauri ne definisse MAINBINARYNAME.
!ifndef ALPAGA_EXE
  !define ALPAGA_EXE "alpaga.exe"
!endif

!macro NSIS_HOOK_PREINSTALL
  Push $0
  Push $1
  Push $2
  Push $3
  ClearErrors
  ${GetOptions} $CMDLINE "/UPDATE" $0
  ${IfNot} ${Errors}
    ClearErrors
    ${GetOptions} $CMDLINE "/ALPAGAPID=" $0
    ${If} ${Errors}
    ${OrIf} $0 == ""
      Sleep 3000
    ${Else}
      ; SYNCHRONIZE (0x00100000), PROCESS_QUERY_LIMITED_INFORMATION (0x1000)
      ; et PROCESS_TERMINATE (0x0001). Tant que ce handle est ouvert, Windows
      ; ne redonne pas ce numero a un autre processus.
      System::Call 'kernel32::OpenProcess(i 0x00101001, i 0, i r0) p .r1'
      ${If} $1 != 0
        ; Le processus est-il bien Alpaga ? Un autre programme a pu reprendre
        ; le numero entre la fin de l'app et cet appel. L'attendre ne coute
        ; que quelques secondes ; l'arreter, jamais.
        StrCpy $3 ""
        System::Call 'kernel32::QueryFullProcessImageNameW(p r1, i 0, w .r3, *i ${NSIS_MAX_STRLEN}) i .r2'
        ; 0 : processus termine ; 258 (WAIT_TIMEOUT) : toujours la.
        System::Call 'kernel32::WaitForSingleObject(p r1, i 15000) i .r2'
        ${If} $2 != 0
        ${AndIf} $3 == "$INSTDIR\${ALPAGA_EXE}"
          System::Call 'kernel32::TerminateProcess(p r1, i 1) i .r2'
          System::Call 'kernel32::WaitForSingleObject(p r1, i 5000) i .r2'
        ${EndIf}
        System::Call 'kernel32::CloseHandle(p r1)'
      ${EndIf}
    ${EndIf}
  ${EndIf}
  ClearErrors
  Pop $3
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
  ${AndIf} ${FileExists} "$INSTDIR\${ALPAGA_EXE}"
    nsis_tauri_utils::RunAsUser "$INSTDIR\${ALPAGA_EXE}" ""
  ${EndIf}
FunctionEnd
