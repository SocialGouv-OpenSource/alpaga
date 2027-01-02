//! Les messages qui partent (#1627). Le moteur garde leur ordre, canal par
//! canal, s'il les reçoit dans l'ordre : il donne sa place à un message dès
//! l'appel (`turns.rs`). [`preparer`] l'appelle donc tout de suite, et ne rend
//! que l'attente de la réponse, à confier à une tâche.

use std::{pin::Pin, sync::Arc, time::Duration};

use alpaga_moteur::MatrixService;
use serde::{Deserialize, Serialize};
use tokio::sync::mpsc::UnboundedSender;

use crate::{
    citations::{self, Citee},
    citer::ReponseCitee,
    etat::{Action, Appli, Brouillon, Lieu, Refus, Session, executer, informer, prevenir},
    hote::Evenement,
    sondages::{self, Creation},
    transferer::{Depuis, Destination},
};

/// Au-delà, le message part sans attendre que le canal rouvre : ceux d'après
/// attendent derrière lui.
const REOUVERTURE: Duration = Duration::from_secs(30);

/// L'événement de la TUI : un message attend son tour, ou ne l'attend plus.
pub const ATTENTE: &str = "tui:envoi-en-cours";

/// En deçà, l'attente ne se dit pas, comme au bureau : le message est presque
/// toujours déjà affiché.
const DELAI: Duration = Duration::from_millis(500);

/// Un message parti de la saisie et pas encore dans la conversation.
#[derive(Debug, Default, Deserialize, Serialize)]
#[serde(default)]
struct Attente {
    room_id: String,
    thread_root: Option<String>,
    en_cours: bool,
}

/// Un envoi qui a sa place : il reste à attendre son issue.
pub(crate) type Envoi = Pin<Box<dyn Future<Output = ()> + Send>>;

/// Confie un message au moteur, et suit son envoi. Rend l'action si ce n'est
/// pas un message.
pub(crate) fn lancer(
    service: &Arc<MatrixService>,
    retour: &UnboundedSender<Evenement>,
    action: Action,
) -> Option<Action> {
    let lieu = lieu(&action);
    match preparer(service, retour, action) {
        Ok(envoi) => {
            match lieu {
                Some(lieu) => tokio::spawn(suivre(retour.clone(), DELAI, lieu, envoi)),
                None => tokio::spawn(envoi),
            };
            None
        }
        Err(action) => Some(*action),
    }
}

/// La conversation dont la saisie dit l'attente. Un sondage a sa fenêtre pour
/// la dire, et un transfert part d'une autre conversation.
fn lieu(action: &Action) -> Option<Lieu> {
    match action {
        Action::Envoyer { room_id, thread_root, .. } | Action::EnvoyerUneAction { room_id, thread_root, .. } => {
            Some((room_id.clone(), thread_root.clone()))
        }
        Action::Repondre(reponse) => Some((reponse.room_id.clone(), reponse.thread_root.clone())),
        Action::AuDirect { puis, .. } => puis.iter().find_map(lieu),
        _ => None,
    }
}

/// Attend la fin d'un envoi ; au bout de `delai`, l'écran l'apprend, puis
/// apprend sa fin, même s'il s'arrête net.
async fn suivre(retour: UnboundedSender<Evenement>, delai: Duration, lieu: Lieu, mut envoi: Envoi) {
    struct Dite(UnboundedSender<Evenement>, Attente);
    impl Dite {
        fn dire(&self) {
            let json = serde_json::to_string(&self.1).unwrap_or_default();
            let _ = self.0.send(Evenement { nom: ATTENTE.to_owned(), json });
        }
    }
    impl Drop for Dite {
        fn drop(&mut self) {
            self.1.en_cours = false;
            self.dire();
        }
    }
    if tokio::time::timeout(delai, &mut envoi).await.is_ok() {
        return;
    }
    let (room_id, thread_root) = lieu;
    let dite = Dite(retour, Attente { room_id, thread_root, en_cours: true });
    dite.dire();
    envoi.await;
}

impl Appli {
    pub(crate) fn attente_recue(&mut self, json: &str) {
        let Ok(Attente { room_id, thread_root, en_cours }) = serde_json::from_str(json) else { return };
        let lieu = (room_id, thread_root);
        let nombre = self.envois.get(&lieu).copied().unwrap_or(0);
        let nombre = if en_cours { nombre + 1 } else { nombre.saturating_sub(1) };
        if nombre > 0 {
            self.envois.insert(lieu, nombre);
        } else {
            self.envois.remove(&lieu);
        }
    }

    /// Ce que dit le bord de la saisie : l'envoi en cours, sinon qui écrit.
    pub(crate) fn a_dire_sur_la_saisie(&self, room_id: &str, thread_root: Option<&str>) -> Option<String> {
        self.envoi_en_cours(room_id, thread_root).or_else(|| self.qui_ecrit(room_id).filter(|_| thread_root.is_none()))
    }

    /// « Envoi en cours… », tant qu'un message de cette conversation attend.
    fn envoi_en_cours(&self, room_id: &str, thread_root: Option<&str>) -> Option<String> {
        let lieu = (room_id.to_owned(), thread_root.map(str::to_owned));
        match self.envois.get(&lieu)? {
            1 => Some("Envoi en cours…".to_owned()),
            nombre => Some(format!("Envoi de {nombre}\u{a0}messages…")),
        }
    }
}

/// Donne sa place à un message, et rend la suite. Rend l'action si ce n'est pas
/// un message. Chaque sorte d'envoi a sa fonction : ensemble, leurs piles
/// débordaient sans optimisation.
pub(crate) fn preparer(
    service: &Arc<MatrixService>,
    retour: &UnboundedSender<Evenement>,
    action: Action,
) -> Result<Envoi, Box<Action>> {
    let (service, retour) = (service.clone(), retour.clone());
    Ok(match action {
        Action::Envoyer { room_id, thread_root, texte, citees } => {
            texte_simple(&service, retour, Brouillon { room_id, thread_root, texte, citees })
        }
        Action::EnvoyerUneAction { room_id, thread_root, texte } => {
            une_action(service, retour, room_id, thread_root, texte)
        }
        Action::Repondre(reponse) => une_reponse(&service, retour, reponse),
        Action::CreerUnSondage(creation) => un_sondage(service, retour, creation),
        Action::Transferer { depuis, vers } => un_transfert(service, retour, depuis, vers),
        Action::AuDirect { room_id, puis } => au_direct(service, retour, room_id, puis),
        autre => return Err(Box::new(autre)),
    })
}

fn texte_simple(service: &Arc<MatrixService>, retour: UnboundedSender<Evenement>, ecrit: Brouillon) -> Envoi {
    let auteur = compte(service);
    let envoi = message(service, &ecrit.room_id, &ecrit.thread_root, &ecrit.texte, &ecrit.citees, None);
    Box::pin(async move {
        if let Err(e) = envoi.await {
            non_envoye(&retour, &e, auteur, ecrit);
        }
    })
}

fn une_action(
    service: Arc<MatrixService>,
    retour: UnboundedSender<Evenement>,
    room_id: String,
    thread_root: Option<String>,
    texte: String,
) -> Envoi {
    let auteur = compte(&service);
    // « @room » y vaut une mention, comme dans un message.
    let (markdown, mentions) = citations::rendre(&texte, &[]);
    let mentions = mentions.and_then(|m| serde_json::from_value(m).ok());
    let envoi = service.send_emote(room_id.clone(), thread_root.clone(), markdown, mentions);
    Box::pin(async move {
        if let Err(e) = envoi.await {
            let texte = format!("/me {texte}");
            non_envoye(&retour, &e, auteur, Brouillon { room_id, thread_root, texte, citees: Vec::new() });
        }
    })
}

fn une_reponse(service: &Arc<MatrixService>, retour: UnboundedSender<Evenement>, reponse: ReponseCitee) -> Envoi {
    let auteur = compte(service);
    let cite = Some(reponse.cite.event_id.clone());
    let envoi = message(service, &reponse.room_id, &reponse.thread_root, &reponse.texte, &reponse.citees, cite);
    Box::pin(async move {
        if let Err(e) = envoi.await {
            tracing::warn!("réponse : {e:#}");
            let avis = format!("Réponse non envoyée : {e}");
            prevenir(&retour, &Refus { avis, reponse: Some(reponse), auteur, ..Default::default() });
        }
    })
}

fn un_sondage(service: Arc<MatrixService>, retour: UnboundedSender<Evenement>, creation: Creation) -> Envoi {
    let (question, reponses, max) = creation.a_envoyer();
    let envoi = service.poll_create(creation.room_id, question, reponses, creation.visibles, max);
    Box::pin(async move {
        let refus = envoi.await.err().map(|e| {
            tracing::warn!("sondage : {e:#}");
            format!("Sondage non envoyé : {e}")
        });
        let _ = retour.send(Evenement { nom: sondages::CREE.to_owned(), json: refus.unwrap_or_default() });
    })
}

fn un_transfert(
    service: Arc<MatrixService>,
    retour: UnboundedSender<Evenement>,
    Depuis { room_id, thread_root, event_id }: Depuis,
    vers: Destination,
) -> Envoi {
    let ou = vers.ou();
    let envoi = service.forward_message(room_id, thread_root, event_id, vers.room_id);
    Box::pin(async move {
        match envoi.await {
            Ok(()) => informer(&retour, &format!("Message transféré {ou}.")),
            Err(e) => {
                tracing::warn!("transfert : {e:#}");
                let avis = format!("Message non transféré : {e}");
                prevenir(&retour, &Refus { avis, ..Default::default() });
            }
        }
    })
}

/// Le message a sa place avant que le canal ne rouvre : le suivant, tapé
/// entre-temps, reste derrière.
fn au_direct(
    service: Arc<MatrixService>,
    retour: UnboundedSender<Evenement>,
    room_id: String,
    puis: Vec<Action>,
) -> Envoi {
    let suite: Vec<_> = puis.into_iter().map(|action| preparer(&service, &retour, action)).collect();
    Box::pin(async move {
        service.timeline_close(room_id.clone(), None).await;
        match tokio::time::timeout(REOUVERTURE, service.clone().timeline_open(room_id, None)).await {
            Ok(Ok(())) => {}
            Ok(Err(e)) => tracing::warn!("retour aux derniers messages : {e:#}"),
            Err(_) => tracing::warn!("retour aux derniers messages : trop long"),
        }
        // Le canal est rouvert : ce qui part s'y affiche.
        for suivant in suite {
            match suivant {
                Ok(envoi) => envoi.await,
                // Un fichier joint.
                Err(action) => executer(&service, &retour, *action),
            }
        }
    })
}

/// Le compte ouvert, comme la TUI l'écrit dans [`Session`].
fn compte(service: &MatrixService) -> Option<String> {
    let session = serde_json::to_value(service.session_state()).ok()?;
    serde_json::from_value::<Session>(session).ok()?.compte().map(str::to_owned)
}

/// Confie un texte au moteur ; `cite` : le message auquel il répond.
fn message(
    service: &Arc<MatrixService>,
    room_id: &str,
    thread_root: &Option<String>,
    texte: &str,
    citees: &[Citee],
    cite: Option<String>,
) -> impl Future<Output = anyhow::Result<()>> + Send + use<> {
    let (markdown, mentions) = citations::rendre(texte, citees);
    let mentions = mentions.and_then(|m| serde_json::from_value(m).ok());
    service.clone().send_message(room_id.to_owned(), thread_root.clone(), markdown, mentions, Vec::new(), cite)
}

fn non_envoye(retour: &UnboundedSender<Evenement>, erreur: &anyhow::Error, auteur: Option<String>, message: Brouillon) {
    tracing::warn!("envoi : {erreur:#}");
    let avis = format!("Message non envoyé : {erreur}");
    prevenir(retour, &Refus { avis, message: Some(message), auteur, ..Default::default() });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::etat::{AVIS, Appli};

    fn message(room_id: &str, texte: &str) -> Action {
        Action::Envoyer { room_id: room_id.into(), thread_root: None, texte: texte.into(), citees: Vec::new() }
    }

    /// Un refus n'arrête pas les suivants : chacun a son avis, dans l'ordre. Les
    /// textes reviennent dans la saisie, dans cet ordre aussi.
    #[tokio::test]
    async fn chacun_son_avis() {
        let (hote, mut recus) = crate::hote::Hote::essai(std::env::temp_dir());
        let retour = hote.emetteur();
        // Sans session : le moteur refuse tout.
        let service = Arc::new(MatrixService::with_host(Box::new(hote), None));
        for n in 1..=5 {
            executer(&service, &retour, message("!a", &format!("message {n}")));
        }
        let mut appli = Appli::new();
        for n in 1..=5 {
            let refus = recus.recv().await.unwrap();
            assert_eq!(refus.nom, AVIS);
            assert!(refus.json.contains(&format!("message {n}")), "{}", refus.json);
            appli.recevoir(&refus.nom, &refus.json);
            assert!(appli.avis.as_deref().is_some_and(|a| a.starts_with("Message non envoyé : ")));
        }
        let rendu = (1..=5).map(|n| format!("message {n}")).collect::<Vec<_>>().join("\n\n");
        assert_eq!(appli.brouillons[&("!a".to_owned(), None)].texte, rendu);
    }

    /// Confier un message demande peu de pile, même sans optimisation : la TUI le
    /// fait sur son fil principal, et un débordement l'arrête net.
    #[test]
    fn peu_de_pile() {
        let confier = || {
            let moteur = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
            moteur.block_on(async {
                let (hote, _recus) = crate::hote::Hote::essai(std::env::temp_dir());
                let retour = hote.emetteur();
                let service = Arc::new(MatrixService::with_host(Box::new(hote), None));
                let puis = vec![message("!a", "bonjour")];
                executer(&service, &retour, Action::AuDirect { room_id: "!a".into(), puis });
            });
        };
        std::thread::Builder::new().stack_size(1 << 20).spawn(confier).unwrap().join().unwrap();
    }

    /// Une attente courte ne se dit pas. Longue, elle se compte par conversation,
    /// canal et fil à part, passe devant « … écrit », et finit avec l'envoi.
    #[tokio::test]
    async fn l_attente_se_dit() {
        let (retour, mut recus) = tokio::sync::mpsc::unbounded_channel();
        let ici = ("!a".to_owned(), None);
        let long = Duration::from_secs(60);
        suivre(retour.clone(), long, ici.clone(), Box::pin(async {})).await;
        assert!(recus.try_recv().is_err(), "un envoi rapide ne se dit pas");

        let mut appli = Appli::new();
        appli.recevoir("typing", r#"{"roomId": "!a", "names": ["Camille"]}"#);
        let mut lacher = Vec::new();
        for lieu in [ici.clone(), ici, ("!a".to_owned(), Some("$fil".to_owned()))] {
            let (libre, attend) = tokio::sync::oneshot::channel::<()>();
            lacher.push(libre);
            let envoi = Box::pin(async { attend.await.unwrap() });
            tokio::spawn(suivre(retour.clone(), Duration::ZERO, lieu, envoi));
            let attente = recus.recv().await.unwrap();
            appli.recevoir(&attente.nom, &attente.json);
        }
        let dit = |appli: &Appli, fil| appli.a_dire_sur_la_saisie("!a", fil);
        assert_eq!(dit(&appli, None).as_deref(), Some("Envoi de 2\u{a0}messages…"));
        assert_eq!(dit(&appli, Some("$fil")).as_deref(), Some("Envoi en cours…"));

        // Le second s'arrête net : l'attente finit quand même.
        let premier = lacher.remove(0);
        drop(lacher);
        for _ in 0..2 {
            let fin = recus.recv().await.unwrap();
            appli.recevoir(&fin.nom, &fin.json);
        }
        assert_eq!((dit(&appli, None).as_deref(), dit(&appli, Some("$fil"))), (Some("Envoi en cours…"), None));
        premier.send(()).unwrap();
        let fin = recus.recv().await.unwrap();
        appli.recevoir(&fin.nom, &fin.json);
        assert_eq!(dit(&appli, None).as_deref(), Some("Camille écrit…"));
        assert!(appli.envois.is_empty());
    }
}
