//! Le choix du modèle, sur des noms tels que des services les écrivent.

use super::*;

fn models(ids: &[&str]) -> Vec<DigestModel> {
    ids.iter().map(|id| DigestModel { id: (*id).to_owned(), tools: None }).collect()
}

fn described(name: &str, mode: Option<&str>, tools: Option<bool>) -> Described {
    Described { name: name.to_owned(), mode: mode.map(str::to_owned), tools }
}

/// Le choix ne dépend pas de l'ordre du service : chaque liste passe dans les deux sens.
fn chosen(ids: &[&str], current: &str) -> Option<String> {
    let mut listed = models(ids);
    let one = suggested(&listed, current);
    listed.reverse();
    assert_eq!(suggested(&listed, current), one, "l'ordre du service change le choix parmi {ids:?}");
    one
}

#[test]
fn le_deepseek_le_plus_recent_est_retenu() {
    let cases: [(&str, &[&str], Option<&str>); 34] = [
        ("versions", &["deepseek-v3.1", "deepseek-v4", "deepseek-v3.2"], Some("deepseek-v4")),
        ("pas l'ordre alphabétique", &["deepseek-v9", "deepseek-v10"], Some("deepseek-v10")),
        ("mineure", &["deepseek-v3", "deepseek-v3.2", "deepseek-v3.1"], Some("deepseek-v3.2")),
        ("r1 et v3", &["deepseek-r1", "deepseek-v3"], Some("deepseek-v3")),
        ("éditeur devant", &["deepseek-ai/DeepSeek-V3.2", "deepseek/deepseek-r1"], Some("deepseek-ai/DeepSeek-V3.2")),
        ("point pour séparateur", &["us.deepseek.r1-v1:0", "deepseek.v3-v1:0"], Some("deepseek.v3-v1:0")),
        ("« p » pour un point", &["fournisseur/deepseek-v3p1", "deepseek-v3"], Some("fournisseur/deepseek-v3p1")),
        ("tiret pour un point", &["deepseek-v3-1", "deepseek-v3-0324"], Some("deepseek-v3-1")),
        ("une date n'est pas une version", &["deepseek-v3-0324", "deepseek-v3.1"], Some("deepseek-v3.1")),
        ("allégé", &["deepseek-v4-flash", "deepseek-v4-pro"], Some("deepseek-v4-pro")),
        ("allégé mais plus récent", &["deepseek-v5-flash", "deepseek-v4-pro"], Some("deepseek-v5-flash")),
        ("le nom sans variante", &["deepseek-v4-pro", "deepseek-v4"], Some("deepseek-v4")),
        ("sans version", &["deepseek-chat", "deepseek-r1"], Some("deepseek-r1")),
        ("sans version, seul", &["deepseek-chat", "mistral-large"], Some("deepseek-chat")),
        ("formé sur ses réponses", &["deepseek-r1-distill-llama-70b", "deepseek-chat"], Some("deepseek-chat")),
        (
            "d'une autre lignée, ou qui n'écrit pas",
            &["deepseek-coder-v2", "deepseek-ocr-2", "deepseek-v3-base", "deepseek-v3.2-speciale", "deepseek-67b-chat"],
            None,
        ),
        ("aucun DeepSeek", &["mistral-large", "gpt-oss-120b"], None),
        (
            "la dernière édition",
            &["deepseek-v4.1-flash", "deepseek-v4.1-flash-1017", "deepseek-v4.1-flash-1214"],
            Some("deepseek-v4.1-flash-1214"),
        ),
        (
            "la dernière édition, quel que soit l'éditeur",
            &["deepseek/deepseek-v4.1-flash-1017", "deepseek-ai/DeepSeek-V4.1-Flash-1214"],
            Some("deepseek-ai/DeepSeek-V4.1-Flash-1214"),
        ),
        ("une version passe devant une édition", &["deepseek-v3-1214", "deepseek-v3.1"], Some("deepseek-v3.1")),
        (
            "ni une taille ni une année ne sont une édition",
            &["deepseek-v4-1048", "deepseek-v4-2024", "deepseek-v4"],
            Some("deepseek-v4"),
        ),
        ("une date n'est pas une version, sans version", &["deepseek-20250324", "deepseek-v4"], Some("deepseek-v4")),
        ("le nom d'usage sans version", &["DeepSeek-Flash", "MiniMax-M3"], Some("DeepSeek-Flash")),
        ("le nom d'usage derrière une version", &["deepseek-flash", "deepseek-v4-pro"], Some("deepseek-v4-pro")),
        ("le nom d'usage, puis « latest »", &["deepseek-pro-latest"], Some("deepseek-pro-latest")),
        (
            "la version après « chat »",
            &["deepseek/deepseek-chat-v3.1", "deepseek/deepseek-r1"],
            Some("deepseek/deepseek-chat-v3.1"),
        ),
        (
            "sans garde-fous, ou gratuit",
            &[
                "deepseek-v4-uncensored",
                "deepseek-v4-abliterated",
                "deepseek/deepseek-v4:free",
                "deepseek-v4-heretic",
                "deepseek-v4-unrestricted",
            ],
            None,
        ),
        (
            "sans garde-fous, ou gratuit, dit devant le nom",
            &[
                "free/deepseek-v4",
                "free-deepseek-v4",
                "uncensored/deepseek-ai/deepseek-v4",
                "deepseek-free/deepseek-v4",
            ],
            None,
        ),
        (
            "une édition sans année est de la dernière année écrite",
            &["deepseek-v4-pro-20260423", "deepseek-v4-pro-0813", "deepseek-v4-pro-250930"],
            Some("deepseek-v4-pro-0813"),
        ),
        (
            "l'année compte entre deux éditions qui la disent",
            &["deepseek-v3-20241226", "deepseek-v3-250324"],
            Some("deepseek-v3-250324"),
        ),
        ("formé sur ses réponses, au participe", &["deepseek-r1-distilled-7b", "deepseek-chat"], Some("deepseek-chat")),
        ("d'une autre famille : qwen", &["deepseek-r1-0528-qwen3-8b", "deepseek-chat"], Some("deepseek-chat")),
        ("d'une autre famille : llama", &["deepseek-r1-llama-8b", "deepseek-chat"], Some("deepseek-chat")),
        ("sans préfixe d'abord", &["e2ee-deepseek-v4", "deepseek-v4"], Some("deepseek-v4")),
    ];
    for (what, ids, wanted) in cases {
        assert_eq!(chosen(ids, "").as_deref(), wanted, "{what}");
    }
}

#[test]
fn deux_rangs_egaux_se_departagent_par_le_nom() {
    assert_eq!(chosen(&["b/deepseek-v4", "a/deepseek-v4"], "").as_deref(), Some("b/deepseek-v4"));
}

#[test]
fn un_modele_deja_choisi_n_est_remplace_que_par_un_deepseek_plus_recent() {
    let served = ["deepseek-v4", "deepseek-v4-flash", "deepseek-v3.2", "mistral-large"];
    let cases = [
        ("plus ancien", "deepseek-v3.2", Some("deepseek-v4")),
        ("plus ancien, retiré du service", "deepseek-r1", Some("deepseek-v4")),
        ("le même", "deepseek-v4", None),
        ("la même version, allégée", "deepseek-v4-flash", None),
        ("plus récent, retiré du service", "deepseek-v5", None),
        ("d'une autre famille", "mistral-large", None),
        ("un nom sans version, qui suit celle du service", "deepseek-latest", None),
        ("la version après « chat »", "deepseek/deepseek-chat-v4", None),
    ];
    for (what, current, wanted) in cases {
        assert_eq!(chosen(&served, current).as_deref(), wanted, "{what}");
    }
}

/// À version égale, seule une édition plus récente de la même variante se propose.
#[test]
fn une_edition_plus_recente_se_propose_dans_la_meme_variante() {
    let served = ["deepseek-v4-flash", "deepseek-v4-flash-1017", "deepseek-v4-flash-1214", "deepseek-v4-pro-1224"];
    let cases = [
        ("sans date", "deepseek-v4-flash", Some("deepseek-v4-flash-1214")),
        ("plus ancienne", "deepseek-v4-flash-1017", Some("deepseek-v4-flash-1214")),
        ("la dernière", "deepseek-v4-flash-1214", None),
        ("la dernière, chez un autre éditeur", "deepseek-ai/DeepSeek-V4-Flash-1214", None),
        ("l'autre variante", "deepseek-v4-pro-1224", None),
        ("une version plus ancienne", "deepseek-v3.2", Some("deepseek-v4-pro-1224")),
    ];
    for (what, current, wanted) in cases {
        assert_eq!(chosen(&served, current).as_deref(), wanted, "{what}");
    }
    // Une année écrite ou non ne fait pas une édition plus récente.
    assert_eq!(chosen(&["deepseek-v4-20260423"], "deepseek-v4-0813"), None);
    assert_eq!(chosen(&["deepseek-v4-0813"], "deepseek-v4-20260423").as_deref(), Some("deepseek-v4-0813"));
    // Un petit modèle formé sur ses réponses ne prend pas la place d'un DeepSeek choisi.
    assert_eq!(chosen(&["deepseek-r2-distill-llama-70b"], "deepseek-r1"), None);
}

#[test]
fn un_modele_qui_n_appelle_pas_d_outil_n_est_pas_retenu() {
    let mut listed = models(&["deepseek-v4", "deepseek-v3.2"]);
    listed[0].tools = Some(false);
    assert_eq!(suggested(&listed, "").as_deref(), Some("deepseek-v3.2"));
}

#[test]
fn les_modeles_proposes_suivent_ce_que_le_service_en_dit() {
    let ids = ["ecrit", "vecteurs", "inconnu", "sans-outil", "double", "partage", "ecrit"].map(str::to_owned).to_vec();
    let said = [
        described("ecrit", Some("chat"), Some(true)),
        described("vecteurs", Some("embedding"), None),
        described("sans-outil", None, Some(false)),
        // Deux déploiements sous un nom : d'accord, puis non.
        described("double", Some("chat"), Some(false)),
        described("double", Some("responses"), Some(false)),
        described("partage", Some("embedding"), Some(false)),
        described("partage", Some("chat"), Some(true)),
        described("absent-de-la-liste", Some("chat"), Some(true)),
    ];
    let wanted = [
        ("ecrit", Some(true)),
        ("inconnu", None),
        ("sans-outil", Some(false)),
        ("double", Some(false)),
        ("partage", None),
    ]
    .map(|(id, tools)| DigestModel { id: id.to_owned(), tools });
    assert_eq!(offered(ids.clone(), &said), wanted);
    let mut reversed = said;
    reversed.reverse();
    assert_eq!(offered(ids, &reversed), wanted, "l'ordre des déploiements change la réponse");
}

#[test]
fn un_service_qui_ne_dit_rien_laisse_la_liste_telle_quelle() {
    assert_eq!(offered(vec!["b".to_owned(), "a".to_owned()], &[]), models(&["b", "a"]));
}
