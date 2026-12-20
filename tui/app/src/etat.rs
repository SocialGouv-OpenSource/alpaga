//! L'état de l'écran : ce que le moteur a dit (ses événements JSON) et ce que
//! l'utilisateur fait au clavier. Une touche donne au plus une [`Action`],
//! que [`executer`] confie au moteur.
//!
//! Le moteur n'envoie que du JSON (`src-tauri/src/model.rs`, en camelCase). La
//! TUI en lit ce dont elle a besoin, dans ses propres structures : un champ
//! ajouté au modèle ne la gêne pas. Les essais sérialisent le vrai modèle pour
//! vérifier qu'elle le lit toujours.

use std::sync::Arc;

use alpaga_moteur::{MatrixService, matrix::URL_SCHEME};
use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use serde::Deserialize;
use url::Url;

use crate::{
    canaux::{Canal, Salons},
    serveurs::SERVEURS,
};

/// L'état de la session, comme le moteur l'envoie (`SessionState`).
#[derive(Clone, Debug, Deserialize, PartialEq)]
#[serde(tag = "kind", rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum Session {
    Loading,
    LoggedOut {
        #[serde(default)]
        error: Option<String>,
        #[serde(default)]
        kept: bool,
        #[serde(default)]
        notice: Option<String>,
    },
    LoggingIn {
        homeserver: String,
        #[serde(default)]
        url: Option<String>,
    },
    Syncing {
        user_id: String,
    },
    NeedsRecovery {
        user_id: String,
        #[serde(default)]
        error: Option<String>,
    },
    Ready {
        user_id: String,
        display_name: String,
        #[serde(default)]
        verified: bool,
        #[serde(default)]
        keys_missing: bool,
    },
}

/// Ce que l'utilisateur demande au moteur.
#[derive(Clone, Debug, PartialEq)]
pub enum Action {
    /// Connexion à ce serveur, par le navigateur.
    Connexion(String),
    AnnulerConnexion,
    /// Le lien de retour de la connexion, collé dans la TUI.
    Lien(Url),
    Deconnexion,
    /// Clé de récupération : plus tard.
    PlusTard,
}

pub struct Appli {
    pub session: Session,
    /// Serveur choisi dans la liste de l'écran de connexion.
    pub serveur: usize,
    /// Ce qui est tapé ou collé : le lien de retour de la connexion.
    pub saisie: String,
    /// Erreur de la TUI elle-même (lien collé illisible).
    pub erreur: Option<String>,
    /// « Se déconnecter ? » est affiché.
    pub confirmer_deconnexion: bool,
    /// La liste des salons, telle que le moteur l'a envoyée.
    pub salons: Salons,
    /// Équipe affichée ; au départ, le premier vrai espace.
    pub equipe: Option<String>,
    /// Canal choisi dans la liste.
    pub canal: Option<String>,
    pub quitter: bool,
}

impl Default for Appli {
    fn default() -> Self {
        Self::new()
    }
}

impl Appli {
    pub fn new() -> Self {
        Self {
            session: Session::Loading,
            serveur: 0,
            saisie: String::new(),
            erreur: None,
            confirmer_deconnexion: false,
            salons: Salons::default(),
            equipe: None,
            canal: None,
            quitter: false,
        }
    }

    /// Un événement du moteur.
    pub fn recevoir(&mut self, nom: &str, json: &str) {
        if nom == "rooms" {
            match serde_json::from_str::<Salons>(json) {
                Ok(salons) => {
                    self.salons = salons;
                    self.recaler();
                }
                Err(e) => tracing::warn!("liste des salons illisible : {e}"),
            }
        }
        if nom == "session" {
            match serde_json::from_str::<Session>(json) {
                Ok(session) => {
                    if !matches!(session, Session::LoggingIn { .. }) {
                        self.saisie.clear();
                        self.erreur = None;
                    }
                    if !matches!(session, Session::Ready { .. }) {
                        self.confirmer_deconnexion = false;
                    }
                    self.session = session;
                }
                Err(e) => tracing::warn!("état de session illisible : {e}"),
            }
        }
    }

    /// Une touche.
    pub fn touche(&mut self, cle: KeyEvent) -> Option<Action> {
        let ctrl = cle.modifiers.contains(KeyModifiers::CONTROL);
        if ctrl && matches!(cle.code, KeyCode::Char('c') | KeyCode::Char('q')) {
            self.quitter = true;
            return None;
        }
        // Une copie : les branches changent `self`.
        match self.session.clone() {
            Session::LoggedOut { .. } => match cle.code {
                KeyCode::Up => {
                    self.serveur = self.serveur.checked_sub(1).unwrap_or(SERVEURS.len() - 1);
                    None
                }
                KeyCode::Down => {
                    self.serveur = (self.serveur + 1) % SERVEURS.len();
                    None
                }
                KeyCode::Enter => Some(Action::Connexion(SERVEURS[self.serveur].1.to_owned())),
                KeyCode::Char('q') => {
                    self.quitter = true;
                    None
                }
                _ => None,
            },
            Session::LoggingIn { .. } => match cle.code {
                KeyCode::Esc => {
                    self.saisie.clear();
                    Some(Action::AnnulerConnexion)
                }
                KeyCode::Enter => self.envoyer_lien(),
                KeyCode::Backspace => {
                    self.saisie.pop();
                    None
                }
                KeyCode::Char(c) if !ctrl => {
                    self.saisie.push(c);
                    None
                }
                _ => None,
            },
            Session::NeedsRecovery { .. } => match cle.code {
                KeyCode::Esc => Some(Action::PlusTard),
                KeyCode::Char('q') => {
                    self.quitter = true;
                    None
                }
                _ => None,
            },
            Session::Ready { .. } if self.confirmer_deconnexion => {
                self.confirmer_deconnexion = false;
                matches!(cle.code, KeyCode::Char('o') | KeyCode::Char('O')).then_some(Action::Deconnexion)
            }
            Session::Ready { .. } => match cle.code {
                KeyCode::Up => {
                    self.deplacer(-1);
                    None
                }
                KeyCode::Down => {
                    self.deplacer(1);
                    None
                }
                KeyCode::Tab => {
                    self.changer_d_equipe(1);
                    None
                }
                KeyCode::BackTab => {
                    self.changer_d_equipe(-1);
                    None
                }
                KeyCode::Char('d') => {
                    self.confirmer_deconnexion = true;
                    None
                }
                KeyCode::Char('q') => {
                    self.quitter = true;
                    None
                }
                _ => None,
            },
            Session::Loading | Session::Syncing { .. } => {
                if cle.code == KeyCode::Char('q') {
                    self.quitter = true;
                }
                None
            }
        }
    }

    /// Les canaux de l'équipe affichée, dans l'ordre de la liste.
    pub fn canaux(&self) -> Vec<&Canal> {
        let Some(equipe) = &self.equipe else { return Vec::new() };
        self.salons.sections(equipe).into_iter().flat_map(|section| section.canaux).collect()
    }

    /// Après une nouvelle liste ou un changement d'équipe : une équipe qui
    /// existe, un canal qu'elle montre.
    fn recaler(&mut self) {
        let equipes = self.salons.equipes();
        if !self.equipe.as_ref().is_some_and(|id| equipes.iter().any(|e| &e.id == id)) {
            let premiere = equipes.iter().find(|e| e.id != crate::canaux::AUTRES).or(equipes.first());
            self.equipe = premiere.map(|e| e.id.clone());
        }
        let canaux = self.canaux();
        if !self.canal.as_ref().is_some_and(|id| canaux.iter().any(|c| &c.id == id)) {
            self.canal = canaux.first().map(|c| c.id.clone());
        }
    }

    fn deplacer(&mut self, pas: isize) {
        let canaux = self.canaux();
        if canaux.is_empty() {
            return;
        }
        let ici = self.canal.as_ref().and_then(|id| canaux.iter().position(|c| &c.id == id)).unwrap_or(0);
        let la = (ici as isize + pas).rem_euclid(canaux.len() as isize) as usize;
        self.canal = Some(canaux[la].id.clone());
    }

    fn changer_d_equipe(&mut self, pas: isize) {
        let equipes = self.salons.equipes();
        if equipes.is_empty() {
            return;
        }
        let ici = self.equipe.as_ref().and_then(|id| equipes.iter().position(|e| &e.id == id)).unwrap_or(0);
        let la = (ici as isize + pas).rem_euclid(equipes.len() as isize) as usize;
        self.equipe = Some(equipes[la].id.clone());
        self.canal = None;
        self.recaler();
    }

    /// Du texte collé dans le terminal. Pendant la connexion, c'est le lien de
    /// retour : envoyé tout de suite s'il en a l'air.
    pub fn coller(&mut self, texte: &str) -> Option<Action> {
        if !matches!(self.session, Session::LoggingIn { .. }) {
            return None;
        }
        self.saisie = texte.trim().to_owned();
        self.envoyer_lien()
    }

    fn envoyer_lien(&mut self) -> Option<Action> {
        match Url::parse(self.saisie.trim()) {
            Ok(lien) if lien.scheme() == URL_SCHEME => {
                self.erreur = None;
                self.saisie.clear();
                Some(Action::Lien(lien))
            }
            _ => {
                self.erreur = Some(format!("Ce n’est pas le lien de retour : il commence par {URL_SCHEME}://"));
                None
            }
        }
    }
}

/// Confie une action au moteur. Les erreurs arrivent par l'état de la session.
pub fn executer(service: &Arc<MatrixService>, action: Action) {
    let service = service.clone();
    match action {
        Action::Connexion(serveur) => {
            tokio::spawn(async move {
                let _ = service.login(serveur).await;
            });
        }
        Action::AnnulerConnexion => service.cancel_login(),
        Action::Lien(lien) => service.open_url(lien),
        Action::Deconnexion => {
            tokio::spawn(async move {
                if let Err(e) = service.logout().await {
                    tracing::warn!("déconnexion : {e:#}");
                }
            });
        }
        Action::PlusTard => service.skip_recovery(),
    }
}

#[cfg(test)]
mod tests {
    use alpaga_moteur::model::SessionState;

    use super::*;

    fn recu(etat: SessionState) -> Session {
        let mut appli = Appli::new();
        appli.recevoir("session", &serde_json::to_string(&etat).unwrap());
        appli.session
    }

    fn touche(code: KeyCode) -> KeyEvent {
        KeyEvent::new(code, KeyModifiers::NONE)
    }

    /// La TUI lit l'état tel que le moteur l'écrit.
    #[test]
    fn etats_du_moteur() {
        assert_eq!(recu(SessionState::Loading), Session::Loading);
        assert_eq!(
            recu(SessionState::LoggedOut { error: Some("refusé".into()), kept: true, notice: None }),
            Session::LoggedOut { error: Some("refusé".into()), kept: true, notice: None }
        );
        assert_eq!(
            recu(SessionState::LoggingIn { homeserver: "https://serveur".into(), url: Some("https://page".into()) }),
            Session::LoggingIn { homeserver: "https://serveur".into(), url: Some("https://page".into()) }
        );
        assert_eq!(
            recu(SessionState::Syncing { user_id: "@agent:serveur".into() }),
            Session::Syncing { user_id: "@agent:serveur".into() }
        );
        assert_eq!(
            recu(SessionState::NeedsRecovery { user_id: "@agent:serveur".into(), error: None }),
            Session::NeedsRecovery { user_id: "@agent:serveur".into(), error: None }
        );
        assert_eq!(
            recu(SessionState::Ready {
                user_id: "@agent:serveur".into(),
                display_name: "Agent".into(),
                avatar: None,
                verified: true,
                keys_missing: false,
            }),
            Session::Ready {
                user_id: "@agent:serveur".into(),
                display_name: "Agent".into(),
                verified: true,
                keys_missing: false
            }
        );
    }

    #[test]
    fn choix_du_serveur() {
        let mut appli = Appli::new();
        appli.session = Session::LoggedOut { error: None, kept: false, notice: None };
        assert_eq!(appli.touche(touche(KeyCode::Up)), None);
        assert_eq!(appli.serveur, SERVEURS.len() - 1, "la liste boucle");
        appli.touche(touche(KeyCode::Down));
        appli.touche(touche(KeyCode::Down));
        assert_eq!(appli.touche(touche(KeyCode::Enter)), Some(Action::Connexion(SERVEURS[1].1.to_owned())));
    }

    #[test]
    fn lien_de_retour_colle_ou_tape() {
        let mut appli = Appli::new();
        appli.session = Session::LoggingIn { homeserver: "https://serveur".into(), url: None };
        // Autre chose qu'un lien de retour : refusé, rien n'est envoyé.
        assert_eq!(appli.coller("https://serveur/autre"), None);
        assert!(appli.erreur.is_some());
        // Collé : envoyé tout de suite.
        let lien = format!("{URL_SCHEME}://sso?state=abc&loginToken=jeton-fictif");
        assert_eq!(appli.coller(&format!("  {lien}\n")), Some(Action::Lien(Url::parse(&lien).unwrap())));
        assert!(appli.erreur.is_none());
        assert!(appli.saisie.is_empty());
        // Tapé : envoyé sur Entrée.
        for c in lien.chars() {
            assert_eq!(appli.touche(touche(KeyCode::Char(c))), None);
        }
        assert_eq!(appli.touche(touche(KeyCode::Enter)), Some(Action::Lien(Url::parse(&lien).unwrap())));
        assert_eq!(appli.touche(touche(KeyCode::Esc)), Some(Action::AnnulerConnexion));
    }

    #[test]
    fn deconnexion_confirmee() {
        let mut appli = Appli::new();
        appli.session = Session::Ready {
            user_id: "@agent:serveur".into(),
            display_name: "Agent".into(),
            verified: true,
            keys_missing: false,
        };
        assert_eq!(appli.touche(touche(KeyCode::Char('d'))), None);
        assert!(appli.confirmer_deconnexion);
        assert_eq!(appli.touche(touche(KeyCode::Char('n'))), None, "autre touche : annulé");
        appli.touche(touche(KeyCode::Char('d')));
        assert_eq!(appli.touche(touche(KeyCode::Char('o'))), Some(Action::Deconnexion));
    }

    #[test]
    fn liste_des_canaux_au_clavier() {
        let mut appli = Appli::new();
        appli.session = Session::Ready {
            user_id: "@agent:serveur".into(),
            display_name: "Agent".into(),
            verified: true,
            keys_missing: false,
        };
        let json = serde_json::json!({
            "teams": [{"id": "!e1", "name": "Équipe 1"}, {"id": "!e2", "name": "Équipe 2"}],
            "channels": [
                {"id": "!a", "teamIds": ["!e1"], "name": "alpha", "kind": "team", "order": 1},
                {"id": "!b", "teamIds": ["!e1"], "name": "bêta", "kind": "team", "unread": true, "mentions": 2, "order": 0},
                {"id": "!c", "teamIds": ["!e2"], "name": "gamma", "kind": "team", "order": 2},
                {"id": "!orphelin", "teamIds": [], "name": "seul", "kind": "invite", "order": 3}
            ],
            "sections": [],
            "sectionOrder": ["channels", "dms"]
        });
        appli.recevoir("rooms", &json.to_string());
        assert_eq!(appli.equipe.as_deref(), Some("!e1"), "le premier vrai espace");
        assert_eq!(appli.canal.as_deref(), Some("!a"));
        assert_eq!(appli.canaux()[1].mentions, 2);
        appli.touche(touche(KeyCode::Down));
        assert_eq!(appli.canal.as_deref(), Some("!b"));
        appli.touche(touche(KeyCode::Down));
        assert_eq!(appli.canal.as_deref(), Some("!a"), "la liste boucle");
        appli.touche(touche(KeyCode::Tab));
        // Équipes : Autres canaux (un canal rangé nulle part), Équipe 1, Équipe 2.
        assert_eq!((appli.equipe.as_deref(), appli.canal.as_deref()), (Some("!e2"), Some("!c")));
        appli.touche(touche(KeyCode::BackTab));
        appli.touche(touche(KeyCode::BackTab));
        assert_eq!((appli.equipe.as_deref(), appli.canal.as_deref()), (Some(crate::canaux::AUTRES), Some("!orphelin")));
    }

    #[test]
    fn quitter() {
        let mut appli = Appli::new();
        appli.touche(KeyEvent::new(KeyCode::Char('c'), KeyModifiers::CONTROL));
        assert!(appli.quitter);
    }
}
