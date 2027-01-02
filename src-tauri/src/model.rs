//! Données envoyées à l'interface (sérialisées en JSON, champs en camelCase).

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

/// État de la session, piloté par le moteur Matrix.
#[derive(Clone, Debug, Serialize)]
#[serde(tag = "kind", rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum SessionState {
    /// Démarrage : lecture de la session enregistrée.
    Loading,
    /// Écran de secours (#1186) : Alpaga s'est fermé plusieurs fois de suite à
    /// l'ouverture. Rien n'est lu ni synchronisé avant le choix de l'agent
    /// (`launches.rs`). L'app seulement, pas la version terminal.
    Rescue,
    /// Aucune session ouverte : écran de connexion. `kept` : une session reste
    /// rangée dans le trousseau, illisible pour l'instant (accès refusé). Elle
    /// reprendra au lancement suivant : l'interface garde ce qu'elle a pour elle.
    /// `notice` : une information, pas une erreur, comme l'absence de trousseau (#589).
    LoggedOut {
        error: Option<String>,
        kept: bool,
        #[serde(skip_serializing_if = "Option::is_none")]
        notice: Option<String>,
    },
    /// Connexion en cours dans le navigateur. `url` : la page de connexion, dès
    /// qu'elle est connue. L'écran d'attente propose de la copier, pour le cas
    /// où le navigateur ne s'ouvre pas (#501).
    LoggingIn { homeserver: String, url: Option<String> },
    /// Connecté, première synchronisation en cours.
    Syncing { user_id: String },
    /// Cette session doit être déverrouillée avec la clé de récupération.
    /// `other_server` : comme pour `Ready`, l'écran ne parle pas de Tchap (#1726).
    NeedsRecovery { user_id: String, error: Option<String>, other_server: bool },
    /// Prêt.
    /// `keys_missing` : le compte a une sauvegarde des clés que cet appareil
    /// ne sait pas ouvrir (#551) ; la clé de récupération y donne accès.
    /// `other_server` : un serveur Matrix hors Tchap (#1179) ; l'interface cache
    /// ce qui est propre à Tchap.
    Ready {
        user_id: String,
        display_name: String,
        avatar: Option<String>,
        verified: bool,
        keys_missing: bool,
        other_server: bool,
    },
}

/// Un emoji de la comparaison, lors de la vérification depuis un autre appareil.
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SasEmoji {
    /// Position dans la table des emojis de la spécification Matrix : sert à
    /// afficher le nom en français.
    pub index: u8,
    pub symbol: String,
    /// Nom anglais, au cas où l'interface ne connaît pas l'index.
    pub description: String,
}

/// Étape d'une vérification entre cette session et un autre appareil du compte.
#[derive(Clone, Debug, Serialize)]
#[serde(tag = "stage", rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum VerificationUpdate {
    /// Demande reçue d'un autre appareil du compte (#1725) : à accepter ou refuser ici.
    /// Le nom est celui que cet appareil se donne.
    Received { device: String },
    /// Demande envoyée : à accepter sur un autre appareil.
    Requested,
    /// Demande acceptée : la comparaison se prépare.
    Accepted,
    /// Emojis à comparer avec ceux de l'autre appareil.
    Emojis { emojis: Vec<SasEmoji> },
    /// Confirmé ici : on attend l'autre appareil.
    Confirmed,
    /// Session vérifiée : récupération des clés de l'historique.
    Done,
    /// Vérification annulée ou échouée.
    Cancelled { reason: String },
}

/// Une équipe = un espace Tchap de premier niveau.
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Team {
    pub id: String,
    pub name: String,
    /// Avatar de l'espace (adresse `mxc://`).
    pub avatar: Option<String>,
    pub member_count: u64,
    /// L'utilisateur peut y ranger un nouveau canal (droit d'envoyer `m.space.child` ;
    /// sur Tchap, réservé par défaut aux administrateurs de l'espace).
    pub can_add_channels: bool,
}

/// Invitation en attente à une équipe (espace Tchap, #1080). Celles à un canal ou
/// à une conversation sont dans les canaux (`Channel::invited`) : une équipe,
/// elle, ne s'ouvre pas comme une conversation.
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TeamInvite {
    pub id: String,
    pub name: String,
    /// Avatar de l'espace (adresse `mxc://`).
    pub avatar: Option<String>,
    pub topic: String,
    /// Nom de la personne qui invite, si l'invitation le dit.
    pub inviter: Option<String>,
}

/// Formulaire « Nouveau canal ».
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NewChannel {
    /// Équipe (espace Tchap) où ranger le canal ; `None` : hors équipe.
    pub team_id: Option<String>,
    pub name: String,
    pub topic: String,
    /// `team` : ouvert aux membres de l'équipe ; `invite` : sur invitation ; `forum` : ouvert à
    /// tous les agents, non chiffré (#1750).
    pub access: String,
    /// Ouvert aux externes (règle Tchap `unrestricted`, définitive).
    pub external: bool,
}

/// Le canal qui vient d'être créé.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct CreatedChannel {
    pub id: String,
    /// Faux : il existe, mais son équipe a refusé de le ranger (#1750). Ce n'est pas une erreur :
    /// recommencer en créerait un second.
    pub filed: bool,
    /// Vrai : un essai précédent, resté sans réponse, l'avait déjà créé (#1830).
    pub already: bool,
}

/// Notifications d'un canal, au choix de la personne : les mêmes que dans
/// Tchap web et Element.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum NotifyMode {
    /// Tous les messages.
    All,
    /// Mentions et mots-clés seulement.
    Mentions,
    /// Aucune notification, ni pastille.
    Mute,
}

/// Un canal = un salon (ou une conversation directe).
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Channel {
    pub id: String,
    /// Espaces de premier niveau qui contiennent ce salon.
    pub team_ids: Vec<String>,
    pub name: String,
    /// Avatar du salon ; pour un message direct, celui de l'autre personne.
    pub avatar: Option<String>,
    /// `team` (ouvert aux membres de l'espace), `invite`, `forum`, `dm` ou `group`.
    pub kind: &'static str,
    /// Forum fermé aux autres serveurs (`m.federate` faux), comme ceux d'Intradef (#1830).
    pub own_server_only: bool,
    /// Pour un message direct : l'identifiant de l'autre personne.
    pub peer: Option<String>,
    /// Règle Tchap « externes autorisés », si elle est connue.
    pub external: Option<bool>,
    pub encrypted: bool,
    pub topic: String,
    pub member_count: u64,
    pub unread: bool,
    /// Messages non lus de la conversation principale, hors fils (#366) : le
    /// compteur du SDK, qui ne compte que les messages qu'il a reçus. Celui du
    /// serveur n'est pas pris : il compte aussi les réponses des fils. Un salon
    /// peut donc être `unread` à 0 : réponses de fil seules, salon marqué non
    /// lu, ou messages que le SDK n'a pas encore reçus.
    pub unread_count: u64,
    pub mentions: u64,
    /// Fils qui ont des réponses non lues (racines).
    pub unread_threads: Vec<String>,
    /// Heure de la dernière réponse non lue de chacun de ces fils, par racine :
    /// l'interface marque un canal dont un fil a reçu une réponse depuis la
    /// dernière visite (#1740). Un fil gardé pour une modification seule n'y est pas.
    pub unread_thread_ts: BTreeMap<String, u64>,
    pub favourite: bool,
    pub low_priority: bool,
    /// Réglage des notifications propre au canal, rangé dans les règles de
    /// notification du compte : Tchap web et Element le montrent aussi.
    /// `None` : le réglage par défaut du compte.
    pub notify: Option<NotifyMode>,
    /// @room ne vaut plus une mention dans ce canal (#500) : rangé dans les
    /// règles de notification du compte, comme le niveau.
    pub ignore_room_mention: bool,
    /// Personnes dans l'appel de groupe en cours dans ce salon, lancé depuis
    /// Tchap web (#1160). 0 : pas d'appel.
    pub call_participants: u64,
    pub invited: bool,
    /// Rang dans l'ordre d'activité récente calculé par le SDK.
    pub order: u32,
    /// Section personnelle où le canal est rangé (identifiant de la section).
    pub section: Option<String>,
    /// Conversation privée masquée de la liste, sans l'avoir quittée (#1825). Elle y
    /// revient au message suivant, ou quand on l'ouvre.
    pub hidden: bool,
    /// Adresses du salon (`#nom:serveur`) : un lien Tchap peut le désigner ainsi.
    pub aliases: Vec<String>,
    /// Le canal est remplacé par une nouvelle version (`m.room.tombstone`, #1139) :
    /// celle où aller.
    pub replaced_by: Option<String>,
}

/// Section personnelle de la barre latérale, au format d'Element : Tchap web
/// montre les mêmes (voir sections.rs).
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Section {
    /// Étiquette posée sur les canaux rangés dedans (`element.io.section.<uuid>`).
    pub id: String,
    pub name: String,
    /// Espace où la section a été créée : elle y reste visible même vide.
    /// `None` : créée hors de tout espace.
    pub space_id: Option<String>,
}

#[derive(Clone, Debug, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RoomsUpdate {
    pub teams: Vec<Team>,
    /// Invitations à une équipe, en attente d'une réponse (#1080).
    pub team_invites: Vec<TeamInvite>,
    pub channels: Vec<Channel>,
    /// Canaux remplacés dont on a rejoint la suite (#1139) : hors de la liste et des
    /// non-lus, mais leurs messages restent à lire (recherche, enregistrés, rappels).
    pub replaced: Vec<Channel>,
    /// Sections personnelles, dans leur ordre.
    pub sections: Vec<Section>,
    /// Ordre des sections qu'on peut déplacer : sections personnelles,
    /// `channels` (Canaux) et `dms` (Messages directs).
    pub section_order: Vec<String>,
}

/// Réaction sous un message : un emoji, combien de personnes l'ont mis, si
/// l'utilisateur en fait partie, et qui.
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Reaction {
    pub key: String,
    pub count: usize,
    pub mine: bool,
    /// Qui a réagi, de la première à la dernière réaction, utilisateur compris.
    /// Au-delà des premières, `count` dit combien d'autres.
    pub senders: Vec<ReactionSender>,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ReactionSender {
    pub user_id: String,
    pub name: String,
    /// Avatar de la personne, s'il est connu (#377) ; absent sinon.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub avatar: Option<String>,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ThreadInfo {
    pub count: u32,
    pub latest_ts: Option<u64>,
    pub latest_sender: Option<String>,
}

/// Personne qui a lu un message (son dernier accusé de lecture porte dessus).
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Reader {
    pub user_id: String,
    pub name: String,
    pub avatar: Option<String>,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Message {
    /// Identifiant stable dans la timeline (même avant l'envoi effectif).
    pub id: String,
    pub event_id: Option<String>,
    pub sender: String,
    pub sender_name: String,
    pub sender_avatar: Option<String>,
    pub ts: u64,
    pub body: String,
    /// Mise en forme HTML du message (titres, listes, tableaux, mentions…),
    /// déjà nettoyée par le SDK, sans la citation des réponses. Absente pour
    /// un texte sans mise en forme.
    pub html: Option<String>,
    /// `text`, `notice`, `emote`, `image`, `file`, `video`, `audio`,
    /// `location`, `utd`, `redacted`, `membership` ou `other`.
    pub kind: &'static str,
    /// Pièce jointe d'une image, d'un fichier, d'une vidéo ou d'un son. Le
    /// corps du message est alors sa légende s'il diffère du nom du fichier.
    pub attachment: Option<Attachment>,
    /// Aperçus de liens joints par l'expéditeur (#16, MSC4095) ; absents sinon.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub link_previews: Vec<LinkPreview>,
    pub own: bool,
    pub highlighted: bool,
    pub edited: bool,
    pub reactions: Vec<Reaction>,
    pub thread: Option<ThreadInfo>,
    /// `sending` ou `failed` tant que le message n'est pas parti.
    pub send_state: Option<&'static str>,
    /// Lecteurs arrêtés sur ce message, les plus récents d'abord (les premiers
    /// seulement), hors soi-même et l'auteur.
    pub readers: Vec<Reader>,
    /// Nombre total de ces lecteurs.
    pub readers_count: usize,
    /// Message auquel celui-ci répond en le citant (#602), comme dans Tchap :
    /// absent pour un message qui ne répond à rien.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reply_to: Option<ReplyTo>,
    /// Sondage de Tchap ou d'Element (#627), avec ses votes : absent sinon.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub poll: Option<Poll>,
    /// Position partagée (`m.location`, #782) : absente sinon.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub location: Option<Location>,
    /// L'appareil qui a chiffré le message est à signaler (#1730) : `unsignedDevice` (son
    /// propriétaire ne l'a pas vérifié), `unknownDevice` (inconnu ou supprimé) ou
    /// `mismatchedSender` (il est à un autre compte que l'auteur). Absent sinon.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub device_warning: Option<&'static str>,
}

/// Position partagée depuis Tchap ou Element (#782), lue dans son adresse
/// `geo:` (RFC 5870). La page n'en tire qu'un lien vers une carte publique :
/// rien n'est demandé à un service de cartes à l'affichage.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Location {
    pub latitude: f64,
    pub longitude: f64,
    /// Précision, en mètres, si l'envoyeur l'a donnée.
    pub uncertainty: Option<f64>,
}

impl Location {
    /// `geo:48.8584,2.2945` ou `geo:48.8584,2.2945,35;u=20` ; rien pour une
    /// adresse illisible ou hors des bornes de la Terre.
    pub fn from_geo_uri(uri: &str) -> Option<Self> {
        let uri = uri.trim();
        let rest = uri.get(..4).filter(|scheme| scheme.eq_ignore_ascii_case("geo:")).and(uri.get(4..))?;
        let mut parts = rest.split(';');
        let mut coordinates = parts.next()?.split(',');
        let latitude: f64 = coordinates.next()?.trim().parse().ok()?;
        let longitude: f64 = coordinates.next()?.trim().parse().ok()?;
        if !(latitude.is_finite() && longitude.is_finite())
            || !(-90.0..=90.0).contains(&latitude)
            || !(-180.0..=180.0).contains(&longitude)
        {
            return None;
        }
        let uncertainty = parts
            .filter_map(|param| param.split_once('='))
            .find(|(name, _)| name.trim().eq_ignore_ascii_case("u"))
            .and_then(|(_, value)| value.trim().parse::<f64>().ok())
            .filter(|meters| meters.is_finite() && *meters >= 0.0);
        Some(Self { latitude, longitude, uncertainty })
    }
}

#[cfg(test)]
mod location_tests {
    use super::Location;

    #[test]
    fn adresse_geo_lue() {
        let tour = Location::from_geo_uri("geo:48.8584,2.2945").unwrap();
        assert_eq!((tour.latitude, tour.longitude, tour.uncertainty), (48.8584, 2.2945, None));
        let precise = Location::from_geo_uri("GEO:-33.8568,151.2153,12;u=25;crs=wgs84").unwrap();
        assert_eq!((precise.latitude, precise.longitude, precise.uncertainty), (-33.8568, 151.2153, Some(25.0)));
    }

    #[test]
    fn adresse_geo_refusee() {
        for uri in ["", "geo:", "geo:48.8", "geo:abc,2", "geo:91,0", "geo:0,181", "geo:NaN,0", "https://example.org"] {
            assert_eq!(Location::from_geo_uri(uri), None, "{uri}");
        }
    }
}

/// Sondage (MSC3381, comme Tchap et Element) et ses votes, tels que le SDK
/// les compte : un vote par personne, le dernier, avant la clôture.
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Poll {
    pub question: String,
    /// Votes visibles pendant le sondage (`m.disclosed`) ; sinon, à la clôture.
    pub disclosed: bool,
    /// Nombre de réponses qu'on peut cocher (1 : choix unique).
    pub max_selections: u64,
    pub answers: Vec<PollAnswer>,
    /// Personnes qui ont voté.
    pub voters: usize,
    pub ended: bool,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PollAnswer {
    pub id: String,
    pub text: String,
    pub votes: usize,
    /// L'utilisateur a choisi cette réponse.
    pub mine: bool,
}

/// Message cité par une réponse (#602). Les clients récents n'en recopient
/// plus le texte dans la réponse : le moteur le retrouve, dans la timeline ou
/// auprès du serveur.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ReplyTo {
    pub event_id: String,
    /// Auteur du message cité, une fois celui-ci trouvé.
    pub sender: Option<String>,
    pub sender_name: Option<String>,
    /// Début du message cité, sur une ligne : son texte, ou ce qu'il est
    /// (« Image », nom du fichier, « Message supprimé »…).
    pub excerpt: Option<String>,
    /// `loading` tant qu'on le cherche, `ready`, ou `missing` s'il est
    /// introuvable (supprimé de l'historique, ou hors de portée).
    pub state: &'static str,
}

/// Aperçu d'un lien du message, préparé par l'expéditeur (#16) : le
/// destinataire l'affiche sans contacter le site.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LinkPreview {
    /// Le lien, tel qu'il est écrit dans le message.
    pub url: String,
    pub title: Option<String>,
    pub description: Option<String>,
    /// Une vignette est jointe : la page la demande au moteur (`?apercu=`).
    pub image: bool,
}

/// Ce que l'envoyeur dit d'une pièce jointe. Le fichier lui-même reste dans
/// le moteur (`media_scan`, protocole `alpaga-media`).
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Attachment {
    /// Nom du fichier.
    pub name: String,
    /// Taille en octets.
    pub size: Option<u64>,
    pub mimetype: Option<String>,
    /// Dimensions d'une image ou d'une vidéo, en pixels : la page réserve sa
    /// place avant de l'avoir.
    pub width: Option<u64>,
    pub height: Option<u64>,
}

/// Fichiers d'un canal (#671) : ceux trouvés en remontant son historique sur
/// l'appareil, les plus récents d'abord.
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RoomFiles {
    pub room_id: String,
    pub files: Vec<RoomFile>,
    /// Tout l'historique a été parcouru.
    pub at_start: bool,
    /// Date du plus ancien message parcouru (millisecondes) : la recherche est
    /// allée jusque-là. Rien si aucun message n'est chargé.
    pub searched_since: Option<u64>,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RoomFile {
    pub message: Message,
    /// Fil du message, s'il y a été envoyé.
    pub thread_root: Option<String>,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TimelineUpdate {
    pub room_id: String,
    pub thread_root: Option<String>,
    pub items: Vec<Message>,
    pub at_start: bool,
    /// Canal seulement (#366) : le premier message après le repère de lecture
    /// du compte (`m.fully_read`, partagé avec Tchap web), placé par le SDK
    /// après ses propres messages. Rien si tout est lu, ou si la dernière
    /// position lue n'est pas parmi les messages chargés.
    pub read_marker: Option<String>,
    /// Canal ouvert sur un message (#614) : le message visé, et si la suite est
    /// chargée jusqu'au dernier message. Absent pour le direct.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub focus: Option<Focus>,
}

/// Timeline d'un canal centrée sur un message (#614) : résultat de recherche,
/// lien ou citation. Elle ne reçoit pas les nouveaux messages.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Focus {
    pub event_id: String,
    /// La suite est chargée jusqu'au dernier message du canal.
    pub at_end: bool,
}

/// Qui écrit dans un canal ouvert (#605), sans l'utilisateur : noms lisibles.
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Typing {
    pub room_id: String,
    pub names: Vec<String>,
}

/// Messages épinglés d'un canal (visio du canal, signets).
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PinsUpdate {
    pub room_id: String,
    pub items: Vec<Message>,
    /// L'utilisateur peut épingler et désépingler (droit d'envoyer
    /// `m.room.pinned_events` : les administrateurs, par défaut sur Tchap).
    pub can_pin: bool,
    /// La lecture est finie : chaque message épinglé connu du salon est dans
    /// `items`. Faux tant qu'il en manque un : le SDK charge la liste en tâche
    /// de fond, et la première qu'il rend est vide (#1382).
    pub complete: bool,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RoomMeta {
    pub room_id: String,
    pub external: Option<bool>,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BrowseItem {
    pub id: String,
    pub name: String,
    pub avatar: Option<String>,
    pub topic: String,
    pub member_count: u64,
    pub joined: bool,
    /// `team`, `invite` ou `space`.
    pub kind: &'static str,
    pub via: Vec<String>,
}

/// Membre d'un canal (panneau « Membres »).
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Member {
    pub user_id: String,
    pub name: String,
    pub avatar: Option<String>,
    /// `admin` (niveau 100), `moderator` (50) ou `member`.
    pub role: &'static str,
    /// Invité, pas encore entré.
    pub invited: bool,
    /// Compte du serveur des externes de Tchap.
    pub external: bool,
    /// L'utilisateur peut changer le rôle de ce membre.
    pub can_change_role: bool,
    /// L'utilisateur peut retirer ce membre (ou annuler son invitation).
    pub can_remove: bool,
}

/// Canaux en commun avec une personne (#1815), parmi ceux demandés.
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SharedRooms {
    /// La personne y est.
    pub room_ids: Vec<String>,
    /// L'appareil ne connaît pas tous leurs membres : elle y est peut-être.
    pub unsure: Vec<String>,
}

/// Membres d'un canal ou d'une équipe et ce que l'utilisateur peut y faire.
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Members {
    pub members: Vec<Member>,
    /// Droit d'inviter (sur Tchap, modérateurs et administrateurs par défaut).
    pub can_invite: bool,
    /// Le canal accepte les externes (règle Tchap `unrestricted`).
    pub external_allowed: bool,
    /// Conversation privée Tchap (règle `direct`) : elle reste à deux.
    pub direct: bool,
    /// L'utilisateur peut ouvrir le canal aux externes (choix définitif).
    pub can_open_to_externals: bool,
    /// Rôle de l'utilisateur lui-même.
    pub my_role: &'static str,
    /// Droit de prévenir tout le canal par « @room » (niveau `notifications.room`,
    /// modérateurs par défaut sur Tchap).
    pub can_mention_room: bool,
}

/// Nom et description d'un canal ou d'une équipe, et droit de les modifier.
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RoomSettings {
    pub name: String,
    pub topic: String,
    pub can_edit_name: bool,
    pub can_edit_topic: bool,
}

/// Écran « Mon compte » : ce que le serveur permet de changer, et les réglages
/// du compte. Le nom et l'avatar viennent de l'état de la session.
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Account {
    /// Tchap déduit le nom de l'adresse e-mail et en refuse la modification.
    pub can_set_name: bool,
    pub can_set_avatar: bool,
    /// Inscrit sur la liste rouge : introuvable dans l'annuaire Tchap
    /// (`None` : le serveur n'a pas répondu).
    pub red_list: Option<bool>,
    /// Page de compte du serveur (mot de passe, adresses, appareils), dans le navigateur.
    pub account_url: Option<String>,
    /// Pages qu'elle sait ouvrir directement (`org.matrix.profile`…).
    pub account_actions: Vec<String>,
    /// Lien qui ouvre une conversation avec soi (signature mail).
    pub permalink: String,
}

/// Personne trouvée dans l'annuaire Tchap, ou par son adresse e-mail.
#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Person {
    /// Identifiant Matrix ; absent pour une adresse e-mail sans compte Tchap.
    pub user_id: Option<String>,
    pub name: String,
    pub avatar: Option<String>,
    /// Adresse e-mail, quand la recherche en était une.
    pub email: Option<String>,
    /// Compte (ou adresse) du serveur des externes.
    pub external: bool,
}

#[cfg(test)]
mod tests {
    use super::*;

    /// L'interface lit `kept` pour garder ce qui appartient à une session encore rangée.
    #[test]
    fn logged_out_says_whether_a_session_is_kept() {
        let state =
            SessionState::LoggedOut { error: Some("Impossible de lire le trousseau".into()), kept: true, notice: None };
        assert_eq!(
            serde_json::to_value(state).unwrap(),
            serde_json::json!({"kind": "loggedOut", "error": "Impossible de lire le trousseau", "kept": true})
        );
    }

    /// Sans trousseau (#589), le message est une information : il part dans `notice`, pas dans `error`.
    #[test]
    fn logged_out_carries_a_notice_apart_from_errors() {
        let state = SessionState::LoggedOut { error: None, kept: false, notice: Some("Pas de trousseau".into()) };
        assert_eq!(
            serde_json::to_value(state).unwrap(),
            serde_json::json!({"kind": "loggedOut", "error": null, "kept": false, "notice": "Pas de trousseau"})
        );
    }
}
