//! Les commandes que la page appelle. Chacune rejoue la garde : l'aperçu
//! n'autorise rien, et la page ne décide de rien.

use std::{
    collections::HashMap,
    path::{Path, PathBuf},
    sync::{
        Arc, Mutex, PoisonError,
        atomic::{AtomicBool, Ordering},
    },
};

use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager, State};

use super::{
    Acces, Apercu, Avance, ESSAI, FOURNISSEURS, MESSAGES_REELS, Refus, Reglages, Trousseau, apercu, autoriser, cle,
    compte, corpus::corpus, envoi::Limites, evaluation, hote, journal, modele_valide, resumer,
};
use crate::{matrix::MatrixService, model::SessionState, storage};

/// Un refus ou une erreur, pour la page : le code dit quelle suite proposer.
#[derive(Clone, Debug, Serialize)]
pub struct Echec {
    code: &'static str,
    message: String,
}

impl From<Refus> for Echec {
    fn from(refus: Refus) -> Self {
        Self { code: refus.code(), message: refus.to_string() }
    }
}

impl From<anyhow::Error> for Echec {
    fn from(erreur: anyhow::Error) -> Self {
        match erreur.downcast_ref::<Refus>() {
            Some(refus) => (*refus).into(),
            None => Self { code: "erreur", message: format!("{erreur:#}") },
        }
    }
}

/// Ce que la page reçoit pendant un résumé, par l'événement `ia-resume`.
#[derive(Clone, Debug, Serialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum Evenement {
    Texte {
        demande: u64,
        texte: String,
    },
    /// Plusieurs lots : `faite` sur `total` sont relevés.
    Partie {
        demande: u64,
        faite: usize,
        total: usize,
    },
    Fin {
        demande: u64,
    },
    Erreur {
        demande: u64,
        message: String,
    },
}

/// Ce que la page reçoit pendant une évaluation, par l'événement `ia-evaluation`.
#[derive(Clone, Debug, Serialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum Evaluation {
    Avance { faite: usize, total: usize },
    Fin { rapport: evaluation::Rapport },
    Erreur { message: String },
}

/// Les résumés en cours, pour pouvoir les arrêter.
#[derive(Default)]
pub struct Demandes {
    en_cours: Mutex<HashMap<u64, tauri::async_runtime::JoinHandle<()>>>,
    /// L'évaluation en cours : une seule à la fois.
    evaluation: Mutex<Option<tauri::async_runtime::JoinHandle<()>>>,
    /// La dernière grille écrite, pour la montrer dans son dossier.
    grille: Mutex<Option<PathBuf>>,
    /// Une seule fenêtre de saisie de clé à la fois.
    saisie: AtomicBool,
}

/// Les réglages tels que la page les voit. La clé n'en fait pas partie : la
/// page sait seulement si elle est enregistrée.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Etat {
    /// Cette version sait-elle résumer ? Faux hors de la version d'essai.
    essai: bool,
    active: bool,
    fournisseur: String,
    modele: String,
    fournisseurs: Vec<FournisseurVu>,
    /// Identifiants des conversations fictives que le moteur connaît.
    conversations: Vec<&'static str>,
    /// Salons chiffrés où l'agent a autorisé le résumé.
    salons_autorises: Vec<String>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct FournisseurVu {
    id: &'static str,
    nom: &'static str,
    hote: String,
    hebergement: &'static str,
    modeles: &'static [&'static str],
    cle: bool,
    cle_enregistree: bool,
}

fn dossier(app: &AppHandle) -> Result<PathBuf, Echec> {
    app.path()
        .app_data_dir()
        .map_err(|e| Echec { code: "erreur", message: format!("dossier de données introuvable\u{a0}: {e}") })
}

fn etat(app: &AppHandle) -> Result<Etat, Echec> {
    let reglages = Reglages::lire(&dossier(app)?);
    Ok(Etat {
        essai: ESSAI && cfg!(desktop),
        active: reglages.active,
        fournisseur: reglages.fournisseur,
        modele: reglages.modele,
        fournisseurs: FOURNISSEURS
            .iter()
            .map(|f| FournisseurVu {
                id: f.id,
                nom: f.nom,
                hote: hote(f),
                hebergement: f.hebergement,
                modeles: f.modeles,
                cle: f.cle,
                // Hors de l'essai, le trousseau n'est même pas consulté.
                cle_enregistree: ESSAI && f.cle && storage::secret_exists(&compte(f)),
            })
            .collect(),
        conversations: if ESSAI { corpus().toutes().map(|c| c.id.as_str()).collect() } else { Vec::new() },
        salons_autorises: reglages.salons_autorises,
    })
}

/// Ce dont la garde dépend, tel que l'app le voit : les deux constantes, la
/// session du moteur, les réglages de l'agent, le trousseau.
fn acces<'a>(
    session: &'a SessionState,
    reglages: &'a Reglages,
    service: &'a MatrixService,
    journal: Option<&'a Path>,
    decalage: i32,
) -> Acces<'a> {
    Acces {
        essai: ESSAI,
        reels: MESSAGES_REELS,
        session,
        reglages,
        cles: &Trousseau,
        salons: Some(service),
        limites: Limites::default(),
        decalage,
        journal,
    }
}

/// Hors de la version d'essai, les réglages ne s'écrivent pas non plus.
fn en_essai() -> Result<(), Echec> {
    if ESSAI { Ok(()) } else { Err(Refus::HorsEssai.into()) }
}

#[tauri::command]
pub fn ia_etat(app: AppHandle) -> Result<Etat, Echec> {
    etat(&app)
}

/// Active ou désactive le résumé, choisit le fournisseur et le modèle.
#[tauri::command]
pub fn ia_regler(app: AppHandle, active: bool, fournisseur: String, modele: String) -> Result<Etat, Echec> {
    en_essai()?;
    if super::fournisseur(&fournisseur).is_none() {
        return Err(Refus::FournisseurInconnu.into());
    }
    let modele = modele.trim().to_owned();
    if !modele_valide(&modele) {
        return Err(Refus::ModeleInvalide.into());
    }
    let dossier = dossier(&app)?;
    Reglages { active, fournisseur, modele, ..Reglages::lire(&dossier) }.ecrire(&dossier)?;
    etat(&app)
}

/// Autorise le résumé dans un salon chiffré, ou retire cette autorisation.
/// C'est un geste de l'agent, salon par salon : rien ne l'accorde d'avance.
#[tauri::command]
pub fn ia_autoriser_salon(app: AppHandle, salon: String, autorise: bool) -> Result<Etat, Echec> {
    en_essai()?;
    if salon.is_empty() || salon.len() > 255 {
        return Err(Refus::ConversationInconnue.into());
    }
    let dossier = dossier(&app)?;
    let mut reglages = Reglages::lire(&dossier);
    reglages.salons_autorises.retain(|autre| *autre != salon);
    if autorise {
        reglages.salons_autorises.push(salon);
    }
    reglages.ecrire(&dossier)?;
    etat(&app)
}

/// La clé d'API est saisie dans une fenêtre du système, hors de la page
/// (`cle.rs`), puis rangée dans le trousseau : la page ne la voit jamais. Rend
/// `false` si l'agent a annulé.
#[tauri::command]
pub async fn ia_saisir_cle(app: AppHandle, fournisseur: String) -> Result<bool, Echec> {
    en_essai()?;
    let fournisseur = super::fournisseur(&fournisseur).filter(|f| f.cle).ok_or(Refus::FournisseurInconnu)?;
    let demandes = app.state::<Demandes>();
    if demandes.saisie.swap(true, Ordering::SeqCst) {
        return Err(Echec { code: "erreur", message: "La fenêtre de saisie de la clé est déjà ouverte.".into() });
    }
    let saisie = tauri::async_runtime::spawn_blocking(move || cle::saisir(fournisseur.nom)).await;
    demandes.saisie.store(false, Ordering::SeqCst);
    let saisie = saisie.map_err(|e| Echec { code: "erreur", message: e.to_string() })??;
    let Some(cle) = saisie else { return Ok(false) };
    storage::secret_save(&compte(fournisseur), &cle)?;
    tracing::info!("clé d’API {} enregistrée dans le trousseau", fournisseur.nom);
    Ok(true)
}

#[tauri::command]
pub fn ia_effacer_cle(fournisseur: String) -> Result<(), Echec> {
    let fournisseur = super::fournisseur(&fournisseur).ok_or(Refus::FournisseurInconnu)?;
    Ok(storage::secret_clear(&compte(fournisseur))?)
}

/// Ce qui va partir pour ce salon, et vers qui : rien n'est envoyé.
/// `decalage` : minutes d'écart de l'heure de l'appareil sur UTC.
#[tauri::command]
pub async fn ia_apercu(
    app: AppHandle,
    service: State<'_, Arc<MatrixService>>,
    conversation: String,
    decalage: i32,
) -> Result<Apercu, Echec> {
    let dossier = dossier(&app)?;
    let reglages = Reglages::lire(&dossier);
    let session = service.session_state();
    let acces = acces(&session, &reglages, service.inner(), None, decalage);
    Ok(apercu(&acces, &conversation, |f| storage::secret_exists(&compte(f))).await?)
}

/// Lance le résumé ; la réponse arrive par l'événement `ia-resume`, avec le
/// numéro `demande` choisi par la page. La garde est rejouée ici.
#[tauri::command]
pub fn ia_resumer(
    app: AppHandle,
    service: State<'_, Arc<MatrixService>>,
    demandes: State<'_, Demandes>,
    conversation: String,
    demande: u64,
    decalage: i32,
) -> Result<(), Echec> {
    let dossier = dossier(&app)?;
    let reglages = Reglages::lire(&dossier);
    let session = service.session_state();
    let service = service.inner().clone();
    // Un refus se dit tout de suite, sans attendre l'événement.
    autoriser(&acces(&session, &reglages, &service, Some(&dossier), decalage), &conversation)?;
    let emetteur = app.clone();
    let tache = tauri::async_runtime::spawn(async move {
        let acces = acces(&session, &reglages, &service, Some(&dossier), decalage);
        let vers_la_page = emetteur.clone();
        let resultat = resumer(&acces, &conversation, |avance| {
            let evenement = match avance {
                Avance::Texte(texte) => Evenement::Texte { demande, texte: texte.to_owned() },
                Avance::Partie { faite, total } => Evenement::Partie { demande, faite, total },
            };
            let _ = vers_la_page.emit("ia-resume", evenement);
        })
        .await;
        let fin = match resultat {
            Ok(()) => Evenement::Fin { demande },
            Err(e) => {
                tracing::warn!("résumé échoué : {e:#}");
                Evenement::Erreur { demande, message: format!("{e:#}") }
            }
        };
        let _ = emetteur.emit("ia-resume", fin);
        emetteur.state::<Demandes>().en_cours.lock().unwrap_or_else(PoisonError::into_inner).remove(&demande);
    });
    demandes.en_cours.lock().unwrap_or_else(PoisonError::into_inner).insert(demande, tache);
    Ok(())
}

/// Arrête un résumé en cours : la connexion est coupée.
#[tauri::command]
pub fn ia_annuler(demandes: State<'_, Demandes>, demande: u64) {
    if let Some(tache) = demandes.en_cours.lock().unwrap_or_else(PoisonError::into_inner).remove(&demande) {
        tache.abort();
    }
}

/// Le journal des envois, du plus récent au plus ancien : des nombres, jamais de contenu.
#[tauri::command]
pub fn ia_journal(app: AppHandle) -> Result<Vec<journal::Ligne>, Echec> {
    let mut lignes = journal::lire(&dossier(&app)?);
    lignes.reverse();
    Ok(lignes)
}

#[tauri::command]
pub fn ia_effacer_journal(app: AppHandle) -> Result<(), Echec> {
    Ok(journal::effacer(&dossier(&app)?)?)
}

/// Délai entre deux demandes d'une évaluation : le service limite le débit.
const PAUSE_EVALUATION: std::time::Duration = std::time::Duration::from_secs(2);

/// Combien de demandes une évaluation ferait partir, pour la confirmation de
/// l'agent. Refuse comme `ia_evaluer` : rien n'est envoyé.
#[tauri::command]
pub fn ia_evaluation_prevue(
    app: AppHandle,
    service: State<'_, Arc<MatrixService>>,
    second_modele: Option<String>,
) -> Result<usize, Echec> {
    let dossier = dossier(&app)?;
    let reglages = Reglages::lire(&dossier);
    let session = service.session_state();
    let modeles = evaluation::modeles(&reglages.modele, second_modele.as_deref())?;
    let premiere = corpus().conversations().first().map_or("", |c| c.id.as_str());
    autoriser(&acces(&session, &reglages, service.inner(), None, 0), premiere)?;
    Ok(evaluation::demandes(modeles.len()))
}

/// L'évaluation du français : les vingt conversations fictives par le modèle
/// des réglages, et par un second s'il est donné. L'avancée et la fin arrivent
/// par l'événement `ia-evaluation` ; la grille va dans Téléchargements.
#[tauri::command]
pub fn ia_evaluer(
    app: AppHandle,
    service: State<'_, Arc<MatrixService>>,
    demandes: State<'_, Demandes>,
    second_modele: Option<String>,
    decalage: i32,
) -> Result<usize, Echec> {
    let dossier = dossier(&app)?;
    let sortie = app
        .path()
        .download_dir()
        .map_err(|e| Echec { code: "erreur", message: format!("dossier Téléchargements introuvable\u{a0}: {e}") })?;
    let reglages = Reglages::lire(&dossier);
    let session = service.session_state();
    let service = service.inner().clone();
    let modeles = evaluation::modeles(&reglages.modele, second_modele.as_deref())?;
    // La garde, tout de suite : un refus n'attend pas l'événement.
    let premiere = corpus().conversations().first().map_or("", |c| c.id.as_str());
    autoriser(&acces(&session, &reglages, &service, Some(&dossier), decalage), premiere)?;
    let mut en_cours = demandes.evaluation.lock().unwrap_or_else(PoisonError::into_inner);
    if en_cours.as_ref().is_some_and(|tache| !tache.inner().is_finished()) {
        return Err(Echec { code: "erreur", message: "Une évaluation est déjà en cours.".into() });
    }
    let total = evaluation::demandes(modeles.len());
    let emetteur = app.clone();
    *en_cours = Some(tauri::async_runtime::spawn(async move {
        let acces = acces(&session, &reglages, &service, Some(&dossier), decalage);
        let vers_la_page = emetteur.clone();
        let resultat = evaluation::evaluer(&acces, &modeles, None, &sortie, PAUSE_EVALUATION, |faite, total| {
            let _ = vers_la_page.emit("ia-evaluation", Evaluation::Avance { faite, total });
        })
        .await;
        let fin = match resultat {
            Ok(rapport) => {
                let etat = emetteur.state::<Demandes>();
                *etat.grille.lock().unwrap_or_else(PoisonError::into_inner) = Some(rapport.grille.clone());
                Evaluation::Fin { rapport }
            }
            Err(e) => {
                tracing::warn!("évaluation échouée : {e:#}");
                Evaluation::Erreur { message: format!("{e:#}") }
            }
        };
        let _ = emetteur.emit("ia-evaluation", fin);
    }));
    Ok(total)
}

/// Arrête l'évaluation en cours : les réponses déjà reçues sont perdues.
#[tauri::command]
pub fn ia_arreter_evaluation(demandes: State<'_, Demandes>) {
    if let Some(tache) = demandes.evaluation.lock().unwrap_or_else(PoisonError::into_inner).take() {
        tache.abort();
    }
}

/// Montre la dernière grille écrite dans son dossier.
#[tauri::command]
pub fn ia_montrer_grille(demandes: State<'_, Demandes>) -> Result<(), Echec> {
    let grille = demandes.grille.lock().unwrap_or_else(PoisonError::into_inner).clone();
    let grille =
        grille.ok_or_else(|| Echec { code: "erreur", message: "Aucune grille n’a été écrite.".into() })?;
    tauri_plugin_opener::reveal_item_in_dir(&grille)
        .map_err(|e| Echec { code: "erreur", message: format!("dossier non ouvert\u{a0}: {e}") })
}
