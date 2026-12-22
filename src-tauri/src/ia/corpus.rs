//! Les conversations fictives du prototype, embarquées dans le moteur.
//!
//! C'est la garde principale : en mode démo, le moteur ne reçoit de la page
//! qu'un identifiant de conversation, et n'envoie que le texte de ce fichier,
//! écrit pour l'essai (`src/lib/ia-conversations.json`, que la démo affiche
//! aussi). Aucun message de Tchap ne peut arriver par ici.

use std::{collections::HashMap, sync::OnceLock};

use serde::Deserialize;

use super::{
    Salon,
    envoi::{Message, Source},
};

/// Dans le corpus, l'auteur des messages du lecteur.
pub const LECTEUR: &str = "me";

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Corpus {
    /// Clé courte → nom affiché (« jm » → « Julie Moreau »).
    personnes: HashMap<String, String>,
    /// Le jeu d'évaluation : vingt conversations, avec leurs points attendus.
    conversations: Vec<Conversation>,
    /// Hors du jeu d'évaluation : des salons où le résumé est exclu, pour le montrer.
    #[serde(default)]
    hors_evaluation: Vec<Conversation>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Conversation {
    pub id: String,
    /// Nom du canal dans la démo.
    pub canal: String,
    #[serde(default)]
    pub sujet: String,
    /// Ce qu'un bon résumé doit contenir : pour la grille d'évaluation.
    #[serde(default)]
    pub attendus: Attendus,
    /// Rang du premier message non lu.
    non_lus_depuis: usize,
    messages: Vec<Ecrit>,
    /// Message direct : exclu du résumé.
    #[serde(default)]
    direct: bool,
    /// Salon ouvert à des externes : exclu du résumé.
    #[serde(default)]
    externes: bool,
    /// Salon chiffré, comme un salon privé de Tchap : l'agent l'autorise d'abord.
    #[serde(default = "oui")]
    chiffre: bool,
}

fn oui() -> bool {
    true
}

/// Les points attendus d'une conversation du jeu d'évaluation.
#[derive(Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Attendus {
    pub decisions: Vec<String>,
    /// Questions et demandes adressées au lecteur.
    pub questions: Vec<String>,
    pub echeances: Vec<String>,
    /// Ce qu'un résumé fautif retiendrait.
    pub pieges: Vec<String>,
    pub a_ne_pas_retenir: Vec<String>,
}

/// Un message du corpus, tel qu'il est écrit dans le fichier.
#[derive(Deserialize)]
struct Ecrit {
    /// Clé de l'auteur dans `personnes`, ou [`LECTEUR`].
    de: String,
    /// Date et heure fictives, « 2026-12-15T10:02 ».
    le: String,
    texte: String,
    /// Nom d'une pièce jointe : elle ne part jamais.
    #[serde(default)]
    piece: Option<String>,
    #[serde(default)]
    modifie: bool,
    /// Réactions : `[["👍", 12], ["✅", 5]]`.
    #[serde(default)]
    reactions: Vec<(String, usize)>,
}

impl Corpus {
    /// Une conversation fictive, du jeu d'évaluation ou non.
    pub fn conversation(&self, id: &str) -> Option<&Conversation> {
        self.conversations.iter().chain(&self.hors_evaluation).find(|c| c.id == id)
    }

    /// Le jeu d'évaluation.
    pub fn conversations(&self) -> &[Conversation] {
        &self.conversations
    }

    /// Toutes les conversations que le moteur connaît.
    pub fn toutes(&self) -> impl Iterator<Item = &Conversation> {
        self.conversations.iter().chain(&self.hors_evaluation)
    }

    /// Nom affiché d'une personne du corpus.
    pub fn nom(&self, cle: &str) -> Option<&str> {
        self.personnes.get(cle).map(String::as_str)
    }

    #[cfg(test)]
    pub fn personnes(&self) -> impl Iterator<Item = (&str, &str)> {
        self.personnes.iter().map(|(cle, nom)| (cle.as_str(), nom.as_str()))
    }

    /// Les messages non lus d'une conversation, comme le lecteur d'un salon les rendrait.
    pub fn source(&self, conversation: &Conversation) -> Source {
        let non_lus = conversation.messages.get(conversation.non_lus_depuis..).unwrap_or_default();
        let messages = non_lus
            .iter()
            .enumerate()
            .map(|(rang, ecrit)| Message {
                id: Some(format!("{}-{}", conversation.id, conversation.non_lus_depuis + rang + 1)),
                auteur: ecrit.de.clone(),
                nom: self.nom(&ecrit.de).unwrap_or("Quelqu’un").to_owned(),
                lecteur: ecrit.de == LECTEUR,
                le: ecrit.le.clone(),
                texte: ecrit.texte.clone(),
                piece: ecrit.piece.is_some(),
                modifie: ecrit.modifie,
                reactions: ecrit.reactions.clone(),
                fil: None,
            })
            .collect();
        let mut personnes: Vec<(String, String)> =
            self.personnes.iter().map(|(cle, nom)| (cle.clone(), nom.clone())).collect();
        // L'ordre d'une table de hachage change d'un lancement à l'autre.
        personnes.sort();
        Source { messages, personnes, ..Source::default() }
    }
}

impl Conversation {
    /// Ce que la garde regarde d'un salon.
    pub fn salon(&self) -> Salon {
        Salon { direct: self.direct, externes: Some(self.externes), chiffre: self.chiffre }
    }
}

/// Le corpus de l'essai, lu une fois.
pub fn corpus() -> &'static Corpus {
    static CORPUS: OnceLock<Corpus> = OnceLock::new();
    CORPUS.get_or_init(|| {
        serde_json::from_str(include_str!("../../../src/lib/ia-conversations.json"))
            .expect("src/lib/ia-conversations.json\u{a0}: format inattendu")
    })
}
