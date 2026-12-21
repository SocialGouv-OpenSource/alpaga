//! Essais du prototype « Résumer les non-lus » : la garde d'abord (aucun
//! message réel ne part, et rien ne part hors du mode démo), puis ce qui est
//! envoyé, puis le contrat « chat completions » contre un faux serveur local
//! (`wiremock`, déjà dans les dépendances de test par matrix-sdk). Aucun vrai
//! service n'est appelé, aucune vraie clé n'est lue : le trousseau est un faux.

use std::sync::{
    Mutex,
    atomic::{AtomicUsize, Ordering},
};

use matrix_sdk::test_utils::wiremock::{
    Mock, MockServer, ResponseTemplate,
    matchers::{method, path},
};
use serde_json::Value;

use super::{
    corpus::{LECTEUR, corpus},
    flux::{Lecteur, Morceau},
    *,
};

/// Clé fictive, pour le faux trousseau.
const CLE: &str = "cle-fictive-des-essais";

/// Faux trousseau : rend [`CLE`], et compte les lectures.
#[derive(Default)]
struct FauxTrousseau {
    lectures: AtomicUsize,
    vide: bool,
}

impl Cles for FauxTrousseau {
    fn cle(&self, _fournisseur: &Fournisseur) -> Result<Option<String>> {
        self.lectures.fetch_add(1, Ordering::SeqCst);
        Ok((!self.vide).then(|| CLE.to_owned()))
    }
}

/// Le mode démo de l'app de bureau : personne n'est connecté.
fn demo() -> SessionState {
    SessionState::LoggedOut { error: None, kept: false, notice: None }
}

fn actif() -> Reglages {
    Reglages { active: true, ..Reglages::default() }
}

/// Tous les états où une session Tchap existe, se prépare ou attend dans le trousseau.
fn sessions_reelles() -> Vec<SessionState> {
    let user_id = || "@agent:serveur.invalid".to_owned();
    vec![
        SessionState::Loading,
        SessionState::LoggedOut { error: None, kept: true, notice: None },
        SessionState::LoggingIn { homeserver: "https://serveur.invalid".into(), url: None },
        SessionState::Syncing { user_id: user_id() },
        SessionState::NeedsRecovery { user_id: user_id(), error: None },
        SessionState::Ready {
            user_id: user_id(),
            display_name: "Agent".into(),
            avatar: None,
            verified: true,
            keys_missing: false,
        },
    ]
}

/// Une réponse au fil de l'eau, comme celle d'un service compatible OpenAI.
fn flux_de(morceaux: &[&str]) -> ResponseTemplate {
    let mut corps = String::from(": ouverture\n\n");
    for morceau in morceaux {
        let json = serde_json::json!({ "choices": [{ "index": 0, "delta": { "content": morceau } }] });
        corps.push_str(&format!("data: {json}\n\n"));
    }
    corps.push_str("data: [DONE]\n\n");
    ResponseTemplate::new(200).set_body_raw(corps, "text/event-stream")
}

async fn faux_serveur(reponse: ResponseTemplate) -> MockServer {
    let serveur = MockServer::start().await;
    Mock::given(method("POST")).and(path("/v1/chat/completions")).respond_with(reponse).mount(&serveur).await;
    serveur
}

/// Résume `conversation` contre le faux serveur ; rend le résultat et le texte reçu.
async fn resumer_sur(serveur: &MockServer, acces: &Acces<'_>, conversation: &str) -> (Result<()>, String) {
    let recu = Mutex::new(String::new());
    let base = format!("{}/v1", serveur.uri());
    let resultat = resumer_vers(acces, conversation, Some(&base), |texte| recu.lock().unwrap().push_str(texte)).await;
    (resultat, recu.into_inner().unwrap())
}

fn refus_de(resultat: &Result<()>) -> Option<Refus> {
    resultat.as_ref().err().and_then(|e| e.downcast_ref::<Refus>()).copied()
}

// ---------------------------------------------------------------- la garde

/// LA règle : hors du mode démo, le moteur refuse, et rien ne part. Pour chaque
/// état où une session Tchap existe, le faux serveur ne reçoit aucune requête
/// et le trousseau n'est pas lu, alors que tout le reste est en ordre.
#[tokio::test]
async fn hors_du_mode_demo_rien_ne_part() {
    let serveur = faux_serveur(flux_de(&["ne doit jamais être demandé"])).await;
    let (reglages, cles) = (actif(), FauxTrousseau::default());
    for session in sessions_reelles() {
        let acces = Acces { essai: true, session: &session, reglages: &reglages, cles: &cles };
        let (resultat, recu) = resumer_sur(&serveur, &acces, "ia-01").await;
        assert_eq!(refus_de(&resultat), Some(Refus::SessionOuverte), "{session:?}");
        assert_eq!(recu, "");
        assert_eq!(apercu(&acces, "ia-01", |_| true).unwrap_err(), Refus::SessionOuverte, "{session:?}");
    }
    assert!(serveur.received_requests().await.unwrap().is_empty(), "une requête est partie hors du mode démo");
    assert_eq!(cles.lectures.load(Ordering::SeqCst), 0, "le trousseau a été lu hors du mode démo");
}

/// Un salon qui n'est pas une conversation fictive de l'essai ne se résume
/// pas, même en mode démo : le moteur n'a pas d'autre texte à envoyer.
#[tokio::test]
async fn seules_les_conversations_fictives_se_resument() {
    let serveur = faux_serveur(flux_de(&["ne doit jamais être demandé"])).await;
    let (session, reglages, cles) = (demo(), actif(), FauxTrousseau::default());
    let acces = Acces { essai: true, session: &session, reglages: &reglages, cles: &cles };
    for salon in ["!salon:serveur.invalid", "produit", "", "ia-21", "IA-01", "ia-01 "] {
        let (resultat, _) = resumer_sur(&serveur, &acces, salon).await;
        assert_eq!(refus_de(&resultat), Some(Refus::ConversationInconnue), "{salon:?}");
    }
    assert!(serveur.received_requests().await.unwrap().is_empty());
    assert_eq!(cles.lectures.load(Ordering::SeqCst), 0);
}

/// Sans l'option de compilation, désactivé, ou sans clé : rien ne part non plus.
#[tokio::test]
async fn sans_option_sans_reglage_ou_sans_cle_rien_ne_part() {
    let serveur = faux_serveur(flux_de(&["ne doit jamais être demandé"])).await;
    let session = demo();
    let cles = FauxTrousseau::default();

    let reglages = actif();
    let hors_essai = Acces { essai: false, session: &session, reglages: &reglages, cles: &cles };
    assert_eq!(refus_de(&resumer_sur(&serveur, &hors_essai, "ia-01").await.0), Some(Refus::HorsEssai));

    // Les réglages par défaut : désactivé.
    let defaut = Reglages::default();
    assert!(!defaut.active);
    let desactive = Acces { essai: true, session: &session, reglages: &defaut, cles: &cles };
    assert_eq!(refus_de(&resumer_sur(&serveur, &desactive, "ia-01").await.0), Some(Refus::Desactive));

    let ailleurs = Reglages { fournisseur: "ailleurs".into(), ..actif() };
    let inconnu = Acces { essai: true, session: &session, reglages: &ailleurs, cles: &cles };
    assert_eq!(refus_de(&resumer_sur(&serveur, &inconnu, "ia-01").await.0), Some(Refus::FournisseurInconnu));

    let piege = Reglages { modele: "modele\", \"stream\": false".into(), ..actif() };
    let invalide = Acces { essai: true, session: &session, reglages: &piege, cles: &cles };
    assert_eq!(refus_de(&resumer_sur(&serveur, &invalide, "ia-01").await.0), Some(Refus::ModeleInvalide));
    assert_eq!(cles.lectures.load(Ordering::SeqCst), 0);

    let vide = FauxTrousseau { vide: true, ..FauxTrousseau::default() };
    let sans_cle = Acces { essai: true, session: &session, reglages: &reglages, cles: &vide };
    assert_eq!(refus_de(&resumer_sur(&serveur, &sans_cle, "ia-01").await.0), Some(Refus::CleAbsente));

    assert!(serveur.received_requests().await.unwrap().is_empty());
}

/// Compilé sans `essai-ia`, comme l'app publiée : la constante que les
/// commandes passent à la garde est fausse, donc elles refusent. Vérifié à la
/// compilation.
#[cfg(not(feature = "essai-ia"))]
const _: () = assert!(!ESSAI);

/// Sans l'option, la garde refuse avant tout, session ou pas.
#[test]
fn sans_l_option_essai_ia_la_garde_refuse_avant_tout() {
    let (reglages, cles) = (actif(), FauxTrousseau::default());
    for session in sessions_reelles().into_iter().chain([demo()]) {
        let acces = Acces { essai: false, session: &session, reglages: &reglages, cles: &cles };
        assert_eq!(autoriser(&acces, "ia-01").err(), Some(Refus::HorsEssai));
    }
}

/// La liste fermée : Scaleway, et le faux serveur de ce poste. Rien d'autre.
#[test]
fn les_adresses_forment_une_liste_fermee() {
    let bases: Vec<&str> = FOURNISSEURS.iter().map(|f| f.base).collect();
    assert_eq!(bases, ["https://api.scaleway.ai/v1", "http://127.0.0.1:8787/v1"]);
    // Seul le poste lui-même s'appelle sans TLS ni clé.
    for f in FOURNISSEURS {
        assert_eq!(f.base.starts_with("https://"), f.cle, "{}", f.id);
    }
    assert_eq!(Reglages::default().fournisseur, "scaleway");
}

#[test]
fn les_reglages_absents_ou_abimes_valent_desactive() {
    let dossier = std::env::temp_dir().join(format!("alpaga-essai-ia-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dossier);
    assert_eq!(Reglages::lire(&dossier), Reglages::default());
    let choisis = Reglages { active: true, fournisseur: "local".into(), modele: "simulation".into() };
    choisis.ecrire(&dossier).unwrap();
    assert_eq!(Reglages::lire(&dossier), choisis);
    std::fs::write(dossier.join("ia.json"), b"{ pas du json").unwrap();
    assert!(!Reglages::lire(&dossier).active);
    std::fs::remove_dir_all(&dossier).unwrap();
}

// ---------------------------------------------------------------- ce qui part

#[test]
fn le_corpus_a_vingt_conversations_avec_des_non_lus() {
    let conversations = corpus().conversations();
    assert_eq!(conversations.len(), 20);
    for c in conversations {
        let non_lus = c.non_lus();
        assert!(non_lus.len() >= 2, "{} : trop peu de non-lus", c.id);
        for m in non_lus {
            assert_ne!(m.de, LECTEUR, "{} : un message du lecteur est non lu", c.id);
            assert!(corpus().nom(&m.de).is_some(), "{} : auteur inconnu {}", c.id, m.de);
            assert_ne!(date_courte(&m.le), m.le, "{} : date illisible {}", c.id, m.le);
        }
    }
}

#[test]
fn les_dates_portent_leur_jour() {
    assert_eq!(date_courte("2026-12-15T10:02"), "mar. 15/12 10:02");
    assert_eq!(date_courte("2026-12-21T08:00"), "lun. 21/12 08:00");
    assert_eq!(date_courte("2027-01-28T14:30"), "jeu. 28/01 14:30");
    assert_eq!(date_courte("2028-02-29T09:00"), "mar. 29/02 09:00");
    assert_eq!(date_courte("hier"), "hier");
}

/// Ni identifiant Matrix, ni nom de pièce jointe, ni nom de famille, ni
/// message déjà lu dans ce qui part, pour aucune des vingt conversations.
#[test]
fn l_envoi_ne_porte_que_le_texte_les_prenoms_et_les_heures() {
    for c in corpus().conversations() {
        let envoi = preparer(corpus(), c);
        assert_eq!(envoi.messages, c.non_lus().len());
        assert_eq!(envoi.texte.lines().filter(|l| l.starts_with('[')).count(), envoi.messages, "{}", c.id);
        assert!(!envoi.texte.contains(":demo"), "{} : identifiant dans l’envoi", c.id);
        for (cle, nom) in corpus().personnes() {
            let famille = nom.split_whitespace().last().unwrap();
            assert!(!envoi.texte.contains(famille), "{} : nom de famille de {cle} dans l’envoi", c.id);
        }
    }
    // #copil-atlas : le message lu « Noté, j’y serai. » reste sur l'appareil.
    let atlas = preparer(corpus(), corpus().conversation("ia-01").unwrap());
    assert!(!atlas.texte.contains("Noté, j’y serai"));
    assert!(atlas.texte.contains("[mar. 15/12 10:02] Julie\u{a0}: Point d’étape"));
    assert_eq!((atlas.debut.as_str(), atlas.fin.as_str()), ("2026-12-15T10:02", "2026-12-15T14:03"));
    // Une pièce jointe : son nom ne part pas, le modèle sait seulement qu'il y en avait une.
    let cadran = preparer(corpus(), corpus().conversation("ia-06").unwrap());
    assert_eq!(cadran.pieces_ecartees, 1);
    assert!(!cadran.texte.contains("rapport-test-intrusion"));
    assert!(cadran.texte.contains("[pièce jointe non transmise]"));
}

/// Deux auteurs du même prénom se distinguent par une initiale.
#[test]
fn deux_thomas_gardent_une_initiale() {
    let astreinte = preparer(corpus(), corpus().conversation("ia-14").unwrap());
    assert!(astreinte.texte.contains("] Thomas G.\u{a0}: Je peux prendre le 24"));
    assert!(astreinte.texte.contains("] Thomas R.\u{a0}: Je prends le 25"));
    assert!(astreinte.texte.contains("] Karim\u{a0}: "));
    // Un seul Thomas : le prénom suffit.
    let tma = preparer(corpus(), corpus().conversation("ia-05").unwrap());
    assert!(tma.texte.contains("] Thomas\u{a0}: Sur l’allotissement"));
}

#[test]
fn les_identifiants_matrix_du_texte_deviennent_des_prenoms() {
    let nom = |cle: &str| (cle == "jm").then(|| "Julie".to_owned());
    assert_eq!(sans_identifiants("Vu avec @jm:demo ce matin.", nom), "Vu avec Julie ce matin.");
    assert_eq!(
        sans_identifiants("Demande à @prenom.nom-exemple.invalid:serveur.exemple.invalid.", nom),
        "Demande à une personne."
    );
    assert_eq!(sans_identifiants("(@jm:demo, @x:demo)", nom), "(Julie, une personne)");
    // Ni une adresse e-mail, ni « @vous », ni une heure n'ont cette forme.
    for texte in ["contact@exemple.invalid : à voir", "@vous peux-tu relire ?", "RDV à 10:30 @ la salle 2", "é@è:ù"]
    {
        assert_eq!(sans_identifiants(texte, nom), texte);
    }
}

// ---------------------------------------------------------------- l'appel

/// En mode démo, la demande part au faux serveur selon le contrat « chat
/// completions », et le résumé revient morceau par morceau.
#[tokio::test]
async fn en_mode_demo_le_resume_arrive_au_fil_de_l_eau() {
    let serveur =
        faux_serveur(flux_de(&["En bref : la MEP est repor", "tée.\n", "Décisions :\n- MEP le 26 janvier (Julie)."]))
            .await;
    let (session, reglages, cles) = (demo(), actif(), FauxTrousseau::default());
    let acces = Acces { essai: true, session: &session, reglages: &reglages, cles: &cles };
    let (resultat, recu) = resumer_sur(&serveur, &acces, "ia-01").await;
    resultat.unwrap();
    assert_eq!(recu, "En bref : la MEP est reportée.\nDécisions :\n- MEP le 26 janvier (Julie).");

    let requetes = serveur.received_requests().await.unwrap();
    assert_eq!(requetes.len(), 1);
    let requete = &requetes[0];
    assert_eq!(requete.headers.get("authorization").unwrap().to_str().unwrap(), format!("Bearer {CLE}"));
    let corps: Value = serde_json::from_slice(&requete.body).unwrap();
    assert_eq!(corps["model"], reglages.modele.as_str());
    assert_eq!(corps["stream"], true);
    assert_eq!(corps["messages"][0]["role"], "system");
    assert_eq!(corps["messages"][0]["content"], CONSIGNE);
    assert_eq!(corps["messages"][1]["role"], "user");
    // Ce qui part est exactement ce que l'aperçu a montré.
    let vu = apercu(&acces, "ia-01", |_| true).unwrap();
    assert_eq!(corps["messages"][1]["content"], vu.envoi.texte.as_str());
    assert_eq!((vu.envoi.messages, vu.fournisseur, vu.hote.as_str()), (10, "Scaleway", "api.scaleway.ai"));
    assert_eq!(corps["messages"].as_array().unwrap().len(), 2);
}

/// Le faux serveur de l'essai s'appelle sans clé : le trousseau n'est pas lu.
#[tokio::test]
async fn le_faux_serveur_local_ne_recoit_pas_de_cle() {
    let serveur = faux_serveur(flux_de(&["Simulation."])).await;
    let session = demo();
    let reglages = Reglages { active: true, fournisseur: "local".into(), modele: "simulation".into() };
    let cles = FauxTrousseau::default();
    let acces = Acces { essai: true, session: &session, reglages: &reglages, cles: &cles };
    let (resultat, recu) = resumer_sur(&serveur, &acces, "ia-19").await;
    resultat.unwrap();
    assert_eq!(recu, "Simulation.");
    assert_eq!(cles.lectures.load(Ordering::SeqCst), 0);
    assert!(serveur.received_requests().await.unwrap()[0].headers.get("authorization").is_none());
}

/// Un refus du serveur se dit par son code, sans son corps ni la clé.
#[tokio::test]
async fn un_refus_du_serveur_ne_cite_ni_son_corps_ni_la_cle() {
    let (session, reglages, cles) = (demo(), actif(), FauxTrousseau::default());
    let acces = Acces { essai: true, session: &session, reglages: &reglages, cles: &cles };
    for (code, attendu) in [
        (401, "refuse la clé"),
        (404, "ne connaît pas ce modèle"),
        (429, "trop de demandes"),
        (500, "erreur 500"),
        (307, "renvoie ailleurs"),
    ] {
        let reponse = ResponseTemplate::new(code)
            .insert_header("Location", "http://127.0.0.1:9/ailleurs")
            .set_body_string("corps du serveur, qui pourrait reprendre le texte envoyé");
        let serveur = faux_serveur(reponse).await;
        let (resultat, recu) = resumer_sur(&serveur, &acces, "ia-01").await;
        let message = format!("{:#}", resultat.unwrap_err());
        assert!(message.contains(attendu), "{code} : {message}");
        assert!(!message.contains("corps du serveur") && !message.contains(CLE), "{message}");
        assert_eq!(recu, "");
        // Une redirection n'est pas suivie : une seule requête, ici.
        assert_eq!(serveur.received_requests().await.unwrap().len(), 1);
    }
}

#[tokio::test]
async fn une_reponse_sans_texte_est_une_erreur() {
    let serveur = faux_serveur(flux_de(&[])).await;
    let (session, reglages, cles) = (demo(), actif(), FauxTrousseau::default());
    let acces = Acces { essai: true, session: &session, reglages: &reglages, cles: &cles };
    let (resultat, _) = resumer_sur(&serveur, &acces, "ia-01").await;
    assert!(format!("{:#}", resultat.unwrap_err()).contains("sans texte"));
}

/// Le réseau coupe le flux n'importe où : au milieu d'une ligne, d'un « é ».
#[test]
fn le_flux_se_lit_quelle_que_soit_la_coupe() {
    let flux = "event: message\ndata: {\"choices\":[{\"delta\":{\"role\":\"assistant\",\"content\":\"\"}}]}\n\n: ping\n\ndata: {\"choices\":[{\"delta\":{\"content\":\"Décidé : \"}}]}\r\n\r\ndata:{\"choices\":[{\"delta\":{\"content\":\"réunion à 14 h.\"}}]}\n\ndata: {\"choices\":[]}\n\ndata: [DONE]\n\ndata: {\"choices\":[{\"delta\":{\"content\":\"après la fin\"}}]}\n\n";
    let attendu = vec![Morceau::Texte("Décidé : ".into()), Morceau::Texte("réunion à 14 h.".into()), Morceau::Fin];
    let octets = flux.as_bytes();
    for taille in [1, 2, 3, 7, 64, octets.len()] {
        let mut lecteur = Lecteur::default();
        let mut lus = Vec::new();
        for bloc in octets.chunks(taille) {
            lus.extend(lecteur.pousser(bloc));
            if lus.last() == Some(&Morceau::Fin) {
                break;
            }
        }
        assert_eq!(lus, attendu, "blocs de {taille} octets");
    }
}

/// Le vrai chemin de l'app, de bout en bout, contre le faux serveur de
/// `outils/faux-serveur-ia.mjs` : fournisseur « local » de la liste fermée,
/// vrai flux réseau. À lancer à la main, le faux serveur tournant :
/// `cargo test --lib -- --ignored contre_le_faux_serveur_de_outils`.
#[tokio::test]
#[ignore = "demande « node outils/faux-serveur-ia.mjs » sur ce poste"]
async fn contre_le_faux_serveur_de_outils() {
    let session = demo();
    let reglages = Reglages { active: true, fournisseur: "local".into(), modele: "simulation".into() };
    let cles = FauxTrousseau::default();
    let acces = Acces { essai: true, session: &session, reglages: &reglages, cles: &cles };
    let (mut recu, mut morceaux) = (String::new(), 0);
    resumer(&acces, "ia-14", |texte| {
        recu.push_str(texte);
        morceaux += 1;
    })
    .await
    .unwrap();
    assert!(recu.starts_with("[Simulation"), "{recu}");
    assert!(recu.contains("Thomas G.") && recu.contains("Échéances"), "{recu}");
    assert!(morceaux > 20, "réponse reçue en {morceaux} morceaux : pas au fil de l’eau");
    assert_eq!(cles.lectures.load(Ordering::SeqCst), 0);
}
