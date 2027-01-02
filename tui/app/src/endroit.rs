//! Où l'on en était (#1767) : au lancement, la TUI rouvre l'équipe et le canal
//! d'avant, comme le bureau (#1483, `placeToReopen` dans `src/lib/store.ts`).
//!
//! L'endroit est gardé dans `endroit.json`, lisible par la seule session de
//! l'agent, et jamais écrit dans le journal. La déconnexion l'efface, et il ne
//! sert qu'au compte qui l'a laissé.

use std::{
    fs::OpenOptions,
    io::{self, Write},
    path::Path,
    time::{Duration, Instant},
};

use serde::{Deserialize, Serialize};

use crate::etat::{Action, Appli, Session};

const FICHIER: &str = "endroit.json";

/// Un canal rouvert au lancement n'est gardé de nouveau qu'après ce temps.
const DELAI: Duration = Duration::from_secs(5);

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
pub struct Endroit {
    compte: String,
    equipe: String,
    /// Le canal ouvert, ou celui que le curseur montre dans la liste.
    canal: Option<String>,
    ouvert: bool,
}

/// La reprise, une fois par session ouverte.
#[derive(Debug, Default)]
pub(crate) struct Reprise {
    /// L'endroit gardé a servi, ou l'agent a déjà fait autre chose.
    pub(crate) faite: bool,
    /// Quand un canal a été rouvert, jusqu'à ce que l'endroit puisse se garder de nouveau.
    rouvert: Option<Instant>,
}

/// L'endroit gardé ; rien si le fichier manque ou ne se lit pas.
pub fn lire(dossier: &Path) -> Option<Endroit> {
    serde_json::from_slice(&std::fs::read(dossier.join(FICHIER)).ok()?).ok()
}

/// Garde l'endroit, ou l'efface.
pub fn garder(dossier: &Path, endroit: Option<&Endroit>) {
    let fichier = dossier.join(FICHIER);
    let fait = match endroit {
        Some(endroit) => ecrire(&fichier, endroit),
        None => std::fs::remove_file(&fichier).or_else(|e| match e.kind() {
            io::ErrorKind::NotFound => Ok(()),
            _ => Err(e),
        }),
    };
    if let Err(e) = fait {
        tracing::warn!("endroit non gardé : {e}");
    }
}

fn ecrire(fichier: &Path, endroit: &Endroit) -> io::Result<()> {
    let mut options = OpenOptions::new();
    options.create(true).write(true).truncate(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
    options.open(fichier)?.write_all(&serde_json::to_vec(endroit)?)
}

impl Appli {
    /// Session ouverte et première liste reçue : l'équipe et le canal d'avant,
    /// ou celui qui l'a remplacé (#1150). La première liste suffit : le moteur
    /// la calcule d'un coup, avec tous les canaux de la base locale.
    ///
    /// L'endroit est oublié le temps que le canal se rouvre : si la TUI s'arrête
    /// aussitôt, le lancement suivant ne recommence pas avec lui.
    pub(crate) fn reprendre(&mut self) -> Option<Action> {
        let Session::Ready { user_id, .. } = &self.session else { return None };
        if self.reprise.faite || self.salons.channels.is_empty() {
            return None;
        }
        self.reprise.faite = true;
        let garde = self.endroit.take().filter(|e| &e.compte == user_id)?;
        self.equipe = Some(garde.equipe);
        self.recaler();
        let canal = self.salons.a_sa_place(&garde.canal?).to_owned();
        // Plus dans ce canal : la liste, comme sans reprise.
        self.salons.channels.iter().find(|c| c.id == canal && !c.invited)?;
        self.montrer(canal);
        if !garde.ouvert {
            return None;
        }
        self.reprise.rouvert = Some(Instant::now());
        self.ouvrir_canal()
    }

    /// Quand l'endroit rouvert pourra se garder, même si rien d'autre n'arrive (#1821).
    pub fn echeance_de_l_endroit(&self) -> Option<Instant> {
        self.reprise.rouvert.map(|quand| quand + DELAI)
    }

    /// Met `endroit` à jour, pour que la boucle le garde. `fin` : on quitte.
    pub fn noter_l_endroit(&mut self, maintenant: Instant, fin: bool) {
        // D'abord, quel que soit l'état de la session : une échéance passée
        // réveillerait la boucle sans fin.
        if self.echeance_de_l_endroit().is_some_and(|echeance| maintenant >= echeance) {
            self.reprise.rouvert = None;
        }
        let compte = match &self.session {
            Session::LoggedOut { kept: false, .. } => {
                self.endroit = None;
                return;
            }
            Session::Ready { user_id, .. } if self.reprise.faite && !self.salons.channels.is_empty() => user_id,
            _ => return,
        };
        if !fin && self.reprise.rouvert.is_some() {
            return;
        }
        let Some(equipe) = self.equipe.clone() else { return };
        let ouvert = self.canal_ouvert.as_ref().map(|vue| vue.room_id.clone());
        self.endroit = Some(Endroit {
            compte: compte.clone(),
            equipe,
            ouvert: ouvert.is_some(),
            canal: ouvert.or_else(|| self.canal.clone()),
        });
    }
}

#[cfg(test)]
mod tests {
    use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
    use serde_json::{Value, json};

    use super::*;
    use crate::etat::Zone;

    const PRET: &str = r#"{"kind":"ready","userId":"@agent:exemple.fr","displayName":"Agent"}"#;
    const PARTI: &str = r#"{"kind":"loggedOut"}"#;

    fn canal(id: &str, equipe: &str) -> Value {
        json!({ "id": id, "teamIds": [equipe], "name": id, "kind": "team" })
    }

    fn liste(channels: &[Value], replaced: &[Value]) -> String {
        let teams = json!([{ "id": "!a", "name": "A" }, { "id": "!b", "name": "B" }]);
        json!({ "teams": teams, "channels": channels, "replaced": replaced }).to_string()
    }

    fn tous() -> Vec<Value> {
        let direct = json!({ "id": "!direct", "name": "Camille", "kind": "dm" });
        vec![canal("!general", "!a"), canal("!accueil", "!b"), canal("!projet", "!b"), direct]
    }

    /// Un lancement : l'endroit gardé, la session ouverte, la première liste.
    fn lancer(endroit: Option<Endroit>, rooms: &str) -> (Appli, Option<Action>) {
        let mut appli = Appli::new();
        appli.endroit = endroit;
        assert_eq!(appli.recevoir("session", PRET), None, "rien avant la liste");
        let action = appli.recevoir("rooms", rooms);
        (appli, action)
    }

    fn endroit(equipe: &str, canal: &str, ouvert: bool) -> Option<Endroit> {
        Some(Endroit { compte: "@agent:exemple.fr".into(), equipe: equipe.into(), canal: Some(canal.into()), ouvert })
    }

    fn ou(appli: &Appli) -> (Option<&str>, Option<&str>, Option<&str>) {
        let ouvert = appli.canal_ouvert.as_ref().map(|vue| vue.room_id.as_str());
        (appli.equipe.as_deref(), appli.canal.as_deref(), ouvert)
    }

    /// Ce que le fichier contient quand on quitte.
    fn quitter(mut appli: Appli) -> Option<Endroit> {
        appli.noter_l_endroit(Instant::now(), true);
        appli.endroit
    }

    #[test]
    fn rouvre_l_equipe_et_le_canal() {
        let rooms = liste(&tous(), &[]);
        let (mut appli, action) = lancer(None, &rooms);
        assert_eq!((ou(&appli), action), ((Some("!a"), Some("!general"), None), None));
        appli.changer_d_equipe(1);
        appli.montrer("!projet".into());
        appli.ouvrir_canal();
        let garde = quitter(appli);
        assert_eq!(garde, endroit("!b", "!projet", true));

        let (appli, action) = lancer(garde.clone(), &rooms);
        assert_eq!(ou(&appli), (Some("!b"), Some("!projet"), Some("!projet")));
        assert_eq!(appli.zone, Zone::Canal);
        assert_eq!(action, Some(Action::Ouvrir { room_id: "!projet".into(), thread_root: None, fermer: vec![] }));
        assert_eq!(quitter(appli), garde, "et encore au lancement d'après");
    }

    /// Revenu à la liste avant de quitter : le curseur y retourne, rien ne s'ouvre.
    /// Une conversation directe reste dans l'équipe où l'on était.
    #[test]
    fn le_curseur_de_la_liste() {
        for id in ["!projet", "!direct"] {
            let (appli, action) = lancer(endroit("!b", id, false), &liste(&tous(), &[]));
            assert_eq!((ou(&appli), action), ((Some("!b"), Some(id), None), None));
            assert_eq!(quitter(appli), endroit("!b", id, false));
        }
    }

    #[test]
    fn canal_disparu_ou_invitation() {
        let mut invite = canal("!projet", "!b");
        invite["invited"] = true.into();
        for channels in [vec![canal("!general", "!a"), canal("!accueil", "!b")], vec![canal("!accueil", "!b"), invite]]
        {
            let (appli, action) = lancer(endroit("!b", "!projet", true), &liste(&channels, &[]));
            assert_eq!((appli.zone, action), (Zone::Liste, None));
            assert_eq!((appli.equipe.as_deref(), appli.canal_ouvert.is_none()), (Some("!b"), true));
            assert!(appli.invitation.is_none());
        }
        // L'équipe quittée aussi : la première, comme aujourd'hui.
        let (appli, _) = lancer(endroit("!quittee", "!parti", true), &liste(&tous(), &[]));
        assert_eq!(ou(&appli), (Some("!a"), Some("!general"), None));
    }

    #[test]
    fn canal_remplace() {
        let ancien =
            json!({ "id": "!projet", "teamIds": ["!b"], "name": "projet", "kind": "team", "replacedBy": "!v2" });
        let rooms = liste(&[canal("!general", "!a"), canal("!v2", "!b")], &[ancien]);
        let (appli, _) = lancer(endroit("!b", "!projet", true), &rooms);
        assert_eq!(ou(&appli), (Some("!b"), Some("!v2"), Some("!v2")));
    }

    #[test]
    fn un_autre_compte() {
        let autre = endroit("!b", "!projet", true).map(|e| Endroit { compte: "@autre:exemple.fr".into(), ..e });
        let (appli, action) = lancer(autre, &liste(&tous(), &[]));
        assert_eq!((ou(&appli), action), ((Some("!a"), Some("!general"), None), None));
        assert_eq!(quitter(appli), endroit("!a", "!general", false));
    }

    /// La déconnexion efface l'endroit et la liste ; une session seulement
    /// illisible les garde.
    #[test]
    fn deconnexion() {
        let (mut appli, _) = lancer(endroit("!b", "!projet", true), &liste(&tous(), &[]));
        appli.noter_l_endroit(Instant::now(), true);
        appli.recevoir("session", r#"{"kind":"loggedOut","error":"trousseau","kept":true}"#);
        appli.noter_l_endroit(Instant::now(), true);
        assert_eq!(appli.endroit, endroit("!b", "!projet", true));

        appli.recevoir("session", PARTI);
        appli.noter_l_endroit(Instant::now(), true);
        assert_eq!((&appli.endroit, ou(&appli)), (&None, (None, None, None)));
        // Le compte suivant n'écrit rien avant sa propre liste.
        appli.recevoir("session", PRET);
        assert_eq!(quitter(appli), None);
    }

    /// Arrêtée juste après l'ouverture, la TUI ne recommence pas avec ce canal.
    #[test]
    fn oublie_le_temps_de_rouvrir() {
        let (mut appli, _) = lancer(endroit("!b", "!projet", true), &liste(&tous(), &[]));
        appli.noter_l_endroit(Instant::now(), false);
        assert_eq!(appli.endroit, None);
        // La boucle s'y réveille seule, et une seule fois.
        let echeance = appli.echeance_de_l_endroit().expect("une échéance");
        appli.noter_l_endroit(echeance, false);
        assert_eq!(appli.endroit, endroit("!b", "!projet", true));
        assert_eq!(appli.echeance_de_l_endroit(), None);
    }

    /// La session perdue avant l'échéance ne laisse pas la boucle tourner à vide.
    /// Rien de rouvert : aucune échéance.
    #[test]
    fn echeance_sans_session() {
        let rooms = liste(&tous(), &[]);
        let (mut appli, _) = lancer(endroit("!b", "!projet", true), &rooms);
        let echeance = appli.echeance_de_l_endroit().expect("une échéance");
        appli.recevoir("session", r#"{"kind":"loggedOut","error":"trousseau","kept":true}"#);
        appli.noter_l_endroit(echeance, false);
        assert_eq!(appli.echeance_de_l_endroit(), None);

        for garde in [None, endroit("!b", "!projet", false)] {
            assert_eq!(lancer(garde, &rooms).0.echeance_de_l_endroit(), None);
        }
    }

    /// Une touche avant la liste : l'agent a la main, rien ne s'ouvre sous ses
    /// doigts. Quitter avant la liste garde l'endroit.
    #[test]
    fn une_touche_avant_la_liste() {
        let mut appli = Appli::new();
        appli.endroit = endroit("!b", "!projet", true);
        appli.recevoir("session", PRET);
        appli.touche(KeyEvent::new(KeyCode::Char('?'), KeyModifiers::NONE));
        appli.noter_l_endroit(Instant::now(), true);
        assert_eq!(appli.endroit, endroit("!b", "!projet", true));
        assert_eq!(appli.recevoir("rooms", &liste(&tous(), &[])), None);
        assert_eq!(appli.canal_ouvert, None);
    }

    #[test]
    fn le_fichier() {
        let dossier = std::env::temp_dir().join(format!("alpaga-endroit-{}", std::process::id()));
        std::fs::create_dir_all(&dossier).unwrap();
        garder(&dossier, None);
        assert_eq!(lire(&dossier), None);
        garder(&dossier, endroit("!b", "!projet", true).as_ref());
        assert_eq!(lire(&dossier), endroit("!b", "!projet", true));
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let droits = std::fs::metadata(dossier.join(FICHIER)).unwrap().permissions().mode();
            assert_eq!(droits & 0o777, 0o600);
        }
        for illisible in ["{", "null", "3", r#"{"canal":4}"#] {
            std::fs::write(dossier.join(FICHIER), illisible).unwrap();
            assert_eq!(lire(&dossier), None, "{illisible}");
        }
        garder(&dossier, None);
        assert!(!dossier.join(FICHIER).exists());
        std::fs::remove_dir_all(&dossier).unwrap();
    }
}
