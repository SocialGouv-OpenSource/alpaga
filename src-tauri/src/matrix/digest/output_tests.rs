//! Validation de la sortie du modèle (#1021) : ce qu'iterion laisse passer et
//! que le moteur refuse, les sources hors du lot, les adresses web que le lot
//! ne contient pas, les caractères invisibles, la borne des extraits.

use serde_json::{Value, json};

use super::{
    super::model::{Batch, Invalid, Kind, Message, Summary},
    *,
};
use crate::iterion::workflow::tests::Journal;

/// Une adresse que le premier message du lot contient.
const KNOWN_URL: &str = "https://intranet.exemple.invalid/note";
/// Une adresse qu'aucun message ne contient.
const FOREIGN_URL: &str = "https://ailleurs.exemple.invalid/clic?q=secret";

fn message(n: usize, text: &str, ts: Option<u64>) -> Message {
    Message {
        id: format!("m{n}"),
        room_id: format!("!salon{n}:serveur.exemple.invalid"),
        room_name: format!("Canal {n}"),
        event_id: format!("$evenement{n}"),
        thread_root: (n == 2).then(|| "$racine2".to_owned()),
        sender: format!("@compte{n}:serveur.exemple.invalid"),
        sender_name: format!("Auteur {n}"),
        own: false,
        ts,
        kind: Kind::Text,
        text: text.to_owned(),
    }
}

/// Un lot de trois messages ; le premier porte une adresse web, le dernier n'a pas d'heure.
fn batch() -> Batch {
    Batch {
        messages: vec![
            message(1, &format!("La mise en production est jeudi, voir {KNOWN_URL}."), Some(1_797_840_720_000)),
            message(2, "La recette doit être finie mercredi soir.", Some(1_797_844_500_000)),
            message(3, "Le portail est réparé.", None),
        ],
        ..Batch::default()
    }
}

/// Un point valide, qui cite `sources`.
fn point(title: &str, sources: Value) -> Value {
    json!({ "title": title, "summary": format!("Résumé de {title}."), "importance": "act", "sources": sources })
}

fn output(points: Vec<Value>) -> Value {
    json!({ "nothing": false, "title": "Titre de la synthèse", "points": points })
}

/// La synthèse que donne une sortie acceptée.
fn summary(output: &Value) -> Summary {
    validated(output, &batch()).expect("une sortie acceptée").expect("une synthèse")
}

/// Les titres des points gardés, dans l'ordre.
fn titles(summary: &Summary) -> Vec<&str> {
    summary.items.iter().map(|item| item.title.as_str()).collect()
}

#[test]
fn un_point_qui_cite_un_message_absent_du_lot_est_rejete_seul() {
    let kept = summary(&output(vec![
        point("Connu", json!(["m1"])),
        point("Inconnu", json!(["m9"])),
        point("Connu et inconnu", json!(["m2", "m9"])),
        point("Deux connus", json!(["m2", "m3"])),
    ]));
    assert_eq!(titles(&kept), ["Connu", "Deux connus"]);
    let cited: Vec<&str> = kept.items[1].sources.iter().map(|source| source.event_id.as_str()).collect();
    assert_eq!(cited, ["$evenement2", "$evenement3"]);
}

#[test]
fn une_adresse_web_absente_du_lot_est_retiree() {
    let mut said = point("Notes", json!(["m1"]));
    said["summary"] = json!(format!("Voir {KNOWN_URL} et {FOREIGN_URL} pour le détail."));
    let kept = summary(&output(vec![said]));
    assert_eq!(kept.items[0].summary, format!("Voir {KNOWN_URL} et pour le détail."));
    // Sous toutes ses formes, et avec la ponctuation qui la suit.
    let clean = |text: &str| without_foreign_urls(text, &batch());
    assert_eq!(clean(&format!("Ouvrez {FOREIGN_URL}.")), "Ouvrez.");
    assert_eq!(clean("Lien (HTTP://Ailleurs.exemple.invalid/x), puis la suite"), "Lien (), puis la suite");
    assert_eq!(clean("voir www.ailleurs.exemple.invalid/x"), "voir");
    assert_eq!(clean(&format!("[ici]({FOREIGN_URL})")), "[ici]()");
    assert_eq!(clean(&format!("{KNOWN_URL}, {KNOWN_URL}/autre")), format!("{KNOWN_URL},"), "à la lettre près");
    let plain = "Le protocole http:// et le préfixe www. ne sont pas des adresses.";
    assert_eq!(clean(plain), plain);
    assert_eq!(
        urls(&format!("a {KNOWN_URL}. b <{FOREIGN_URL}> c WWW.exemple.invalid! d http:// e")),
        [KNOWN_URL, FOREIGN_URL, "WWW.exemple.invalid"]
    );
    // Ce qui reste d'un retrait ne forme pas une autre adresse.
    for text in [
        "hthttps://a.invalid/ tp://b.invalid/x",
        "wwhttps://a.invalid/x w.c.invalid",
        "www https://a.invalid/x. c.invalid",
    ] {
        assert_eq!(urls(&clean(text)), Vec::<&str>::new(), "{text}");
    }
    // Une adresse que des caractères invisibles coupent est retirée elle aussi.
    let mut hidden = point("Lien caché", json!(["m1"]));
    hidden["summary"] = json!("Suivez ht\u{200b}tps://ailleurs.exemple.invalid/clic maintenant.");
    assert_eq!(summary(&output(vec![hidden])).items[0].summary, "Suivez maintenant.");
}

#[test]
fn l_extrait_d_une_source_fait_280_caracteres_au_plus_sans_caractere_invisible() {
    // Des lettres accentuées : deux octets chacune.
    let long = format!("\u{202e}Début\u{200b} {}", "é".repeat(400));
    let excerpt = source(&message(1, &long, None)).excerpt;
    assert_eq!(excerpt.chars().count(), 280);
    assert!(excerpt.starts_with("Début ééé"), "{excerpt}");
    assert!(!excerpt.contains('\u{202e}') && !excerpt.contains('\u{200b}'), "{excerpt:?}");
    // Un texte court reste entier, sur une ligne.
    assert_eq!(source(&message(1, " Bonjour,\nà demain\u{a0}! ", None)).excerpt, "Bonjour, à demain\u{a0}!");
}

#[test]
fn des_points_qui_ne_sont_pas_un_tableau_font_refuser_la_sortie() {
    for points in [json!("pas un tableau"), json!({ "0": point("Dans un objet", json!(["m1"])) }), Value::Null] {
        let said = json!({ "nothing": false, "title": "x", "points": points });
        assert_eq!(validated(&said, &batch()), Err(Invalid::Points), "{said}");
    }
    assert_eq!(validated(&json!({ "nothing": false, "title": "x" }), &batch()), Err(Invalid::Points));
}

#[test]
fn une_sortie_qui_n_est_pas_un_objet_est_refusee() {
    for said in [json!([output(vec![point("Dans un tableau", json!(["m1"]))])]), json!("texte"), Value::Null] {
        assert_eq!(validated(&said, &batch()), Err(Invalid::NotObject), "{said}");
    }
}

#[test]
fn les_champs_en_trop_sont_ignores() {
    let mut said = output(vec![point("Gardé", json!(["m1"]))]);
    // Ce qu'iterion ajoute, ce qu'un modèle ajoute, et un `_model` que le modèle prétend.
    said["_model"] = json!("usurpe");
    said["_tokens"] = json!(1290);
    said["extra"] = json!(1);
    said["points"][0]["extra"] = json!({ "encore": true });
    let kept = summary(&said);
    assert_eq!(kept.title, "Titre de la synthèse");
    assert_eq!(titles(&kept), ["Gardé"]);
}

#[test]
fn au_dela_de_vingt_points_les_vingt_premiers_sont_lus() {
    let numbered = |count: usize| (1..=count).map(|n| point(&format!("Point {n}"), json!(["m1"]))).collect::<Vec<_>>();
    let kept = summary(&output(numbered(23)));
    let expected: Vec<String> = (1..=20).map(|n| format!("Point {n}")).collect();
    assert_eq!(titles(&kept), expected);
    // Un point rejeté parmi les vingt premiers n'est pas remplacé par le vingt et unième.
    let mut points = numbered(23);
    points[4]["importance"] = json!("urgent");
    let kept = summary(&output(points));
    assert_eq!(kept.items.len(), 19);
    assert_eq!(titles(&kept).last(), Some(&"Point 20"));
}

#[test]
fn un_point_mal_forme_est_rejete_seul() {
    let with = |field: &str, value: Value| {
        let mut said = point(&format!("Mauvais {field}"), json!(["m1"]));
        said[field] = value;
        said
    };
    let without = |field: &str| {
        let mut said = point(&format!("Sans {field}"), json!(["m1"]));
        said.as_object_mut().unwrap().remove(field);
        said
    };
    let kept = summary(&output(vec![
        with("importance", json!("urgent")),
        with("importance", json!("ACT")),
        with("importance", json!(1)),
        without("importance"),
        with("sources", json!([])),
        with("sources", json!("m1")),
        with("sources", json!([1])),
        with("sources", json!(["m1", null])),
        without("sources"),
        with("title", json!(12)),
        with("title", json!("")),
        with("title", json!("\u{200b}\u{3164} ")),
        without("title"),
        with("summary", json!(["une liste"])),
        with("summary", json!("\u{202e}")),
        without("summary"),
        json!("pas un objet"),
        json!(["m1"]),
        Value::Null,
        point("Le seul valide", json!(["m2"])),
    ]));
    assert_eq!(titles(&kept), ["Le seul valide"]);
    // Les trois importances connues passent.
    let kept = summary(&output(vec![
        with("importance", json!("act")),
        with("importance", json!("important")),
        with("importance", json!("info")),
    ]));
    let importances: Vec<&str> = kept.items.iter().map(|item| item.importance.as_str()).collect();
    assert_eq!(importances, ["act", "important", "info"]);
}

#[test]
fn un_titre_ou_un_resume_trop_long_est_coupe_a_sa_borne() {
    let mut said = output(vec![point(&"é".repeat(201), json!(["m1"]))]);
    said["points"][0]["summary"] = json!("à".repeat(1001));
    said["title"] = json!("ù".repeat(201));
    let kept = summary(&said);
    assert_eq!(kept.title, "ù".repeat(200));
    assert_eq!(kept.items[0].title, "é".repeat(200));
    assert_eq!(kept.items[0].summary, "à".repeat(1000));
    // À la borne, rien n'est coupé.
    let mut said = output(vec![point(&"é".repeat(200), json!(["m1"]))]);
    said["points"][0]["summary"] = json!("à".repeat(1000));
    let kept = summary(&said);
    assert_eq!((kept.items[0].title.chars().count(), kept.items[0].summary.chars().count()), (200, 1000));
    // Une adresse du lot que la borne coupe n'est plus celle du lot : elle part.
    let mut said = output(vec![point("Coupe", json!(["m1"]))]);
    said["title"] = json!(format!("{} {KNOWN_URL}", "t".repeat(180)));
    assert_eq!(summary(&said).title, "t".repeat(180));
}

#[test]
fn sans_rien_a_signaler_il_n_y_a_pas_de_synthese() {
    let valid = || vec![point("Valide", json!(["m1"]))];
    // `nothing` doit être un booléen : absent ou d'un autre genre, la sortie est refusée.
    for nothing in [json!("false"), json!(0), Value::Null] {
        let said = json!({ "nothing": nothing, "title": "x", "points": valid() });
        assert_eq!(validated(&said, &batch()), Err(Invalid::Nothing), "{said}");
    }
    assert_eq!(validated(&json!({ "title": "x", "points": valid() }), &batch()), Err(Invalid::Nothing));
    // Rien à signaler, même si des points suivent, ou si le reste est mal formé.
    assert_eq!(validated(&json!({ "nothing": true, "title": "x", "points": valid() }), &batch()), Ok(None));
    assert_eq!(validated(&json!({ "nothing": true, "title": "", "points": null }), &batch()), Ok(None));
    // Aucun point valide : rien à signaler non plus.
    assert_eq!(validated(&output(vec![]), &batch()), Ok(None));
    assert_eq!(validated(&output(vec![point("Inconnu", json!(["m9"]))]), &batch()), Ok(None));
}

#[test]
fn une_synthese_sans_titre_lisible_recoit_le_titre_fixe() {
    let titled = |title: Value| {
        let mut said = output(vec![point("Un point", json!(["m1"]))]);
        said["title"] = title;
        said
    };
    for title in ["", "   ", "\u{200b}\u{202e}", "\u{3164}", FOREIGN_URL] {
        assert_eq!(summary(&titled(json!(title))).title, "Synthèse", "{title:?}");
    }
    assert_eq!(summary(&titled(json!("  Un vrai titre  "))).title, "Un vrai titre");
    // Un titre qui n'est pas une chaîne : la sortie n'a pas la forme convenue.
    for title in [json!(12), Value::Null, json!(["titre"])] {
        assert_eq!(validated(&titled(title.clone()), &batch()), Err(Invalid::Title), "{title}");
    }
    let mut untitled = titled(json!("x"));
    untitled.as_object_mut().unwrap().remove("title");
    assert_eq!(validated(&untitled, &batch()), Err(Invalid::Title));
}

#[test]
fn les_caracteres_invisibles_sont_retires_des_titres_et_des_resumes() {
    let mut said = output(vec![point("Fac\u{202e}ture\u{200b} à\u{a0}payer", json!(["m1"]))]);
    said["points"][0]["summary"] = json!("Première\u{200b} ligne\n\u{202e}seconde\u{2029}troisième\ttabulée\u{feff}.");
    said["title"] = json!("\u{202e}Titre\u{200b} du\u{2066} jour\u{0007}");
    let kept = summary(&said);
    assert_eq!(kept.title, "Titre du jour");
    assert_eq!(kept.items[0].title, "Facture à\u{a0}payer");
    assert_eq!(kept.items[0].summary, "Première ligne seconde troisième tabulée.");
    // Aucun contrôle, aucun caractère de mise en forme, aucun contrôle du sens d'écriture ne reste.
    let removed = |c: char| c.is_control() || texte::is_format(c) || texte::is_direction_control(c);
    let hidden: String = texte::tests::all_chars().filter(|&c| removed(c)).collect();
    assert!(hidden.chars().count() > 200, "le témoin : des caractères à retirer");
    let left = visible(&format!("a{hidden}b"));
    assert_eq!(left.chars().filter(|&c| removed(c)).count(), 0);
    assert!(left.starts_with('a') && left.ends_with('b') && left.trim_matches(['a', 'b']).chars().all(|c| c == ' '));
}

#[test]
fn une_source_recopie_le_message_cite() {
    let kept = summary(&output(vec![point("Sources", json!(["m2", "m3", "m2"]))]));
    assert_eq!(
        kept.items[0].sources,
        [
            DigestSource {
                room_id: "!salon2:serveur.exemple.invalid".to_owned(),
                room_name: "Canal 2".to_owned(),
                event_id: "$evenement2".to_owned(),
                thread_root: Some("$racine2".to_owned()),
                sender: "@compte2:serveur.exemple.invalid".to_owned(),
                sender_name: "Auteur 2".to_owned(),
                ts: 1_797_844_500_000,
                excerpt: "La recette doit être finie mercredi soir.".to_owned(),
            },
            // Sans heure : zéro. Cité deux fois, le deuxième message ne revient pas.
            DigestSource {
                room_id: "!salon3:serveur.exemple.invalid".to_owned(),
                room_name: "Canal 3".to_owned(),
                event_id: "$evenement3".to_owned(),
                thread_root: None,
                sender: "@compte3:serveur.exemple.invalid".to_owned(),
                sender_name: "Auteur 3".to_owned(),
                ts: 0,
                excerpt: "Le portail est réparé.".to_owned(),
            },
        ]
    );
}

#[test]
fn une_coupe_se_journalise_sans_rien_de_la_sortie() {
    let mut said = output((1..=23).map(|n| point(&format!("Point-reconnaissable {n}"), json!(["m1"]))).collect());
    said["title"] = json!(format!("titre-reconnaissable {}", "t".repeat(300)));
    said["points"][0]["importance"] = json!("urgent");
    let journal = Journal::default();
    let kept = tracing::dispatcher::with_default(&journal.subscriber(), || summary(&said));
    assert_eq!(kept.items.len(), 19);
    let text = journal.text();
    assert!(text.contains("23 points rendus, 20 gardés"), "{text}");
    assert!(text.contains("un texte de 321 caractères, 200 gardés"), "{text}");
    assert!(text.contains("1 points rejetés sur 20"), "{text}");
    assert!(!text.contains("reconnaissable"), "le journal cite la sortie du modèle : {text}");
}
