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
/// Un DeepSeek qui porte un de ces mots n'est jamais retenu d'office : modèle
/// brut, lecture d'images, vecteurs, variante sans appel d'outil, variante dont
/// un tiers a retiré les garde-fous, ou offre gratuite, dont le fournisseur
/// peut garder ce qu'il reçoit.
const UNFIT: [&str; 11] = [
    "base",
    "ocr",
    "embedding",
    "embed",
    "vl",
    "speciale",
    "uncensored",
    "abliterated",
    "unrestricted",
    "heretic",
    "free",
];
/// Un DeepSeek allégé : à version égale, l'autre passe devant.
const LIGHT: [&str; 4] = ["flash", "lite", "mini", "tiny"];
/// Ce qui commence un mot d'un petit modèle d'une autre famille formé sur les
/// réponses de DeepSeek.
const FOREIGN: [&str; 3] = ["distil", "qwen", "llama"];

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
/// modèle déjà choisi (`current`), seulement s'il est plus récent que lui
/// ([`Rank::renews`]) : le choix d'une autre famille est celui de l'agent. Un
/// modèle que le service dit incapable d'appeler un outil n'est pas retenu :
/// iterion demande la synthèse par un appel d'outil.
pub(super) fn suggested(models: &[DigestModel], current: &str) -> Option<String> {
    let mut chosen = Rank::of(current);
    if chosen.is_none() && !current.is_empty() {
        return None;
    }
    let mut ranked: Vec<(Rank, &String)> = models
        .iter()
        .filter(|model| model.tools != Some(false))
        .filter_map(|model| Some((Rank::of(&model.id)?, &model.id)))
        .collect();
    let years = ranked.iter().map(|(rank, _)| rank).chain(&chosen).filter_map(|rank| rank.edition);
    let year = years.map(|(year, _)| year).max().unwrap_or_default();
    for rank in ranked.iter_mut().map(|(rank, _)| rank).chain(&mut chosen) {
        rank.edition = rank.edition.map(|(own, day)| (if own == 0 { year } else { own }, day));
    }
    ranked
        .into_iter()
        .filter(|(rank, _)| chosen.as_ref().is_none_or(|chosen| rank.renews(chosen)))
        .max()
        .map(|(_, id)| id.clone())
}

/// `id` peut être retenu d'office.
pub(super) fn eligible(id: &str) -> bool {
    Rank::of(id).is_some()
}

/// La place d'un DeepSeek parmi les autres, du premier critère au dernier. Le
/// nom entier départage deux rangs égaux ([`suggested`]) : l'ordre du service
/// ne compte jamais.
#[derive(Debug, Eq, Ord, PartialEq, PartialOrd)]
struct Rank {
    /// Pas un petit modèle d'une autre famille ([`FOREIGN`]).
    own: bool,
    /// Vide pour un nom sans version (« deepseek-chat »).
    version: Vec<u32>,
    full: bool,
    /// La date de l'édition, si le nom en porte une ([`edition`]). Un nom sans
    /// année est de la dernière que les autres écrivent ([`suggested`]).
    edition: Option<(u32, u32)>,
    /// Le nom le plus court : celui qu'aucune variante ne précise.
    words: Reverse<usize>,
    /// Puis celui que son préfixe allonge le moins.
    length: Reverse<usize>,
}

impl Rank {
    /// Rien si `id` n'est pas un DeepSeek, si ce qui suit ce nom n'est ni une
    /// version ni un nom d'usage (« deepseek-coder-v2 » est d'une autre
    /// lignée), ou s'il ne se retient pas d'office ([`UNFIT`]).
    fn of(id: &str) -> Option<Self> {
        let id = id.to_lowercase();
        // Le dernier : « deepseek-ai/deepseek-v3.2 » nomme d'abord son éditeur.
        let (before, rest) = id.rsplit_once("deepseek")?;
        let words = words_of(rest);
        let has = |among: &[&str]| words.iter().any(|word| among.contains(word));
        // Devant le nom aussi : « free/deepseek-v4 ».
        if has(&UNFIT) || words_of(before).iter().any(|word| UNFIT.contains(word)) {
            return None;
        }
        let version = match words.split_first() {
            None => Vec::new(),
            // Un nom d'usage, seul ou devant la version (« deepseek-chat-v3.1 »).
            Some((&("chat" | "latest" | "pro" | "flash"), more)) => version(more).unwrap_or_default(),
            Some(_) => version(&words)?,
        };
        Some(Self {
            own: !words.iter().any(|word| FOREIGN.iter().any(|foreign| word.starts_with(foreign))),
            version,
            full: !has(&LIGHT),
            edition: words.iter().rev().find_map(|word| edition(word)),
            words: Reverse(words.len()),
            length: Reverse(id.len()),
        })
    }

    /// Plus récent que le modèle déjà choisi : une version plus haute, ou une
    /// édition plus récente de la même variante. Un nom sans version suit celle
    /// que le service lui donne : rien ne se dit plus récent que lui.
    fn renews(&self, chosen: &Self) -> bool {
        let edited = self.version == chosen.version && self.full == chosen.full && self.edition > chosen.edition;
        !chosen.version.is_empty() && self.own >= chosen.own && (self.version > chosen.version || edited)
    }
}

/// Les mots d'un nom : des lettres, des chiffres, et les points qu'ils entourent.
fn words_of(name: &str) -> Vec<&str> {
    name.split(|c: char| !(c.is_ascii_alphanumeric() || c == '.'))
        .map(|word| word.trim_matches('.'))
        .filter(|word| !word.is_empty())
        .collect()
}

/// La version que `words` commence par dire, s'il en dit une.
fn version(words: &[&str]) -> Option<Vec<u32>> {
    let (first, more) = words.split_first()?;
    let mut version = numbers(first)?;
    // « v3-1 » pour 3.1 ; un nombre plus long est une date ou une taille.
    if let [_] = version[..]
        && let Some(minor) = more.first().and_then(|word| number(word))
    {
        version.push(minor);
    }
    Some(version)
}

/// Les nombres d'une version : « v3.2 », « r1 », « 4 », et « v3p1 » chez les
/// services qui n'écrivent pas de point. Rien pour un autre mot.
fn numbers(word: &str) -> Option<Vec<u32>> {
    let digits = word.strip_prefix(['v', 'r']).unwrap_or(word);
    digits.split(['.', 'p']).map(number).collect()
}

/// Un nombre d'une version : deux chiffres au plus, au-delà c'est une date.
fn number(digits: &str) -> Option<u32> {
    (digits.len() <= 2).then(|| digits.parse().ok()).flatten()
}

/// La date qu'un mot du nom écrit : MMJJ, AAMMJJ ou AAAAMMJJ. Son année, 0 si
/// le mot n'en a pas, puis MMJJ.
fn edition(word: &str) -> Option<(u32, u32)> {
    let date: u32 = matches!(word.len(), 4 | 6 | 8).then(|| word.parse().ok()).flatten()?;
    let (month, day) = (date / 100 % 100, date % 100);
    let year = if word.len() == 6 { 2000 + date / 10_000 } else { date / 10_000 };
    ((1..=12).contains(&month) && (1..=31).contains(&day)).then_some((year, date % 10_000))
}

#[cfg(test)]
#[path = "choice_tests.rs"]
mod tests;
