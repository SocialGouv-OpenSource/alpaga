; Version d'essai des onglets : le desinstalleur retire aussi ses donnees, et
; rien d'autre. Les dossiers portent son identifiant a elle, jamais celui
; d'Alpaga.
!macro NSIS_HOOK_POSTUNINSTALL
  ${If} $UpdateMode <> 1
    Push $0
    ; WebView2 garde ses fichiers ouverts quelques secondes apres l'app.
    StrCpy $0 0
    ${Do}
      ClearErrors
      RMDir /r "$LOCALAPPDATA\fr.gouv.social.alpaga.essai-onglets"
      ${IfNot} ${FileExists} "$LOCALAPPDATA\fr.gouv.social.alpaga.essai-onglets\*.*"
        ${ExitDo}
      ${EndIf}
      IntOp $0 $0 + 1
      Sleep 500
    ${LoopUntil} $0 >= 20
    RMDir /r "$APPDATA\fr.gouv.social.alpaga.essai-onglets"
    nsExec::Exec 'cmdkey /delete:parc.fr.gouv.social.alpaga.essai-onglets.source'
    Pop $0
    nsExec::Exec 'cmdkey /delete:session.fr.gouv.social.alpaga.essai-onglets'
    Pop $0
    ClearErrors
    Pop $0
  ${EndIf}
!macroend
