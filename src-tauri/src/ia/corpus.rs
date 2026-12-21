//! Les conversations fictives du prototype, embarquées dans le moteur.
//!
//! C'est la garde principale : le moteur ne reçoit de la page qu'un
//! identifiant de conversation, et ne sait envoyer que le texte de ce fichier,
//! écrit pour l'essai (`src/lib/ia-conversations.json`, que la démo affiche
//! aussi). Aucun message de Tchap ne peut arriver jusqu'ici.

use std::{collections::HashMap, sync::OnceLock};

use serde::Deserialize;

/// Dans le corpus, l'auteur des messages du lecteur.
pub const LECTEUR: &str = "me";

#[derive(Deserialize)]
pub struct Corpus {
    /// Clé courte → nom affiché (« jm » → « Julie Moreau »).
    personnes: HashMap<String, String>,
    conversations: Vec<Conversation>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Conversation {
    pub id: String,
    /// Rang du premier message non lu.
    non_lus_depuis: usize,
    messages: Vec<Message>,
}

#[derive(Deserialize)]
pub struct Message {
    /// Clé de l'auteur dans `personnes`, ou [`LECTEUR`].
    pub de: String,
    /// Date et heure fictives, « 2026-12-15T10:02 ».
    pub le: String,
    pub texte: String,
    /// Nom d'une pièce jointe : elle ne part jamais.
    #[serde(default)]
    pub piece: Option<String>,
}

impl Corpus {
    pub fn conversation(&self, id: &str) -> Option<&Conversation> {
        self.conversations.iter().find(|c| c.id == id)
    }

    pub fn conversations(&self) -> &[Conversation] {
        &self.conversations
    }

    /// Nom affiché d'une personne du corpus.
    pub fn nom(&self, cle: &str) -> Option<&str> {
        self.personnes.get(cle).map(String::as_str)
    }

    #[cfg(test)]
    pub fn personnes(&self) -> impl Iterator<Item = (&str, &str)> {
        self.personnes.iter().map(|(cle, nom)| (cle.as_str(), nom.as_str()))
    }
}

impl Conversation {
    /// Les messages que le lecteur n'a pas lus : ce qui part.
    pub fn non_lus(&self) -> &[Message] {
        self.messages.get(self.non_lus_depuis..).unwrap_or_default()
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
