//! Le registre : les intégrations que l'app connaît. C'est la seule ligne à
//! ajouter pour une intégration de plus ; la coque, elle, n'en nomme aucune.
//!
//! Il donne les cases des réglages et les entrées du menu. Il sert au lancement,
//! pour refaire les onglets épinglés : une clé gardée dans le fichier d'épingles
//! ne redevient un onglet que si elle est ici.

use std::sync::Arc;

use super::{Behaviour, declaration::Integration};

pub type Registered = (&'static Integration, Arc<dyn Behaviour>);

pub fn all() -> Vec<Registered> {
    vec![(&crate::parc::PARC, crate::parc::behaviour())]
}
