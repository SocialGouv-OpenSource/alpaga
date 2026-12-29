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
    let cases: [(&str, &[&str], Option<&str>); 17] = [
        ("versions", &["deepseek-v3.1", "deepseek-v4", "deepseek-v3.2"], Some("deepseek-v4")),
        ("pas l'ordre alphabétique", &["deepseek-v9", "deepseek-v10"], Some("deepseek-v10")),
        ("mineure", &["deepseek-v3", "deepseek-v3.2", "deepseek-v3.1"], Some("deepseek-v3.2")),
        ("r1 et v3", &["deepseek-r1", "deepseek-v3"], Some("deepseek-v3")),
        ("éditeur devant", &["deepseek-ai/DeepSeek-V3.2", "deepseek/deepseek-r1"], Some("deepseek-ai/DeepSeek-V3.2")),
        ("point pour séparateur", &["us.deepseek.r1-v1:0", "deepseek.v3-v1:0"], Some("deepseek.v3-v1:0")),
        ("« p » pour un point", &["fournisseur/deepseek-v3p1", "deepseek-v3"], Some("fournisseur/deepseek-v3p1")),
        ("tiret pour un point", &["deepseek-v3-1-250821", "deepseek-v3"], Some("deepseek-v3-1-250821")),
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
    ];
    for (what, current, wanted) in cases {
        assert_eq!(chosen(&served, current).as_deref(), wanted, "{what}");
    }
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
