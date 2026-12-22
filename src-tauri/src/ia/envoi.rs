//! Ce qui part vers le modèle : des messages lus (corpus fictif ou salon), on
//! fait le texte envoyé. N'en sortent que le texte nettoyé (`nettoyage.rs`),
//! le prénom des auteurs et l'heure ; ni identifiant, ni pièce jointe, ni nom
//! du canal. Trop de messages : les plus récents seulement, découpés en lots.

use std::collections::HashMap;

use serde::Serialize;

use super::nettoyage::{self, Personne, Retraits};

/// Un message à résumer, quelle que soit sa source.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Message {
    /// Identifiant de l'événement, pour relier une réponse à son fil. Ne part jamais.
    pub id: Option<String>,
    /// Identifiant stable de l'auteur (clé du corpus, identifiant Matrix). Ne part jamais.
    pub auteur: String,
    /// Nom affiché de l'auteur : seul son prénom part.
    pub nom: String,
    /// Écrit par le lecteur lui-même.
    pub lecteur: bool,
    /// Date et heure locales, « 2026-12-15T10:02 ».
    pub le: String,
    pub texte: String,
    /// Une pièce jointe l'accompagne : elle reste sur l'appareil.
    pub piece: bool,
    pub modifie: bool,
    /// Réactions : l'emoji et le nombre de personnes, sans leurs noms.
    pub reactions: Vec<(String, usize)>,
    /// Réponse dans un fil : l'événement qui l'a ouvert.
    pub fil: Option<String>,
}

/// Ce qu'on a lu d'une conversation.
#[derive(Clone, Debug, Default)]
pub struct Source {
    /// Les messages non lus, du plus ancien au plus récent.
    pub messages: Vec<Message>,
    /// Personnes connues de la conversation (identifiant, nom affiché), pour
    /// reconnaître leurs noms dans le texte.
    pub personnes: Vec<(String, String)>,
    /// Messages supprimés par leur auteur : ils ne partent pas.
    pub supprimes: usize,
    /// Messages chiffrés que l'appareil ne sait pas lire.
    pub illisibles: usize,
    /// Le repère de lecture n'a pas été retrouvé : la liste peut être incomplète.
    pub incomplet: bool,
}

/// Les tailles au-delà desquelles on coupe.
#[derive(Clone, Copy, Debug)]
pub struct Limites {
    /// Messages par résumé : au-delà, les plus récents seulement.
    pub messages: usize,
    /// Caractères par message : au-delà, le début seulement.
    pub par_message: usize,
    /// Caractères par demande au modèle : au-delà, plusieurs demandes.
    pub par_lot: usize,
}

impl Default for Limites {
    fn default() -> Self {
        Self { messages: 300, par_message: 2_000, par_lot: 24_000 }
    }
}

/// Ce qui part, et de quoi le dire à l'agent avant l'envoi.
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Envoi {
    /// Nombre de messages envoyés.
    pub messages: usize,
    pub auteurs: usize,
    /// Premier et dernier message envoyés, « 2026-12-15T10:02 ».
    pub debut: String,
    pub fin: String,
    /// Pièces jointes laissées sur l'appareil.
    pub pieces_ecartees: usize,
    /// Réponses dans un fil, parmi les messages envoyés.
    pub fils: usize,
    pub supprimes: usize,
    pub illisibles: usize,
    /// Messages plus anciens laissés de côté (plafond dépassé).
    pub ecartes: usize,
    /// Messages dont seul le début part.
    pub raccourcis: usize,
    pub incomplet: bool,
    /// Ce que le nettoyage a remplacé dans le texte.
    pub retraits: Retraits,
    /// Le texte exact de chaque demande, après la consigne.
    pub lots: Vec<String>,
}

const JOURS: [&str; 7] = ["lun.", "mar.", "mer.", "jeu.", "ven.", "sam.", "dim."];

/// Jours depuis le 1er janvier 1970 (calendrier grégorien).
fn jours_depuis_1970(annee: i64, mois: i64, jour: i64) -> i64 {
    let a = if mois <= 2 { annee - 1 } else { annee };
    let ere = a.div_euclid(400);
    let dans_ere = a - ere * 400;
    let dans_annee = (153 * ((mois + 9) % 12) + 2) / 5 + jour - 1;
    ere * 146_097 + dans_ere * 365 + dans_ere / 4 - dans_ere / 100 + dans_annee - 719_468
}

/// « 2026-12-15T10:02 » → « mar. 15/12 10:02 ». Une date illisible reste telle quelle.
pub fn date_courte(le: &str) -> String {
    let lue = (|| {
        let (date, heure) = le.split_once('T')?;
        let mut parts = date.split('-').map(|p| p.parse::<i64>().ok());
        let (annee, mois, jour) = (parts.next()??, parts.next()??, parts.next()??);
        if !(1..=12).contains(&mois) || !(1..=31).contains(&jour) {
            return None;
        }
        // Le 1er janvier 1970 était un jeudi.
        let semaine = JOURS[(jours_depuis_1970(annee, mois, jour) + 3).rem_euclid(7) as usize];
        Some(format!("{semaine} {jour:02}/{mois:02} {heure}"))
    })();
    lue.unwrap_or_else(|| le.to_owned())
}

/// L'heure d'un message, « 10:02 ».
fn heure(le: &str) -> &str {
    le.split_once('T').map_or(le, |(_, heure)| heure)
}

/// Un horodatage de Matrix (millisecondes, UTC) à l'heure de l'appareil, dont
/// la page donne le décalage en minutes : « 2026-12-15T10:02 ». Le moteur n'a
/// pas de fuseaux horaires.
pub fn date_locale(ts_ms: u64, decalage_minutes: i32) -> String {
    let minutes = (ts_ms / 60_000) as i64 + i64::from(decalage_minutes.clamp(-14 * 60, 14 * 60));
    let jours = minutes.div_euclid(1440);
    let dans_le_jour = minutes.rem_euclid(1440);
    // L'inverse de `jours_depuis_1970`.
    let z = jours + 719_468;
    let ere = z.div_euclid(146_097);
    let dans_ere = z - ere * 146_097;
    let annee_ere = (dans_ere - dans_ere / 1_460 + dans_ere / 36_524 - dans_ere / 146_096) / 365;
    let dans_annee = dans_ere - (365 * annee_ere + annee_ere / 4 - annee_ere / 100);
    let m = (5 * dans_annee + 2) / 153;
    let jour = dans_annee - (153 * m + 2) / 5 + 1;
    let mois = if m < 10 { m + 3 } else { m - 9 };
    let annee = annee_ere + ere * 400 + i64::from(mois <= 2);
    format!("{annee:04}-{mois:02}-{jour:02}T{:02}:{:02}", dans_le_jour / 60, dans_le_jour % 60)
}

/// Le nom d'une personne sans le service que Tchap lui accole : « Julie
/// Moreau [Direction] » → « Julie Moreau ».
pub fn nom_propre(nom: &str) -> &str {
    nom.split_once(" [").map_or(nom, |(avant, _)| avant).trim()
}

/// Le prénom d'un nom affiché : son premier mot.
pub fn prenom(nom: &str) -> &str {
    nom_propre(nom).split_whitespace().next().unwrap_or(nom)
}

/// Comment chaque personne est nommée dans l'envoi : par son prénom, jamais
/// par son identifiant Matrix (sur Tchap, il reprend l'adresse e-mail). Deux
/// personnes du même prénom gardent l'initiale de leur nom : « Thomas G. ».
fn etiquettes<'a>(personnes: &[(&'a str, &'a str)]) -> HashMap<&'a str, String> {
    personnes
        .iter()
        .map(|&(id, nom)| {
            let seul = personnes.iter().filter(|(_, autre)| prenom(autre) == prenom(nom)).count() == 1;
            let mots = nom_propre(nom).split_whitespace().count();
            let initiale = nom_propre(nom).split_whitespace().last().and_then(|mot| mot.chars().next());
            let etiquette = match (seul, initiale) {
                (false, Some(initiale)) if mots > 1 => format!("{} {initiale}.", prenom(nom)),
                _ => prenom(nom).to_owned(),
            };
            (id, etiquette)
        })
        .collect()
}

/// Le début d'un texte trop long, coupé entre deux caractères.
fn raccourcir(texte: &str, max: usize) -> Option<String> {
    if texte.chars().count() <= max {
        return None;
    }
    let debut: String = texte.chars().take(max).collect();
    Some(format!("{} […]", debut.trim_end()))
}

/// Les réactions d'un message, sans les noms : « 👍 12, ✅ 5 ». Une réaction
/// peut être un texte libre : cinq au plus, courtes.
fn reactions(liste: &[(String, usize)]) -> Option<String> {
    let dites: Vec<String> = liste
        .iter()
        .filter(|(cle, nombre)| *nombre > 0 && cle.chars().count() <= 8 && !cle.contains(['[', ']', '\n']))
        .take(5)
        .map(|(cle, nombre)| format!("{cle} {nombre}"))
        .collect();
    (!dites.is_empty()).then(|| dites.join(", "))
}

/// Prépare l'envoi : les messages les plus récents dans la limite, nettoyés,
/// une ligne chacun, répartis en lots.
pub fn preparer(source: &Source, limites: &Limites) -> Envoi {
    let ecartes = source.messages.len().saturating_sub(limites.messages);
    let gardes = &source.messages[ecartes..];

    // Les personnes à nommer : les auteurs, et celles que le texte cite.
    let mut nommees: Vec<(&str, &str)> = Vec::new();
    for message in gardes.iter().filter(|m| !m.lecteur) {
        if !nommees.iter().any(|(id, _)| *id == message.auteur) {
            nommees.push((message.auteur.as_str(), message.nom.as_str()));
        }
    }
    let auteurs = nommees.len();
    for (id, nom) in &source.personnes {
        if !nommees.iter().any(|(connu, _)| connu == id)
            && gardes.iter().any(|m| nettoyage::cite(&m.texte, nom_propre(nom)))
        {
            nommees.push((id.as_str(), nom.as_str()));
        }
    }
    let noms = etiquettes(&nommees);
    // Toutes les personnes connues servent au nettoyage : un identifiant peut
    // désigner quelqu'un qui n'a rien écrit.
    let mut personnes: Vec<Personne<'_>> =
        nommees.iter().map(|&(id, nom)| Personne { id, nom: nom_propre(nom), etiquette: noms[id].clone() }).collect();
    for (id, nom) in &source.personnes {
        if !personnes.iter().any(|p| p.id == id.as_str()) {
            personnes.push(Personne { id: id.as_str(), nom: nom_propre(nom), etiquette: prenom(nom).to_owned() });
        }
    }

    // Les fils ouverts dans ce lot : une réponse dit de qui, et de quelle heure.
    let racines: HashMap<&str, (&str, &str)> = gardes
        .iter()
        .filter_map(|m| {
            let auteur = if m.lecteur { "@vous" } else { noms.get(m.auteur.as_str())?.as_str() };
            Some((m.id.as_deref()?, (auteur, heure(&m.le))))
        })
        .collect();

    let mut retraits = Retraits::default();
    let (mut pieces_ecartees, mut fils, mut raccourcis) = (0, 0, 0);
    let mut lignes = Vec::with_capacity(gardes.len());
    for message in gardes {
        let auteur = if message.lecteur {
            "@vous"
        } else {
            noms.get(message.auteur.as_str()).map_or("Quelqu’un", String::as_str)
        };
        let fil = match &message.fil {
            None => String::new(),
            Some(racine) => {
                fils += 1;
                match racines.get(racine.as_str()) {
                    Some((de, a)) => format!(", dans le fil ouvert par {de} à {a}"),
                    None => ", dans un fil plus ancien".to_owned(),
                }
            }
        };
        let propre = nettoyage::nettoyer(&message.texte, &personnes, &mut retraits);
        let texte = match raccourcir(&propre, limites.par_message) {
            Some(debut) => {
                raccourcis += 1;
                debut
            }
            None => propre,
        };
        // Les lignes suivantes d'un message sont décalées : le modèle voit où il finit.
        let mut ligne =
            format!("[{}] {auteur}{fil}\u{a0}: {}", date_courte(&message.le), texte.replace('\n', "\n    "));
        if message.modifie {
            ligne.push_str(" [modifié]");
        }
        if message.piece {
            pieces_ecartees += 1;
            ligne.push_str(" [pièce jointe non transmise]");
        }
        if let Some(reactions) = reactions(&message.reactions) {
            ligne.push_str(&format!(" [réactions\u{a0}: {reactions}]"));
        }
        lignes.push((ligne, message.le.as_str()));
    }

    // Les lots : autant de lignes que la taille le permet, jamais une ligne coupée.
    let mut groupes: Vec<Vec<&(String, &str)>> = Vec::new();
    let mut taille = 0;
    for ligne in &lignes {
        let longueur = ligne.0.chars().count() + 1;
        if groupes.is_empty() || taille + longueur > limites.par_lot {
            groupes.push(Vec::new());
            taille = 0;
        }
        taille += longueur;
        groupes.last_mut().expect("un lot vient d'être ouvert").push(ligne);
    }
    let total = groupes.len();
    let lots = groupes
        .iter()
        .enumerate()
        .map(|(rang, groupe)| {
            let (debut, fin) = (date_courte(groupe[0].1), date_courte(groupe[groupe.len() - 1].1));
            let titre = if total == 1 {
                format!("Messages non lus ({}), du {debut} au {fin}.", groupe.len())
            } else {
                format!(
                    "Messages non lus, partie {} sur {total} ({} messages), du {debut} au {fin}.",
                    rang + 1,
                    groupe.len()
                )
            };
            let corps: Vec<&str> = groupe.iter().map(|(ligne, _)| ligne.as_str()).collect();
            format!("{titre} Le lecteur est désigné par «\u{a0}@vous\u{a0}».\n\n{}", corps.join("\n"))
        })
        .collect();

    Envoi {
        messages: gardes.len(),
        auteurs,
        debut: gardes.first().map(|m| m.le.clone()).unwrap_or_default(),
        fin: gardes.last().map(|m| m.le.clone()).unwrap_or_default(),
        pieces_ecartees,
        fils,
        supprimes: source.supprimes,
        illisibles: source.illisibles,
        ecartes,
        raccourcis,
        incomplet: source.incomplet,
        retraits,
        lots,
    }
}
