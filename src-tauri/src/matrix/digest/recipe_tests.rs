//! La recette donnée à iterion (#1021) : ses variables sont des valeurs JSON
//! natives, le nonce y est toujours, et rien du lot qui désigne un compte ou
//! un salon n'y entre.

use std::collections::BTreeSet;

use serde_json::{Value, json};

use super::{
    super::model::{Batch, Kind, Message},
    *,
};

/// Le 21 décembre 2026 à 8 h 12 UTC, en millisecondes.
const KNOWN: u64 = 1_797_840_720_000;

/// Un message du lot. Ses identifiants Matrix sont reconnaissables : aucun ne
/// doit se retrouver dans la recette.
fn message(n: usize, own: bool, ts: Option<u64>) -> Message {
    Message {
        id: format!("m{n}"),
        room_id: format!("!salon-reconnaissable-{n}:serveur.exemple.invalid"),
        room_name: "Équipe produit".to_owned(),
        event_id: format!("$evenement-reconnaissable-{n}"),
        thread_root: Some(format!("$racine-reconnaissable-{n}")),
        sender: format!("@compte-reconnaissable-{n}:serveur.exemple.invalid"),
        sender_name: "Camille".to_owned(),
        own,
        ts,
        kind: Kind::Text,
        text: format!("Texte du message {n}."),
    }
}

fn batch() -> Batch {
    Batch {
        messages: vec![message(1, false, Some(KNOWN)), message(2, true, None), message(3, false, Some(KNOWN + 1))],
        ..Batch::default()
    }
}

/// La recette d'essai : un lot de trois messages, une consigne, un titre déjà envoyé.
fn made() -> Value {
    recipe(&batch(), "Ce qui touche la mise en production.", &["Séminaire reporté".to_owned()], "3f9a1c0b7e2d4a68")
}

/// Les variables que `digest.bot` déclare, avec leur type, dans l'ordre.
fn declared() -> Vec<(String, String)> {
    bot()
        .lines()
        .skip_while(|line| *line != "vars:")
        .skip(1)
        .take_while(|line| line.is_empty() || line.starts_with(' '))
        .filter(|line| !line.trim().is_empty() && !line.trim().starts_with('#'))
        .map(|line| {
            let (name, kind) = line.trim().split_once(':').expect("une variable et son type");
            (name.to_owned(), kind.split_whitespace().next().expect("un type").to_owned())
        })
        .collect()
}

/// Le nom qui suit `keyword` en début de ligne dans `digest.bot` (`workflow`, `agent`).
fn named(keyword: &str) -> &'static str {
    bot()
        .lines()
        .find_map(|line| line.strip_prefix(keyword)?.strip_prefix(' ')?.strip_suffix(':'))
        .unwrap_or_else(|| panic!("pas de «\u{a0}{keyword}\u{a0}» dans digest.bot"))
}

#[test]
fn les_donnees_du_lot_sont_des_valeurs_json_natives() {
    let made = made();
    let vars = &made["preset_vars"];
    assert!(vars["messages_json"].is_array(), "le lot est un tableau, pas une chaîne : {}", vars["messages_json"]);
    assert_eq!(vars["messages_json"].as_array().unwrap().len(), 3);
    assert!(vars["recent_json"].is_array(), "les titres déjà envoyés sont un tableau : {}", vars["recent_json"]);
    assert_eq!(vars["recent_json"], json!(["Séminaire reporté"]));
    assert!(vars["instruction_json"].is_object(), "la consigne est un objet : {}", vars["instruction_json"]);
    assert_eq!(vars["instruction_json"], json!({ "consigne": "Ce qui touche la mise en production." }));
}

#[test]
fn le_nonce_est_la_seule_variable_en_chaine_du_workflow() {
    assert_eq!(
        declared(),
        [("messages_json", "json"), ("instruction_json", "json"), ("recent_json", "json"), ("nonce", "string")]
            .map(|(name, kind)| (name.to_owned(), kind.to_owned()))
    );
}

#[test]
fn la_recette_donne_chaque_variable_du_workflow_et_rien_d_autre() {
    let made = made();
    let given: BTreeSet<&str> = made["preset_vars"].as_object().unwrap().keys().map(String::as_str).collect();
    let declared = declared();
    let wanted: BTreeSet<&str> = declared.iter().map(|(name, _)| name.as_str()).collect();
    assert_eq!(given, wanted);
    // Chacune est bien placée dans le prompt.
    for name in wanted {
        assert!(bot().contains(&format!("{{{{vars.{name}}}}}")), "{name} n'est pas dans le prompt");
    }
}

#[test]
fn le_nonce_est_toujours_donne_et_tire_au_hasard() {
    assert_eq!(made()["preset_vars"]["nonce"], "3f9a1c0b7e2d4a68");
    let (first, second) = (nonce().unwrap(), nonce().unwrap());
    for drawn in [&first, &second] {
        // Le motif que `digest.bot` exige : ^[0-9a-f]{16,64}$.
        assert!((16..=64).contains(&drawn.len()), "{drawn}");
        assert!(drawn.bytes().all(|byte| matches!(byte, b'0'..=b'9' | b'a'..=b'f')), "{drawn}");
    }
    assert_ne!(first, second, "deux tirages diffèrent");
}

#[test]
fn aucun_identifiant_matrix_du_lot_n_entre_dans_la_recette() {
    let written = made().to_string();
    // Le témoin : ce que le modèle doit recevoir y est.
    assert!(written.contains("Texte du message 1.") && written.contains("Camille"), "{written}");
    let batch = batch();
    for message in &batch.messages {
        for hidden in [&message.sender, &message.room_id, &message.event_id, message.thread_root.as_ref().unwrap()] {
            assert!(!written.contains(hidden.as_str()), "«\u{a0}{hidden}\u{a0}» dans la recette : {written}");
        }
    }
    for marker in ["reconnaissable", "serveur.exemple.invalid"] {
        assert!(!written.contains(marker), "«\u{a0}{marker}\u{a0}» dans la recette : {written}");
    }
}

#[test]
fn un_message_de_la_recette_a_six_champs_tous_en_chaines() {
    let made = made();
    let messages = made["preset_vars"]["messages_json"].as_array().unwrap();
    for message in messages {
        let fields = message.as_object().unwrap();
        let names: BTreeSet<&str> = fields.keys().map(String::as_str).collect();
        assert_eq!(names, BTreeSet::from(["author", "channel", "id", "mine", "text", "time"]));
        for (name, value) in fields {
            assert!(value.is_string(), "{name} n'est pas une chaîne : {value}");
        }
    }
    assert_eq!(
        messages[0],
        json!({
            "id": "m1",
            "channel": "Équipe produit",
            "author": "Camille",
            "time": "2026-12-21T08:12:00Z",
            "text": "Texte du message 1.",
            "mine": "non",
        })
    );
}

#[test]
fn les_messages_de_l_agent_sont_marques() {
    let made = made();
    let marks: Vec<&str> = made["preset_vars"]["messages_json"]
        .as_array()
        .unwrap()
        .iter()
        .map(|message| message["mine"].as_str().unwrap_or("absente"))
        .collect();
    assert_eq!(marks, ["non", "oui", "non"]);
    // Le prompt dit ce que la marque veut dire.
    assert!(bot().contains("`mine` vaut « oui »"), "le prompt ne nomme pas la marque");
}

#[test]
fn l_heure_s_ecrit_en_utc_et_reste_vide_quand_elle_manque() {
    let made = made();
    let times: Vec<&str> = made["preset_vars"]["messages_json"]
        .as_array()
        .unwrap()
        .iter()
        .map(|message| message["time"].as_str().unwrap_or("pas une chaîne"))
        .collect();
    assert_eq!(times, ["2026-12-21T08:12:00Z", "", "2026-12-21T08:12:00Z"], "sans heure, la chaîne vide");
    assert_eq!(utc(0), "1970-01-01T00:00:00Z");
    assert_eq!(utc(999), "1970-01-01T00:00:00Z");
    assert_eq!(utc(1_798_761_600_000), "2027-01-01T00:00:00Z");
    // Bissextile parce qu'elle se divise par 4 ; par 400 ; pas par 100 seulement.
    assert_eq!(utc(1_835_481_599_000), "2028-02-29T23:59:59Z");
    assert_eq!(utc(951_825_600_000), "2000-02-29T12:00:00Z");
    assert_eq!(utc(4_107_542_400_000), "2100-03-01T00:00:00Z");
    assert_eq!(utc(4_107_542_400_000 - 1), "2100-02-28T23:59:59Z");
    // Au-delà de l'an 9999, l'heure qu'un serveur déclare n'en est pas une.
    assert_eq!(utc(253_402_300_799_999), "9999-12-31T23:59:59Z");
    assert_eq!(utc(253_402_300_800_000), "");
    assert_eq!(utc(u64::MAX), "");
}

#[test]
fn la_recette_nomme_le_workflow_et_le_noeud_de_digest_bot() {
    let made = made();
    assert_eq!(made["workflow_ref"]["name"], named("workflow"));
    assert_eq!(NODE, named("agent"), "le nœud dont la sortie est lue est l'agent du workflow");
    assert_eq!(made["name"], "alpaga_digest_run");
}

#[test]
fn le_workflow_ne_lit_rien_dans_l_environnement() {
    assert!(!bot().contains("${"), "une variable d'environnement dans digest.bot");
    // Ni sous la forme `$NOM` : le seul « $ » est la fin du motif du nonce.
    let named =
        bot().as_bytes().windows(2).any(|pair| pair[0] == b'$' && (pair[1].is_ascii_alphanumeric() || pair[1] == b'_'));
    assert!(!named, "une variable d'environnement dans digest.bot");
    // Le modèle est un identifiant fixe, que le lancement remplace toujours.
    let model = bot().lines().find_map(|line| line.trim().strip_prefix("model: ")).expect("un modèle dans digest.bot");
    assert_eq!(model, "\"openai_compatible/modele-donne-au-lancement\"");
}
