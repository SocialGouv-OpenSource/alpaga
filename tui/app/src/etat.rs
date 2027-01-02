//! L'état de l'écran : ce que le moteur a dit (ses événements JSON) et ce que
//! l'utilisateur fait au clavier. Une touche donne au plus une [`Action`],
//! que [`executer`] confie au moteur.
//!
//! Le moteur n'envoie que du JSON (`src-tauri/src/model.rs`, en camelCase). La
//! TUI en lit ce dont elle a besoin, dans ses propres structures : un champ
//! ajouté au modèle ne la gêne pas. Les essais sérialisent le vrai modèle pour
//! vérifier qu'elle le lit toujours.

use std::{
    cell::Cell,
    collections::HashMap,
    path::PathBuf,
    sync::Arc,
    time::{Duration, Instant},
};

use alpaga_moteur::{
    MatrixService,
    matrix::URL_SCHEME,
    model::{Members, NotifyMode},
};
use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use serde::{Deserialize, Serialize};
use tokio::sync::mpsc::UnboundedSender;
use url::Url;

use crate::{
    adresses::Adresses,
    alertes::{Alertes, MOTS},
    brouillons::garder_brouillon,
    canaux::{AUTRES, Canal, Place, Salons, Tenu, plier},
    citations::{self, Citee},
    citer::{Cite, ReponseCitee},
    copier::Copie,
    creer::{self, NouveauCanal},
    depart::Depart,
    endroit::{Endroit, Reprise},
    envois,
    epingles::{self, EpinglesConnus, VueEpingles},
    fichiers,
    gardes::{self, Garde, Gardes, Rappel},
    hote::{self, Evenement},
    inviter::{self, Inviter},
    membres::{self, Membres},
    mentionner::{Mentionnables, Proposition},
    messages::{Message, Timeline},
    ouverture::{Suite, enregistrer_et_ouvrir},
    page::{Attente, Haut},
    panne::{self, Panne},
    partages::{self, Connus, Partages},
    rapports::{self, RAPPORTS, Rapports},
    reactions::{ChoixDeReaction, telle_que_posee},
    saisie::Signal,
    serveurs::SERVEURS,
    sondages::{self, Cloture, Commande, Creation, Vote},
    suivant::Tour,
    tardifs::{TARDIF, Tardifs},
    transferer::{Depuis, Destination, Transfert},
    trouve::Vise,
    version::VERSION,
};

/// Les fils où l'on participe : l'événement du moteur, et la réponse à
/// [`Action::Fils`] sous le même nom (#930).
pub const FILS: &str = "participated-threads";

/// Les messages qui vous mentionnent : l'événement du moteur (la liste), et la
/// réponse à [`Action::Mentions`] sous le même nom (#931).
pub const MENTIONS: &str = "recent-mentions";

/// L'événement de la TUI qui porte un refus du moteur, à dire à l'écran (#932).
pub const AVIS: &str = "tui:avis";

/// L'événement de la TUI qui porte le brouillon gardé d'un canal ou d'un fil
/// qu'on ouvre (#940).
pub const BROUILLON: &str = "tui:brouillon";

/// Les événements de la TUI pour rejoindre un canal (#936) : les canaux d'une
/// équipe, puis le canal rejoint.
pub const PARCOURS: &str = "tui:parcours";
pub const REJOINT: &str = "tui:rejoint";

/// Une nouvelle à dire en bas de l'écran (un texte simple) : fichier
/// enregistré, fichier envoyé (#937).
pub const INFO: &str = "tui:info";

/// Une photo ou une vidéo que le moteur n'a pas pu nettoyer de sa position :
/// rien n'est parti, la TUI demande (#937, #450).
pub const POSITION: &str = "tui:position";

/// L'avancée d'un envoi, donnée par le moteur.
const AVANCEE: &str = "upload-progress";

/// Le texte qui se tape se garde au plus tard après ce temps.
const GARDER_LA_SAISIE: Duration = Duration::from_secs(2);

/// L'événement de la TUI qui porte les réponses du moteur pour une
/// conversation directe (#934) : personnes trouvées, conversation existante
/// ou créée, erreur.
pub const DIRECT: &str = "tui:direct";

/// L'événement de la TUI elle-même qui porte les résultats d'une recherche.
pub const RESULTATS: &str = "tui:recherche";

/// Les réactions rapides, touches 1 à 6 : celles du bureau
/// (`DEFAULT_REACTIONS`, `src/lib/reactions.ts`).
pub const REACTIONS: [&str; 6] = ["👍", "❤️", "😂", "🎉", "👀", "✅"];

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

impl Session {
    /// Le compte ouvert.
    pub(crate) fn compte(&self) -> Option<&str> {
        match self {
            Session::Ready { user_id, .. } => Some(user_id),
            _ => None,
        }
    }
}

/// Étape de la vérification de cette session depuis un autre appareil, comme
/// le moteur l'envoie (`VerificationUpdate`, événement `verification`).
#[derive(Clone, Debug, Deserialize, PartialEq)]
#[serde(tag = "stage", rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum Verification {
    Requested,
    Accepted,
    Emojis { emojis: Vec<Emoji> },
    Confirmed,
    Done,
    Cancelled { reason: String },
}

#[derive(Clone, Debug, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Emoji {
    pub index: u8,
    pub symbol: String,
    #[serde(default)]
    pub description: String,
}

/// La clé de récupération tapée par l'utilisateur. Jamais écrite : ni à
/// l'écran (des points), ni dans le journal (`Debug` la cache).
#[derive(Clone, Default, PartialEq)]
pub struct Cle(pub String);

impl std::fmt::Debug for Cle {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Cle(…)")
    }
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
    /// Ouvre un canal (`thread_root` absent) ou un fil, après avoir fermé
    /// ceux qui ne sont plus affichés.
    Ouvrir {
        room_id: String,
        thread_root: Option<String>,
        fermer: Vec<(String, Option<String>)>,
    },
    Fermer {
        room_id: String,
        thread_root: Option<String>,
    },
    /// Charge des messages plus anciens.
    Remonter {
        room_id: String,
        thread_root: Option<String>,
    },
    /// Ouvre le canal autour d'un message (#1215).
    Viser {
        room_id: String,
        event_id: String,
    },
    /// Ouvre ce lien d'un message dans le navigateur (#1765).
    OuvrirLeLien(Url),
    /// Canal ouvert autour d'un message : charge les suivants.
    Avancer {
        room_id: String,
    },
    /// Le canal revient à ses derniers messages ; puis `puis`.
    AuDirect {
        room_id: String,
        puis: Vec<Action>,
    },
    Envoyer {
        room_id: String,
        thread_root: Option<String>,
        texte: String,
        /// Les personnes que le texte mentionne (#1118).
        citees: Vec<Citee>,
    },
    /// Répond en citant un message (#1216).
    Repondre(ReponseCitee),
    /// Transfère un message vers un autre canal (#1404).
    Transferer {
        depuis: Depuis,
        vers: Destination,
    },
    /// Ajoute ou retire sa réaction sur un message (#929).
    Reagir {
        room_id: String,
        thread_root: Option<String>,
        event_id: String,
        cle: String,
    },
    /// Remplace le texte d'un de ses messages (#932).
    Modifier {
        edition: Edition,
        texte: String,
    },
    /// Supprime un de ses messages, pour tout le monde (#932).
    Supprimer(Suppression),
    /// Renvoie un message refusé par le serveur (#1997).
    Renvoyer {
        room_id: String,
        thread_root: Option<String>,
        id: String,
    },
    /// Garde le brouillon d'un canal ou d'un fil ; vide, l'efface (#940).
    GarderBrouillon(Brouillon),
    /// Marque un canal comme non lu, ou comme lu (#942).
    Marquer {
        room_id: String,
        non_lu: bool,
    },
    /// Enregistre la pièce jointe d'un message dans Téléchargements (#937).
    Enregistrer(String),
    /// L'enregistre, puis l'ouvre dans l'application du système (#1890).
    OuvrirLeFichier(String),
    /// Envoie un fichier dans un canal ou un fil (#937).
    Joindre(Envoi),
    /// Lit les canaux d'une équipe (#936).
    Parcourir(String),
    /// Rejoint un canal, ou accepte son invitation (#936).
    Rejoindre {
        room_id: String,
        via: Vec<String>,
    },
    /// Refuse l'invitation à un canal (#936).
    Refuser(String),
    /// Quitte un canal où l'on est entré (#1119).
    Quitter {
        room_id: String,
        nom: String,
    },
    /// `/me` : une action à la troisième personne (#948).
    EnvoyerUneAction {
        room_id: String,
        thread_root: Option<String>,
        texte: String,
    },
    /// Vote à un sondage, ou change son vote (#948).
    Voter(Vote),
    /// Envoie un nouveau sondage (#1075).
    CreerUnSondage(Creation),
    /// Crée un canal (#1808).
    CreerUnCanal(creer::Demande),
    /// Clôt son sondage, définitivement (#1075).
    Clore(Cloture),
    /// Dit aux autres qu'on écrit dans ce canal, ou qu'on n'écrit plus (#1076).
    SignalerLaSaisie {
        room_id: String,
        ecrit: bool,
    },
    /// Lit les membres d'un canal (#947).
    LireLesMembres(String),
    /// Lit sur l'appareil les personnes connues (#1625) : celles des
    /// conversations privées, et les membres des canaux de l'équipe.
    LireLesConnues {
        directs: Vec<String>,
        equipe: Vec<String>,
    },
    /// Cherche dans l'annuaire quelqu'un à inviter.
    ChercherAInviter(String),
    Inviter {
        room_id: String,
        personne: Personne,
    },
    /// Les fichiers d'un canal (#1587) ; `plus_loin` remonte l'historique d'une page.
    LireLesFichiers {
        room_id: String,
        plus_loin: bool,
    },
    /// Épingle un message au canal, ou l'en retire (#1602).
    Epingler {
        room_id: String,
        event_id: String,
        epingle: bool,
    },
    /// Demande à l'antivirus son verdict sur ces fichiers.
    Analyser(Vec<String>),
    /// Lit les messages enregistrés et les rappels (#944).
    LireLesGardes,
    Garder(Garde),
    NePlusGarder(String),
    Rappeler(Garde),
    OublierLeRappel(String),
    /// L'état des rapports d'erreur, puis le choix de l'agent (#1697).
    LireLesRapports,
    EnvoyerLesRapports(bool),
    /// Lit les mots-clés du compte (#933).
    LireLesMots,
    AjouterUnMot(String),
    RetirerUnMot(String),
    /// Ce qui notifie dans un canal (#933) ; sans mode, le réglage par défaut.
    Notifier {
        room_id: String,
        mode: Option<NotifyMode>,
    },
    /// Range un canal (#942) : `fav`, `low`, ou `none` pour le remettre dans
    /// Canaux ou Messages directs.
    Ranger {
        room_id: String,
        place: &'static str,
    },
    /// Le canal ou le fil affiché est lu jusqu'au dernier message.
    Lu {
        room_id: String,
        thread_root: Option<String>,
    },
    /// Déverrouille la session avec la clé de récupération.
    Recuperer(Cle),
    /// Vérifie la session depuis un autre appareil.
    Verifier,
    ConfirmerEmojis,
    EmojisDifferents,
    AnnulerVerification,
    /// Cherche dans l'index de l'appareil, dans tous les salons (#679).
    /// Dans un canal, ou partout.
    Rechercher {
        texte: String,
        room_id: Option<String>,
    },
    /// Plusieurs actions de suite : un canal, puis un fil.
    Suite(Vec<Action>),
    /// Les fils où l'on participe (#930).
    Fils,
    /// Les messages qui vous mentionnent (#931).
    Mentions,
    /// Cherche des personnes dans l'annuaire, pour une conversation directe (#934).
    ChercherPersonnes(String),
    /// La conversation directe avec cette personne, si elle existe.
    TrouverDirect(String),
    /// Le premier message à une personne : la conversation se crée avec lui.
    DemarrerDirect {
        user_id: String,
        texte: String,
    },
}

/// Le message que la saisie modifie (#932).
#[derive(Clone, Debug, Default, Deserialize, PartialEq, Serialize)]
pub struct Edition {
    pub room_id: String,
    pub thread_root: Option<String>,
    pub event_id: String,
    /// Le texte de départ : inchangé, rien ne part.
    pub origine: String,
    pub citees: Vec<Citee>,
    /// Une mention choisie depuis (#1118) : à enregistrer même si le texte est
    /// le même, celui d'un message parti sans mention.
    #[serde(default)]
    pub mention_ajoutee: bool,
}

/// Un fichier à envoyer (#937).
#[derive(Clone, Debug, Default, Deserialize, PartialEq, Serialize)]
pub struct Envoi {
    pub room_id: String,
    pub thread_root: Option<String>,
    pub chemin: PathBuf,
    /// L'envoyer même si le moteur n'a pas pu en retirer la position.
    pub malgre_la_position: bool,
}

impl Envoi {
    pub fn nom(&self) -> String {
        self.chemin.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default()
    }
}

/// « Joindre un fichier » (Ctrl+F, #937) : le chemin tapé, collé ou glissé.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Jointe {
    pub texte: String,
    pub erreur: Option<String>,
}

#[derive(Deserialize)]
struct Avancee {
    /// Le nom du fichier, que la TUI donne pour identifiant.
    id: String,
    percent: u8,
}

/// Les canaux d'une équipe, ouverts par « p » (#936).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Parcours {
    pub equipe: String,
    pub nom: String,
    /// Le texte tapé, qui filtre les canaux par leur nom.
    pub texte: String,
    /// Absents tant que le moteur n'a pas répondu.
    pub canaux: Option<Vec<CanalDEquipe>>,
    pub choisi: usize,
    pub erreur: bool,
}

/// Un canal d'une équipe, comme le moteur le rend (`BrowseItem`).
#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct CanalDEquipe {
    pub id: String,
    pub name: String,
    pub topic: String,
    pub member_count: u64,
    pub joined: bool,
    /// `team`, `invite` (sur invitation) ou `space`.
    pub kind: String,
    pub via: Vec<String>,
}

impl CanalDEquipe {
    /// Ouvert aux membres de l'équipe : on y entre sans invitation.
    pub fn ouvert(&self) -> bool {
        self.kind == "team"
    }
}

#[derive(Deserialize)]
struct ParcoursRecu {
    equipe: String,
    /// `null` : le moteur n'a pas pu les lire.
    canaux: Option<Vec<CanalDEquipe>>,
}

/// L'invitation affichée : le canal (#936), ou l'équipe (#1080).
#[derive(Clone, Debug, PartialEq)]
pub struct Invitation {
    pub room_id: String,
    pub nom: String,
    /// Une équipe : qui invite, si on le sait, et son sujet.
    pub equipe: Option<(Option<String>, String)>,
}

/// Le canal qu'on vient de demander à rejoindre : il s'ouvre une fois entré,
/// quand la liste des salons le montre (#936).
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Attendu {
    pub(crate) room_id: String,
    pub(crate) entre: bool,
    /// Demandé depuis ce canal ouvert, que celui-ci remplace (#1150).
    pub(crate) depuis: Option<String>,
    /// Créé dans cette équipe : il s'ouvre une fois qu'il y est rangé (#1808).
    pub(crate) dans: Option<String>,
}

/// Le brouillon d'un canal, ou d'un de ses fils (#940).
#[derive(Clone, Debug, Default, Deserialize, PartialEq, Serialize)]
pub struct Brouillon {
    pub room_id: String,
    pub thread_root: Option<String>,
    pub texte: String,
    /// Les personnes que le texte mentionne (#1118).
    pub citees: Vec<Citee>,
}

/// Une zone de saisie : un canal, ou un de ses fils.
pub(crate) type Lieu = (String, Option<String>);

/// Le message à supprimer, tant que la confirmation est affichée (#932).
#[derive(Clone, Debug, PartialEq)]
pub struct Suppression {
    pub room_id: String,
    pub thread_root: Option<String>,
    /// Celui du message ; jamais parti, celui de sa ligne.
    pub event_id: String,
    pub corps: String,
    /// Refusé par le serveur, il se retire de cet appareil (#1997).
    pub jamais_parti: bool,
}

/// Un refus du moteur ([`AVIS`]). Une modification refusée revient avec son
/// texte, pour réessayer.
#[derive(Default, Deserialize, Serialize)]
#[serde(default)]
pub(crate) struct Refus {
    pub avis: String,
    pub edition: Option<Edition>,
    pub texte: String,
    /// Une réponse citée qui n'est pas partie (#1216).
    pub reponse: Option<ReponseCitee>,
    /// Un message qui n'est pas parti (#1627).
    pub message: Option<Brouillon>,
    /// Le compte qui l'a écrit : son texte ne revient pas chez un autre.
    pub auteur: Option<String>,
}

/// Une nouvelle conversation directe (#934), comme « Nouveau message » du
/// bureau : chercher une personne, puis ouvrir la conversation qui existe, ou
/// écrire le premier message, qui la crée.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Direct {
    pub texte: String,
    /// Le texte de la dernière recherche finie.
    pub cherche: Option<String>,
    pub personnes: Vec<Personne>,
    pub choisi: usize,
    /// Une demande au moteur est en cours.
    pub en_cours: bool,
    /// La personne choisie, sans conversation avec elle : le premier message s'écrit.
    pub a: Option<Personne>,
    pub message: String,
    pub erreur: Option<String>,
}

/// Une personne de l'annuaire, comme le moteur la rend (`Person`).
#[derive(Clone, Debug, Default, Deserialize, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Personne {
    /// Absent pour une adresse e-mail sans compte Tchap.
    pub user_id: Option<String>,
    pub name: String,
    pub external: bool,
    /// L'adresse cherchée, si la recherche en était une.
    pub email: Option<String>,
}

/// Une réponse du moteur pour [`Direct`], renvoyée par [`executer`].
#[derive(Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
struct ReponseDirect {
    texte: Option<String>,
    personnes: Option<Vec<Personne>>,
    user_id: Option<String>,
    room_id: Option<String>,
    erreur: Option<String>,
}

/// La vue « Mentions » (#931), comme le moteur la tient : les plus récentes
/// d'abord.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ListeMentions {
    pub mentions: Vec<Resultat>,
    pub choisi: usize,
    /// Une première liste est arrivée.
    pub recue: bool,
    pub erreur: bool,
}

/// « Aller à » (Ctrl+K, #950) : le nom tapé et le canal choisi parmi ceux
/// qu'il désigne, dans toutes les équipes.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Aller {
    pub texte: String,
    pub choisi: usize,
}

impl Aller {
    /// Le nom se tape, ↑ ↓ choisissent parmi les `nombre` canaux affichés.
    pub(crate) fn touche(&mut self, cle: KeyEvent, ctrl: bool, nombre: usize) {
        match cle.code {
            KeyCode::Up => self.choisi = self.choisi.saturating_sub(1),
            KeyCode::Down if self.choisi + 1 < nombre => self.choisi += 1,
            KeyCode::Backspace => {
                self.texte.pop();
                self.choisi = 0;
            }
            KeyCode::Char(c) if !ctrl => {
                self.texte.push(c);
                self.choisi = 0;
            }
            _ => {}
        }
    }
}

/// La vue « Fils » : les fils où l'on participe, non lus d'abord (#930).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ListeFils {
    pub fils: Vec<FilSuivi>,
    /// Le fil choisi au clavier, parmi ceux de l'équipe ouverte (#1650).
    pub choisi: usize,
    /// Le moteur parcourt encore les salons : la liste peut s'allonger.
    pub en_cours: bool,
    /// Une première liste est arrivée.
    pub recue: bool,
}

/// Un fil où l'on participe, comme le moteur le rend (`ParticipatedThread`).
#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct FilSuivi {
    pub room_id: String,
    pub root: Message,
    pub unread: bool,
}

#[derive(Default, Deserialize)]
#[serde(default)]
struct FilsRecus {
    items: Vec<FilSuivi>,
    loading: bool,
}

/// La recherche dans tout l'historique : le texte tapé, puis les résultats du
/// moteur, les plus récents d'abord.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Recherche {
    pub texte: String,
    /// Le texte de la dernière recherche finie ; absent avant la première.
    pub cherche: Option<String>,
    pub resultats: Vec<Resultat>,
    /// Le résultat choisi au clavier.
    pub choisi: usize,
    /// Le texte demandé au moteur, jusqu'à sa réponse.
    pub en_cours: Option<String>,
    pub erreur: bool,
    /// D'autres messages répondent, plus anciens que ceux-ci.
    pub partiel: bool,
    /// Le canal d'où la recherche est ouverte ; aucun depuis la liste (#1887).
    pub canal: Option<String>,
    /// Élargie à tous les canaux, par Tab.
    pub partout: bool,
}

impl Recherche {
    /// Le seul canal où chercher, ou partout.
    pub fn portee(&self) -> Option<&str> {
        self.canal.as_deref().filter(|_| !self.partout)
    }

    fn lancer(&mut self) -> Option<Action> {
        let texte = self.texte.trim().to_owned();
        if texte.is_empty() {
            return None;
        }
        self.en_cours = Some(texte.clone());
        Some(Action::Rechercher { texte, room_id: self.portee().map(str::to_owned) })
    }

    /// Tab : la même recherche, dans ce canal ou partout.
    fn changer_de_portee(&mut self) -> Option<Action> {
        self.canal.as_ref()?;
        *self = Self {
            texte: std::mem::take(&mut self.texte),
            canal: self.canal.take(),
            partout: !self.partout,
            ..Default::default()
        };
        self.lancer()
    }
}

/// Un message trouvé, comme le moteur le rend (`SavedMessage`, en camelCase).
#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct Resultat {
    /// L'identifiant du message ; absent pour ouvrir le canal ou le fil seul.
    #[serde(rename = "key")]
    pub event_id: Option<String>,
    pub room_id: String,
    pub thread_root: Option<String>,
    pub sender_name: String,
    pub body: String,
    pub ts: u64,
}

/// La réponse du moteur, renvoyée à l'écran par [`executer`].
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Reponse {
    texte: String,
    room_id: Option<String>,
    #[serde(default)]
    partiel: bool,
    #[serde(default)]
    resultats: Vec<Resultat>,
    #[serde(default)]
    erreur: bool,
}

/// Où vont les touches, session ouverte.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Zone {
    /// La liste des canaux.
    #[default]
    Liste,
    /// Le canal ouvert et sa zone de saisie.
    Canal,
    /// Le fil ouvert et sa zone de saisie.
    Fil,
}

/// Un canal ou un fil ouvert.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Vue {
    pub room_id: String,
    pub thread_root: Option<String>,
    pub timeline: Timeline,
    /// Message choisi au clavier (son identifiant), pour ouvrir son fil.
    pub choisi: Option<String>,
    /// Dernier message marqué lu.
    dernier_lu: Option<String>,
    /// Le message à choisir dès qu'il est chargé (#1215).
    pub(crate) vise: Option<Vise>,
    /// Le haut de l'écran, quand on lit par pages (#1236).
    pub(crate) page: Option<Haut>,
    pub(crate) attente: Option<Attente>,
    /// Les colonnes et les lignes des messages, au dernier dessin.
    pub(crate) taille: Cell<(usize, usize)>,
}

impl Vue {
    pub(crate) fn new(room_id: String, thread_root: Option<String>) -> Self {
        Self { room_id, thread_root, ..Default::default() }
    }

    /// Marque lus les messages affichés, s'il en est arrivé depuis la dernière
    /// fois. Lire d'anciens messages ne lit pas les derniers (#1215).
    fn lire(&mut self) -> Option<Action> {
        let dernier = self.timeline.items.iter().rev().find_map(|m| m.event_id.clone());
        let au_bout = self.timeline.focus.as_ref().is_none_or(|f| f.at_end);
        if !au_bout || dernier.is_none() || dernier == self.dernier_lu {
            return None;
        }
        self.dernier_lu = dernier;
        Some(Action::Lu { room_id: self.room_id.clone(), thread_root: self.thread_root.clone() })
    }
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
    pub zone: Zone,
    pub canal_ouvert: Option<Vue>,
    pub fil_ouvert: Option<Vue>,
    /// Le dernier canal ouvert garde sa place dans la liste (#857, #928).
    pub tenu: Option<Tenu>,
    /// Le tour des canaux non lus, et le canal d'avant (#1885).
    pub(crate) tour: Tour,
    /// Le message en cours d'écriture.
    pub brouillon: String,
    /// Ce qui reste derrière le curseur, en octets (#1763) : voir `curseur.rs`.
    pub(crate) derriere: usize,
    /// Les colonnes de la saisie, au dernier dessin.
    pub(crate) largeur_de_saisie: Cell<usize>,
    /// Les personnes que le message en cours mentionne (#1118).
    pub citees: Vec<Citee>,
    /// La mention qui se tape, et les membres du canal (#1118).
    pub proposition: Option<Proposition>,
    pub(crate) mentionnables: Option<Mentionnables>,
    /// Les brouillons des autres zones de saisie, tels que le moteur les garde
    /// (#940) ; vide pour un brouillon effacé.
    pub(crate) brouillons: HashMap<Lieu, Brouillon>,
    /// Quand garder le texte affiché.
    a_garder: Option<Instant>,
    /// Le message auquel répond chaque zone de saisie (#1216).
    pub(crate) cites: HashMap<Lieu, Cite>,
    /// La saisie modifie ce message au lieu d'en écrire un nouveau (#932).
    pub edition: Option<Edition>,
    /// « Supprimer ce message ? » est affiché (#932).
    pub suppression: Option<Suppression>,
    /// « Joindre un fichier », ouvert par Ctrl+F (#937).
    pub jointe: Option<Jointe>,
    /// « Envoyer avec sa position ? » est affiché (#937).
    pub position: Option<Envoi>,
    /// Une nouvelle, à la place de la ligne d'aide jusqu'à la touche suivante.
    pub info: Option<String>,
    /// Les canaux d'une équipe, ouverts par « p » (#936).
    pub parcours: Option<Parcours>,
    /// « Rejoindre ce canal ? », sur une invitation (#936).
    pub invitation: Option<Invitation>,
    /// « Quitter ce canal ? » (#1119).
    pub depart: Option<Depart>,
    pub(crate) attendu: Option<Attendu>,
    /// « Voter », sur un sondage choisi (#948).
    pub vote: Option<Vote>,
    /// Le choix d'un lien à ouvrir, et ce qui part au presse-papiers (#1765).
    pub(crate) adresses: Option<Adresses>,
    pub copie: Option<Copie>,
    /// « Créer un sondage », ouvert par Ctrl+P (#1075).
    pub creation: Option<Creation>,
    /// « Nouveau canal », ouvert par « N » (#1808).
    pub nouveau_canal: Option<NouveauCanal>,
    /// Combien se sont ouvertes : le numéro de la dernière.
    pub(crate) fenetres_de_canal: u64,
    /// Un serveur Matrix hors Tchap (#1179).
    pub(crate) autre_serveur: bool,
    /// « Clore ce sondage ? » (#1075).
    pub cloture: Option<Cloture>,
    /// Signaler aux autres qu'on écrit : coupé par défaut (#1076).
    pub signal: Signal,
    /// La synchronisation coupée, ou qui reprend (#1764).
    pub panne: Panne,
    /// Les membres d'un canal, ouverts par « l » ou Ctrl+L (#947).
    pub membres: Option<Membres>,
    /// Inviter dans un canal : « i », ou Tab parmi les membres (#1625).
    pub inviter: Option<Inviter>,
    /// Les fichiers d'un canal, ouverts par « o » ou Ctrl+O (#1587).
    pub partages: Option<Partages>,
    pub(crate) fichiers_connus: Connus,
    /// Les messages épinglés, ouverts par Ctrl+E (#1602).
    pub vue_epingles: Option<VueEpingles>,
    pub(crate) epingles: EpinglesConnus,
    /// Le canal ouvert, et qui y écrit en ce moment (#947).
    pub(crate) ecrivent: (String, Vec<String>),
    /// Les messages qui attendent leur tour depuis assez longtemps pour le dire,
    /// comptés par conversation (#1627).
    pub(crate) envois: HashMap<Lieu, usize>,
    /// Les textes refusés déjà revenus en tête d'une saisie (#1627).
    pub(crate) revenus: HashMap<Lieu, String>,
    /// Les rappels et les messages enregistrés, ouverts par « g » (#944).
    pub gardes: Option<Gardes>,
    /// « Me le rappeler », sur un message choisi (#944).
    pub rappel: Option<Rappel>,
    /// Les rappels échus, à ouvrir par Ctrl+R (#944).
    pub echus: Vec<Garde>,
    /// La fenêtre « Notifications », ouverte par « a » (#933).
    pub alertes: Option<Alertes>,
    /// Les rapports d'erreur, et leur fenêtre, ouverte par « r » (#1697).
    pub rapports: Rapports,
    /// Le numéro d'une version plus récente que celle-ci (#1978).
    pub version_publiee: Option<String>,
    /// « Ne pas déranger » (#949) : une mention ne sonne pas.
    pub silence: bool,
    /// Le terminal a le focus ; faux tant qu'il ne l'a pas dit, tous ne le disent pas.
    pub au_premier_plan: bool,
    /// L'heure de la mention la plus récente déjà vue : au départ, celle du
    /// lancement. Les mentions d'avant se lisent dans la liste, sans sonner.
    derniere_mention: u64,
    pub(crate) sonner: bool,
    /// Ce que dit la notification du système, à la même occasion (#1888).
    pub a_notifier: Option<String>,
    /// Toutes les touches de la liste sont affichées, par « ? ».
    pub aide: bool,
    /// Un refus du moteur, à la place de la ligne d'aide jusqu'à la touche suivante.
    pub avis: Option<String>,
    pub verification: Option<Verification>,
    /// Session ouverte : la saisie de la clé de récupération est affichée
    /// (clés de l'historique manquantes).
    pub saisir_cle: bool,
    /// La clé de récupération en cours de saisie.
    pub cle: Cle,
    /// La recherche, ouverte par « / » depuis la liste des canaux.
    pub recherche: Option<Recherche>,
    /// La vue « Fils », ouverte par « f » depuis la liste des canaux.
    pub fils: Option<ListeFils>,
    /// « Aller à », ouvert par Ctrl+K.
    pub aller: Option<Aller>,
    /// « Transférer le message », ouvert par « t » (#1404).
    pub transfert: Option<Transfert>,
    /// « + » : le choix d'une réaction (#1889).
    pub reaction: Option<ChoixDeReaction>,
    /// Les refus arrivés après coup (#1949).
    pub tardifs: Tardifs,
    /// La vue « Mentions », ouverte par « m » depuis la liste des canaux.
    pub mentions: Option<ListeMentions>,
    /// Une nouvelle conversation directe, ouverte par « n ».
    pub direct: Option<Direct>,
    pub quitter: bool,
    /// Où l'on en est, à garder pour le prochain lancement (#1767).
    pub endroit: Option<Endroit>,
    pub(crate) reprise: Reprise,
}

impl Default for Appli {
    fn default() -> Self {
        Self::new()
    }
}

impl Parcours {
    /// Les canaux dont le nom contient le texte tapé, sans casse ni accents.
    pub fn visibles(&self) -> Vec<&CanalDEquipe> {
        let texte = plier(self.texte.trim());
        self.canaux.iter().flatten().filter(|c| plier(&c.name).contains(&texte)).collect()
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
            zone: Zone::Liste,
            canal_ouvert: None,
            tenu: None,
            tour: Tour::default(),
            fil_ouvert: None,
            brouillon: String::new(),
            derriere: 0,
            largeur_de_saisie: Cell::new(usize::MAX),
            citees: Vec::new(),
            proposition: None,
            mentionnables: None,
            brouillons: HashMap::new(),
            a_garder: None,
            cites: HashMap::new(),
            edition: None,
            suppression: None,
            jointe: None,
            position: None,
            info: None,
            parcours: None,
            invitation: None,
            depart: None,
            attendu: None,
            alertes: None,
            rapports: Rapports::default(),
            version_publiee: None,
            vote: None,
            adresses: None,
            copie: None,
            creation: None,
            nouveau_canal: None,
            fenetres_de_canal: 0,
            autre_serveur: false,
            cloture: None,
            signal: Signal::default(),
            panne: Panne::default(),
            membres: None,
            partages: None,
            fichiers_connus: Connus::default(),
            vue_epingles: None,
            inviter: None,
            epingles: EpinglesConnus::default(),
            ecrivent: Default::default(),
            envois: HashMap::new(),
            revenus: HashMap::new(),
            gardes: None,
            rappel: None,
            echus: Vec::new(),
            silence: false,
            au_premier_plan: false,
            derniere_mention: u64::try_from(chrono::Utc::now().timestamp_millis()).unwrap_or_default(),
            sonner: false,
            a_notifier: None,
            aide: false,
            avis: None,
            verification: None,
            saisir_cle: false,
            cle: Cle::default(),
            recherche: None,
            fils: None,
            aller: None,
            transfert: None,
            reaction: None,
            tardifs: Tardifs::default(),
            mentions: None,
            direct: None,
            quitter: false,
            endroit: None,
            reprise: Reprise::default(),
        }
    }

    /// Un événement du moteur. De nouveaux messages dans ce qui est affiché le
    /// marquent lu.
    pub fn recevoir(&mut self, nom: &str, json: &str) -> Option<Action> {
        if nom == "timeline" {
            return match serde_json::from_str::<Timeline>(json) {
                Ok(timeline) => self.messages_recus(timeline),
                Err(e) => {
                    tracing::warn!("messages illisibles : {e}");
                    None
                }
            };
        }
        if nom == AVIS {
            return self.refus(json);
        }
        if nom == TARDIF {
            self.tardifs.recu(json, Instant::now());
            return None;
        }
        if nom == BROUILLON {
            self.brouillon_garde(json);
            return None;
        }
        if nom == DIRECT {
            // La réponse peut ouvrir une conversation.
            return self.suivre_la_saisie(|appli| appli.reponse_direct(json));
        }
        if nom == MENTIONS {
            let lues = serde_json::from_str::<Vec<Resultat>>(json);
            self.annoncer(lues.as_deref().unwrap_or_default());
            if let Some(liste) = self.mentions.as_mut() {
                match lues {
                    Ok(mentions) => {
                        liste.choisi = liste.choisi.min(mentions.len().saturating_sub(1));
                        liste.mentions = mentions;
                        liste.erreur = false;
                    }
                    Err(_) => liste.erreur = true,
                }
                liste.recue = true;
            }
            return None;
        }
        if nom == FILS {
            match serde_json::from_str::<FilsRecus>(json) {
                Ok(recus) => {
                    if let Some(liste) = self.fils.as_mut() {
                        let mut fils = recus.items;
                        // Non lus d'abord ; sinon l'ordre du moteur, le plus récent d'abord.
                        fils.sort_by_key(|f| !f.unread);
                        liste.fils = fils;
                        liste.en_cours = recus.loading;
                        liste.recue = true;
                    }
                }
                Err(e) => tracing::warn!("fils illisibles : {e}"),
            }
            return None;
        }
        if nom == RESULTATS {
            match serde_json::from_str::<Reponse>(json) {
                Ok(reponse) => {
                    // Celle d'une recherche refermée, ou élargie depuis, ne compte plus.
                    let attendue = |r: &&mut Recherche| {
                        r.en_cours.as_ref() == Some(&reponse.texte) && r.portee() == reponse.room_id.as_deref()
                    };
                    if let Some(recherche) = self.recherche.as_mut().filter(attendue) {
                        recherche.cherche = Some(reponse.texte);
                        recherche.partiel = reponse.partiel;
                        recherche.resultats = reponse.resultats;
                        recherche.erreur = reponse.erreur;
                        recherche.choisi = 0;
                        recherche.en_cours = None;
                    }
                }
                Err(e) => tracing::warn!("résultats illisibles : {e}"),
            }
            return None;
        }
        if nom == "verification" {
            match serde_json::from_str::<Verification>(json) {
                Ok(etape) => self.verification = Some(etape),
                Err(e) => tracing::warn!("vérification illisible : {e}"),
            }
        }
        if nom == "rooms" {
            match serde_json::from_str::<Salons>(json) {
                Ok(mut salons) => {
                    salons.ranger_les_equipes();
                    self.salons = salons;
                    self.recaler();
                    self.marquer_les_fils_non_lus();
                }
                Err(e) => tracing::warn!("liste des salons illisible : {e}"),
            }
            return self.suivre_la_saisie(|appli| appli.ouvrir_l_attendu().or_else(|| appli.reprendre()));
        }
        if nom == INFO {
            self.info = Some(json.to_owned());
            return None;
        }
        if nom == AVANCEE {
            if let Ok(Avancee { id, percent }) = serde_json::from_str(json) {
                self.info = Some(format!("Envoi de {id} : {percent} %"));
            }
            return None;
        }
        if nom == POSITION {
            self.info = None;
            self.position = serde_json::from_str(json).ok();
            return None;
        }
        if matches!(nom, gardes::ENREGISTRES | gardes::RAPPELS | gardes::ECHU) {
            self.gardes_recus(nom, json);
            return None;
        }
        if nom == sondages::CREE {
            self.sondage_cree(json);
            return None;
        }
        if nom == creer::CREE {
            return self.suivre_la_saisie(|appli| appli.canal_cree(json));
        }
        if nom == membres::MEMBRES {
            self.membres_recus(json);
            return None;
        }
        if nom == inviter::CONNUES {
            self.connues_recues(json);
            return None;
        }
        if nom == inviter::ANNUAIRE {
            self.annuaire_recu(json);
            return None;
        }
        if nom == inviter::INVITE {
            return self.invitation_recue(json);
        }
        if nom == epingles::EPINGLES {
            self.epingles_recus(json);
            return None;
        }
        if nom == epingles::EPINGLE {
            self.epingle_recue(json);
            return None;
        }
        if nom == partages::FICHIERS {
            return self.fichiers_recus(json);
        }
        if nom == partages::VERDICT {
            self.verdict_recu(json);
            return None;
        }
        if nom == envois::ATTENTE {
            self.attente_recue(json);
            return None;
        }
        if nom == membres::ECRIVENT {
            self.ecrivent_recus(json);
            return None;
        }
        if nom == VERSION {
            self.version_recue(json);
            return None;
        }
        if nom == RAPPORTS {
            self.rapports_recus(json);
            return None;
        }
        if nom == MOTS {
            self.mots_recus(json);
            return None;
        }
        if nom == PARCOURS {
            self.parcours_recu(json);
            return None;
        }
        if nom == REJOINT {
            if let Some(attendu) = self.attendu.as_mut().filter(|a| a.room_id == json) {
                attendu.entre = true;
            }
            return self.suivre_la_saisie(Self::ouvrir_l_attendu);
        }
        if nom == panne::STATUT {
            self.panne.statut(json, Instant::now());
            return None;
        }
        if nom == panne::REPRISE {
            self.panne.reprise(json, Instant::now());
            return None;
        }
        if nom == "session" {
            match serde_json::from_str::<Session>(json) {
                Ok(session) => {
                    self.autre_serveur =
                        serde_json::from_str(json).is_ok_and(|s: serde_json::Value| s["otherServer"] == true);
                    if matches!(session, Session::LoggedOut { .. } | Session::LoggingIn { .. }) {
                        self.panne = Panne::default();
                    }
                    if !matches!(session, Session::LoggingIn { .. }) {
                        self.saisie.clear();
                        self.erreur = None;
                    }
                    if matches!(session, Session::Ready { keys_missing: false, .. }) {
                        self.saisir_cle = false;
                        self.cle = Cle::default();
                    }
                    if !matches!(session, Session::Ready { .. } | Session::NeedsRecovery { .. }) {
                        self.verification = None;
                        self.saisir_cle = false;
                        self.cle = Cle::default();
                    }
                    if !matches!(session, Session::Ready { .. }) {
                        self.confirmer_deconnexion = false;
                        self.zone = Zone::Liste;
                        self.canal_ouvert = None;
                        self.fil_ouvert = None;
                        self.vider_la_saisie();
                        self.brouillons.clear();
                        self.cites.clear();
                        self.mentionnables = None;
                        self.suppression = None;
                        self.transfert = None;
                        self.reaction = None;
                        self.tardifs = Tardifs::default();
                        self.jointe = None;
                        self.position = None;
                        self.info = None;
                        self.parcours = None;
                        self.invitation = None;
                        self.depart = None;
                        self.attendu = None;
                        self.alertes = None;
                        self.rapports.ouverte = false;
                        self.vote = None;
                        self.adresses = None;
                        self.copie = None;
                        self.creation = None;
                        self.nouveau_canal = None;
                        self.cloture = None;
                        self.signal.fin();
                        self.membres = None;
                        self.inviter = None;
                        self.partages = None;
                        self.fichiers_connus = Connus::default();
                        self.vue_epingles = None;
                        self.epingles = EpinglesConnus::default();
                        self.ecrivent = Default::default();
                        self.envois.clear();
                        self.revenus.clear();
                        self.gardes = None;
                        self.rappel = None;
                        self.echus.clear();
                        self.aide = false;
                        self.avis = None;
                        self.tenu = None;
                        self.tour = Tour::default();
                        self.recherche = None;
                        self.fils = None;
                        self.aller = None;
                        self.mentions = None;
                        self.direct = None;
                        self.reprise = Reprise::default();
                    }
                    // La liste d'un compte ne sert pas au suivant (#1767).
                    if matches!(session, Session::LoggedOut { kept: false, .. }) {
                        self.salons = Salons::default();
                        self.equipe = None;
                        self.canal = None;
                    }
                    self.session = session;
                    return self.suivre_la_saisie(Self::reprendre);
                }
                Err(e) => tracing::warn!("état de session illisible : {e}"),
            }
        }
        None
    }

    fn messages_recus(&mut self, timeline: Timeline) -> Option<Action> {
        // Les fichiers et les épinglés cachent la conversation : rien n'y est lu.
        let cachee = self.partages.is_some() || self.vue_epingles.is_some();
        let vue = [self.canal_ouvert.as_mut(), self.fil_ouvert.as_mut()]
            .into_iter()
            .flatten()
            .find(|vue| vue.room_id == timeline.room_id && vue.thread_root == timeline.thread_root)?;
        if vue.choisi.as_ref().is_some_and(|id| !timeline.items.iter().any(|m| &m.id == id)) {
            vue.choisi = None;
        }
        vue.timeline = timeline;
        self.epingles.marquer(vue);
        crate::fils::marquer(&self.salons, vue);
        vue.montrer_la_page_attendue();
        if let Some(action) = vue.chercher_le_vise() {
            return Some(action);
        }
        if cachee { None } else { vue.lire() }
    }

    /// Le canal et le fil affichés de nouveau : ce qui y est arrivé est lu.
    pub(crate) fn lire_la_conversation(&mut self) -> Option<Action> {
        let vues = [self.canal_ouvert.as_mut(), self.fil_ouvert.as_mut()];
        let mut lus: Vec<Action> = vues.into_iter().flatten().filter_map(Vue::lire).collect();
        if lus.len() > 1 { Some(Action::Suite(lus)) } else { lus.pop() }
    }

    /// La vue où vont les touches : le canal ou le fil ouvert.
    pub fn vue_active(&self) -> Option<&Vue> {
        match self.zone {
            Zone::Liste => None,
            Zone::Canal => self.canal_ouvert.as_ref(),
            Zone::Fil => self.fil_ouvert.as_ref(),
        }
    }

    pub(crate) fn vue_active_mut(&mut self) -> Option<&mut Vue> {
        match self.zone {
            Zone::Liste => None,
            Zone::Canal => self.canal_ouvert.as_mut(),
            Zone::Fil => self.fil_ouvert.as_mut(),
        }
    }

    /// Une touche.
    pub fn touche(&mut self, cle: KeyEvent) -> Option<Action> {
        // L'agent a la main : plus rien ne se rouvre tout seul (#1767).
        self.reprise.faite |= matches!(self.session, Session::Ready { .. });
        self.tardifs.touche(Instant::now());
        self.suivre_la_saisie(|appli| {
            let action = appli.appliquer(cle)?;
            Some(appli.envoyer_au_direct(action))
        })
    }

    pub(crate) fn lieu(&self) -> Option<Lieu> {
        self.vue_active().map(|vue| (vue.room_id.clone(), vue.thread_root.clone()))
    }

    /// Un brouillon par canal et par fil (#940) : si `geste` change de zone de
    /// saisie, le texte de celle qu'on quitte est gardé, et celui de la
    /// nouvelle revient. Envoyé ou effacé, il ne revient plus.
    fn suivre_la_saisie(&mut self, geste: impl FnOnce(&mut Self) -> Option<Action>) -> Option<Action> {
        let avant = self.lieu();
        let texte_avant = self.brouillon.clone();
        let edition_avant = self.edition.is_some();
        let curseur_avant = self.curseur();
        let en_cours = self.brouillon_en_cours();
        let action = geste(self);
        let apres = self.lieu();
        // Un autre texte a le curseur à la fin.
        if avant != apres || edition_avant != self.edition.is_some() || self.brouillon.is_empty() {
            self.derriere = 0;
        }
        // La modification finie, un texte refusé entre-temps reprend la saisie (#1627).
        if edition_avant
            && self.edition.is_none()
            && avant == apres
            && self.brouillon.is_empty()
            && let Some(b) = apres.as_ref().and_then(|lieu| self.brouillons.get(lieu))
        {
            self.brouillon = b.texte.clone();
            self.citees = b.citees.clone();
        }
        let garder = if avant == apres {
            // Rien d'autre à garder que la fin d'un brouillon déjà gardé.
            self.brouillon_en_cours().filter(|b| b.texte.is_empty())
        } else {
            self.vider_la_saisie();
            en_cours
        };
        if let Some(b) = &garder {
            self.brouillons.insert((b.room_id.clone(), b.thread_root.clone()), b.clone());
        }
        let reste_ici = avant == apres;
        let change = self.brouillon != texte_avant;
        let signal = self.signaler_la_saisie(reste_ici && change, reste_ici);
        // Le curseur a quitté le nom qui se tapait.
        if !change && self.curseur() != curseur_avant {
            self.proposition = None;
        }
        let membres = self.suivre_la_mention(change, reste_ici && edition_avant == self.edition.is_some());
        if !reste_ici && let Some(b) = apres.and_then(|lieu| self.brouillons.get(&lieu)) {
            self.brouillon = b.texte.clone();
            self.citees = b.citees.clone();
        }
        let mut suite: Vec<Action> =
            garder.map(Action::GarderBrouillon).into_iter().chain(action).chain(signal).chain(membres).collect();
        if suite.len() > 1 { Some(Action::Suite(suite)) } else { suite.pop() }
    }

    /// Dit aux autres qu'on écrit (#1076), si le texte du canal vient de
    /// `changer`, ou qu'on n'écrit plus : envoyé, vidé, ou canal quitté.
    fn signaler_la_saisie(&mut self, change: bool, reste_ici: bool) -> Option<Action> {
        let ecrit = reste_ici && self.edition.is_none() && !self.brouillon.trim().is_empty();
        if !ecrit {
            return self.signal.fin().map(|room_id| Action::SignalerLaSaisie { room_id, ecrit: false });
        }
        let (room_id, None) = self.lieu()? else { return None };
        let signaler = change && self.signal.frappe(&room_id, Instant::now());
        signaler.then_some(Action::SignalerLaSaisie { room_id, ecrit: true })
    }

    /// Plus de frappe depuis un moment (#1076).
    pub fn saisie_en_pause(&mut self, maintenant: Instant) -> Option<Action> {
        self.signal.expirer(maintenant).map(|room_id| Action::SignalerLaSaisie { room_id, ecrit: false })
    }

    /// Le brouillon affiché, s'il diffère de celui que le moteur garde. Le
    /// texte d'un message qu'on modifie n'en est pas un.
    pub fn brouillon_en_cours(&self) -> Option<Brouillon> {
        let (room_id, thread_root) = self.lieu()?;
        let texte = match &self.edition {
            Some(_) => return None,
            None if self.brouillon.trim().is_empty() => String::new(),
            None => self.brouillon.clone(),
        };
        let citees = citations::presentes(&texte, &self.citees);
        let garde = self.brouillons.get(&(room_id.clone(), thread_root.clone()));
        let inchange = garde.map_or(texte.is_empty(), |g| g.texte == texte && g.citees == citees);
        (!inchange).then_some(Brouillon { room_id, thread_root, texte, citees })
    }

    /// Quand le texte affiché doit se garder, même si l'on tape encore.
    pub fn echeance_du_brouillon(&self) -> Option<Instant> {
        self.a_garder
    }

    /// Garde le texte qui se tape, sans attendre qu'on change de canal (#1821) :
    /// un plantage ferme la TUI aussitôt, comme une fenêtre de terminal fermée.
    /// À appeler à chaque tour de la boucle.
    pub fn garder_la_saisie(&mut self, maintenant: Instant) -> Option<Action> {
        let Some(brouillon) = self.brouillon_en_cours() else {
            self.a_garder = None;
            return None;
        };
        if maintenant < *self.a_garder.get_or_insert(maintenant + GARDER_LA_SAISIE) {
            return None;
        }
        self.a_garder = None;
        self.brouillons.insert((brouillon.room_id.clone(), brouillon.thread_root.clone()), brouillon.clone());
        Some(Action::GarderBrouillon(brouillon))
    }

    /// Le brouillon du canal qu'on vient d'ouvrir, gardé par un lancement
    /// précédent. Un texte déjà en cours d'écriture l'emporte.
    fn brouillon_garde(&mut self, json: &str) {
        let Ok(b) = serde_json::from_str::<Brouillon>(json) else { return };
        let lieu = (b.room_id.clone(), b.thread_root.clone());
        let ici = self.lieu().as_ref() == Some(&lieu);
        if self.brouillons.contains_key(&lieu) || (ici && (!self.brouillon.is_empty() || self.edition.is_some())) {
            return;
        }
        if ici {
            self.brouillon = b.texte.clone();
            self.citees = b.citees.clone();
        }
        self.brouillons.insert(lieu, b);
    }

    fn appliquer(&mut self, cle: KeyEvent) -> Option<Action> {
        let ctrl = cle.modifiers.contains(KeyModifiers::CONTROL);
        if ctrl && matches!(cle.code, KeyCode::Char('c') | KeyCode::Char('q')) {
            self.quitter = true;
            return None;
        }
        self.avis = None;
        self.info = None;
        if self.verification.is_some() {
            return self.touche_verification(cle);
        }
        let ouverte = matches!(self.session, Session::Ready { .. });
        if matches!(self.session, Session::NeedsRecovery { .. }) || (ouverte && self.saisir_cle) {
            return self.touche_cle(cle, ctrl);
        }
        // L'aide : une touche la referme, sans rien faire d'autre.
        if std::mem::take(&mut self.aide) {
            return None;
        }
        // « Envoyer avec sa position ? » arrive pendant qu'on écrit peut-être :
        // seuls Ctrl+E et Échap y répondent, une lettre ne l'envoie pas.
        if let Some(envoi) = self.position.take() {
            match cle.code {
                KeyCode::Char('e') if ctrl => {
                    self.info = Some(format!("Envoi de {}…", envoi.nom()));
                    return Some(Action::Joindre(Envoi { malgre_la_position: true, ..envoi }));
                }
                KeyCode::Esc => {}
                _ => self.position = Some(envoi),
            }
            return None;
        }
        if ouverte && self.jointe.is_some() {
            return self.touche_jointe(cle, ctrl);
        }
        // Une invitation : « o » la prend, « r » la refuse, toute autre touche referme.
        if let Some(Invitation { room_id, .. }) = self.invitation.take() {
            return match cle.code {
                KeyCode::Char('o' | 'O') => Some(self.rejoindre(room_id, Vec::new())),
                KeyCode::Char('r' | 'R') => Some(Action::Refuser(room_id)),
                _ => None,
            };
        }
        if ouverte && self.depart.is_some() {
            return self.touche_depart(cle);
        }
        // « Supprimer ce message ? » : « o » supprime, toute autre touche referme.
        if let Some(suppression) = self.suppression.take() {
            return matches!(cle.code, KeyCode::Char('o' | 'O')).then_some(Action::Supprimer(suppression));
        }
        if ouverte && self.transfert.is_some() {
            return self.touche_transfert(cle, ctrl);
        }
        if ouverte && self.reaction.is_some() {
            return self.touche_reaction(cle, ctrl);
        }
        // Ctrl+K, de partout : aller à un canal par son nom (#950).
        if ouverte && ctrl && cle.code == KeyCode::Char('k') {
            self.aller = Some(Aller::default());
            return None;
        }
        // Ctrl+R, de partout : le message d'un rappel échu (#944).
        if ouverte && ctrl && cle.code == KeyCode::Char('r') && !self.echus.is_empty() {
            return self.ouvrir_le_rappel();
        }
        if ouverte && self.rappel.is_some() {
            return self.touche_rappel(cle);
        }
        if ouverte && self.adresses.is_some() {
            return self.touche_adresses(cle);
        }
        if ouverte && self.vote.is_some() {
            return self.touche_vote(cle);
        }
        if ouverte && self.creation.is_some() {
            return self.touche_creation(cle, ctrl);
        }
        if ouverte && self.nouveau_canal.is_some() {
            return self.touche_nouveau_canal(cle, ctrl);
        }
        // « Clore ce sondage ? » : « o » le clôt, toute autre touche referme.
        if let Some(cloture) = self.cloture.take() {
            return matches!(cle.code, KeyCode::Char('o' | 'O')).then_some(Action::Clore(cloture));
        }
        // Ctrl+G et Ctrl+T : le canal non lu suivant, et le canal d'avant (#1885).
        if ouverte && let Some(action) = self.touche_du_tour(cle, ctrl) {
            return action;
        }
        if ouverte && self.aller.is_some() {
            return self.touche_aller(cle, ctrl);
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
            Session::NeedsRecovery { .. } => None,
            Session::Ready { .. } if self.confirmer_deconnexion => {
                self.confirmer_deconnexion = false;
                matches!(cle.code, KeyCode::Char('o') | KeyCode::Char('O')).then_some(Action::Deconnexion)
            }
            Session::Ready { .. } if self.recherche.is_some() => self.touche_recherche(cle, ctrl),
            Session::Ready { .. } if self.fils.is_some() => self.touche_fils(cle),
            Session::Ready { .. } if self.mentions.is_some() => self.touche_mentions(cle),
            Session::Ready { .. } if self.direct.is_some() => self.touche_direct(cle, ctrl),
            Session::Ready { .. } if self.parcours.is_some() => self.touche_parcours(cle, ctrl),
            Session::Ready { .. } if self.alertes.is_some() => self.touche_alertes(cle, ctrl),
            Session::Ready { .. } if self.rapports.ouverte => self.touche_rapports(cle),
            Session::Ready { .. } if self.gardes.is_some() => self.touche_gardes(cle),
            Session::Ready { .. } if self.inviter.is_some() => self.touche_inviter(cle, ctrl),
            Session::Ready { .. } if self.membres.is_some() => self.touche_membres(cle, ctrl),
            Session::Ready { .. } if self.vue_epingles.is_some() => self.touche_epingles(cle, ctrl),
            Session::Ready { .. } if self.partages.is_some() => self.touche_partages(cle, ctrl),
            Session::Ready { .. } if self.zone != Zone::Liste => self.touche_messages(cle, ctrl),
            Session::Ready { verified, keys_missing, .. } => match cle.code {
                KeyCode::Enter => self.ouvrir_canal(),
                KeyCode::Char('/') => {
                    self.recherche = Some(Recherche::default());
                    None
                }
                KeyCode::Char('?') => {
                    self.aide = true;
                    None
                }
                KeyCode::Char('p') => self.parcourir(),
                KeyCode::Char('N') => {
                    self.proposer_un_canal();
                    None
                }
                KeyCode::Char('a') => self.ouvrir_les_alertes(),
                KeyCode::Char('r') => self.ouvrir_les_rapports(),
                KeyCode::Char('l') => {
                    let room_id = self.canal_choisi()?.id.clone();
                    self.ouvrir_les_membres(room_id)
                }
                KeyCode::Char('i') => {
                    let room_id = self.canal_choisi().filter(|c| !c.invited)?.id.clone();
                    self.ouvrir_l_invitation(room_id)
                }
                KeyCode::Char('o') => {
                    let room_id = self.canal_choisi().filter(|c| !c.invited)?.id.clone();
                    self.ouvrir_les_fichiers(room_id)
                }
                KeyCode::Char('g') => {
                    self.gardes = Some(Gardes::default());
                    Some(Action::LireLesGardes)
                }
                KeyCode::Char('z') => {
                    self.silence = !self.silence;
                    let info = if self.silence {
                        "Ne pas déranger : une mention ne sonne plus."
                    } else {
                        "Une nouvelle mention fait sonner le terminal."
                    };
                    self.info = Some(info.into());
                    None
                }
                KeyCode::Char('t') => {
                    self.signal.actif = !self.signal.actif;
                    let info = if self.signal.actif {
                        "Les autres voient maintenant quand vous écrivez dans un canal."
                    } else {
                        "Les autres ne voient plus quand vous écrivez."
                    };
                    self.info = Some(info.into());
                    None
                }
                KeyCode::Char('u') => self.marquer(),
                KeyCode::Char('x') => self.proposer_le_depart(),
                KeyCode::Char('+') => self.ranger("fav", |c| c.favourite),
                KeyCode::Char('-') => self.ranger("low", |c| c.low_priority && !c.favourite),
                KeyCode::Char('f') => {
                    self.fils = Some(ListeFils { en_cours: true, ..Default::default() });
                    Some(Action::Fils)
                }
                KeyCode::Char('m') => {
                    self.mentions = Some(ListeMentions::default());
                    Some(Action::Mentions)
                }
                KeyCode::Char('n') => {
                    self.direct = Some(Direct::default());
                    None
                }
                KeyCode::Char('v') if !verified => {
                    self.verification = Some(Verification::Requested);
                    Some(Action::Verifier)
                }
                KeyCode::Char('c') if keys_missing => {
                    self.saisir_cle = true;
                    None
                }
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

    /// Pendant la vérification par emojis.
    fn touche_verification(&mut self, cle: KeyEvent) -> Option<Action> {
        // Une copie : les branches changent `self.verification`.
        match (self.verification.clone()?, cle.code) {
            (Verification::Emojis { .. }, KeyCode::Char('o' | 'O')) => Some(Action::ConfirmerEmojis),
            (Verification::Emojis { .. }, KeyCode::Char('n' | 'N')) => Some(Action::EmojisDifferents),
            // Finie : une touche referme la fenêtre.
            (Verification::Done | Verification::Cancelled { .. }, _) => {
                self.verification = None;
                None
            }
            (_, KeyCode::Esc) => {
                self.verification = None;
                Some(Action::AnnulerVerification)
            }
            _ => None,
        }
    }

    /// La saisie de la clé de récupération.
    fn touche_cle(&mut self, cle: KeyEvent, ctrl: bool) -> Option<Action> {
        match cle.code {
            KeyCode::Enter if !self.cle.0.trim().is_empty() => {
                let saisie = std::mem::take(&mut self.cle);
                self.saisir_cle = false;
                Some(Action::Recuperer(saisie))
            }
            KeyCode::Esc => {
                self.cle = Cle::default();
                if self.saisir_cle {
                    self.saisir_cle = false;
                    None
                } else {
                    Some(Action::PlusTard)
                }
            }
            KeyCode::Char('e') if ctrl => {
                self.verification = Some(Verification::Requested);
                Some(Action::Verifier)
            }
            KeyCode::Backspace => {
                self.cle.0.pop();
                None
            }
            KeyCode::Char(c) if !ctrl => {
                self.cle.0.push(c);
                None
            }
            _ => None,
        }
    }

    /// La recherche : Entrée cherche le texte tapé, puis ouvre le résultat
    /// choisi ; Échap la ferme.
    fn touche_recherche(&mut self, cle: KeyEvent, ctrl: bool) -> Option<Action> {
        let recherche = self.recherche.as_mut()?;
        match cle.code {
            KeyCode::Esc => {
                self.recherche = None;
                None
            }
            KeyCode::Enter => {
                let texte = recherche.texte.trim();
                if !texte.is_empty() && recherche.cherche.as_deref() != Some(texte) {
                    return if recherche.en_cours.is_some() { None } else { recherche.lancer() };
                }
                let resultat = recherche.resultats.get(recherche.choisi)?.clone();
                self.recherche = None;
                self.ouvrir_resultat(resultat)
            }
            KeyCode::Tab => recherche.changer_de_portee(),
            KeyCode::Up => {
                recherche.choisi = recherche.choisi.saturating_sub(1);
                None
            }
            KeyCode::Down => {
                if recherche.choisi + 1 < recherche.resultats.len() {
                    recherche.choisi += 1;
                }
                None
            }
            KeyCode::Backspace => {
                recherche.texte.pop();
                None
            }
            KeyCode::Char(c) if !ctrl => {
                recherche.texte.push(c);
                None
            }
            _ => None,
        }
    }

    /// Les canaux et conversations que désigne le texte d'« Aller à », dans
    /// toutes les équipes : ceux dont le nom commence par lui d'abord, puis les
    /// plus récents. Sans texte, les plus récents.
    pub fn destinations(&self) -> Vec<&Canal> {
        self.canaux_nommes(self.aller.as_ref().map_or("", |a| &a.texte))
    }

    pub(crate) fn canaux_nommes(&self, texte: &str) -> Vec<&Canal> {
        let texte = plier(texte.trim());
        let mut canaux: Vec<(bool, &Canal)> = self
            .salons
            .channels
            .iter()
            .filter(|c| !c.invited)
            .filter_map(|c| {
                let nom = plier(&c.name);
                let nom = nom.trim_start_matches('#').trim_start();
                nom.contains(&texte).then_some((nom.starts_with(&texte), c))
            })
            .collect();
        canaux.sort_by_key(|(debut, c)| (!debut, c.order));
        canaux.into_iter().map(|(_, c)| c).collect()
    }

    /// Referme tout ce qui est ouvert par-dessus la liste et les canaux.
    pub(crate) fn fermer_les_fenetres(&mut self) {
        // Sinon un « o » écrit ensuite dans un message déconnecterait.
        self.confirmer_deconnexion = false;
        self.aller = None;
        self.recherche = None;
        self.fils = None;
        self.mentions = None;
        self.direct = None;
        self.parcours = None;
        self.alertes = None;
        self.rapports.ouverte = false;
        self.gardes = None;
        self.membres = None;
        self.inviter = None;
        self.partages = None;
        self.vue_epingles = None;
        self.jointe = None;
    }

    /// « Aller à » : le nom se tape, ↑ ↓ choisissent, Entrée ouvre.
    fn touche_aller(&mut self, cle: KeyEvent, ctrl: bool) -> Option<Action> {
        let nombre = self.destinations().len();
        let aller = self.aller.as_mut()?;
        match cle.code {
            KeyCode::Esc => {
                self.aller = None;
                None
            }
            KeyCode::Enter => {
                let choisi = aller.choisi;
                let room_id = self.destinations().get(choisi)?.id.clone();
                self.fermer_les_fenetres();
                self.ouvrir_resultat(Resultat { room_id, ..Default::default() })
            }
            _ => {
                aller.touche(cle, ctrl, nombre);
                None
            }
        }
    }

    /// Une nouvelle conversation directe : le nom se tape, Entrée cherche,
    /// puis ouvre la conversation avec la personne choisie ; sans
    /// conversation, Entrée envoie le premier message, qui la crée.
    fn touche_direct(&mut self, cle: KeyEvent, ctrl: bool) -> Option<Action> {
        let direct = self.direct.as_mut()?;
        if let Some(personne) = direct.a.clone() {
            match cle.code {
                KeyCode::Esc => {
                    direct.a = None;
                    direct.message.clear();
                    direct.erreur = None;
                }
                KeyCode::Backspace => {
                    direct.message.pop();
                }
                KeyCode::Char(c) if !ctrl => direct.message.push(c),
                KeyCode::Enter if !direct.en_cours && !direct.message.trim().is_empty() => {
                    direct.en_cours = true;
                    direct.erreur = None;
                    let texte = direct.message.trim().to_owned();
                    return Some(Action::DemarrerDirect { user_id: personne.user_id?, texte });
                }
                _ => {}
            }
            return None;
        }
        match cle.code {
            KeyCode::Esc => self.direct = None,
            KeyCode::Up => direct.choisi = direct.choisi.saturating_sub(1),
            KeyCode::Down => {
                if direct.choisi + 1 < direct.personnes.len() {
                    direct.choisi += 1;
                }
            }
            KeyCode::Backspace => {
                direct.texte.pop();
            }
            KeyCode::Char(c) if !ctrl => direct.texte.push(c),
            KeyCode::Enter if !direct.en_cours => {
                let texte = direct.texte.trim().to_owned();
                direct.erreur = None;
                if texte.chars().count() >= 2 && direct.cherche.as_deref() != Some(texte.as_str()) {
                    direct.en_cours = true;
                    return Some(Action::ChercherPersonnes(texte));
                }
                let user_id = direct.personnes.get(direct.choisi)?.user_id.clone()?;
                direct.en_cours = true;
                return Some(Action::TrouverDirect(user_id));
            }
            _ => {}
        }
        None
    }

    /// Une réponse du moteur pour la conversation directe en cours.
    fn reponse_direct(&mut self, json: &str) -> Option<Action> {
        let direct = self.direct.as_mut()?;
        let Ok(reponse) = serde_json::from_str::<ReponseDirect>(json) else {
            tracing::warn!("réponse illisible pour la conversation directe");
            return None;
        };
        direct.en_cours = false;
        if let Some(erreur) = reponse.erreur {
            direct.erreur = Some(erreur);
            return None;
        }
        if let Some(personnes) = reponse.personnes {
            // Une adresse e-mail sans compte Tchap ne s'ouvre pas ici.
            direct.personnes = personnes.into_iter().filter(|p| p.user_id.is_some()).collect();
            direct.cherche = reponse.texte;
            direct.choisi = 0;
            return None;
        }
        let user_id = reponse.user_id?;
        match reponse.room_id {
            Some(room_id) => {
                self.direct = None;
                let room_id = self.salons.a_sa_place(&room_id).to_owned();
                self.ouvrir_resultat(Resultat { room_id, ..Default::default() })
            }
            None => {
                direct.a = direct.personnes.iter().find(|p| p.user_id.as_deref() == Some(user_id.as_str())).cloned();
                None
            }
        }
    }

    /// La vue « Mentions » : ↑ ↓ choisissent, Entrée ouvre le message dans
    /// son canal, ou son fil.
    fn touche_mentions(&mut self, cle: KeyEvent) -> Option<Action> {
        let liste = self.mentions.as_mut()?;
        match cle.code {
            KeyCode::Esc => {
                self.mentions = None;
                None
            }
            KeyCode::Up => {
                liste.choisi = liste.choisi.saturating_sub(1);
                None
            }
            KeyCode::Down => {
                if liste.choisi + 1 < liste.mentions.len() {
                    liste.choisi += 1;
                }
                None
            }
            KeyCode::Enter => {
                let mention = liste.mentions.get(liste.choisi)?.clone();
                self.mentions = None;
                self.ouvrir_resultat(mention)
            }
            _ => None,
        }
    }

    /// Ouvre le canal d'un résultat, et son fil s'il est dans un fil, sur le
    /// message trouvé (#1215). La liste passe à une équipe qui montre ce canal.
    pub(crate) fn ouvrir_resultat(&mut self, resultat: Resultat) -> Option<Action> {
        self.montrer(resultat.room_id.clone());
        let canal = self.ouvrir_canal();
        // Un canal remplacé n'est plus dans la liste : le curseur y va sur sa suite (#1150).
        self.montrer(self.salons.a_sa_place(&resultat.room_id).to_owned());
        let Some(racine) = resultat.thread_root else {
            let vue = self.canal_ouvert.as_mut().filter(|vue| vue.room_id == resultat.room_id);
            let viser = vue.zip(resultat.event_id).and_then(|(vue, id)| vue.viser(id));
            return match (canal, viser) {
                (Some(canal), Some(viser)) => Some(Action::Suite(vec![canal, viser])),
                (canal, viser) => canal.or(viser),
            };
        };
        let mut suite: Vec<Action> = canal.into_iter().collect();
        let mut fil = Vue::new(resultat.room_id.clone(), Some(racine.clone()));
        // Rien n'y est encore chargé : le message sera choisi à son arrivée.
        if let Some(id) = resultat.event_id {
            fil.viser(id);
        }
        self.fil_ouvert = Some(fil);
        self.zone = Zone::Fil;
        suite.push(Action::Ouvrir { room_id: resultat.room_id, thread_root: Some(racine), fermer: Vec::new() });
        Some(Action::Suite(suite))
    }

    /// Met le curseur de la liste sur un canal, dans une équipe qui le montre.
    pub(crate) fn montrer(&mut self, room_id: String) {
        if !self.canaux().iter().any(|c| c.id == room_id)
            && let Some(canal) = self.salons.channels.iter().find(|c| c.id == room_id)
        {
            self.equipe = Some(canal.team_ids.first().cloned().unwrap_or_else(|| AUTRES.to_owned()));
        }
        self.canal = Some(room_id);
    }

    /// « p » : les canaux de l'équipe affichée (#936).
    fn parcourir(&mut self) -> Option<Action> {
        let equipe = self.equipe.clone()?;
        let Some(nom) = self.salons.teams.iter().find(|e| e.id == equipe).map(|e| e.name.clone()) else {
            self.avis = Some("Choisissez d’abord une équipe avec Tab : ces canaux ne sont dans aucune.".into());
            return None;
        };
        self.attendu = None;
        self.parcours = Some(Parcours { equipe: equipe.clone(), nom, ..Default::default() });
        Some(Action::Parcourir(equipe))
    }

    fn parcours_recu(&mut self, json: &str) {
        let Ok(recu) = serde_json::from_str::<ParcoursRecu>(json) else { return };
        let Some(parcours) = self.parcours.as_mut().filter(|p| p.equipe == recu.equipe) else { return };
        parcours.erreur = recu.canaux.is_none();
        let mut canaux = recu.canaux.unwrap_or_default();
        canaux.retain(|c| c.kind != "space");
        // Ceux qu'on peut rejoindre d'abord, puis ceux où l'on est déjà.
        canaux.sort_by_key(|c| (c.joined, !c.ouvert(), plier(&c.name)));
        parcours.canaux = Some(canaux);
    }

    /// Une invitation prise, ou un canal choisi : il s'ouvrira une fois rejoint.
    fn rejoindre(&mut self, room_id: String, via: Vec<String>) -> Action {
        self.attendu = Some(Attendu { room_id: room_id.clone(), entre: false, depuis: None, dans: None });
        Action::Rejoindre { room_id, via }
    }

    /// Le canal rejoint s'ouvre quand la liste le montre, sauf si l'on est
    /// passé à autre chose entre-temps.
    pub(crate) fn ouvrir_l_attendu(&mut self) -> Option<Action> {
        let Attendu { room_id, dans, .. } = self.attendu.clone().filter(|a| a.entre)?;
        // Une équipe (#1080) : la liste y passe, et dit comment voir ses canaux.
        if let Some(equipe) = self.salons.teams.iter().find(|e| e.id == room_id).cloned() {
            self.attendu = None;
            if self.zone == Zone::Liste {
                self.equipe = Some(equipe.id);
                self.recaler();
                self.info = Some(format!("Vous êtes dans l’équipe {} : « p » montre ses canaux.", equipe.name));
            }
            return None;
        }
        self.salons
            .channels
            .iter()
            .find(|c| c.id == room_id && !c.invited && dans.as_deref().is_none_or(|equipe| c.dans(equipe)))?;
        let depuis = self.attendu.take().and_then(|a| a.depuis);
        self.parcours = None;
        let libre = (self.zone == Zone::Liste || depuis.is_some_and(|ancien| self.lit_encore(&ancien)))
            && self.aller.is_none()
            && self.recherche.is_none()
            && self.fils.is_none()
            && self.mentions.is_none()
            && self.direct.is_none()
            && self.invitation.is_none()
            && self.alertes.is_none()
            && !self.rapports.ouverte
            && self.gardes.is_none()
            && self.membres.is_none()
            && self.inviter.is_none()
            && self.partages.is_none()
            && self.vue_epingles.is_none()
            && self.nouveau_canal.is_none()
            && self.verification.is_none();
        if libre { self.ouvrir_resultat(Resultat { room_id, ..Default::default() }) } else { None }
    }

    /// Les canaux de l'équipe : le nom filtre, Entrée rejoint, ou ouvre celui
    /// où l'on est déjà.
    fn touche_parcours(&mut self, cle: KeyEvent, ctrl: bool) -> Option<Action> {
        let parcours = self.parcours.as_mut()?;
        match cle.code {
            KeyCode::Esc => {
                self.parcours = None;
                self.attendu = None;
            }
            KeyCode::Up => parcours.choisi = parcours.choisi.saturating_sub(1),
            KeyCode::Down => {
                if parcours.choisi + 1 < parcours.visibles().len() {
                    parcours.choisi += 1;
                }
            }
            KeyCode::Backspace => {
                parcours.texte.pop();
                parcours.choisi = 0;
            }
            KeyCode::Char(c) if !ctrl => {
                parcours.texte.push(c);
                parcours.choisi = 0;
            }
            KeyCode::Enter if self.attendu.is_none() => {
                let canal = (*parcours.visibles().get(parcours.choisi)?).clone();
                if canal.joined {
                    self.parcours = None;
                    let room_id = self.salons.a_sa_place(&canal.id).to_owned();
                    return self.ouvrir_resultat(Resultat { room_id, ..Default::default() });
                }
                // Invité dans ce canal : c'est l'invitation qui se prend.
                let invite = self.salons.channels.iter().any(|c| c.id == canal.id && c.invited);
                if canal.ouvert() || invite {
                    return Some(self.rejoindre(canal.id, canal.via));
                }
                self.avis = Some("Ce canal est sur invitation : demandez à l’un de ses membres.".into());
            }
            _ => {}
        }
        None
    }

    /// Le canal est en train d'être rejoint.
    pub fn on_rejoint(&self) -> bool {
        self.attendu.is_some()
    }

    /// Une nouvelle mention sonne (#949), sauf en « Ne pas déranger », dans un
    /// canal en sourdine, ou dans le canal ou le fil qu'on a sous les yeux.
    fn annoncer(&mut self, mentions: &[Resultat]) {
        let nouvelles = mentions.iter().filter(|m| m.ts > self.derniere_mention);
        let ailleurs = nouvelles.clone().filter(|m| {
            let affichee = |vue: &Option<Vue>| {
                vue.as_ref().is_some_and(|v| v.room_id == m.room_id && v.thread_root == m.thread_root)
            };
            let sous_les_yeux = self.au_premier_plan && (affichee(&self.canal_ouvert) || affichee(&self.fil_ouvert));
            !sous_les_yeux && !self.en_sourdine(&m.room_id)
        });
        let ailleurs: Vec<&Resultat> = ailleurs.collect();
        let derniere = nouvelles.map(|m| m.ts).max();
        if !ailleurs.is_empty() && !self.silence {
            self.a_notifier = self.notification(&ailleurs);
            self.sonner = true;
        }
        self.derniere_mention = derniere.unwrap_or(self.derniere_mention);
    }

    /// Le terminal doit sonner : dit une seule fois par nouvelle mention.
    pub fn sonner(&mut self) -> bool {
        std::mem::take(&mut self.sonner)
    }

    /// Le titre de la fenêtre du terminal (#949), comme la pastille du bureau :
    /// le nombre de mentions, sinon un point s'il y a du non-lu.
    pub fn titre(&self) -> String {
        let canaux = || self.salons.channels.iter().filter(|c| !c.invited);
        match canaux().map(|c| c.mentions).sum::<u64>() {
            0 if canaux().any(Canal::non_lu) => "• Alpaga".into(),
            0 => "Alpaga".into(),
            n => format!("({n}) Alpaga"),
        }
    }

    /// Le canal choisi dans la liste, hors invitation.
    pub(crate) fn canal_choisi(&self) -> Option<&Canal> {
        let id = self.canal.as_ref()?;
        self.salons.channels.iter().find(|c| &c.id == id && !c.invited)
    }

    /// « u » : marque le canal comme lu s'il a du non-lu, sinon comme non lu (#942).
    fn marquer(&self) -> Option<Action> {
        let canal = self.canal_choisi()?;
        Some(Action::Marquer { room_id: canal.id.clone(), non_lu: Place::de(canal) == Place::Section })
    }

    /// « + » et « - » : range le canal dans les Favoris ou la Basse priorité,
    /// ou l'en retire s'il y est (#942).
    fn ranger(&self, place: &'static str, y_est: impl Fn(&Canal) -> bool) -> Option<Action> {
        let canal = self.canal_choisi()?;
        Some(Action::Ranger { room_id: canal.id.clone(), place: if y_est(canal) { "none" } else { place } })
    }

    /// Ouvre le canal choisi dans la liste.
    pub(crate) fn ouvrir_canal(&mut self) -> Option<Action> {
        let room_id = self.canal.clone()?;
        // Une invitation ne s'ouvre pas : elle se prend ou se refuse (#936).
        if let Some(canal) = self.salons.channels.iter().find(|c| c.id == room_id && c.invited) {
            let equipe = canal.est_une_equipe().then(|| (canal.inviter.clone(), canal.topic.clone()));
            self.invitation = Some(Invitation { room_id, nom: canal.name.clone(), equipe });
            return None;
        }
        let mut fermer = Vec::new();
        if let Some(fil) = self.fil_ouvert.take() {
            fermer.push((fil.room_id, fil.thread_root));
        }
        self.zone = Zone::Canal;
        match self.canal_ouvert.take() {
            // Déjà ouvert : il reste tel quel.
            Some(ancien) if ancien.room_id == room_id => {
                self.canal_ouvert = Some(ancien);
                return fermer.into_iter().next().map(|(room_id, thread_root)| Action::Fermer { room_id, thread_root });
            }
            Some(ancien) => fermer.push((ancien.room_id, None)),
            None => {}
        }
        // Sa place à l'ouverture : il la garde tant qu'aucun autre canal n'est ouvert.
        if self.tenu.as_ref().is_none_or(|t| t.room_id != room_id) {
            let place = self.salons.channels.iter().find(|c| c.id == room_id).map_or(Place::Section, Place::de);
            self.tenu = Some(Tenu { room_id: room_id.clone(), place });
        }
        self.tour.ouvert(&room_id);
        self.canal_ouvert = Some(Vue::new(room_id.clone(), None));
        Some(Action::Ouvrir { room_id, thread_root: None, fermer })
    }

    /// Les touches d'un canal ou d'un fil ouvert : la saisie, le choix d'un
    /// message, son fil, les messages plus anciens.
    fn touche_messages(&mut self, cle: KeyEvent, ctrl: bool) -> Option<Action> {
        let dans_un_fil = self.zone == Zone::Fil;
        let (room_id, thread_root) = {
            let vue = self.vue_active()?;
            (vue.room_id.clone(), vue.thread_root.clone())
        };
        // Puis la liste des mentions, si elle est affichée, prend ses touches (#1118).
        if self.touche_a_la_ligne(cle, ctrl) || self.touche_mention(cle) || self.touche_du_curseur(cle, ctrl) {
            return None;
        }
        match cle.code {
            KeyCode::Esc => {
                if self.edition.is_some() {
                    self.vider_la_saisie();
                    return None;
                }
                if self.ne_plus_citer().is_some() {
                    return None;
                }
                if self.vue_active_mut().and_then(|vue| vue.choisi.take()).is_some() {
                    return None;
                }
                if dans_un_fil {
                    self.fil_ouvert = None;
                    self.zone = Zone::Canal;
                } else {
                    self.canal_ouvert = None;
                    self.zone = Zone::Liste;
                }
                Some(Action::Fermer { room_id, thread_root })
            }
            KeyCode::Enter => {
                let texte = self.brouillon.trim().to_owned();
                // Un texte vide ne supprime pas le message : la suppression a sa confirmation.
                if self.edition.is_some() && texte.is_empty() {
                    return None;
                }
                if let Some(edition) = self.edition.take() {
                    self.brouillon.clear();
                    let change = edition.mention_ajoutee || texte != edition.origine.trim();
                    return change.then_some(Action::Modifier { edition, texte });
                }
                if !texte.is_empty() {
                    let action = match sondages::commande(&texte) {
                        Commande::Texte(texte) => {
                            let citees = citations::presentes(&texte, &self.citees);
                            match self.ne_plus_citer() {
                                Some(cite) => {
                                    if let Some(vue) = self.vue_active_mut() {
                                        vue.choisi = None;
                                    }
                                    Action::Repondre(ReponseCitee { room_id, thread_root, texte, citees, cite })
                                }
                                None => Action::Envoyer { room_id, thread_root, texte, citees },
                            }
                        }
                        Commande::Emote(texte) => Action::EnvoyerUneAction { room_id, thread_root, texte },
                        // Rien ne part, et le texte reste.
                        Commande::Refusee(avis) => {
                            self.avis = Some(avis);
                            return None;
                        }
                    };
                    self.vider_la_saisie();
                    return Some(action);
                }
                if dans_un_fil || self.cite().is_some() {
                    return None;
                }
                // Le fil du message choisi.
                let racine = {
                    let vue = self.vue_active()?;
                    let choisi = vue.choisi.as_ref()?;
                    vue.timeline.items.iter().find(|m| &m.id == choisi)?.event_id.clone()?
                };
                let fermer = self.fil_ouvert.take().map(|fil| (fil.room_id, fil.thread_root)).into_iter().collect();
                self.fil_ouvert = Some(Vue::new(room_id.clone(), Some(racine.clone())));
                self.zone = Zone::Fil;
                Some(Action::Ouvrir { room_id, thread_root: Some(racine), fermer })
            }
            // Pendant une modification, le message choisi reste celui qu'on modifie.
            KeyCode::Up | KeyCode::Down if self.edition.is_some() => None,
            KeyCode::Up => {
                self.choisir(true);
                None
            }
            KeyCode::Down => {
                // Sous le dernier chargé, la suite, s'il y en a une (#1215).
                let suite = self.avancer();
                if suite.is_none() {
                    self.choisir(false);
                }
                suite
            }
            KeyCode::PageUp => self.tourner_la_page(true),
            KeyCode::PageDown => self.tourner_la_page(false),
            KeyCode::Char('d') if ctrl && !dans_un_fil => self.au_direct(),
            // Échap garde le brouillon (#940) : Ctrl+U l'efface.
            KeyCode::Char('u') if ctrl => {
                self.brouillon.clear();
                self.citees.clear();
                None
            }
            // Sur le message choisi, saisie vide : 1 à 6 basculent les réactions rapides.
            KeyCode::Char(c @ '1'..='6') if !ctrl && self.en_main().is_some() => {
                let message = self.en_main()?;
                let event_id = message.event_id.clone()?;
                let cle = telle_que_posee(&message.reactions, REACTIONS[usize::from(c as u8 - b'1')]);
                Some(Action::Reagir { room_id, thread_root, event_id, cle })
            }
            KeyCode::Char('+') if !ctrl && self.en_main().is_some_and(Message::gardable) => {
                self.proposer_une_reaction();
                None
            }
            KeyCode::Char('l') if ctrl => self.ouvrir_les_membres(room_id),
            KeyCode::Char('o') if ctrl => self.ouvrir_les_fichiers(room_id),
            KeyCode::Char('s') if ctrl => {
                self.recherche = Some(Recherche { canal: Some(room_id), ..Default::default() });
                None
            }
            KeyCode::Char('e') if ctrl => {
                self.vue_epingles = Some(VueEpingles { room_id, choisi: 0 });
                None
            }
            KeyCode::Char('p') if !ctrl && self.epinglage().is_some() => {
                let (epingle, event_id) = (self.epinglage()?, self.en_main()?.event_id.clone()?);
                self.epingler(room_id, event_id, epingle)
            }
            KeyCode::Char('n') if ctrl => self.aller_au_nouveau(&room_id),
            KeyCode::Char('p') if ctrl => {
                if dans_un_fil {
                    self.avis = Some("Un sondage se crée dans le canal, pas dans un fil.".into());
                } else {
                    self.creation = Some(Creation::new(room_id));
                }
                None
            }
            KeyCode::Char('f') if ctrl => {
                self.jointe = Some(Jointe::default());
                None
            }
            KeyCode::Char('s') if !ctrl && self.en_main().is_some_and(Message::enregistrable) => {
                let event_id = self.en_main()?.event_id.clone()?;
                self.info = Some("Téléchargement…".into());
                Some(Action::Enregistrer(event_id))
            }
            KeyCode::Char('f') if !ctrl && self.en_main().is_some_and(Message::enregistrable) => {
                let event_id = self.en_main()?.event_id.clone()?;
                self.info = Some("Téléchargement, puis ouverture…".into());
                Some(Action::OuvrirLeFichier(event_id))
            }
            // Voter, tant que le sondage est ouvert (#948).
            KeyCode::Char('v') if !ctrl && self.en_main().is_some_and(Message::votable) => {
                self.proposer_le_vote();
                None
            }
            KeyCode::Char('c') if !ctrl && self.en_main().is_some_and(Message::cloturable) => {
                self.proposer_la_cloture();
                None
            }
            // Ouvrir son lien, copier son texte ou le lien vers lui (#1765).
            KeyCode::Char('o') if !ctrl && self.en_main().is_some_and(Message::a_un_lien) => self.ouvrir_un_lien(),
            KeyCode::Char('c') if !ctrl && self.en_main().is_some_and(Message::copiable) => {
                self.copier_le_texte();
                None
            }
            KeyCode::Char('l') if !ctrl && self.en_main().is_some_and(Message::gardable) => {
                self.copier_le_lien(&room_id);
                None
            }
            KeyCode::Char('a') if !ctrl && self.en_main().is_some_and(Message::gardable) => {
                self.citer();
                None
            }
            KeyCode::Char('t') if !ctrl && self.en_main().is_some_and(Message::transferable) => {
                self.proposer_le_transfert();
                None
            }
            // Garder un message, ou se le faire rappeler (#944).
            KeyCode::Char('g') if !ctrl && self.en_main().is_some_and(Message::gardable) => self.garder_le_message(),
            KeyCode::Char('r') if !ctrl && self.en_main().is_some_and(Message::gardable) => {
                self.proposer_un_rappel();
                None
            }
            // « e » reprend son message dans la saisie, pour le modifier (#932).
            KeyCode::Char('e') if !ctrl && self.en_main().is_some_and(Message::modifiable) => {
                let message = self.en_main()?;
                let event_id = message.event_id.clone()?;
                let (origine, citees) = citations::reprendre(&message.body, message.html.as_deref());
                self.brouillon = origine.clone();
                self.edition =
                    Some(Edition { room_id, thread_root, event_id, origine, citees, mention_ajoutee: false });
                None
            }
            KeyCode::Delete if self.en_main().is_some_and(Message::supprimable) => {
                let message = self.en_main()?;
                let (event_id, corps) = (message.event_id.clone()?, message.body.clone());
                self.suppression = Some(Suppression { room_id, thread_root, event_id, corps, jamais_parti: false });
                None
            }
            // Refusé par le serveur, un message se renvoie ou se retire (#1997).
            KeyCode::Char('r') if !ctrl && self.en_main().is_some_and(Message::en_echec) => {
                Some(Action::Renvoyer { room_id, thread_root, id: self.en_main()?.id.clone() })
            }
            KeyCode::Delete if self.en_main().is_some_and(Message::en_echec) => {
                let message = self.en_main()?;
                let (event_id, corps) = (message.id.clone(), message.body.clone());
                self.suppression = Some(Suppression { room_id, thread_root, event_id, corps, jamais_parti: true });
                None
            }
            KeyCode::Char(c) if !ctrl => {
                self.ecrire_au_curseur(c.encode_utf8(&mut [0; 4]));
                None
            }
            _ => None,
        }
    }

    /// « Joindre un fichier » : le chemin se tape, Tab le complète, Entrée envoie.
    fn touche_jointe(&mut self, cle: KeyEvent, ctrl: bool) -> Option<Action> {
        let (room_id, thread_root) = self.lieu()?;
        let jointe = self.jointe.as_mut()?;
        jointe.erreur = None;
        match cle.code {
            KeyCode::Esc => self.jointe = None,
            KeyCode::Tab => jointe.texte = fichiers::completer(&jointe.texte),
            KeyCode::Backspace => {
                jointe.texte.pop();
            }
            KeyCode::Char('u') if ctrl => jointe.texte.clear(),
            KeyCode::Char(c) if !ctrl => jointe.texte.push(c),
            KeyCode::Enter if !jointe.texte.trim().is_empty() => {
                let chemin = fichiers::chemin(&jointe.texte);
                let erreur = match std::fs::metadata(&chemin) {
                    Ok(m) if m.is_dir() => "C’est un dossier : choisissez un fichier.",
                    Ok(m) if !m.is_file() => "Ce n’est pas un fichier ordinaire.",
                    Ok(m) if m.len() == 0 => "Ce fichier est vide.",
                    Ok(_) => {
                        let envoi = Envoi { room_id, thread_root, chemin, malgre_la_position: false };
                        self.jointe = None;
                        self.info = Some(format!("Envoi de {}…", envoi.nom()));
                        return Some(Action::Joindre(envoi));
                    }
                    Err(e) if e.kind() == std::io::ErrorKind::NotFound => "Aucun fichier à ce chemin.",
                    Err(_) => "Ce fichier ne peut pas être lu.",
                };
                jointe.erreur = Some(erreur.into());
            }
            _ => {}
        }
        None
    }

    /// Le message choisi, tant que rien ne s'écrit : les touches 1 à 6, « e »
    /// et Suppr agissent sur lui.
    pub fn en_main(&self) -> Option<&Message> {
        let rien = self.brouillon.is_empty() && self.edition.is_none() && self.cite().is_none();
        rien.then(|| self.message_choisi()).flatten()
    }

    fn vider_la_saisie(&mut self) {
        self.brouillon.clear();
        self.citees.clear();
        self.edition = None;
    }

    /// Un refus du moteur : il s'affiche, et une modification refusée revient
    /// dans la saisie si le canal est encore là et que rien ne s'y écrit. Rend le
    /// brouillon à garder, si un message refusé revient ailleurs qu'à l'écran.
    fn refus(&mut self, json: &str) -> Option<Action> {
        let refus = serde_json::from_str::<Refus>(json).ok()?;
        self.info = None;
        self.avis = Some(refus.avis);
        self.attendu = None;
        let le_mien = refus.auteur.as_deref() == self.session.compte();
        if let Some(reponse) = refus.reponse.filter(|_| le_mien) {
            return self.reponse_refusee(reponse);
        }
        if let Some(message) = refus.message.filter(|_| le_mien) {
            return self.rendre_le_texte(message);
        }
        let edition = refus.edition?;
        let affiche = self
            .vue_active()
            .is_some_and(|vue| vue.room_id == edition.room_id && vue.thread_root == edition.thread_root);
        if affiche && self.brouillon.is_empty() && self.edition.is_none() {
            self.brouillon = refus.texte;
            self.edition = Some(edition);
        }
        None
    }

    /// Le message choisi au clavier dans le canal ou le fil affiché.
    pub fn message_choisi(&self) -> Option<&Message> {
        let vue = self.vue_active()?;
        let choisi = vue.choisi.as_ref()?;
        vue.timeline.items.iter().find(|m| &m.id == choisi)
    }

    /// Choisit le message précédent (`vers_le_haut`) ou suivant. Sous le
    /// dernier, plus aucun : la saisie reprend la main.
    fn choisir(&mut self, vers_le_haut: bool) {
        let Some(vue) = self.vue_active_mut() else { return };
        let ids: Vec<String> = vue.timeline.items.iter().filter(|m| m.est_un_message()).map(|m| m.id.clone()).collect();
        if ids.is_empty() {
            return;
        }
        let ici = vue.choisi.as_ref().and_then(|id| ids.iter().position(|i| i == id));
        vue.choisi = match (ici, vers_le_haut) {
            (None, _) if vue.page.is_some() => vue.choisir_dans_la_page(vers_le_haut),
            (None, true) => ids.last().cloned(),
            (None, false) => None,
            (Some(i), true) => Some(ids[i.saturating_sub(1)].clone()),
            (Some(i), false) => ids.get(i + 1).cloned(),
        };
        vue.suivre_le_choisi();
    }

    /// Les canaux de l'équipe affichée, dans l'ordre de la liste.
    pub fn canaux(&self) -> Vec<&Canal> {
        let Some(equipe) = &self.equipe else { return Vec::new() };
        self.sections(equipe).into_iter().flat_map(|section| section.canaux).collect()
    }

    /// Les sections de l'équipe, le canal ouvert à sa place gelée (#928).
    pub fn sections(&self, equipe: &str) -> Vec<crate::canaux::Section<'_>> {
        self.salons.sections(equipe, self.tenu.as_ref())
    }

    /// Après une nouvelle liste ou un changement d'équipe : une équipe qui
    /// existe, un canal qu'elle montre.
    pub(crate) fn recaler(&mut self) {
        let equipes = self.salons.equipes();
        if !self.equipe.as_ref().is_some_and(|id| equipes.iter().any(|e| &e.id == id)) {
            let premiere = equipes.iter().find(|e| e.id != crate::canaux::AUTRES).or(equipes.first());
            self.equipe = premiere.map(|e| e.id.clone());
        }
        // Remplacé et sorti de la liste : le curseur suit sa nouvelle version (#1150).
        if let Some(id) = &self.canal
            && self.salons.a_sa_place(id) != id
        {
            self.montrer(self.salons.a_sa_place(id).to_owned());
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

    pub(crate) fn changer_d_equipe(&mut self, pas: isize) {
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
        self.suivre_la_saisie(|appli| appli.coller_ici(texte))
    }

    fn coller_ici(&mut self, texte: &str) -> Option<Action> {
        if matches!(self.session, Session::NeedsRecovery { .. })
            || (matches!(self.session, Session::Ready { .. }) && self.saisir_cle)
        {
            self.cle.0.push_str(texte.trim());
            return None;
        }
        if let (Session::Ready { .. }, Some(direct)) = (&self.session, self.direct.as_mut()) {
            match direct.a {
                Some(_) => direct.message.push_str(texte),
                None => direct.texte.push_str(texte.trim()),
            }
            return None;
        }
        if let (Session::Ready { .. }, Some(transfert)) = (&self.session, self.transfert.as_mut()) {
            // Pendant la confirmation, un collage ne change pas la destination.
            if transfert.vers.is_none() {
                transfert.aller.texte.push_str(texte.trim());
                transfert.aller.choisi = 0;
            }
            return None;
        }
        if let (Session::Ready { .. }, Some(choix)) = (&self.session, self.reaction.as_mut()) {
            choix.aller.texte.push_str(texte.trim());
            choix.aller.choisi = 0;
            return None;
        }
        if let (Session::Ready { .. }, Some(aller)) = (&self.session, self.aller.as_mut()) {
            aller.texte.push_str(texte.trim());
            aller.choisi = 0;
            return None;
        }
        if let (Session::Ready { .. }, Some(membres)) = (&self.session, self.membres.as_mut()) {
            membres.texte.push_str(texte.trim());
            membres.choisi = 0;
            return None;
        }
        if let (Session::Ready { .. }, Some(alertes)) = (&self.session, self.alertes.as_mut()) {
            alertes.texte.push_str(texte.trim());
            return None;
        }
        if let (Session::Ready { .. }, Some(parcours)) = (&self.session, self.parcours.as_mut()) {
            parcours.texte.push_str(texte.trim());
            parcours.choisi = 0;
            return None;
        }
        if let (Session::Ready { .. }, Some(recherche)) = (&self.session, self.recherche.as_mut()) {
            recherche.texte.push_str(texte.trim());
            return None;
        }
        if matches!(self.session, Session::Ready { .. }) && self.inviter.is_some() {
            self.coller_dans_l_invitation(texte);
            return None;
        }
        if self.suppression.is_some()
            || self.depart.is_some()
            || self.position.is_some()
            || self.partages.is_some()
            || self.vue_epingles.is_some()
            || self.rappel.is_some()
            || self.vote.is_some()
            || self.adresses.is_some()
            || self.cloture.is_some()
        {
            return None;
        }
        if let Some(creation) = self.creation.as_mut() {
            creation.ecrire(texte.trim());
            return None;
        }
        if let Some(nouveau) = self.nouveau_canal.as_mut().filter(|n| !n.en_cours) {
            nouveau.ecrire(texte.trim());
            return None;
        }
        if let Some(jointe) = self.jointe.as_mut() {
            jointe.texte.push_str(texte.trim());
            return None;
        }
        if matches!(self.session, Session::Ready { .. }) && self.zone != Zone::Liste {
            // Un terminal colle ses retours à la ligne en « \r ».
            self.ecrire_au_curseur(&texte.replace("\r\n", "\n").replace('\r', "\n"));
            return None;
        }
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

/// Lit le fichier et l'envoie (#937). Trop gros pour le serveur, il n'est même
/// pas lu. Rend l'avis, ou la question sur sa position.
async fn joindre(service: Arc<MatrixService>, envoi: Envoi) -> anyhow::Result<Evenement> {
    let nom = envoi.nom();
    // `Upload` du moteur.
    let description = serde_json::from_value(serde_json::json!({
        "id": nom,
        "roomId": envoi.room_id,
        "threadRoot": envoi.thread_root,
        "name": nom,
        "mimetype": fichiers::type_de(&envoi.chemin),
        "width": null,
        "height": null,
        "sendUncleaned": envoi.malgre_la_position,
    }))?;
    let limite = service.upload_limit().await?;
    let taille = tokio::fs::metadata(&envoi.chemin).await?.len();
    if taille > limite {
        let mo = |octets: u64| octets.div_ceil(1024 * 1024);
        anyhow::bail!("{} Mo, pour {} Mo au plus", mo(taille), mo(limite));
    }
    let octets = tokio::fs::read(&envoi.chemin).await?;
    let issue = service.send_file(description, octets).await?;
    Ok(if serde_json::to_value(issue)? == "uncleaned" {
        Evenement { nom: POSITION.to_owned(), json: serde_json::to_string(&envoi)? }
    } else {
        Evenement { nom: INFO.to_owned(), json: format!("{nom} est envoyé.") }
    })
}

/// Les mots-clés du compte, après une lecture ou un changement (#933).
fn rendre_les_mots(retour: &UnboundedSender<Evenement>, mots: anyhow::Result<Vec<String>>) {
    match mots {
        Ok(mots) => {
            let json = serde_json::to_string(&mots).unwrap_or_default();
            let _ = retour.send(Evenement { nom: MOTS.to_owned(), json });
        }
        Err(e) => {
            tracing::warn!("mots-clés : {e:#}");
            prevenir(retour, &Refus { avis: format!("Mots-clés : {e}"), ..Default::default() });
        }
    }
}

/// Une nouvelle à dire en bas de l'écran.
pub(crate) fn informer(retour: &UnboundedSender<Evenement>, texte: &str) {
    let _ = retour.send(Evenement { nom: INFO.to_owned(), json: texte.to_owned() });
}

/// Une liste de rappels ou de messages enregistrés, après une lecture ou un
/// changement (#944). Rend faux, et le dit, si le moteur a refusé.
fn rendre_les_gardes(
    retour: &UnboundedSender<Evenement>,
    nom: &str,
    liste: anyhow::Result<Vec<impl Serialize>>,
    refus: &str,
) -> bool {
    match liste {
        Ok(liste) => {
            let json = serde_json::to_string(&liste).unwrap_or_default();
            let _ = retour.send(Evenement { nom: nom.to_owned(), json });
            true
        }
        Err(e) => {
            tracing::warn!("{refus} : {e:#}");
            prevenir(retour, &Refus { avis: format!("{refus} : {e}"), ..Default::default() });
            false
        }
    }
}

/// Un refus du moteur, à dire à l'écran.
pub(crate) fn prevenir(retour: &UnboundedSender<Evenement>, refus: &Refus) {
    let json = serde_json::to_string(refus).unwrap_or_default();
    let _ = retour.send(Evenement { nom: AVIS.to_owned(), json });
}

/// Confie une action au moteur. Les erreurs arrivent par l'état de la session,
/// ou par [`AVIS`].
pub fn executer(service: &Arc<MatrixService>, retour: &UnboundedSender<Evenement>, action: Action) {
    // Un message prend sa place ici, avant sa tâche : deux tâches peuvent s'inverser (#1627).
    if let Some(action) = envois::lancer(service, retour, action) {
        confier(service, retour, action);
    }
}

/// Les actions qui ne sont pas des messages. À part d'[`executer`] : sans
/// optimisation, cette fonction prend une grande pile, qui s'ajouterait à celle
/// des envois.
fn confier(service: &Arc<MatrixService>, retour: &UnboundedSender<Evenement>, action: Action) {
    let service = service.clone();
    match action {
        Action::Suite(actions) => {
            for action in actions {
                executer(&service, retour, action);
            }
        }
        Action::Modifier { edition, texte } => {
            let retour = retour.clone();
            tokio::spawn(async move {
                let (markdown, mentions) = citations::rendre(&texte, &edition.citees);
                let mentions = mentions.and_then(|m| serde_json::from_value(m).ok());
                let Edition { room_id, thread_root, event_id, .. } = edition.clone();
                if let Err(e) = service.edit_message(room_id, thread_root, event_id, markdown, mentions).await {
                    tracing::warn!("modification : {e:#}");
                    let avis = format!("Modification non enregistrée : {e}");
                    prevenir(&retour, &Refus { avis, edition: Some(edition), texte, ..Default::default() });
                }
            });
        }
        Action::Renvoyer { room_id, thread_root, id } => {
            let retour = retour.clone();
            tokio::spawn(async move {
                if let Err(e) = service.resend_message(&room_id, thread_root.as_deref(), &id).await {
                    tracing::warn!("renvoi : {e:#}");
                    prevenir(&retour, &Refus { avis: format!("Message non renvoyé : {e}"), ..Default::default() });
                }
            });
        }
        Action::Supprimer(Suppression { room_id, thread_root, event_id, jamais_parti, .. }) => {
            let retour = retour.clone();
            tokio::spawn(async move {
                let fait = if jamais_parti {
                    service.discard_message(&room_id, thread_root.as_deref(), &event_id).await
                } else {
                    service.redact_message(room_id, thread_root, event_id).await
                };
                if let Err(e) = fait {
                    tracing::warn!("suppression : {e:#}");
                    prevenir(&retour, &Refus { avis: format!("Message non supprimé : {e}"), ..Default::default() });
                }
            });
        }
        Action::ChercherPersonnes(texte) => {
            let retour = retour.clone();
            tokio::spawn(async move {
                let reponse = match service.search_people(texte.clone()).await {
                    Ok(personnes) => serde_json::json!({ "texte": texte, "personnes": personnes }),
                    Err(e) => {
                        tracing::warn!("annuaire : {e:#}");
                        serde_json::json!({ "erreur": "La recherche dans l’annuaire a échoué. Réessayez avec Entrée." })
                    }
                };
                let _ = retour.send(Evenement { nom: DIRECT.to_owned(), json: reponse.to_string() });
            });
        }
        Action::TrouverDirect(user_id) => {
            let retour = retour.clone();
            tokio::spawn(async move {
                let reponse = match service.direct_room(user_id.clone()).await {
                    Ok(room_id) => serde_json::json!({ "userId": user_id, "roomId": room_id }),
                    Err(e) => {
                        tracing::warn!("conversation directe : {e:#}");
                        serde_json::json!({ "erreur": "La conversation n’a pas pu être ouverte." })
                    }
                };
                let _ = retour.send(Evenement { nom: DIRECT.to_owned(), json: reponse.to_string() });
            });
        }
        Action::DemarrerDirect { user_id, texte } => {
            let retour = retour.clone();
            tokio::spawn(async move {
                let reponse = match service.start_direct(user_id.clone(), texte).await {
                    Ok(room_id) => serde_json::json!({ "userId": user_id, "roomId": room_id }),
                    // Les erreurs du moteur sont déjà en français (« C'est votre propre compte. »).
                    Err(e) => serde_json::json!({ "erreur": format!("Envoi impossible : {e}") }),
                };
                let _ = retour.send(Evenement { nom: DIRECT.to_owned(), json: reponse.to_string() });
            });
        }
        Action::Mentions => {
            let retour = retour.clone();
            tokio::spawn(async move {
                // Une erreur arrive comme une liste illisible : l'écran le dit.
                let json = match service.mentions_list().await {
                    Ok(mentions) => serde_json::to_string(&mentions).unwrap_or_default(),
                    Err(e) => {
                        tracing::warn!("mentions : {e:#}");
                        "null".to_owned()
                    }
                };
                let _ = retour.send(Evenement { nom: MENTIONS.to_owned(), json });
            });
        }
        Action::Fils => {
            let retour = retour.clone();
            tokio::spawn(async move {
                // Une passe sur les salons peut suivre : la suite arrive par l'événement du moteur.
                let json = match service.participated_threads().await {
                    Ok(fils) => serde_json::to_string(&fils).unwrap_or_default(),
                    Err(e) => {
                        tracing::warn!("fils : {e:#}");
                        serde_json::json!({ "items": [], "loading": false }).to_string()
                    }
                };
                let _ = retour.send(Evenement { nom: FILS.to_owned(), json });
            });
        }
        Action::Rechercher { texte, room_id } => {
            let retour = retour.clone();
            tokio::spawn(async move {
                let reponse = match service.search_messages(texte.clone(), room_id.clone(), false).await {
                    Ok(found) => serde_json::json!({
                        "texte": texte, "roomId": room_id, "resultats": found.hits, "partiel": found.partial,
                    }),
                    Err(e) => {
                        tracing::warn!("recherche : {e:#}");
                        serde_json::json!({ "texte": texte, "roomId": room_id, "erreur": true })
                    }
                };
                let _ = retour.send(Evenement { nom: RESULTATS.to_owned(), json: reponse.to_string() });
            });
        }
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
        Action::Ouvrir { room_id, thread_root, fermer } => {
            let retour = retour.clone();
            tokio::spawn(async move {
                for (salon, fil) in fermer {
                    service.timeline_close(salon, fil).await;
                }
                // Le brouillon d'abord : l'ouverture peut attendre le réseau.
                match service.clone().draft_load(room_id.clone(), thread_root.clone()).await {
                    Ok(Some(garde)) => {
                        let (texte, citees) = citations::reprendre(&garde.text, garde.html.as_deref());
                        let brouillon =
                            Brouillon { room_id: room_id.clone(), thread_root: thread_root.clone(), texte, citees };
                        let json = serde_json::to_string(&brouillon).unwrap_or_default();
                        let _ = retour.send(Evenement { nom: BROUILLON.to_owned(), json });
                    }
                    Ok(None) => {}
                    Err(e) => tracing::warn!("brouillon : {e:#}"),
                }
                if let Err(e) = service.clone().timeline_open(room_id, thread_root).await {
                    tracing::warn!("ouverture : {e:#}");
                }
            });
        }
        Action::Enregistrer(event_id) => {
            let retour = retour.clone();
            tokio::spawn(async move {
                match service.media_save(event_id).await {
                    Ok(nom) => {
                        let json = format!("Enregistré dans Téléchargements : {nom}");
                        let _ = retour.send(Evenement { nom: INFO.to_owned(), json });
                    }
                    Err(e) => {
                        tracing::warn!("enregistrement : {e:#}");
                        prevenir(
                            &retour,
                            &Refus { avis: format!("Fichier non enregistré : {e}"), ..Default::default() },
                        );
                    }
                }
            });
        }
        Action::OuvrirLeFichier(event_id) => {
            let retour = retour.clone();
            tokio::spawn(async move {
                let avis = match enregistrer_et_ouvrir(service, event_id).await {
                    Ok(Suite::Ouvert(json)) => {
                        let _ = retour.send(Evenement { nom: INFO.to_owned(), json });
                        return;
                    }
                    Ok(Suite::Garde(avis)) => avis,
                    Err(e) => {
                        tracing::warn!("ouverture d'un fichier : {e:#}");
                        format!("Fichier ni enregistré ni ouvert : {e}")
                    }
                };
                prevenir(&retour, &Refus { avis, ..Default::default() });
            });
        }
        Action::Joindre(envoi) => {
            let retour = retour.clone();
            tokio::spawn(async move {
                let nom = envoi.nom();
                match joindre(service, envoi).await {
                    Ok(evenement) => {
                        let _ = retour.send(evenement);
                    }
                    Err(e) => {
                        tracing::warn!("fichier joint : {e:#}");
                        prevenir(
                            &retour,
                            &Refus { avis: format!("{nom} n’est pas parti : {e}"), ..Default::default() },
                        );
                    }
                }
            });
        }
        Action::Clore(Cloture { room_id, thread_root, event_id, .. }) => {
            let retour = retour.clone();
            tokio::spawn(async move {
                if let Err(e) = service.poll_end(room_id, thread_root, event_id).await {
                    tracing::warn!("clôture : {e:#}");
                    prevenir(&retour, &Refus { avis: format!("Sondage non clos : {e}"), ..Default::default() });
                }
            });
        }
        Action::SignalerLaSaisie { room_id, ecrit } => {
            tokio::spawn(async move {
                if let Err(e) = service.typing(room_id, ecrit).await {
                    tracing::debug!("signal de saisie : {e:#}");
                }
            });
        }
        Action::Voter(Vote { room_id, thread_root, event_id, coches, .. }) => {
            let retour = retour.clone();
            tokio::spawn(async move {
                if let Err(e) = service.poll_vote(room_id, thread_root, event_id, coches).await {
                    tracing::warn!("vote : {e:#}");
                    prevenir(&retour, &Refus { avis: format!("Vote non envoyé : {e}"), ..Default::default() });
                }
            });
        }
        Action::LireLesMembres(room_id) => {
            let retour = retour.clone();
            tokio::spawn(async move {
                let membres = service.members(room_id.clone()).await;
                if let Err(e) = &membres {
                    tracing::warn!("membres : {e:#}");
                }
                let membres = membres.ok();
                let droit = |lire: fn(&Members) -> bool| membres.as_ref().is_some_and(lire);
                let json = serde_json::json!({
                    "roomId": room_id,
                    "canMentionRoom": droit(|m| m.can_mention_room),
                    "canInvite": droit(|m| m.can_invite),
                    "externalAllowed": droit(|m| m.external_allowed),
                    "members": membres.as_ref().map(|m| &m.members),
                })
                .to_string();
                let _ = retour.send(Evenement { nom: membres::MEMBRES.to_owned(), json });
            });
        }
        Action::LireLesConnues { directs, equipe } => {
            let retour = retour.clone();
            tokio::spawn(async move {
                // Ce qui ne se lit pas manque à la liste ; l'annuaire reste.
                let lire = async |canaux| {
                    service.known_people(canaux).await.unwrap_or_else(|e| {
                        tracing::warn!("personnes connues : {e:#}");
                        Vec::new()
                    })
                };
                let ignorees = service.known_ignored().await.unwrap_or_else(|e| {
                    tracing::warn!("personnes ignorées : {e:#}");
                    Vec::new()
                });
                let json = serde_json::json!({
                    "directs": lire(directs).await,
                    "equipe": lire(equipe).await,
                    "ignorees": ignorees,
                })
                .to_string();
                let _ = retour.send(Evenement { nom: inviter::CONNUES.to_owned(), json });
            });
        }
        Action::ChercherAInviter(texte) => {
            let retour = retour.clone();
            tokio::spawn(async move {
                let personnes = service.search_people(texte.clone()).await;
                if let Err(e) = &personnes {
                    tracing::warn!("annuaire : {e:#}");
                }
                let json = serde_json::json!({ "texte": texte, "personnes": personnes.ok() }).to_string();
                let _ = retour.send(Evenement { nom: inviter::ANNUAIRE.to_owned(), json });
            });
        }
        Action::Inviter { room_id, personne } => {
            let retour = retour.clone();
            tokio::spawn(async move {
                let faite = service.invite(room_id.clone(), personne.user_id.clone(), personne.email.clone()).await;
                if let Err(e) = &faite {
                    tracing::warn!("invitation : {e:#}");
                }
                let erreur = faite.err().map(|e| e.to_string());
                let json = serde_json::json!({ "roomId": room_id, "personne": personne, "erreur": erreur }).to_string();
                let _ = retour.send(Evenement { nom: inviter::INVITE.to_owned(), json });
            });
        }
        Action::LireLesFichiers { room_id, plus_loin } => {
            let retour = retour.clone();
            tokio::spawn(async move {
                let trouves = service.room_files(room_id.clone(), plus_loin).await;
                if let Err(e) = &trouves {
                    tracing::warn!("fichiers du canal : {e:#}");
                }
                let json = serde_json::json!({ "roomId": room_id, "trouves": trouves.ok() }).to_string();
                let _ = retour.send(Evenement { nom: partages::FICHIERS.to_owned(), json });
            });
        }
        Action::Epingler { room_id, event_id, epingle } => {
            let retour = retour.clone();
            tokio::spawn(async move {
                let fait = service.set_pinned(room_id, event_id, epingle).await;
                if let Err(e) = &fait {
                    tracing::warn!("épinglés : {e:#}");
                }
                let erreur = fait.err().map(|e| e.to_string());
                let json = serde_json::json!({ "epingle": epingle, "erreur": erreur }).to_string();
                let _ = retour.send(Evenement { nom: epingles::EPINGLE.to_owned(), json });
            });
        }
        // Un fichier après l'autre : une longue liste ne presse pas l'antivirus.
        Action::Analyser(fichiers) => {
            let retour = retour.clone();
            tokio::spawn(async move {
                for event_id in fichiers {
                    let json = match service.media_scan(event_id.clone()).await {
                        Ok(verdict) => serde_json::json!({ "eventId": event_id, "verdict": verdict }),
                        Err(e) => {
                            tracing::warn!("antivirus : {e:#}");
                            serde_json::json!({ "eventId": event_id, "erreur": e.to_string() })
                        }
                    };
                    let _ = retour.send(Evenement { nom: partages::VERDICT.to_owned(), json: json.to_string() });
                }
            });
        }
        Action::LireLesGardes => {
            let retour = retour.clone();
            tokio::spawn(async move {
                let rappels = service.clone().reminders_list().await;
                rendre_les_gardes(&retour, gardes::RAPPELS, rappels, "Rappels non lus");
                let enregistres = service.saved_list().await;
                if enregistres.is_err() {
                    // Une liste illisible : la vue le dit.
                    let _ = retour.send(Evenement { nom: gardes::ENREGISTRES.to_owned(), json: "null".to_owned() });
                }
                rendre_les_gardes(&retour, gardes::ENREGISTRES, enregistres, "Messages enregistrés non lus");
            });
        }
        Action::Garder(garde) => {
            let retour = retour.clone();
            tokio::spawn(async move {
                // `SavedMessage` du moteur.
                let fait = async { service.saved_add(serde_json::from_value(serde_json::to_value(garde)?)?).await };
                if rendre_les_gardes(&retour, gardes::ENREGISTRES, fait.await, "Message non enregistré") {
                    informer(&retour, "Message enregistré : « g » depuis la liste le retrouve.");
                }
            });
        }
        Action::Rappeler(garde) => {
            let retour = retour.clone();
            tokio::spawn(async move {
                let quand = crate::messages::heure(garde.at, chrono::Local::now());
                // `Reminder` du moteur.
                let fait = async { service.reminder_add(serde_json::from_value(serde_json::to_value(garde)?)?).await };
                if rendre_les_gardes(&retour, gardes::RAPPELS, fait.await, "Rappel non enregistré") {
                    informer(&retour, &format!("Rappel : {quand}. Il sonne dans cette TUI, ouverte."));
                }
            });
        }
        Action::NePlusGarder(cle) => {
            let retour = retour.clone();
            tokio::spawn(async move {
                rendre_les_gardes(&retour, gardes::ENREGISTRES, service.saved_remove(cle).await, "Message non retiré")
            });
        }
        Action::OublierLeRappel(cle) => {
            let retour = retour.clone();
            tokio::spawn(async move {
                rendre_les_gardes(&retour, gardes::RAPPELS, service.reminder_remove(cle).await, "Rappel non retiré")
            });
        }
        Action::LireLesRapports => {
            let _ = retour.send(Evenement { nom: RAPPORTS.to_owned(), json: rapports::lire() });
        }
        Action::EnvoyerLesRapports(envoyer) => {
            if let Err(avis) = rapports::choisir(envoyer) {
                prevenir(retour, &Refus { avis, ..Default::default() });
            }
            // Relu même après un refus : couper vaut tout de suite, écrit ou non.
            let _ = retour.send(Evenement { nom: RAPPORTS.to_owned(), json: rapports::lire() });
        }
        Action::LireLesMots => {
            let retour = retour.clone();
            tokio::spawn(async move { rendre_les_mots(&retour, service.notify_keywords().await) });
        }
        Action::AjouterUnMot(mot) => {
            let retour = retour.clone();
            tokio::spawn(async move { rendre_les_mots(&retour, service.add_notify_keyword(mot).await) });
        }
        Action::RetirerUnMot(mot) => {
            let retour = retour.clone();
            tokio::spawn(async move { rendre_les_mots(&retour, service.remove_notify_keyword(mot).await) });
        }
        Action::Notifier { room_id, mode } => {
            let retour = retour.clone();
            tokio::spawn(async move {
                let avis = match service.set_notify_mode(room_id, mode).await {
                    Ok(true) => return,
                    Ok(false) => crate::alertes::ROOM_PERDU.to_owned(),
                    Err(e) => {
                        tracing::warn!("notifications du canal : {e:#}");
                        format!("Réglage non enregistré : {e}")
                    }
                };
                prevenir(&retour, &Refus { avis, ..Default::default() });
            });
        }
        Action::Parcourir(equipe) => {
            let retour = retour.clone();
            tokio::spawn(async move {
                let canaux = service.browse(equipe.clone()).await;
                if let Err(e) = &canaux {
                    tracing::warn!("canaux de l'équipe : {e:#}");
                }
                let json = serde_json::json!({ "equipe": equipe, "canaux": canaux.ok() }).to_string();
                let _ = retour.send(Evenement { nom: PARCOURS.to_owned(), json });
            });
        }
        Action::Rejoindre { room_id, via } => {
            let retour = retour.clone();
            tokio::spawn(async move {
                match service.join(room_id.clone(), via).await {
                    Ok(()) => {
                        let _ = retour.send(Evenement { nom: REJOINT.to_owned(), json: room_id });
                    }
                    Err(e) => {
                        tracing::warn!("rejoindre : {e:#}");
                        prevenir(&retour, &Refus { avis: format!("Canal non rejoint : {e}"), ..Default::default() });
                    }
                }
            });
        }
        Action::CreerUnCanal(demande) => creer::creer(service, retour.clone(), demande),
        Action::Quitter { room_id, nom } => {
            let retour = retour.clone();
            tokio::spawn(async move {
                match service.leave(room_id).await {
                    Ok(()) => informer(&retour, &format!("Vous avez quitté {nom}.")),
                    Err(e) => {
                        tracing::warn!("départ : {e:#}");
                        prevenir(&retour, &Refus { avis: format!("{nom} : {e}"), ..Default::default() });
                    }
                }
            });
        }
        Action::Refuser(room_id) => {
            let retour = retour.clone();
            tokio::spawn(async move {
                if let Err(e) = service.leave(room_id).await {
                    tracing::warn!("invitation : {e:#}");
                    prevenir(&retour, &Refus { avis: format!("Invitation non refusée : {e}"), ..Default::default() });
                }
            });
        }
        Action::Marquer { room_id, non_lu } => {
            let retour = retour.clone();
            tokio::spawn(async move {
                let fait = if non_lu {
                    service.set_marked_unread(room_id, true).await
                } else {
                    service.mark_read(room_id, None).await
                };
                if let Err(e) = fait {
                    tracing::warn!("non lu : {e:#}");
                    prevenir(&retour, &Refus { avis: format!("Canal non marqué : {e}"), ..Default::default() });
                }
            });
        }
        Action::Ranger { room_id, place } => {
            let retour = retour.clone();
            tokio::spawn(async move {
                if let Err(e) = service.set_channel_section(room_id, place.to_owned()).await {
                    tracing::warn!("rangement : {e:#}");
                    prevenir(&retour, &Refus { avis: format!("Canal non rangé : {e}"), ..Default::default() });
                }
            });
        }
        Action::GarderBrouillon(brouillon) => {
            tokio::spawn(garder_brouillon(service, brouillon));
        }
        Action::Fermer { room_id, thread_root } => {
            tokio::spawn(async move { service.timeline_close(room_id, thread_root).await });
        }
        Action::Remonter { room_id, thread_root } => {
            tokio::spawn(async move {
                if let Err(e) = service.timeline_paginate(room_id, thread_root).await {
                    tracing::warn!("messages plus anciens : {e:#}");
                }
            });
        }
        Action::Viser { room_id, event_id } => {
            let retour = retour.clone();
            tokio::spawn(async move {
                if let Err(e) = service.timeline_focus(room_id, event_id).await {
                    tracing::warn!("message trouvé : {e:#}");
                    prevenir(
                        &retour,
                        &Refus { avis: format!("Impossible d’aller à ce message : {e}"), ..Default::default() },
                    );
                }
            });
        }
        Action::OuvrirLeLien(url) => {
            if let Err(e) = hote::ouvrir(url.as_str()) {
                tracing::warn!("lien : {e:#}");
                prevenir(retour, &Refus { avis: format!("Lien non ouvert : {e}"), ..Default::default() });
            }
        }
        Action::Avancer { room_id } => {
            tokio::spawn(async move {
                if let Err(e) = service.timeline_paginate_forward(room_id).await {
                    tracing::warn!("messages suivants : {e:#}");
                }
            });
        }
        // Déjà confiés au moteur par `preparer`.
        Action::AuDirect { .. }
        | Action::Envoyer { .. }
        | Action::EnvoyerUneAction { .. }
        | Action::Repondre(_)
        | Action::CreerUnSondage(_)
        | Action::Transferer { .. } => {}
        Action::Reagir { room_id, thread_root, event_id, cle } => {
            tokio::spawn(async move {
                if let Err(e) = service.toggle_reaction(room_id, thread_root, event_id, cle).await {
                    tracing::warn!("réaction : {e:#}");
                }
            });
        }
        Action::Recuperer(cle) => {
            // L'écran de la clé lit l'erreur dans l'état de la session. L'app déjà ouverte
            // le reste, et la dit dans un avis (#1610). Le moteur l'a mise au journal.
            let retour = retour.clone();
            tokio::spawn(async move {
                if let Err(e) = service.recover(cle.0).await
                    && matches!(service.session_state(), alpaga_moteur::model::SessionState::Ready { .. })
                {
                    prevenir(&retour, &Refus { avis: e.to_string(), ..Default::default() });
                }
            });
        }
        Action::Verifier => {
            tokio::spawn(async move {
                if let Err(e) = service.verification_start().await {
                    tracing::warn!("vérification : {e:#}");
                }
            });
        }
        Action::ConfirmerEmojis => {
            tokio::spawn(async move {
                if let Err(e) = service.verification_confirm().await {
                    tracing::warn!("vérification : {e:#}");
                }
            });
        }
        Action::EmojisDifferents => {
            tokio::spawn(async move {
                if let Err(e) = service.verification_mismatch().await {
                    tracing::warn!("vérification : {e:#}");
                }
            });
        }
        Action::AnnulerVerification => {
            tokio::spawn(async move { service.verification_cancel().await });
        }
        Action::Lu { room_id, thread_root } => {
            tokio::spawn(async move {
                if let Err(e) = service.mark_read(room_id, thread_root).await {
                    tracing::warn!("lu : {e:#}");
                }
            });
        }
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
            recu(SessionState::NeedsRecovery { user_id: "@agent:serveur".into(), error: None, other_server: false }),
            Session::NeedsRecovery { user_id: "@agent:serveur".into(), error: None }
        );
        assert_eq!(
            recu(SessionState::Ready {
                user_id: "@agent:serveur".into(),
                display_name: "Agent".into(),
                avatar: None,
                verified: true,
                keys_missing: false,
                other_server: false,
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
        // « bêta », non lu, est en tête, dans « Non lus » (#928).
        assert_eq!(appli.canal.as_deref(), Some("!b"));
        assert_eq!(appli.canaux()[0].mentions, 2);
        appli.touche(touche(KeyCode::Down));
        assert_eq!(appli.canal.as_deref(), Some("!a"));
        appli.touche(touche(KeyCode::Down));
        assert_eq!(appli.canal.as_deref(), Some("!b"), "la liste boucle");
        appli.touche(touche(KeyCode::Tab));
        // Équipes : Autres canaux (un canal rangé nulle part), Équipe 1, Équipe 2.
        assert_eq!((appli.equipe.as_deref(), appli.canal.as_deref()), (Some("!e2"), Some("!c")));
        appli.touche(touche(KeyCode::BackTab));
        appli.touche(touche(KeyCode::BackTab));
        assert_eq!((appli.equipe.as_deref(), appli.canal.as_deref()), (Some(crate::canaux::AUTRES), Some("!orphelin")));
    }

    /// La recherche (#679) : « / », le texte, les résultats du moteur, puis le
    /// canal du résultat choisi, et son fil, dans l'équipe qui le montre.
    #[test]
    fn recherche_puis_resultat() {
        let mut appli = Appli::new();
        appli.session = Session::Ready {
            user_id: "@agent:serveur".into(),
            display_name: "Agent".into(),
            verified: true,
            keys_missing: false,
        };
        let rooms = serde_json::json!({
            "teams": [{"id": "!e1", "name": "Équipe 1"}, {"id": "!e2", "name": "Équipe 2"}],
            "channels": [
                {"id": "!a", "teamIds": ["!e1"], "name": "alpha", "kind": "team"},
                {"id": "!c", "teamIds": ["!e2"], "name": "gamma", "kind": "team"}
            ],
        });
        appli.recevoir("rooms", &rooms.to_string());
        assert_eq!(appli.equipe.as_deref(), Some("!e1"));

        assert_eq!(appli.touche(touche(KeyCode::Char('/'))), None);
        for c in "réunion".chars() {
            appli.touche(touche(KeyCode::Char(c)));
        }
        assert_eq!(
            appli.touche(touche(KeyCode::Enter)),
            Some(Action::Rechercher { texte: "réunion".into(), room_id: None })
        );
        assert_eq!(appli.touche(touche(KeyCode::Enter)), None, "une recherche à la fois");

        // La réponse, comme `executer` la renvoie (`SavedMessage` du moteur).
        let reponse = serde_json::json!({
            "texte": "réunion",
            "resultats": [
                {"key": "k1", "roomId": "!a", "threadRoot": null, "sender": "@x:s", "senderName": "Camille",
                 "body": "La réunion est à 10 h", "ts": 1_766_000_000_000u64},
                {"key": "k2", "roomId": "!c", "threadRoot": "$racine", "sender": "@y:s", "senderName": "Dominique",
                 "body": "Compte rendu de la réunion", "ts": 1_765_000_000_000u64}
            ]
        });
        assert_eq!(appli.recevoir(RESULTATS, &reponse.to_string()), None);
        let recherche = appli.recherche.as_ref().unwrap();
        assert_eq!((recherche.en_cours.is_some(), recherche.resultats.len()), (false, 2));
        assert_eq!(recherche.resultats[1].thread_root.as_deref(), Some("$racine"));

        appli.touche(touche(KeyCode::Down));
        appli.touche(touche(KeyCode::Down));
        assert_eq!(appli.recherche.as_ref().unwrap().choisi, 1, "pas au-delà du dernier");
        assert_eq!(
            appli.touche(touche(KeyCode::Enter)),
            Some(Action::Suite(vec![
                Action::Ouvrir { room_id: "!c".into(), thread_root: None, fermer: vec![] },
                Action::Ouvrir { room_id: "!c".into(), thread_root: Some("$racine".into()), fermer: vec![] },
            ]))
        );
        assert_eq!(appli.recherche, None);
        assert_eq!((appli.equipe.as_deref(), appli.canal.as_deref()), (Some("!e2"), Some("!c")));
        assert_eq!(appli.zone, Zone::Fil);

        // Une nouvelle recherche, puis Échap : la liste reprend la main.
        appli.zone = Zone::Liste;
        appli.touche(touche(KeyCode::Char('/')));
        appli.coller("  budget ");
        assert_eq!(appli.recherche.as_ref().unwrap().texte, "budget");
        appli.touche(touche(KeyCode::Esc));
        assert_eq!(appli.recherche, None);
    }

    /// Dans un canal (#1887) : Ctrl+S cherche dans lui seul, Tab partout.
    #[test]
    fn recherche_dans_le_canal_ouvert() {
        let ecran = |appli: &Appli| {
            let mut terminal = ratatui::Terminal::new(ratatui::backend::TestBackend::new(160, 24)).unwrap();
            terminal.draw(|frame| crate::vue::dessiner(frame, appli)).unwrap();
            terminal.backend().buffer().content().iter().map(|case| case.symbol()).collect::<String>()
        };
        let demande = |room_id: Option<&str>| {
            Some(Action::Rechercher { texte: "budget".into(), room_id: room_id.map(str::to_owned) })
        };
        let trouve = |room_id: &str, fil: Option<&str>, corps: &str| {
            serde_json::json!({"key": "$k", "roomId": room_id, "threadRoot": fil, "senderName": "Camille",
                "body": corps, "ts": 1_766_000_000_000u64})
        };
        let reponse = |room_id: Option<&str>, resultats: Vec<serde_json::Value>, partiel: bool| {
            serde_json::json!({"texte": "budget", "roomId": room_id, "resultats": resultats, "partiel": partiel})
                .to_string()
        };
        let mut appli = Appli::new();
        appli.session = Session::Ready {
            user_id: "@agent:exemple.fr".into(),
            display_name: "Agent".into(),
            verified: true,
            keys_missing: false,
        };
        appli.recevoir(
            "rooms",
            r#"{"channels": [{"id": "!a", "name": "alpha", "kind": "team"}, {"id": "!b", "name": "bêta", "kind": "team"}]}"#,
        );
        appli.touche(touche(KeyCode::Enter));
        assert_eq!(appli.zone, Zone::Canal);
        appli.coller("à finir");
        let ctrl_s = || KeyEvent::new(KeyCode::Char('s'), KeyModifiers::CONTROL);

        assert_eq!(appli.touche(ctrl_s()), None);
        let vu = ecran(&appli);
        assert!(vu.contains("Rechercher dans «\u{a0}alpha\u{a0}»") && vu.contains("Tab : tous les canaux"), "{vu}");
        appli.coller("budget");
        assert_eq!(appli.touche(touche(KeyCode::Enter)), demande(Some("!a")));

        // Élargie avant la réponse : celle du canal ne s'affiche pas comme celle de tous.
        assert_eq!(appli.touche(touche(KeyCode::Tab)), demande(None));
        appli.recevoir(RESULTATS, &reponse(Some("!a"), vec![trouve("!a", None, "ici")], false));
        let vu = ecran(&appli);
        assert!(vu.contains("Rechercher dans tous les canaux") && vu.contains("Recherche…"), "{vu}");
        assert!(vu.contains("Tab : ce canal seul") && !vu.contains("ici"), "{vu}");
        appli.recevoir(RESULTATS, &reponse(None, vec![trouve("!b", None, "ailleurs")], true));
        let vu = ecran(&appli);
        assert!(vu.contains("ailleurs") && vu.contains("Les 1 plus récents ; ajoutez un mot"), "{vu}");

        // Échap revient au canal, où la saisie attend. Une réponse en retard ne rouvre rien.
        assert_eq!(appli.touche(touche(KeyCode::Esc)), None);
        appli.recevoir(RESULTATS, &reponse(None, vec![trouve("!b", None, "ailleurs")], false));
        assert_eq!((appli.zone, appli.brouillon.as_str(), appli.recherche.is_none()), (Zone::Canal, "à finir", true));

        // Entrée va au message trouvé, ici dans un fil du canal.
        appli.touche(ctrl_s());
        appli.coller("budget");
        assert_eq!(appli.touche(touche(KeyCode::Enter)), demande(Some("!a")));
        appli.recevoir(RESULTATS, &reponse(Some("!a"), vec![trouve("!a", Some("$racine"), "ici")], false));
        assert!(ecran(&appli).contains("1 résultat"));
        let ouvrir = Action::Ouvrir { room_id: "!a".into(), thread_root: Some("$racine".into()), fermer: vec![] };
        let Some(Action::Suite(suite)) = appli.touche(touche(KeyCode::Enter)) else { panic!("rien ne s'ouvre") };
        // Le message commencé est gardé d'abord.
        assert!(matches!(&suite[0], Action::GarderBrouillon(b) if b.texte == "à finir"), "{suite:?}");
        assert_eq!(suite[1..], [Action::Suite(vec![ouvrir])]);
        assert_eq!(appli.zone, Zone::Fil);

        // Depuis ce fil, la recherche est celle du canal, et Échap y revient.
        appli.touche(ctrl_s());
        assert_eq!(appli.recherche.as_ref().unwrap().portee(), Some("!a"));
        assert_eq!(appli.touche(touche(KeyCode::Tab)), None, "rien à chercher encore");
        assert_eq!(appli.recherche.as_ref().unwrap().portee(), None);
        appli.touche(touche(KeyCode::Esc));
        assert_eq!(appli.zone, Zone::Fil);

        // Depuis la liste, la recherche est déjà partout.
        appli.zone = Zone::Liste;
        appli.touche(touche(KeyCode::Char('/')));
        appli.coller("budget");
        assert_eq!(appli.touche(touche(KeyCode::Tab)), None);
        assert!(!ecran(&appli).contains("Tab : ce canal seul"));
        assert_eq!(appli.touche(touche(KeyCode::Enter)), demande(None));
    }

    /// Une conversation directe (#934) : chercher, choisir, puis ouvrir celle
    /// qui existe, ou écrire le premier message, qui la crée.
    #[test]
    fn conversation_directe() {
        let mut appli = Appli::new();
        appli.session = Session::Ready {
            user_id: "@agent:serveur".into(),
            display_name: "Agent".into(),
            verified: true,
            keys_missing: false,
        };
        let rooms = serde_json::json!({
            "channels": [{"id": "!a", "teamIds": [], "name": "Camille", "kind": "dm"}],
        });
        appli.recevoir("rooms", &rooms.to_string());
        let taper = |appli: &mut Appli, texte: &str| {
            for c in texte.chars() {
                appli.touche(touche(KeyCode::Char(c)));
            }
        };

        appli.touche(touche(KeyCode::Char('n')));
        taper(&mut appli, "Ca");
        assert_eq!(appli.touche(touche(KeyCode::Enter)), Some(Action::ChercherPersonnes("Ca".into())));
        assert_eq!(appli.touche(touche(KeyCode::Enter)), None, "une demande à la fois");
        let personnes = serde_json::json!({
            "texte": "Ca",
            "personnes": [
                {"userId": "@camille:serveur", "name": "Camille", "external": false},
                {"userId": null, "name": "adresse@exemple.fr", "email": "adresse@exemple.fr"},
                {"userId": "@carole:externe", "name": "Carole", "external": true}
            ]
        });
        assert_eq!(appli.recevoir(DIRECT, &personnes.to_string()), None);
        assert_eq!(appli.direct.as_ref().unwrap().personnes.len(), 2, "sans l'adresse sans compte");

        // Une conversation existe : elle s'ouvre.
        assert_eq!(appli.touche(touche(KeyCode::Enter)), Some(Action::TrouverDirect("@camille:serveur".into())));
        let trouvee = serde_json::json!({"userId": "@camille:serveur", "roomId": "!a"});
        assert_eq!(
            appli.recevoir(DIRECT, &trouvee.to_string()),
            Some(Action::Ouvrir { room_id: "!a".into(), thread_root: None, fermer: vec![] })
        );
        assert_eq!(appli.direct, None);

        // Aucune : le premier message la crée ; une erreur se lit, puis on réessaie.
        appli.zone = Zone::Liste;
        appli.touche(touche(KeyCode::Char('n')));
        appli.coller(" Ca ");
        appli.touche(touche(KeyCode::Enter));
        appli.recevoir(DIRECT, &personnes.to_string());
        appli.touche(touche(KeyCode::Down));
        assert_eq!(appli.touche(touche(KeyCode::Enter)), Some(Action::TrouverDirect("@carole:externe".into())));
        appli.recevoir(DIRECT, &serde_json::json!({"userId": "@carole:externe", "roomId": null}).to_string());
        assert_eq!(appli.direct.as_ref().unwrap().a.as_ref().map(|p| p.name.as_str()), Some("Carole"));
        taper(&mut appli, "Bonjour");
        let demarrer = Some(Action::DemarrerDirect { user_id: "@carole:externe".into(), texte: "Bonjour".into() });
        assert_eq!(appli.touche(touche(KeyCode::Enter)), demarrer);
        appli.recevoir(DIRECT, r#"{"erreur": "Envoi impossible : réseau"}"#);
        assert_eq!(appli.direct.as_ref().unwrap().erreur.as_deref(), Some("Envoi impossible : réseau"));
        assert_eq!(appli.touche(touche(KeyCode::Enter)), demarrer);
        assert_eq!(
            appli.recevoir(DIRECT, &serde_json::json!({"userId": "@carole:externe", "roomId": "!nouveau"}).to_string()),
            Some(Action::Ouvrir { room_id: "!nouveau".into(), thread_root: None, fermer: vec![("!a".into(), None)] })
        );

        // Échap revient au choix de la personne, puis referme.
        appli.zone = Zone::Liste;
        appli.touche(touche(KeyCode::Char('n')));
        appli.touche(touche(KeyCode::Esc));
        assert_eq!(appli.direct, None);
    }

    /// La vue « Mentions » (#931) : « m », la liste du moteur, puis le
    /// message choisi dans son fil ; une liste illisible est dite.
    #[test]
    fn mentions_recues() {
        let mut appli = Appli::new();
        appli.session = Session::Ready {
            user_id: "@agent:serveur".into(),
            display_name: "Agent".into(),
            verified: true,
            keys_missing: false,
        };
        let rooms = serde_json::json!({
            "teams": [{"id": "!e1", "name": "Équipe 1"}, {"id": "!e2", "name": "Équipe 2"}],
            "channels": [
                {"id": "!a", "teamIds": ["!e1"], "name": "alpha", "kind": "team"},
                {"id": "!c", "teamIds": ["!e2"], "name": "gamma", "kind": "team"}
            ],
        });
        appli.recevoir("rooms", &rooms.to_string());
        // Fermée, la vue ne garde rien de l'événement du moteur.
        assert_eq!(appli.recevoir(MENTIONS, "[]"), None);
        assert_eq!(appli.mentions, None);

        assert_eq!(appli.touche(touche(KeyCode::Char('m'))), Some(Action::Mentions));
        assert!(!appli.mentions.as_ref().unwrap().recue);
        // Comme le moteur l'envoie (`SavedMessage`), les plus récentes d'abord.
        let liste = serde_json::json!([
            {"key": "k1", "roomId": "!a", "threadRoot": null, "sender": "@x:s", "senderName": "Camille",
             "body": "@Agent tu peux relire ?", "ts": 1_766_000_000_000u64},
            {"key": "k2", "roomId": "!c", "threadRoot": "$racine", "sender": "@y:s", "senderName": "Dominique",
             "body": "Merci @Agent", "ts": 1_765_000_000_000u64}
        ]);
        assert_eq!(appli.recevoir(MENTIONS, &liste.to_string()), None);
        let vue = appli.mentions.as_ref().unwrap();
        assert_eq!((vue.recue, vue.erreur, vue.mentions.len()), (true, false, 2));

        appli.touche(touche(KeyCode::Down));
        assert_eq!(
            appli.touche(touche(KeyCode::Enter)),
            Some(Action::Suite(vec![
                Action::Ouvrir { room_id: "!c".into(), thread_root: None, fermer: vec![] },
                Action::Ouvrir { room_id: "!c".into(), thread_root: Some("$racine".into()), fermer: vec![] },
            ]))
        );
        assert_eq!(appli.mentions, None);
        assert_eq!((appli.equipe.as_deref(), appli.zone), (Some("!e2"), Zone::Fil));

        appli.zone = Zone::Liste;
        appli.touche(touche(KeyCode::Char('m')));
        appli.recevoir(MENTIONS, "null");
        assert!(appli.mentions.as_ref().unwrap().erreur);
        appli.touche(touche(KeyCode::Esc));
        assert_eq!(appli.mentions, None);
    }

    /// « Aller à » (Ctrl+K, #950) : de partout, le nom tapé sans casse ni
    /// accents, ceux qui commencent par lui d'abord, puis le canal ouvert dans
    /// son équipe. Ctrl+K ne s'écrit pas dans la saisie du canal.
    #[test]
    fn aller_a_un_canal() {
        let mut appli = Appli::new();
        appli.session = Session::Ready {
            user_id: "@agent:serveur".into(),
            display_name: "Agent".into(),
            verified: true,
            keys_missing: false,
        };
        let rooms = serde_json::json!({
            "teams": [{"id": "!e1", "name": "Équipe 1"}, {"id": "!e2", "name": "Équipe 2"}],
            "channels": [
                {"id": "!a", "teamIds": ["!e1"], "name": "Alpha", "kind": "team", "order": 5},
                {"id": "!b", "teamIds": ["!e2"], "name": "Palpitant", "kind": "team", "order": 1},
                {"id": "!c", "teamIds": ["!e2"], "name": "gamma", "kind": "team", "order": 2},
                {"id": "!i", "teamIds": ["!e2"], "name": "alpes", "kind": "team", "invited": true}
            ],
        });
        appli.recevoir("rooms", &rooms.to_string());
        appli.touche(touche(KeyCode::Enter));
        for c in "brouillon".chars() {
            appli.touche(touche(KeyCode::Char(c)));
        }

        let ctrl_k = KeyEvent::new(KeyCode::Char('k'), KeyModifiers::CONTROL);
        assert_eq!(appli.touche(ctrl_k), None);
        assert!(appli.aller.is_some());
        assert_eq!(appli.brouillon, "brouillon");
        let noms = |appli: &Appli| appli.destinations().iter().map(|c| c.name.clone()).collect::<Vec<_>>();
        assert_eq!(noms(&appli), ["Palpitant", "gamma", "Alpha"], "sans texte, les plus récents");
        for c in "ÂLP".chars() {
            appli.touche(touche(KeyCode::Char(c)));
        }
        assert_eq!(noms(&appli), ["Alpha", "Palpitant"], "le début du nom d'abord, sans les invitations");
        appli.touche(touche(KeyCode::Down));
        appli.touche(touche(KeyCode::Down));
        assert_eq!(appli.aller.as_ref().unwrap().choisi, 1, "pas au-delà du dernier");
        let garde = Brouillon { room_id: "!a".into(), thread_root: None, texte: "brouillon".into(), citees: vec![] };
        assert_eq!(
            appli.touche(touche(KeyCode::Enter)),
            Some(Action::Suite(vec![
                Action::GarderBrouillon(garde),
                Action::Ouvrir { room_id: "!b".into(), thread_root: None, fermer: vec![("!a".into(), None)] }
            ]))
        );
        assert!(appli.brouillon.is_empty());
        assert_eq!(appli.aller, None);
        assert_eq!((appli.equipe.as_deref(), appli.canal.as_deref()), (Some("!e2"), Some("!b")));

        // Échap referme sans rien ouvrir ; un collage va dans le nom.
        appli.touche(ctrl_k);
        appli.coller(" gam ");
        assert_eq!(noms(&appli), ["gamma"]);
        appli.touche(touche(KeyCode::Esc));
        assert_eq!(appli.aller, None);
    }

    /// La vue « Fils » (#930) : « f », la liste du moteur, non lus d'abord,
    /// puis le fil choisi dans son canal et son équipe.
    #[test]
    fn fils_suivis() {
        let mut appli = Appli::new();
        appli.session = Session::Ready {
            user_id: "@agent:serveur".into(),
            display_name: "Agent".into(),
            verified: true,
            keys_missing: false,
        };
        let rooms = serde_json::json!({
            "teams": [{"id": "!e1", "name": "Équipe 1"}, {"id": "!e2", "name": "Équipe 2"}],
            "channels": [
                {"id": "!a", "teamIds": ["!e1"], "name": "alpha", "kind": "team"},
                {"id": "!c", "teamIds": ["!e2"], "name": "gamma", "kind": "team"}
            ],
        });
        appli.recevoir("rooms", &rooms.to_string());

        assert_eq!(appli.touche(touche(KeyCode::Char('f'))), Some(Action::Fils));
        assert!(appli.fils.as_ref().unwrap().en_cours);
        // Comme le moteur l'envoie (`ParticipatedUpdate`) : le plus récent d'abord.
        let racine = |id: &str, corps: &str| {
            serde_json::json!({"id": id, "eventId": format!("${id}"), "senderName": "Camille", "body": corps,
                               "kind": "text", "ts": 1_766_000_000_000u64, "thread": {"count": 2}})
        };
        let recus = serde_json::json!({
            "items": [
                {"roomId": "!a", "root": racine("r1", "Lu"), "unread": false},
                {"roomId": "!c", "root": racine("r2", "Pas lu"), "unread": true}
            ],
            "loading": true
        });
        assert_eq!(appli.recevoir(FILS, &recus.to_string()), None);
        let liste = appli.fils.as_ref().unwrap();
        assert_eq!(liste.fils.iter().map(|f| f.root.body.as_str()).collect::<Vec<_>>(), ["Pas lu", "Lu"]);
        assert!(liste.en_cours && liste.recue);

        // Le fil de l'autre équipe s'ouvre depuis cette équipe (#1650).
        assert_eq!(appli.touche(touche(KeyCode::Tab)), None);
        assert_eq!(
            appli.touche(touche(KeyCode::Enter)),
            Some(Action::Suite(vec![
                Action::Ouvrir { room_id: "!c".into(), thread_root: None, fermer: vec![] },
                Action::Ouvrir { room_id: "!c".into(), thread_root: Some("$r2".into()), fermer: vec![] },
            ]))
        );
        assert_eq!(appli.fils, None);
        assert_eq!((appli.equipe.as_deref(), appli.zone), (Some("!e2"), Zone::Fil));

        // Fermée, la liste ne suit plus les événements du moteur.
        assert_eq!(appli.recevoir(FILS, &recus.to_string()), None);
        assert_eq!(appli.fils, None);
        appli.zone = Zone::Liste;
        appli.touche(touche(KeyCode::Char('f')));
        appli.touche(touche(KeyCode::Esc));
        assert_eq!(appli.fils, None);
    }

    /// Ouvrir un canal, lire, choisir un message, ouvrir son fil, y répondre,
    /// puis tout refermer.
    #[test]
    fn canal_fil_et_envoi() {
        let mut appli = Appli::new();
        appli.session = Session::Ready {
            user_id: "@agent:serveur".into(),
            display_name: "Agent".into(),
            verified: true,
            keys_missing: false,
        };
        let rooms = serde_json::json!({
            "teams": [],
            "channels": [{"id": "!s", "teamIds": [], "name": "salon", "kind": "team"}],
        });
        appli.recevoir("rooms", &rooms.to_string());
        assert_eq!(
            appli.touche(touche(KeyCode::Enter)),
            Some(Action::Ouvrir { room_id: "!s".into(), thread_root: None, fermer: vec![] })
        );
        assert_eq!(appli.zone, Zone::Canal);

        // Les messages arrivent : le canal est lu, une fois par nouveau message.
        let timeline = |ids: &[&str]| {
            let items: Vec<_> = ids
                .iter()
                .map(|id| serde_json::json!({"id": id, "eventId": format!("${id}"), "senderName": "Camille", "body": id, "kind": "text"}))
                .collect();
            serde_json::json!({"roomId": "!s", "threadRoot": null, "items": items, "atStart": true}).to_string()
        };
        let lu = Some(Action::Lu { room_id: "!s".into(), thread_root: None });
        assert_eq!(appli.recevoir("timeline", &timeline(&["m1", "m2"])), lu);
        assert_eq!(appli.recevoir("timeline", &timeline(&["m1", "m2"])), None);
        assert_eq!(appli.recevoir("timeline", &timeline(&["m1", "m2", "m3"])), lu);
        // Ceux d'un autre canal ne changent rien.
        let ailleurs = timeline(&["x"]).replace("!s", "!autre");
        assert_eq!(appli.recevoir("timeline", &ailleurs), None);
        assert_eq!(appli.canal_ouvert.as_ref().unwrap().timeline.items.len(), 3);

        // Le début de l'historique est là : rien de plus ancien à charger.
        assert_eq!(appli.touche(touche(KeyCode::PageUp)), None);
        // ↑ choisit le dernier message, puis le précédent.
        appli.touche(touche(KeyCode::Up));
        appli.touche(touche(KeyCode::Up));
        assert_eq!(appli.canal_ouvert.as_ref().unwrap().choisi.as_deref(), Some("m2"));
        // 1 à 6 basculent les réactions rapides sur le message choisi (#929).
        let reagir = |cle: &str| {
            Some(Action::Reagir { room_id: "!s".into(), thread_root: None, event_id: "$m2".into(), cle: cle.into() })
        };
        assert_eq!(appli.touche(touche(KeyCode::Char('1'))), reagir("👍"));
        assert_eq!(appli.touche(touche(KeyCode::Char('6'))), reagir("✅"));
        assert!(appli.brouillon.is_empty());
        assert_eq!(
            appli.touche(touche(KeyCode::Enter)),
            Some(Action::Ouvrir { room_id: "!s".into(), thread_root: Some("$m2".into()), fermer: vec![] })
        );
        assert_eq!(appli.zone, Zone::Fil);

        // « q » s'écrit dans la réponse ; Entrée l'envoie dans le fil.
        for c in "quoi ?".chars() {
            appli.touche(touche(KeyCode::Char(c)));
        }
        assert!(!appli.quitter);
        assert_eq!(
            appli.touche(touche(KeyCode::Enter)),
            Some(Action::Envoyer {
                room_id: "!s".into(),
                thread_root: Some("$m2".into()),
                texte: "quoi ?".into(),
                citees: vec![]
            })
        );
        assert!(appli.brouillon.is_empty());

        // Échap ferme le fil, puis le canal.
        assert_eq!(
            appli.touche(touche(KeyCode::Esc)),
            Some(Action::Fermer { room_id: "!s".into(), thread_root: Some("$m2".into()) })
        );
        assert_eq!(appli.zone, Zone::Canal);
        // Le message choisi d'abord, puis le canal.
        assert_eq!(appli.touche(touche(KeyCode::Esc)), None);
        assert_eq!(
            appli.touche(touche(KeyCode::Esc)),
            Some(Action::Fermer { room_id: "!s".into(), thread_root: None })
        );
        assert_eq!(appli.zone, Zone::Liste);
        assert!(appli.canal_ouvert.is_none());
    }

    /// Signaler qu'on écrit (#1076) : jamais sans l'avoir activé, ni dans un fil
    /// ou en modifiant un message ; la fin se dit à l'envoi, vidé, ou parti.
    #[test]
    fn signaler_qu_on_ecrit() {
        let mut appli = Appli::new();
        appli.session = Session::Ready {
            user_id: "@agent:serveur".into(),
            display_name: "Agent".into(),
            verified: true,
            keys_missing: false,
        };
        appli.recevoir("rooms", r#"{"channels": [{"id": "!s", "name": "salon", "kind": "team"}]}"#);
        let ecrit = |ecrit| Action::SignalerLaSaisie { room_id: "!s".into(), ecrit };
        let timeline =
            r#"{"roomId": "!s", "items": [{"id": "m", "eventId": "$m", "own": true, "kind": "text", "body": "x"}]}"#;
        appli.touche(touche(KeyCode::Enter));
        appli.recevoir("timeline", timeline);
        // Coupé, comme au premier lancement.
        assert_eq!(appli.touche(touche(KeyCode::Char('a'))), None);
        appli.touche(touche(KeyCode::Backspace));
        appli.touche(touche(KeyCode::Esc));
        appli.touche(touche(KeyCode::Char('t')));

        appli.touche(touche(KeyCode::Enter));
        appli.recevoir("timeline", timeline);
        assert_eq!(appli.touche(touche(KeyCode::Char('a'))), Some(ecrit(true)));
        assert_eq!(appli.touche(touche(KeyCode::Char('b'))), None, "pas à chaque lettre");
        let envoi = Action::Envoyer { room_id: "!s".into(), thread_root: None, texte: "ab".into(), citees: vec![] };
        assert_eq!(appli.touche(touche(KeyCode::Enter)), Some(Action::Suite(vec![envoi, ecrit(false)])));
        // Un collage aussi ; Échap quitte le canal, et la pause y met fin.
        assert_eq!(appli.coller("collé"), Some(ecrit(true)));
        assert!(
            matches!(appli.touche(touche(KeyCode::Esc)), Some(Action::Suite(s)) if s.last() == Some(&ecrit(false)))
        );
        // Le brouillon rendu n'est pas une frappe.
        assert!(matches!(appli.touche(touche(KeyCode::Enter)), Some(Action::Ouvrir { .. })));
        assert_eq!(appli.touche(touche(KeyCode::Char('!'))), Some(ecrit(true)));
        assert_eq!(appli.saisie_en_pause(Instant::now()), None);
        let plus_tard = Instant::now() + std::time::Duration::from_secs(6);
        assert_eq!(appli.saisie_en_pause(plus_tard), Some(ecrit(false)));
        appli.touche(KeyEvent::new(KeyCode::Char('u'), KeyModifiers::CONTROL));

        // Ni en modifiant un message, ni dans un fil.
        appli.recevoir("timeline", timeline);
        appli.touche(touche(KeyCode::Up));
        appli.touche(touche(KeyCode::Char('e')));
        assert_eq!(appli.touche(touche(KeyCode::Char('y'))), None);
        appli.touche(touche(KeyCode::Esc));
        appli.touche(touche(KeyCode::Enter));
        assert_eq!(appli.zone, Zone::Fil);
        assert_eq!(appli.touche(touche(KeyCode::Char('z'))), None);
    }

    /// Une nouvelle mention sonne une fois (#949) ; ni celles d'avant le
    /// lancement, ni celle qu'on a sous les yeux, ni en « Ne pas déranger ».
    #[test]
    fn alerte_a_une_mention() {
        let mut appli = Appli::new();
        appli.session = Session::Ready {
            user_id: "@agent:serveur".into(),
            display_name: "Agent".into(),
            verified: true,
            keys_missing: false,
        };
        assert_eq!(appli.titre(), "Alpaga");
        let salon = |unread: bool, mentions: u64| {
            let canal = serde_json::json!({"id": "!s", "name": "salon", "kind": "team", "unread": unread, "mentions": mentions});
            serde_json::json!({"channels": [canal]}).to_string()
        };
        appli.recevoir("rooms", &salon(true, 0));
        assert_eq!(appli.titre(), "• Alpaga");
        appli.recevoir("rooms", &salon(true, 3));
        assert_eq!(appli.titre(), "(3) Alpaga");

        let lancement = appli.derniere_mention;
        let mention = |appli: &mut Appli, apres: i64, fil: Option<&str>| {
            let ts = lancement.saturating_add_signed(apres);
            let liste = serde_json::json!([{"roomId": "!s", "threadRoot": fil, "senderName": "Camille", "body": "x", "ts": ts}]);
            appli.recevoir(MENTIONS, &liste.to_string());
            appli.sonner()
        };
        assert!(!mention(&mut appli, -10, None), "reprise de l'historique");
        assert!(mention(&mut appli, 10, None));
        assert!(!mention(&mut appli, 10, None), "la même liste, relue");
        // Le canal est ouvert : sans le focus, elle sonne ; avec, seulement si elle est dans un fil.
        appli.touche(touche(KeyCode::Enter));
        assert!(mention(&mut appli, 20, None));
        appli.au_premier_plan = true;
        assert!(!mention(&mut appli, 30, None));
        assert!(mention(&mut appli, 40, Some("$racine")));

        appli.touche(touche(KeyCode::Esc));
        appli.touche(touche(KeyCode::Char('z')));
        assert!(appli.silence && !mention(&mut appli, 50, None));
        appli.touche(touche(KeyCode::Char('z')));
        assert!(!mention(&mut appli, 50, None), "manquée en silence, elle ne sonne pas après coup");
        assert!(mention(&mut appli, 60, None));
        // Une liste illisible ne sonne pas.
        appli.recevoir(MENTIONS, "null");
        assert!(!appli.sonner());
    }

    /// Enregistrer une pièce jointe, en envoyer une (#937) : le chemin est
    /// vérifié avant l'envoi, et la position d'une photo demande un vrai accord.
    #[test]
    fn pieces_jointes() {
        let mut appli = Appli::new();
        appli.session = Session::Ready {
            user_id: "@agent:serveur".into(),
            display_name: "Agent".into(),
            verified: true,
            keys_missing: false,
        };
        appli.recevoir("rooms", r#"{"channels": [{"id": "!s", "name": "salon", "kind": "team"}]}"#);
        appli.touche(touche(KeyCode::Enter));
        let timeline = r#"{"roomId": "!s", "items": [
            {"id": "t", "eventId": "$t", "kind": "text", "body": "x"},
            {"id": "f", "eventId": "$f", "kind": "file", "body": "note.pdf", "attachment": {"name": "note.pdf"}}]}"#;
        appli.recevoir("timeline", timeline);
        appli.touche(touche(KeyCode::Up));
        assert_eq!(appli.touche(touche(KeyCode::Char('s'))), Some(Action::Enregistrer("$f".into())));
        appli.recevoir(INFO, "Enregistré dans Téléchargements : note.pdf");
        assert_eq!(appli.info.as_deref(), Some("Enregistré dans Téléchargements : note.pdf"));
        appli.touche(touche(KeyCode::Down));
        appli.touche(touche(KeyCode::Up));
        assert_eq!(appli.touche(touche(KeyCode::Char('f'))), Some(Action::OuvrirLeFichier("$f".into())));
        assert_eq!(appli.info.as_deref(), Some("Téléchargement, puis ouverture…"));
        // Un message sans pièce jointe : « s » s'écrit.
        appli.touche(touche(KeyCode::Up));
        assert_eq!((appli.touche(touche(KeyCode::Char('s'))), appli.info.is_none()), (None, true));
        assert_eq!(appli.brouillon, "s");

        let ctrl = |c| KeyEvent::new(KeyCode::Char(c), KeyModifiers::CONTROL);
        let dossier = std::env::temp_dir().join(format!("alpaga-tui-jointe-{}", std::process::id()));
        std::fs::create_dir_all(&dossier).unwrap();
        let chemin = dossier.join("photo.jpg");
        std::fs::write(&chemin, b"x").unwrap();
        appli.touche(ctrl('f'));
        appli.coller(&dossier.to_string_lossy());
        assert_eq!(appli.touche(touche(KeyCode::Enter)), None);
        assert!(appli.jointe.as_ref().unwrap().erreur.as_ref().unwrap().contains("dossier"));
        appli.coller("/absent");
        appli.touche(touche(KeyCode::Enter));
        assert!(appli.jointe.as_ref().unwrap().erreur.as_ref().unwrap().contains("Aucun fichier"));
        appli.touche(ctrl('u'));
        appli.coller(&dossier.join("ph").to_string_lossy());
        appli.touche(touche(KeyCode::Tab));
        let envoi = Envoi { room_id: "!s".into(), thread_root: None, chemin, malgre_la_position: false };
        assert_eq!(appli.touche(touche(KeyCode::Enter)), Some(Action::Joindre(envoi.clone())));
        assert_eq!((appli.jointe.is_none(), appli.brouillon.as_str()), (true, "s"), "la saisie reste");
        std::fs::remove_dir_all(&dossier).unwrap();
        appli.recevoir(AVANCEE, r#"{"id": "photo.jpg", "percent": 40}"#);
        assert_eq!(appli.info.as_deref(), Some("Envoi de photo.jpg : 40 %"));

        // La question arrive pendant qu'on écrit : ni une lettre ni Entrée ne l'envoient.
        let question = serde_json::to_string(&envoi).unwrap();
        appli.recevoir(POSITION, &question);
        for code in [KeyCode::Char('o'), KeyCode::Char('e'), KeyCode::Enter] {
            assert_eq!(appli.touche(touche(code)), None);
        }
        assert!(appli.position.is_some());
        let accord = Envoi { malgre_la_position: true, ..envoi };
        assert_eq!(appli.touche(ctrl('e')), Some(Action::Joindre(accord)));
        appli.recevoir(POSITION, &question);
        assert_eq!(appli.touche(touche(KeyCode::Esc)), None);
        assert_eq!((appli.position.is_none(), appli.brouillon.as_str()), (true, "s"));
    }

    /// La description du fichier se lit comme l'`Upload` du moteur : l'envoi va
    /// jusqu'au moteur, qui refuse faute de session.
    #[tokio::test]
    async fn envoi_lu_par_le_moteur() {
        let (hote, _recus) = crate::hote::Hote::essai(std::env::temp_dir());
        let service = Arc::new(MatrixService::with_host(Box::new(hote), None));
        let erreur = joindre(service, Envoi::default()).await.unwrap_err();
        assert!(erreur.to_string().contains("connecté"), "{erreur}");
    }

    /// Rejoindre un canal de l'équipe (#936) : il s'ouvre une fois que la liste
    /// le montre ; un canal sur invitation ne se rejoint pas.
    #[test]
    fn parcourir_et_rejoindre() {
        let mut appli = Appli::new();
        appli.session = Session::Ready {
            user_id: "@agent:serveur".into(),
            display_name: "Agent".into(),
            verified: true,
            keys_missing: false,
        };
        let rooms = |rejoint: bool| {
            let mut channels =
                vec![serde_json::json!({"id": "!a", "teamIds": ["!e"], "name": "alpha", "kind": "team"})];
            if rejoint {
                channels.push(serde_json::json!({"id": "!z", "teamIds": ["!e"], "name": "Écoles", "kind": "team"}));
            }
            serde_json::json!({"teams": [{"id": "!e", "name": "Équipe"}], "channels": channels}).to_string()
        };
        appli.recevoir("rooms", &rooms(false));
        assert_eq!(appli.touche(touche(KeyCode::Char('p'))), Some(Action::Parcourir("!e".into())));
        // Comme le moteur l'écrit (`BrowseItem`).
        let item = |id: &str, name: &str, kind: &'static str, joined| alpaga_moteur::model::BrowseItem {
            id: id.into(),
            name: name.into(),
            avatar: None,
            topic: String::new(),
            member_count: 3,
            joined,
            kind,
            via: vec!["serveur".into()],
        };
        let canaux = [
            item("!a", "alpha", "team", true),
            item("!s", "sous-espace", "space", false),
            item("!p", "Privé", "invite", false),
            item("!z", "Écoles", "team", false),
        ];
        appli.recevoir(PARCOURS, &serde_json::json!({"equipe": "!e", "canaux": canaux}).to_string());
        let noms = |appli: &Appli| {
            appli.parcours.as_ref().unwrap().visibles().iter().map(|c| c.name.clone()).collect::<Vec<_>>()
        };
        assert_eq!(noms(&appli), ["Écoles", "Privé", "alpha"]);
        appli.touche(touche(KeyCode::Down));
        assert_eq!(appli.touche(touche(KeyCode::Enter)), None);
        assert!(appli.avis.as_ref().unwrap().contains("sur invitation"));

        appli.coller("eco");
        assert_eq!(noms(&appli), ["Écoles"]);
        let rejoindre = Action::Rejoindre { room_id: "!z".into(), via: vec!["serveur".into()] };
        assert_eq!(appli.touche(touche(KeyCode::Enter)), Some(rejoindre.clone()));
        assert_eq!(appli.touche(touche(KeyCode::Enter)), None, "une demande à la fois");
        // Refusé : on peut réessayer.
        appli.recevoir(AVIS, r#"{"avis": "Canal non rejoint"}"#);
        assert_eq!(appli.touche(touche(KeyCode::Enter)), Some(rejoindre));
        assert_eq!(appli.recevoir(REJOINT, "!z"), None, "pas encore dans la liste");
        assert_eq!(
            appli.recevoir("rooms", &rooms(true)),
            Some(Action::Ouvrir { room_id: "!z".into(), thread_root: None, fermer: vec![] })
        );
        assert_eq!((appli.parcours.is_none(), appli.zone), (true, Zone::Canal));

        // Illisibles : c'est dit. « Autres canaux » n'est pas une équipe.
        appli.zone = Zone::Liste;
        appli.touche(touche(KeyCode::Char('p')));
        appli.recevoir(PARCOURS, r#"{"equipe": "!e", "canaux": null}"#);
        assert!(appli.parcours.as_ref().unwrap().erreur);
        appli.touche(touche(KeyCode::Esc));
        appli.equipe = Some(AUTRES.into());
        assert_eq!(appli.touche(touche(KeyCode::Char('p'))), None);
        assert!(appli.parcours.is_none() && appli.avis.is_some());
    }

    /// Une invitation (#936) ne s'ouvre pas : « o » la prend et ouvre le canal,
    /// « r » la refuse ; passé à autre chose, rien ne s'ouvre tout seul.
    #[test]
    fn invitation_prise_ou_refusee() {
        let mut appli = Appli::new();
        appli.session = Session::Ready {
            user_id: "@agent:serveur".into(),
            display_name: "Agent".into(),
            verified: true,
            keys_missing: false,
        };
        let rooms = |invited: bool| {
            serde_json::json!({"channels": [{"id": "!i", "name": "Projet", "kind": "team", "invited": invited}]})
                .to_string()
        };
        appli.recevoir("rooms", &rooms(true));
        let ouvrir_l_invitation = |appli: &mut Appli| {
            assert_eq!(appli.touche(touche(KeyCode::Enter)), None);
            let invitation = Invitation { room_id: "!i".into(), nom: "Projet".into(), equipe: None };
            assert_eq!(appli.invitation, Some(invitation));
        };
        ouvrir_l_invitation(&mut appli);
        assert_eq!(appli.touche(touche(KeyCode::Char('r'))), Some(Action::Refuser("!i".into())));
        ouvrir_l_invitation(&mut appli);
        assert_eq!(appli.touche(touche(KeyCode::Esc)), None);
        assert_eq!((appli.invitation.is_none(), appli.zone), (true, Zone::Liste));

        let prendre = Some(Action::Rejoindre { room_id: "!i".into(), via: vec![] });
        ouvrir_l_invitation(&mut appli);
        assert_eq!(appli.touche(touche(KeyCode::Char('o'))), prendre);
        appli.recevoir("rooms", &rooms(false));
        assert_eq!(appli.zone, Zone::Liste, "pas avant la réponse du moteur");
        assert!(matches!(appli.recevoir(REJOINT, "!i"), Some(Action::Ouvrir { .. })));

        appli.touche(touche(KeyCode::Esc));
        appli.recevoir("rooms", &rooms(true));
        ouvrir_l_invitation(&mut appli);
        assert_eq!(appli.touche(touche(KeyCode::Char('o'))), prendre);
        appli.touche(touche(KeyCode::Char('/')));
        appli.recevoir(REJOINT, "!i");
        assert_eq!(appli.recevoir("rooms", &rooms(false)), None);
        assert!(appli.recherche.is_some());
    }

    /// Une invitation à une équipe (#1080) : même geste, puis la liste passe à
    /// l'équipe rejointe.
    #[test]
    fn invitation_a_une_equipe_prise() {
        let mut appli = Appli::new();
        appli.session = Session::Ready {
            user_id: "@agent:serveur".into(),
            display_name: "Agent".into(),
            verified: true,
            keys_missing: false,
        };
        let invite = r#"{"teams": [{"id": "!e", "name": "Équipe"}], "teamInvites": [{"id": "!n", "name": "Atelier",
            "topic": "Le sujet", "inviter": "Camille"}]}"#;
        appli.recevoir("rooms", invite);
        assert_eq!(appli.touche(touche(KeyCode::Enter)), None);
        let equipe = Some((Some("Camille".to_owned()), "Le sujet".to_owned()));
        assert_eq!(appli.invitation.as_ref().unwrap().equipe, equipe);
        assert_eq!(appli.touche(touche(KeyCode::Char('r'))), Some(Action::Refuser("!n".into())));
        appli.touche(touche(KeyCode::Enter));
        let prendre = Action::Rejoindre { room_id: "!n".into(), via: vec![] };
        assert_eq!(appli.touche(touche(KeyCode::Char('o'))), Some(prendre));
        assert_eq!(appli.recevoir(REJOINT, "!n"), None);
        assert_eq!(appli.equipe.as_deref(), Some("!e"), "pas encore dans la liste");
        appli.recevoir("rooms", r#"{"teams": [{"id": "!e", "name": "Équipe"}, {"id": "!n", "name": "Atelier"}]}"#);
        assert_eq!((appli.equipe.as_deref(), appli.zone), (Some("!n"), Zone::Liste));
        assert!(appli.info.as_ref().unwrap().contains("Atelier"));
    }

    /// Marquer et ranger le canal choisi (#942) : chaque touche fait, puis défait.
    #[test]
    fn marquer_et_ranger() {
        let mut appli = Appli::new();
        appli.session = Session::Ready {
            user_id: "@agent:serveur".into(),
            display_name: "Agent".into(),
            verified: true,
            keys_missing: false,
        };
        let mut essai = |canal: serde_json::Value, c: char| {
            let mut salon = serde_json::json!({"id": "!a", "name": "alpha", "kind": "team"});
            salon.as_object_mut().unwrap().extend(canal.as_object().unwrap().clone());
            appli.recevoir("rooms", &serde_json::json!({"channels": [salon]}).to_string());
            appli.touche(touche(KeyCode::Char(c)))
        };
        let marquer = |non_lu| Some(Action::Marquer { room_id: "!a".into(), non_lu });
        assert_eq!(essai(serde_json::json!({}), 'u'), marquer(true));
        assert_eq!(essai(serde_json::json!({"unread": true}), 'u'), marquer(false));
        assert_eq!(essai(serde_json::json!({"mentions": 1}), 'u'), marquer(false));
        let ranger = |place| Some(Action::Ranger { room_id: "!a".into(), place });
        assert_eq!(essai(serde_json::json!({}), '+'), ranger("fav"));
        assert_eq!(essai(serde_json::json!({"favourite": true}), '+'), ranger("none"));
        assert_eq!(essai(serde_json::json!({"favourite": true}), '-'), ranger("low"));
        assert_eq!(essai(serde_json::json!({"lowPriority": true}), '-'), ranger("none"));
        // Une invitation ne se marque ni ne se range.
        for c in ['u', '+', '-'] {
            assert_eq!(essai(serde_json::json!({"invited": true}), c), None);
        }
        // L'aide se referme à la première touche, qui ne fait rien d'autre.
        appli.touche(touche(KeyCode::Char('?')));
        assert!(appli.aide);
        assert_eq!(appli.touche(touche(KeyCode::Char('q'))), None);
        assert!(!appli.aide && !appli.quitter);
    }

    /// Un brouillon par canal et par fil (#940) : gardé quand on part, rendu au
    /// retour, effacé une fois envoyé ; celui d'un lancement précédent revient
    /// à l'ouverture, sans écraser ce qui s'écrit.
    #[test]
    fn brouillon_par_canal() {
        let mut appli = Appli::new();
        appli.session = Session::Ready {
            user_id: "@agent:serveur".into(),
            display_name: "Agent".into(),
            verified: true,
            keys_missing: false,
        };
        let rooms = r#"{"channels": [{"id": "!a", "name": "alpha", "kind": "team"}, {"id": "!b", "name": "bêta", "kind": "team"}]}"#;
        appli.recevoir("rooms", rooms);
        let taper = |appli: &mut Appli, texte: &str| {
            for c in texte.chars() {
                assert_eq!(appli.touche(touche(KeyCode::Char(c))), None);
            }
        };
        let brouillon = |room_id: &str, thread_root: Option<&str>, texte: &str| Brouillon {
            room_id: room_id.into(),
            thread_root: thread_root.map(Into::into),
            texte: texte.into(),
            citees: vec![],
        };
        let fermer = |thread_root: Option<&str>| Action::Fermer {
            room_id: "!a".into(),
            thread_root: thread_root.map(Into::into),
        };

        // Un message choisi, son fil, un brouillon dans le fil : Échap le garde.
        appli.touche(touche(KeyCode::Enter));
        let timeline = r#"{"roomId": "!a", "items": [{"id": "m", "eventId": "$m", "kind": "text", "body": "x"}]}"#;
        appli.recevoir("timeline", timeline);
        appli.touche(touche(KeyCode::Up));
        appli.touche(touche(KeyCode::Enter));
        taper(&mut appli, "dans le fil");
        assert_eq!(
            appli.touche(touche(KeyCode::Esc)),
            Some(Action::Suite(vec![
                Action::GarderBrouillon(brouillon("!a", Some("$m"), "dans le fil")),
                fermer(Some("$m"))
            ]))
        );
        assert!(appli.brouillon.is_empty(), "le canal a le sien");

        appli.touche(touche(KeyCode::Esc));
        taper(&mut appli, "dans le canal");
        assert_eq!(
            appli.touche(touche(KeyCode::Esc)),
            Some(Action::Suite(vec![Action::GarderBrouillon(brouillon("!a", None, "dans le canal")), fermer(None)]))
        );
        assert_eq!(appli.zone, Zone::Liste);

        // Au retour, il est là ; inchangé, il n'est pas réécrit ; envoyé, il s'efface.
        appli.touche(touche(KeyCode::Enter));
        assert_eq!(appli.brouillon, "dans le canal");
        assert_eq!(appli.touche(touche(KeyCode::Esc)), Some(fermer(None)));
        appli.touche(touche(KeyCode::Enter));
        assert_eq!(
            appli.touche(touche(KeyCode::Enter)),
            Some(Action::Suite(vec![
                Action::GarderBrouillon(brouillon("!a", None, "")),
                Action::Envoyer {
                    room_id: "!a".into(),
                    thread_root: None,
                    texte: "dans le canal".into(),
                    citees: vec![]
                }
            ]))
        );
        // Une lecture tardive de la base ne le fait pas revenir.
        let garde = |b: &Brouillon| serde_json::to_string(b).unwrap();
        appli.recevoir(BROUILLON, &garde(&brouillon("!a", None, "dans le canal")));
        assert!(appli.brouillon.is_empty());
        appli.touche(touche(KeyCode::Esc));

        // Celui d'un lancement précédent, puis Ctrl+U.
        appli.touche(touche(KeyCode::Down));
        appli.touche(touche(KeyCode::Enter));
        appli.recevoir(BROUILLON, &garde(&brouillon("!b", None, "hier")));
        assert_eq!((appli.brouillon.as_str(), appli.brouillon_en_cours()), ("hier", None));
        let ctrl_u = KeyEvent::new(KeyCode::Char('u'), KeyModifiers::CONTROL);
        assert_eq!(appli.touche(ctrl_u), Some(Action::GarderBrouillon(brouillon("!b", None, ""))));

        // À la fermeture de la TUI, `main` garde le brouillon affiché.
        taper(&mut appli, "à finir");
        assert_eq!(appli.brouillon_en_cours(), Some(brouillon("!b", None, "à finir")));
        // Ce qui s'écrit n'est pas écrasé par la base.
        let mut appli2 = Appli::new();
        appli2.session = appli.session.clone();
        appli2.recevoir("rooms", rooms);
        appli2.touche(touche(KeyCode::Enter));
        taper(&mut appli2, "neuf");
        appli2.recevoir(BROUILLON, &garde(&brouillon("!a", None, "vieux")));
        assert_eq!(appli2.brouillon, "neuf");
    }

    /// Modifier et supprimer ses messages (#932) : « e » et Suppr sur le sien,
    /// jamais sur celui d'un autre ; un refus rend le texte.
    #[test]
    fn modifier_et_supprimer() {
        let mut appli = Appli::new();
        appli.session = Session::Ready {
            user_id: "@agent:serveur".into(),
            display_name: "Agent".into(),
            verified: true,
            keys_missing: false,
        };
        let rooms = serde_json::json!({"channels": [{"id": "!s", "teamIds": [], "name": "salon", "kind": "team"}]});
        appli.recevoir("rooms", &rooms.to_string());
        appli.touche(touche(KeyCode::Enter));
        let message = |id: &str, own: bool, kind: &str| {
            serde_json::json!({"id": id, "eventId": format!("${id}"), "own": own, "kind": kind, "body": "@Camille bonjour",
                "html": "<a href=\"https://matrix.to/#/@camille:serveur\">Camille</a> bonjour"})
        };
        let items =
            [message("autre", false, "text"), message("efface", true, "redacted"), message("mien", true, "text")];
        appli.recevoir("timeline", &serde_json::json!({"roomId": "!s", "items": items}).to_string());

        // Le sien : le texte revient dans la saisie, avec ses mentions.
        appli.touche(touche(KeyCode::Up));
        assert_eq!(appli.touche(touche(KeyCode::Char('e'))), None);
        assert_eq!(appli.brouillon, "@Camille bonjour");
        let edition = appli.edition.clone().unwrap();
        assert_eq!((edition.event_id.as_str(), edition.citees[0].user_id.as_str()), ("$mien", "@camille:serveur"));
        // Inchangé, rien ne part.
        assert_eq!(appli.touche(touche(KeyCode::Enter)), None);
        assert_eq!(appli.edition, None);

        appli.touche(touche(KeyCode::Char('e')));
        appli.touche(touche(KeyCode::Char('!')));
        let texte = "@Camille bonjour!".to_owned();
        assert_eq!(
            appli.touche(touche(KeyCode::Enter)),
            Some(Action::Modifier { edition: edition.clone(), texte: texte.clone() })
        );
        assert!(appli.brouillon.is_empty() && appli.edition.is_none());

        // Refusée : l'avis s'affiche et le texte revient ; vidé, il ne part ni ne supprime.
        let refus =
            Refus { avis: "Refusé".into(), edition: Some(edition), texte: texte.clone(), ..Default::default() };
        appli.recevoir(AVIS, &serde_json::to_string(&refus).unwrap());
        assert_eq!((appli.avis.as_deref(), &appli.brouillon), (Some("Refusé"), &texte));
        for _ in texte.chars() {
            appli.touche(touche(KeyCode::Backspace));
        }
        assert_eq!(appli.avis, None);
        assert_eq!(appli.touche(touche(KeyCode::Enter)), None);
        assert!(appli.edition.is_some());
        // Vide, « 1 » s'écrit : pas de réaction pendant une modification.
        assert_eq!(appli.touche(touche(KeyCode::Char('1'))), None);
        assert_eq!(appli.brouillon, "1");
        appli.touche(touche(KeyCode::Esc));
        assert!(appli.brouillon.is_empty() && appli.edition.is_none());

        // Suppr demande ; toute autre touche que « o » referme.
        assert_eq!(appli.touche(touche(KeyCode::Delete)), None);
        let suppression = appli.suppression.clone().unwrap();
        assert_eq!(suppression.event_id, "$mien");
        assert_eq!(appli.touche(touche(KeyCode::Char('n'))), None);
        assert!(appli.suppression.is_none() && appli.brouillon.is_empty());
        appli.touche(touche(KeyCode::Delete));
        assert_eq!(appli.touche(touche(KeyCode::Char('o'))), Some(Action::Supprimer(suppression)));

        // Ni un message supprimé, ni celui d'un autre.
        for _ in 0..2 {
            appli.touche(touche(KeyCode::Up));
            appli.touche(touche(KeyCode::Delete));
            assert_eq!(appli.suppression, None);
            appli.touche(touche(KeyCode::Char('e')));
            assert_eq!((appli.edition.is_none(), appli.brouillon.as_str()), (true, "e"));
            appli.touche(touche(KeyCode::Backspace));
        }
    }

    /// La TUI lit les étapes de la vérification telles que le moteur les écrit.
    #[test]
    fn verification_du_moteur() {
        use alpaga_moteur::model::{SasEmoji, VerificationUpdate};
        let lu = |etape: VerificationUpdate| {
            let mut appli = Appli::new();
            appli.recevoir("verification", &serde_json::to_string(&etape).unwrap());
            appli.verification.unwrap()
        };
        assert_eq!(lu(VerificationUpdate::Requested), Verification::Requested);
        assert_eq!(
            lu(VerificationUpdate::Emojis {
                emojis: vec![SasEmoji { index: 4, symbol: "🦄".into(), description: "Unicorn".into() }]
            }),
            Verification::Emojis {
                emojis: vec![Emoji { index: 4, symbol: "🦄".into(), description: "Unicorn".into() }]
            }
        );
        assert_eq!(
            lu(VerificationUpdate::Cancelled { reason: "annulée".into() }),
            Verification::Cancelled { reason: "annulée".into() }
        );
        assert_eq!(lu(VerificationUpdate::Done), Verification::Done);
    }

    #[test]
    fn cle_de_recuperation() {
        let mut appli = Appli::new();
        appli.session = Session::NeedsRecovery { user_id: "@agent:serveur".into(), error: None };
        // Tout s'écrit dans la clé, « q » compris.
        for c in "EsTq abcd".chars() {
            assert_eq!(appli.touche(touche(KeyCode::Char(c))), None);
        }
        assert!(!appli.quitter);
        assert_eq!(appli.coller(" efgh\n"), None);
        assert_eq!(appli.touche(touche(KeyCode::Enter)), Some(Action::Recuperer(Cle("EsTq abcdefgh".into()))));
        assert!(appli.cle.0.is_empty(), "la clé ne reste pas dans l'écran");
        assert_eq!(format!("{:?}", Cle("secret".into())), "Cle(…)");
        assert_eq!(appli.touche(touche(KeyCode::Esc)), Some(Action::PlusTard));
    }

    #[test]
    fn verification_par_emojis() {
        let mut appli = Appli::new();
        appli.session = Session::NeedsRecovery { user_id: "@agent:serveur".into(), error: None };
        assert_eq!(appli.touche(KeyEvent::new(KeyCode::Char('e'), KeyModifiers::CONTROL)), Some(Action::Verifier));
        assert_eq!(appli.verification, Some(Verification::Requested));
        let emojis =
            serde_json::json!({"stage": "emojis", "emojis": [{"index": 0, "symbol": "🐶", "description": "Dog"}]});
        appli.recevoir("verification", &emojis.to_string());
        assert_eq!(appli.touche(touche(KeyCode::Char('o'))), Some(Action::ConfirmerEmojis));
        appli.recevoir("verification", r#"{"stage": "done"}"#);
        assert_eq!(appli.touche(touche(KeyCode::Char('x'))), None);
        assert_eq!(appli.verification, None, "une touche referme la fenêtre");

        // Session ouverte mais non vérifiée : « v ».
        appli.session = Session::Ready {
            user_id: "@agent:serveur".into(),
            display_name: "Agent".into(),
            verified: false,
            keys_missing: true,
        };
        assert_eq!(appli.touche(touche(KeyCode::Char('v'))), Some(Action::Verifier));
        assert_eq!(appli.touche(touche(KeyCode::Esc)), Some(Action::AnnulerVerification));
        // Clés de l'historique manquantes : « c » ouvre la saisie de la clé.
        assert_eq!(appli.touche(touche(KeyCode::Char('c'))), None);
        assert!(appli.saisir_cle);
        assert_eq!(appli.touche(touche(KeyCode::Esc)), None);
        assert!(!appli.saisir_cle);
    }

    #[test]
    fn quitter() {
        let mut appli = Appli::new();
        appli.touche(KeyEvent::new(KeyCode::Char('c'), KeyModifiers::CONTROL));
        assert!(appli.quitter);
    }

    /// Un plantage ferme la TUI sans rien demander : le texte se garde pendant
    /// la frappe, au plus toutes les deux secondes, et seulement s'il a changé.
    #[test]
    fn texte_garde_pendant_la_frappe() {
        let mut appli = Appli::new();
        appli.recevoir("session", r#"{"kind": "ready", "userId": "@agent:exemple.fr", "displayName": "Agent"}"#);
        appli.recevoir("rooms", r#"{"channels": [{"id": "!a", "name": "alpha", "kind": "team"}]}"#);
        appli.touche(touche(KeyCode::Enter));
        let garde = |texte: &str| {
            Some(Action::GarderBrouillon(Brouillon { room_id: "!a".into(), texte: texte.into(), ..Default::default() }))
        };
        let debut = Instant::now();
        let a = |ms| debut + Duration::from_millis(ms);
        assert_eq!((appli.garder_la_saisie(a(0)), appli.echeance_du_brouillon()), (None, None), "rien d'écrit");

        appli.coller("Bon");
        assert_eq!(appli.garder_la_saisie(a(0)), None);
        assert_eq!(appli.echeance_du_brouillon(), Some(a(2000)));
        // Taper encore ne repousse pas l'échéance.
        appli.coller("jour");
        assert_eq!(appli.garder_la_saisie(a(1900)), None);
        assert_eq!(appli.garder_la_saisie(a(2000)), garde("Bonjour"));
        assert_eq!((appli.garder_la_saisie(a(9000)), appli.echeance_du_brouillon()), (None, None), "déjà gardé");

        // Envoyé : ce qui était gardé s'efface.
        let Some(Action::Suite(suite)) = appli.touche(touche(KeyCode::Enter)) else { panic!("envoi attendu") };
        assert_eq!(suite.first(), garde("").as_ref());

        // Effacé, ou session perdue avant l'échéance : elle ne reste pas.
        for perdre in [r#"{"kind": "ready", "userId": "@agent:exemple.fr", "displayName": "Agent"}"#, PERDUE] {
            appli.coller("encore");
            appli.garder_la_saisie(a(10_000));
            assert!(appli.echeance_du_brouillon().is_some());
            appli.recevoir("session", perdre);
            if perdre != PERDUE {
                appli.touche(KeyEvent::new(KeyCode::Char('u'), KeyModifiers::CONTROL));
            }
            assert_eq!((appli.garder_la_saisie(a(20_000)), appli.echeance_du_brouillon()), (None, None));
        }
    }

    const PERDUE: &str = r#"{"kind": "loggedOut", "error": "trousseau", "kept": true}"#;
}
