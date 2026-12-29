//! Le choix du modèle (#1670) : ce que la page montre des modèles du service,
//! et le modèle retenu quand l'agent n'en a pas choisi, le DeepSeek le plus
//! récent. Pur : la liste vient de [`crate::iterion::workflow::models`], et ce
//! que le service en dit de [`crate::iterion::workflow::described`].
//!
//! Le service ne date pas ses modèles : « le plus récent » se lit dans leur
//! nom. Un nom qui ne se lit pas ainsi n'est jamais retenu d'office.

use std::{
    cmp::Reverse,
    collections::{HashMap, HashSet},
};

use super::DigestModel;
use crate::iterion::workflow::Described;

/// Les genres de modèles qui écrivent un texte, tels que LiteLLM les nomme.
/// Un genre absent ne dit rien : le modèle reste proposé.
const WRITERS: [&str; 3] = ["chat", "completion", "responses"];
/// Un DeepSeek qui porte un de ces mots n'écrit pas de synthèse : modèle brut,
/// lecture d'images, vecteurs, ou variante sans appel d'outil.
const UNFIT: [&str; 6] = ["base", "ocr", "embedding", "embed", "vl", "speciale"];
/// Un DeepSeek allégé : à version égale, l'autre passe devant.
const LIGHT: [&str; 4] = ["flash", "lite", "mini", "tiny"];

/// Les modèles à proposer, dans l'ordre du service et sans doublon : ceux de
/// `ids`, sauf ceux que `described` dit d'un genre qui n'écrit pas de texte.
/// Un nom peut servir plusieurs déploiements : il n'est écarté, ou dit
/// incapable d'appeler un outil, que si tous le disent.
pub(super) fn offered(ids: Vec<String>, described: &[Described]) -> Vec<DigestModel> {
    let mut deployments: HashMap<&str, Vec<&Described>> = HashMap::new();
    for deployment in described {
        deployments.entry(&deployment.name).or_default().push(deployment);
    }
    let mut seen = HashSet::new();
    let mut models = Vec::new();
    for id in ids {
        if !seen.insert(id.clone()) {
            continue;
        }
        let deployed = deployments.get(id.as_str()).map(Vec::as_slice).unwrap_or_default();
        let agree =
            |says: &dyn Fn(&Described) -> bool| !deployed.is_empty() && deployed.iter().all(|model| says(model));
        if agree(&|model| model.mode.as_deref().is_some_and(|mode| !WRITERS.contains(&mode))) {
            continue;
        }
        let tools = [true, false].into_iter().find(|says| agree(&|model| model.tools == Some(*says)));
        models.push(DigestModel { id, tools });
    }
    models
}

/// Le modèle à retenir : le DeepSeek le plus récent de `models`. Avec un
/// modèle déjà choisi (`current`), seulement si c'est un DeepSeek d'une
/// version plus ancienne : le choix d'une autre famille est celui de l'agent.
/// Un modèle que le service dit incapable d'appeler un outil n'est pas retenu :
/// iterion demande la synthèse par un appel d'outil.
pub(super) fn suggested(models: &[DigestModel], current: &str) -> Option<String> {
    let (best, id) = models
        .iter()
        .filter(|model| model.tools != Some(false))
        .filter_map(|model| Some((Rank::of(&model.id)?, &model.id)))
        .max()?;
    let wanted = current.is_empty() || Rank::of(current).is_some_and(|rank| rank.version < best.version);
    wanted.then(|| id.clone())
}

/// La place d'un DeepSeek parmi les autres, du premier critère au dernier. Le
/// nom départage deux rangs égaux ([`suggested`]) : l'ordre du service ne
/// compte jamais.
#[derive(Debug, Eq, Ord, PartialEq, PartialOrd)]
struct Rank {
    /// Pas un petit modèle d'une autre famille formé sur ses réponses.
    own: bool,
    /// Vide pour un nom sans version (« deepseek-chat »).
    version: Vec<u32>,
    full: bool,
    /// Le nom le plus court : celui qu'aucune variante ne précise.
    words: Reverse<usize>,
}

impl Rank {
    /// Rien si `id` n'est pas un DeepSeek, si sa version ne suit pas aussitôt
    /// ce nom (« deepseek-coder-v2 » est d'une autre lignée), ou s'il n'écrit
    /// pas de synthèse ([`UNFIT`]).
    fn of(id: &str) -> Option<Self> {
        let id = id.to_lowercase();
        // Le dernier : « deepseek-ai/deepseek-v3.2 » nomme d'abord son éditeur.
        let (_, rest) = id.rsplit_once("deepseek")?;
        let words: Vec<&str> = rest
            .split(|c: char| !(c.is_ascii_alphanumeric() || c == '.'))
            .map(|word| word.trim_matches('.'))
            .filter(|word| !word.is_empty())
            .collect();
        let has = |among: &[&str]| words.iter().any(|word| among.contains(word));
        if has(&UNFIT) {
            return None;
        }
        let version = match words.split_first() {
            // Le nom que le service donne à sa version courante.
            None | Some((&("chat" | "latest"), _)) => Vec::new(),
            Some((first, more)) => {
                let mut version = numbers(first)?;
                // « v3-1 » pour 3.1 ; un nombre plus long est une date ou une taille.
                if let [_] = version[..]
                    && let Some(minor) = more.first().filter(|word| word.len() <= 2)
                    && let Ok(minor) = minor.parse()
                {
                    version.push(minor);
                }
                version
            }
        };
        Some(Self { own: !has(&["distill"]), version, full: !has(&LIGHT), words: Reverse(words.len()) })
    }
}

/// Les nombres d'une version : « v3.2 », « r1 », « 4 », et « v3p1 » chez les
/// services qui n'écrivent pas de point. Rien pour un autre mot.
fn numbers(word: &str) -> Option<Vec<u32>> {
    let digits = word.strip_prefix(['v', 'r']).unwrap_or(word);
    digits.split(['.', 'p']).map(|part| part.parse().ok()).collect()
}

#[cfg(test)]
#[path = "choice_tests.rs"]
mod tests;
