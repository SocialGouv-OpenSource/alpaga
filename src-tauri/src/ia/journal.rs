//! Le journal des envois, sans contenu : qui a reçu quoi, en nombres.
//!
//! Une ligne par résumé demandé, écrite avant que la demande ne parte et
//! complétée à son retour : la date, le salon, le destinataire, le modèle, le
//! nombre de messages, de caractères et de demandes, la durée et l'issue. Ni
//! texte, ni prénom, ni résumé, ni clé. Le fichier `ia-envois.jsonl` reste
//! dans le dossier de données de l'app ; l'agent le lit et l'efface depuis
//! les réglages.

use std::{
    path::Path,
    time::{SystemTime, UNIX_EPOCH},
};

use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};

const FICHIER: &str = "ia-envois.jsonl";
/// Au-delà, les plus anciennes lignes partent.
const LIGNES_GARDEES: usize = 500;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Ligne {
    /// Numéro de la ligne : l'heure de la demande, en millisecondes.
    pub id: u64,
    /// Identifiant du salon ou de la conversation fictive.
    pub salon: String,
    pub fournisseur: String,
    pub hote: String,
    pub modele: String,
    pub messages: usize,
    /// Caractères envoyés, consignes comprises.
    pub caracteres: usize,
    /// Demandes faites au modèle : une, ou une par lot plus la synthèse.
    pub demandes: usize,
    /// `parti` tant que la réponse n'est pas revenue, puis `ok` ou `erreur`.
    pub issue: String,
    /// Durée jusqu'à la fin de la réponse, en millisecondes.
    pub duree_ms: Option<u64>,
    /// Le message d'erreur du moteur : un code du serveur, jamais son corps.
    pub erreur: Option<String>,
}

pub fn maintenant() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |passe| passe.as_millis() as u64)
}

/// Les lignes du journal, de la plus ancienne à la plus récente.
pub fn lire(dossier: &Path) -> Vec<Ligne> {
    let Ok(contenu) = std::fs::read_to_string(dossier.join(FICHIER)) else { return Vec::new() };
    contenu.lines().filter_map(|ligne| serde_json::from_str(ligne).ok()).collect()
}

fn ecrire(dossier: &Path, lignes: &[Ligne]) -> Result<()> {
    std::fs::create_dir_all(dossier)?;
    let depuis = lignes.len().saturating_sub(LIGNES_GARDEES);
    let mut contenu = String::new();
    for ligne in &lignes[depuis..] {
        contenu.push_str(&serde_json::to_string(ligne)?);
        contenu.push('\n');
    }
    std::fs::write(dossier.join(FICHIER), contenu).context("journal des envois non écrit")
}

/// Avant l'envoi : la ligne est écrite, ou rien ne part.
pub fn ouvrir(dossier: &Path, ligne: &Ligne) -> Result<()> {
    let mut lignes = lire(dossier);
    lignes.push(ligne.clone());
    ecrire(dossier, &lignes)
}

/// Au retour : l'issue et la durée.
pub fn conclure(dossier: &Path, id: u64, erreur: Option<String>) {
    let mut lignes = lire(dossier);
    let Some(ligne) = lignes.iter_mut().rev().find(|ligne| ligne.id == id) else { return };
    ligne.issue = if erreur.is_some() { "erreur" } else { "ok" }.to_owned();
    ligne.duree_ms = Some(maintenant().saturating_sub(id));
    ligne.erreur = erreur;
    if let Err(e) = ecrire(dossier, &lignes) {
        tracing::warn!("journal des envois : {e:#}");
    }
}

pub fn effacer(dossier: &Path) -> Result<()> {
    match std::fs::remove_file(dossier.join(FICHIER)) {
        Ok(()) => Ok(()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(e).context("journal des envois non effacé"),
    }
}
