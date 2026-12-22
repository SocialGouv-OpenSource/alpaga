//! La saisie de la clé d'API, hors de la page : une fenêtre du système à champ
//! masqué, dont le moteur lit le résultat pour le ranger dans le trousseau. La
//! page ne voit jamais la clé.
//!
//! État des essais, à dire tel quel : la fenêtre du Mac (`osascript`) n'a pas
//! encore été vue par une personne ; celles de Windows (`Get-Credential`) et
//! de Linux (`zenity`, `kdialog`) sont écrites sans avoir pu être essayées, le
//! prototype n'ayant tourné que sur Mac. Seule la validation de ce qui est
//! saisi est essayée partout.

use anyhow::{Result, ensure};

/// Ce que la fenêtre a rendu : une clé plausible, ou rien si l'agent a annulé.
/// Une clé d'API est faite de caractères ASCII visibles, sans espace.
// Téléphone : aucune fenêtre de saisie, donc personne ne l'appelle.
#[cfg_attr(mobile, allow(dead_code))]
pub fn valider(saisie: &str) -> Result<Option<String>> {
    let cle = saisie.trim();
    if cle.is_empty() {
        return Ok(None);
    }
    ensure!(
        cle.len() <= 512 && cle.chars().all(|c| c.is_ascii_graphic()),
        "Cette clé n’a pas la forme d’une clé d’API\u{a0}: elle n’a pas été enregistrée."
    );
    Ok(Some(cle.to_owned()))
}

/// Mac : `display dialog … with hidden answer`. Le texte du script est fixe :
/// `nom` vient de la liste fermée des fournisseurs.
#[cfg(target_os = "macos")]
pub fn saisir(nom: &str) -> Result<Option<String>> {
    use anyhow::Context;
    let script = format!(
        "display dialog \"Collez votre clé d’API {nom}.\" & return & return & \"Elle sera rangée dans le trousseau de ce Mac. L’interface d’Alpaga ne la voit pas.\" with title \"Alpaga, essai du résumé par IA\" default answer \"\" with hidden answer buttons {{\"Annuler\", \"Enregistrer\"}} default button \"Enregistrer\" cancel button \"Annuler\""
    );
    let sortie = std::process::Command::new("/usr/bin/osascript")
        .args(["-e", "activate", "-e", &script, "-e", "text returned of result"])
        .output()
        .context("fenêtre de saisie de la clé")?;
    // « Annuler » : osascript finit en erreur (−128).
    if !sortie.status.success() {
        return Ok(None);
    }
    valider(&String::from_utf8_lossy(&sortie.stdout))
}

/// Windows : la fenêtre d'identification du système (`Get-Credential` de
/// Windows PowerShell 5.1, présent sur toute machine). Le champ « mot de
/// passe » reçoit la clé ; le nom d'utilisateur, prérempli, ne sert pas.
/// Écrit sans avoir pu être essayé.
#[cfg(windows)]
pub fn saisir(nom: &str) -> Result<Option<String>> {
    use anyhow::Context;
    use std::os::windows::process::CommandExt;
    /// Pas de fenêtre de console autour de PowerShell.
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    let script = format!(
        "$c = Get-Credential -UserName '{nom}' -Message 'Collez votre clé d’API {nom} dans le champ du mot de passe. Elle sera rangée dans le Gestionnaire d’identification de Windows. L’interface d’Alpaga ne la voit pas.'; if ($c) {{ [Console]::Out.Write($c.GetNetworkCredential().Password) }}"
    );
    let sortie = std::process::Command::new("powershell.exe")
        .args(["-NoProfile", "-ExecutionPolicy", "Bypass", "-Command", &script])
        .creation_flags(CREATE_NO_WINDOW)
        .output()
        .context("fenêtre de saisie de la clé (PowerShell)")?;
    if !sortie.status.success() {
        return Ok(None);
    }
    valider(&String::from_utf8_lossy(&sortie.stdout))
}

/// Linux : `zenity` (GNOME et la plupart des bureaux), sinon `kdialog` (KDE).
/// Sans l'un ni l'autre, l'erreur dit comment ranger la clé à la main dans le
/// trousseau (Secret Service). Écrit sans avoir pu être essayé.
#[cfg(target_os = "linux")]
pub fn saisir(nom: &str) -> Result<Option<String>> {
    use std::{io::ErrorKind, process::Command};
    let texte = format!(
        "Collez votre clé d’API {nom}. Elle sera rangée dans le trousseau de ce bureau. L’interface d’Alpaga ne la voit pas."
    );
    let titre = "Alpaga, essai du résumé par IA";
    let essais: [(&str, Vec<String>); 2] = [
        ("zenity", vec!["--entry".into(), "--hide-text".into(), format!("--title={titre}"), format!("--text={texte}")]),
        ("kdialog", vec!["--title".into(), titre.into(), "--password".into(), texte.clone()]),
    ];
    for (outil, arguments) in essais {
        match Command::new(outil).args(&arguments).output() {
            // Un code de sortie non nul : l'agent a annulé.
            Ok(sortie) if !sortie.status.success() => return Ok(None),
            Ok(sortie) => return valider(&String::from_utf8_lossy(&sortie.stdout)),
            Err(e) if e.kind() == ErrorKind::NotFound => continue,
            Err(e) => return Err(e.into()),
        }
    }
    anyhow::bail!(
        "Ce bureau n’a ni zenity ni kdialog pour saisir la clé hors d’Alpaga. Installez l’un des deux, ou rangez la clé vous-même dans le trousseau avec secret-tool."
    )
}

#[cfg(not(any(target_os = "macos", windows, target_os = "linux")))]
pub fn saisir(_nom: &str) -> Result<Option<String>> {
    anyhow::bail!("La saisie de la clé n’existe que sur ordinateur.")
}
