//! Ce que les modules de la synthèse se passent (#1021) : le lot de messages
//! collecté, le repère de chaque canal, et la synthèse une fois validée.
//!
//! Un message du lot porte deux sortes de champs : ceux que le modèle reçoit
//! (son nom dans le lot, le nom du canal, le nom de l'auteur, l'heure, le
//! texte), et ceux qui restent sur l'appareil pour retrouver le message
//! (identifiants du salon, de l'événement, du fil et de l'auteur). Aucun
//! identifiant Matrix ne part vers le service.
//!
//! La dernière exécution et les repères se rangent dans une seule valeur
//! ([`Progress`]) : ils avancent ensemble, ou pas du tout.

use std::collections::{BTreeMap, HashMap};

use serde::{Deserialize, Serialize};

use super::{DigestExclusion, DigestItem, DigestRun};

/// Le dossier des lancements d'iterion, dans celui de la base du compte : il
/// part avec elle à la déconnexion.
pub(super) const RUN_DIR: &str = "digest-run";

/// Le genre d'un message gardé dans le lot.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Kind {
    Text,
    Notice,
    Emote,
    /// Une image : son texte est le nom du fichier.
    Image,
    /// Un fichier : son texte est son nom.
    File,
}

/// Un message du lot.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Message {
    /// Son nom dans le lot : `m1`, `m2`… dans l'ordre du lot. Le seul que le
    /// modèle voit, et celui qu'il cite dans ses sources.
    pub(super) id: String,
    pub(super) room_id: String,
    /// Le nom du canal, pour le modèle et pour la source : jamais un
    /// identifiant de salon.
    pub(super) room_name: String,
    pub(super) event_id: String,
    /// La racine du fil, pour une réponse dans un fil.
    pub(super) thread_root: Option<String>,
    /// L'identifiant Matrix de l'auteur : pour la source, jamais pour le modèle.
    pub(super) sender: String,
    /// Le nom de l'auteur, pour le modèle et pour la source : jamais tiré de
    /// son identifiant.
    pub(super) sender_name: String,
    /// Écrit par l'agent lui-même : le modèle le sait par la marque `mine`
    /// de la recette.
    pub(super) own: bool,
    /// L'heure de l'événement (ms), telle que son serveur la déclare ; rien
    /// pour une heure absente ou nulle.
    pub(super) ts: Option<u64>,
    pub(super) kind: Kind,
    /// Le texte, après sa dernière modification lue.
    pub(super) text: String,
}

/// Jusqu'où un canal a été lu : le dernier événement collecté. Son heure ne
/// sert qu'à l'affichage et au garde-fou des sept jours ; zéro pour un
/// événement sans heure.
#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct Cursor {
    pub(super) event_id: String,
    pub(super) ts: u64,
}

/// Les repères, par identifiant de salon.
pub(super) type Cursors = BTreeMap<String, Cursor>;

/// La dernière exécution et les repères, tels qu'ils sont rangés chiffrés
/// dans la base du compte, sous une seule valeur (`LAST_RUN_KEY`) : une
/// exécution validée avance les repères par l'écriture même qui la note. Lue
/// comme une [`DigestRun`], la même valeur donne la dernière exécution : les
/// repères y sont un champ de plus, que l'état de la page ignore.
#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct Progress {
    #[serde(flatten)]
    pub(super) run: DigestRun,
    /// Absents d'une valeur rangée sans eux : aucun canal n'a encore de repère.
    #[serde(default)]
    pub(super) cursors: Cursors,
    /// La dernière exécution a refusé en entier la sortie du service : de quoi
    /// reconnaître le même lot au passage suivant. Rien d'un message n'y est
    /// gardé.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(super) refused: Option<Refused>,
}

/// Un lot dont la sortie a été refusée en entier. Un second refus du lot parti
/// des mêmes repères, sous les mêmes réglages, fait avancer les repères
/// jusqu'à la fin de ce lot, pas au-delà : les messages arrivés depuis n'ont
/// été envoyés qu'une fois. Rien d'un message n'y est gardé.
#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct Refused {
    /// Les repères d'où le lot est parti.
    pub(super) start: Cursors,
    /// Les repères où il s'arrêtait.
    pub(super) read: Cursors,
    /// Ses messages.
    pub(super) messages: usize,
    /// Des messages lus étaient restés hors du lot ([`Batch::truncated`]).
    pub(super) truncated: bool,
    /// L'empreinte des réglages qui l'ont lu et envoyé : le service, les
    /// canaux et la consigne (`run.rs`, `settings_print`).
    pub(super) settings: String,
}

/// Le lot collecté.
#[derive(Clone, Debug, Default, PartialEq)]
pub(super) struct Batch {
    /// Les messages : canal après canal, dans l'ordre des identifiants de
    /// salon, et du plus ancien au plus récent dans chaque canal.
    pub(super) messages: Vec<Message>,
    /// Le nouveau repère de chaque canal lu, à ranger une fois l'exécution
    /// réussie et validée. Un canal sauté, ou pas encore lu, n'y est pas.
    pub(super) cursors: Cursors,
    /// Canaux lus.
    pub(super) rooms: u32,
    /// Canaux sautés : lecture en échec, ou plus longue que son délai.
    pub(super) skipped: u32,
    /// Canaux exclus au moment de les lire, par raison : ni lus, ni sautés.
    pub(super) excluded: HashMap<DigestExclusion, u32>,
    /// Des messages, ou la fin d'un message trop long, sont restés hors du
    /// lot, faute de place.
    pub(super) truncated: bool,
    /// Messages des canaux lus que l'appareil ne sait pas déchiffrer : ils ne
    /// sont pas dans le lot, et les nouveaux repères passent au-dessus d'eux.
    pub(super) undecryptable: u32,
    /// Textes et noms du lot dont la clé du service a été retirée.
    pub(super) key_removed: u32,
}

/// La synthèse, une fois la sortie du modèle revalidée : chaque point a au
/// moins une source, et chaque source est un message du lot.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Summary {
    pub(super) title: String,
    pub(super) items: Vec<DigestItem>,
}

/// Pourquoi la sortie du modèle est refusée en entier. Aucune variante ne
/// porte de texte : le refus se journalise sans rien du modèle.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Invalid {
    /// Ce n'est pas un objet JSON.
    NotObject,
    /// `nothing` manque, ou n'est pas un booléen.
    Nothing,
    /// `title` manque, ou n'est pas une chaîne.
    Title,
    /// `points` manque, ou n'est pas un tableau.
    Points,
    /// Des points rendus, et aucun de valide.
    NoValidPoint,
}
