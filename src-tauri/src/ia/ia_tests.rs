//! Essais du prototype « Résumer les non-lus » : la garde d'abord (aucun
//! message réel ne part, et rien ne part hors du mode démo), les exclusions,
//! ce qui est envoyé et son nettoyage, le découpage, le journal, puis le
//! contrat « chat completions » contre un faux serveur local (`wiremock`, déjà
//! dans les dépendances de test par matrix-sdk). Aucun vrai service n'est
//! appelé, aucune vraie clé n'est lue : le trousseau est un faux. La lecture
//! des salons a ses essais dans `matrix/non_lus_tests.rs`.

use std::{
    path::PathBuf,
    sync::{
        Mutex,
        atomic::{AtomicUsize, Ordering},
    },
    time::Duration,
};

use matrix_sdk::test_utils::wiremock::{
    Mock, MockServer, ResponseTemplate,
    matchers::{method, path},
};
use serde_json::Value;

use super::{
    corpus::{LECTEUR, corpus},
    envoi::{Limites, Message, Source, date_courte, date_locale, preparer},
    flux::{Lecteur, Morceau},
    nettoyage::{Personne, Retraits, nettoyer},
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

/// Le réglage activé, et le résumé autorisé dans tous les salons fictifs.
fn actif() -> Reglages {
    Reglages {
        active: true,
        salons_autorises: corpus().toutes().map(|c| c.id.clone()).collect(),
        ..Reglages::default()
    }
}

/// Ce que l'app passe à la garde, la version d'essai en plus.
fn acces<'a>(session: &'a SessionState, reglages: &'a Reglages, cles: &'a FauxTrousseau) -> Acces<'a> {
    Acces {
        essai: true,
        reels: MESSAGES_REELS,
        session,
        reglages,
        cles,
        salons: None,
        limites: Limites::default(),
        decalage: 0,
        journal: None,
    }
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

/// Ce que le résumé a donné à suivre.
#[derive(Default)]
struct Suivi {
    texte: String,
    parties: Vec<(usize, usize)>,
}

/// Résume `conversation` contre le faux serveur ; rend le résultat et ce qui a été reçu.
async fn resumer_sur(serveur: &MockServer, acces: &Acces<'_>, conversation: &str) -> (Result<()>, Suivi) {
    let suivi = Mutex::new(Suivi::default());
    let base = format!("{}/v1", serveur.uri());
    let resultat = resumer_vers(acces, conversation, Some(&base), |avance| {
        let mut suivi = suivi.lock().unwrap();
        match avance {
            Avance::Texte(texte) => suivi.texte.push_str(texte),
            Avance::Partie { faite, total } => suivi.parties.push((faite, total)),
        }
    })
    .await;
    (resultat, suivi.into_inner().unwrap())
}

fn refus_de(resultat: &Result<()>) -> Option<Refus> {
    resultat.as_ref().err().and_then(|e| e.downcast_ref::<Refus>()).copied()
}

/// Le texte de la demande de rang `rang` reçue par le faux serveur (rôle « user »).
async fn contenu(serveur: &MockServer, rang: usize) -> String {
    let requetes = serveur.received_requests().await.unwrap();
    let corps: Value = serde_json::from_slice(&requetes[rang].body).unwrap();
    corps["messages"][1]["content"].as_str().unwrap().to_owned()
}

/// Un dossier temporaire pour le journal d'un essai.
fn dossier(nom: &str) -> PathBuf {
    let dossier = std::env::temp_dir().join(format!("alpaga-essai-ia-{nom}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dossier);
    dossier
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
        let acces = acces(&session, &reglages, &cles);
        let (resultat, suivi) = resumer_sur(&serveur, &acces, "ia-01").await;
        assert_eq!(refus_de(&resultat), Some(Refus::SessionOuverte), "{session:?}");
        assert_eq!(suivi.texte, "");
        let apercu = apercu(&acces, "ia-01", |_| true).await;
        assert_eq!(apercu.unwrap_err().downcast_ref::<Refus>(), Some(&Refus::SessionOuverte), "{session:?}");
    }
    assert!(serveur.received_requests().await.unwrap().is_empty(), "une requête est partie hors du mode démo");
    assert_eq!(cles.lectures.load(Ordering::SeqCst), 0, "le trousseau a été lu hors du mode démo");
}

/// Les messages réels sont fermés par une constante, vérifiée à la
/// compilation : ni réglage, ni option. L'app passe cette constante à la garde.
const _: () = assert!(!MESSAGES_REELS);

/// Un salon qui n'est pas une conversation fictive de l'essai ne se résume
/// pas, même en mode démo : le moteur n'a pas d'autre texte à envoyer.
#[tokio::test]
async fn seules_les_conversations_fictives_se_resument() {
    let serveur = faux_serveur(flux_de(&["ne doit jamais être demandé"])).await;
    let (session, reglages, cles) = (demo(), actif(), FauxTrousseau::default());
    let acces = acces(&session, &reglages, &cles);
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
    let hors_essai = Acces { essai: false, ..acces(&session, &reglages, &cles) };
    assert_eq!(refus_de(&resumer_sur(&serveur, &hors_essai, "ia-01").await.0), Some(Refus::HorsEssai));

    // Les réglages par défaut : désactivé.
    let defaut = Reglages::default();
    assert!(!defaut.active);
    let desactive = acces(&session, &defaut, &cles);
    assert_eq!(refus_de(&resumer_sur(&serveur, &desactive, "ia-01").await.0), Some(Refus::Desactive));

    let ailleurs = Reglages { fournisseur: "ailleurs".into(), ..actif() };
    let inconnu = acces(&session, &ailleurs, &cles);
    assert_eq!(refus_de(&resumer_sur(&serveur, &inconnu, "ia-01").await.0), Some(Refus::FournisseurInconnu));

    let piege = Reglages { modele: "modele\", \"stream\": false".into(), ..actif() };
    let invalide = acces(&session, &piege, &cles);
    assert_eq!(refus_de(&resumer_sur(&serveur, &invalide, "ia-01").await.0), Some(Refus::ModeleInvalide));
    assert_eq!(cles.lectures.load(Ordering::SeqCst), 0);

    let vide = FauxTrousseau { vide: true, ..FauxTrousseau::default() };
    let sans_cle = acces(&session, &reglages, &vide);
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
        let acces = Acces { essai: false, reels: true, ..acces(&session, &reglages, &cles) };
        assert_eq!(autoriser(&acces, "ia-01").err(), Some(Refus::HorsEssai));
    }
}

/// Même les messages réels ouverts (ce que seuls les essais font), une session
/// ne passe pas sans le service Matrix, et jamais avant d'être prête.
#[test]
fn les_salons_ne_s_ouvrent_qu_a_une_session_prete_et_aux_messages_reels() {
    let (reglages, cles) = (actif(), FauxTrousseau::default());
    for session in sessions_reelles() {
        let acces = Acces { reels: true, ..acces(&session, &reglages, &cles) };
        assert_eq!(autoriser(&acces, "!salon:serveur.invalid").err(), Some(Refus::SessionOuverte), "{session:?}");
    }
}

/// La liste fermée du produit : Scaleway, seul. Le faux serveur de ce poste
/// n'existe que dans une version compilée avec l'option d'essai.
#[test]
fn les_adresses_forment_une_liste_fermee() {
    let bases: Vec<&str> = FOURNISSEURS.iter().map(|f| f.base).collect();
    if ESSAI {
        assert_eq!(bases, ["https://api.scaleway.ai/v1", "http://127.0.0.1:8787/v1"]);
    } else {
        assert_eq!(bases, ["https://api.scaleway.ai/v1"]);
    }
    assert_eq!(fournisseur("local").is_some(), ESSAI);
    // Seul le poste lui-même s'appelle sans TLS ni clé.
    for f in FOURNISSEURS {
        assert_eq!(f.base.starts_with("https://"), f.cle, "{}", f.id);
    }
    assert_eq!(Reglages::default().fournisseur, "scaleway");
}

/// Hors de la version d'essai, un réglage qui nomme le faux serveur est refusé
/// comme tout fournisseur inconnu : rien ne part vers ce poste non plus.
#[cfg(not(feature = "essai-ia"))]
#[tokio::test]
async fn hors_de_l_essai_le_faux_serveur_local_n_existe_pas() {
    let serveur = faux_serveur(flux_de(&["ne doit jamais être demandé"])).await;
    let (session, cles) = (demo(), FauxTrousseau::default());
    let reglages = Reglages { fournisseur: "local".into(), modele: "simulation".into(), ..actif() };
    let (resultat, _) = resumer_sur(&serveur, &acces(&session, &reglages, &cles), "ia-19").await;
    assert_eq!(refus_de(&resultat), Some(Refus::FournisseurInconnu));
    assert!(serveur.received_requests().await.unwrap().is_empty());
}

#[test]
fn les_reglages_absents_ou_abimes_valent_desactive() {
    let dossier = dossier("reglages");
    assert_eq!(Reglages::lire(&dossier), Reglages::default());
    let choisis = Reglages {
        active: true,
        fournisseur: "local".into(),
        modele: "simulation".into(),
        salons_autorises: vec!["ia-01".into()],
    };
    choisis.ecrire(&dossier).unwrap();
    assert_eq!(Reglages::lire(&dossier), choisis);
    std::fs::write(dossier.join("ia.json"), b"{ pas du json").unwrap();
    let abimes = Reglages::lire(&dossier);
    assert!(!abimes.active && abimes.salons_autorises.is_empty());
    std::fs::remove_dir_all(&dossier).unwrap();
}

// ---------------------------------------------------------------- les exclusions

/// Jamais un message direct, jamais un salon ouvert à des externes ; un salon
/// chiffré seulement après l'autorisation de l'agent, pour ce salon. D'un
/// salon exclu, rien ne part et le trousseau n'est pas lu.
#[tokio::test]
async fn messages_directs_externes_et_salons_chiffres_non_autorises_sont_exclus() {
    let serveur = faux_serveur(flux_de(&["Résumé."])).await;
    let (session, cles) = (demo(), FauxTrousseau::default());
    // Activé, mais aucun salon chiffré autorisé.
    let sans_autorisation = Reglages { active: true, ..Reglages::default() };
    let acces_sans = acces(&session, &sans_autorisation, &cles);
    for (salon, attendu) in [
        ("ia-direct", Refus::MessageDirect),
        ("ia-externes", Refus::OuvertAuxExternes),
        // #copil-atlas est chiffré, comme un salon privé de Tchap.
        ("ia-01", Refus::SalonNonAutorise),
    ] {
        let (resultat, _) = resumer_sur(&serveur, &acces_sans, salon).await;
        assert_eq!(refus_de(&resultat), Some(attendu), "{salon}");
        let apercu = apercu(&acces_sans, salon, |_| true).await;
        assert_eq!(apercu.unwrap_err().downcast_ref::<Refus>(), Some(&attendu), "{salon}");
    }
    // Tout autoriser n'ouvre ni le message direct ni le salon aux externes.
    let tout = actif();
    let acces_tout = acces(&session, &tout, &cles);
    for (salon, attendu) in [("ia-direct", Refus::MessageDirect), ("ia-externes", Refus::OuvertAuxExternes)] {
        assert_eq!(refus_de(&resumer_sur(&serveur, &acces_tout, salon).await.0), Some(attendu), "{salon}");
    }
    assert!(serveur.received_requests().await.unwrap().is_empty());
    assert_eq!(cles.lectures.load(Ordering::SeqCst), 0);

    // Un salon non chiffré se résume sans autorisation ; l'autorisation d'un
    // salon ne vaut que pour lui.
    resumer_sur(&serveur, &acces_sans, "ia-19").await.0.unwrap();
    let un_seul = Reglages { active: true, salons_autorises: vec!["ia-01".into()], ..Reglages::default() };
    let acces_un = acces(&session, &un_seul, &cles);
    resumer_sur(&serveur, &acces_un, "ia-01").await.0.unwrap();
    assert_eq!(refus_de(&resumer_sur(&serveur, &acces_un, "ia-02").await.0), Some(Refus::SalonNonAutorise));
    assert_eq!(serveur.received_requests().await.unwrap().len(), 2);
}

#[test]
fn dans_le_doute_sur_les_externes_le_salon_est_exclu() {
    let reglages = Reglages { salons_autorises: vec!["!a:b".into()], ..Reglages::default() };
    let salon = |direct, externes, chiffre| Salon { direct, externes, chiffre };
    assert_eq!(exclusions(&salon(false, Some(false), false), &reglages, "!x:y"), Ok(()));
    assert_eq!(exclusions(&salon(false, None, false), &reglages, "!x:y"), Err(Refus::AccesInconnu));
    assert_eq!(exclusions(&salon(false, Some(true), false), &reglages, "!a:b"), Err(Refus::OuvertAuxExternes));
    assert_eq!(exclusions(&salon(true, Some(false), false), &reglages, "!a:b"), Err(Refus::MessageDirect));
    assert_eq!(exclusions(&salon(false, Some(false), true), &reglages, "!x:y"), Err(Refus::SalonNonAutorise));
    assert_eq!(exclusions(&salon(false, Some(false), true), &reglages, "!a:b"), Ok(()));
}

// ---------------------------------------------------------------- ce qui part

#[test]
fn le_corpus_a_vingt_conversations_avec_des_non_lus() {
    let conversations = corpus().conversations();
    assert_eq!(conversations.len(), 20);
    assert_eq!(corpus().toutes().count(), 22);
    for c in conversations {
        let source = corpus().source(c);
        assert!(source.messages.len() >= 2, "{} : trop peu de non-lus", c.id);
        for m in &source.messages {
            assert_ne!(m.auteur, LECTEUR, "{} : un message du lecteur est non lu", c.id);
            assert!(corpus().nom(&m.auteur).is_some(), "{} : auteur inconnu {}", c.id, m.auteur);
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

/// L'heure d'un message de Matrix (UTC) à l'heure de l'appareil.
#[test]
fn l_heure_d_un_message_est_celle_de_l_appareil() {
    // Le 15 décembre 2026 à 9 h UTC.
    const TS: u64 = 1_797_325_200_000;
    assert_eq!(date_locale(TS, 0), "2026-12-15T09:00");
    assert_eq!(date_locale(TS, 60), "2026-12-15T10:00");
    assert_eq!(date_locale(TS + 15 * 3_600_000, 60), "2026-12-16T01:00");
    assert_eq!(date_locale(TS, -600), "2026-12-14T23:00");
    assert_eq!(date_locale(0, 0), "1970-01-01T00:00");
    assert_eq!(date_locale(1_709_251_199_000, 0), "2024-02-29T23:59");
    // Un décalage absurde ne dépasse pas quatorze heures.
    assert_eq!(date_locale(TS, 100_000), "2026-12-15T23:00");
}

/// Ni identifiant Matrix, ni nom de pièce jointe, ni nom de famille, ni
/// message déjà lu dans ce qui part, pour aucune conversation.
#[test]
fn l_envoi_ne_porte_que_le_texte_les_prenoms_et_les_heures() {
    for c in corpus().toutes() {
        let source = corpus().source(c);
        let envoi = preparer(&source, &Limites::default());
        assert_eq!(envoi.messages, source.messages.len());
        assert_eq!(envoi.lots.len(), 1, "{}", c.id);
        let texte = &envoi.lots[0];
        assert_eq!(texte.lines().filter(|l| l.starts_with('[')).count(), envoi.messages, "{}", c.id);
        assert!(!texte.contains(":demo"), "{} : identifiant dans l’envoi", c.id);
        for (cle, nom) in corpus().personnes() {
            let famille = nom.split_whitespace().last().unwrap();
            assert!(!texte.contains(famille), "{} : nom de famille de {cle} dans l’envoi", c.id);
        }
    }
    // #copil-atlas : le message lu « Noté, j’y serai. » reste sur l'appareil.
    let atlas = preparer(&corpus().source(corpus().conversation("ia-01").unwrap()), &Limites::default());
    assert!(!atlas.lots[0].contains("Noté, j’y serai"));
    assert!(atlas.lots[0].contains("[mar. 15/12 10:02] Julie\u{a0}: Point d’étape"));
    assert!(atlas.lots[0].starts_with("Messages non lus (10), du mar. 15/12 10:02 au mar. 15/12 14:03."));
    assert_eq!((atlas.debut.as_str(), atlas.fin.as_str()), ("2026-12-15T10:02", "2026-12-15T14:03"));
    // Les réactions : l'emoji et le nombre, pas les personnes.
    assert!(atlas.lots[0].contains("Des objections ? [réactions\u{a0}: 👍 3]"));
    // Une pièce jointe : son nom ne part pas, le modèle sait seulement qu'il y en avait une.
    let cadran = preparer(&corpus().source(corpus().conversation("ia-06").unwrap()), &Limites::default());
    assert_eq!(cadran.pieces_ecartees, 1);
    assert!(!cadran.lots[0].contains("rapport-test-intrusion"));
    assert!(cadran.lots[0].contains("[pièce jointe non transmise]"));
    // Un message modifié le dit.
    let tma = preparer(&corpus().source(corpus().conversation("ia-05").unwrap()), &Limites::default());
    assert!(tma.lots[0].contains("Je tiens la plume sur le CCTP. [modifié]"));
}

/// Deux auteurs du même prénom se distinguent par une initiale.
#[test]
fn deux_thomas_gardent_une_initiale() {
    let astreinte = preparer(&corpus().source(corpus().conversation("ia-14").unwrap()), &Limites::default());
    assert!(astreinte.lots[0].contains("] Thomas G.\u{a0}: Je peux prendre le 24"));
    assert!(astreinte.lots[0].contains("] Thomas R.\u{a0}: Je prends le 25"));
    assert!(astreinte.lots[0].contains("] Karim\u{a0}: "));
    assert_eq!(astreinte.auteurs, 5);
    // Un seul Thomas : le prénom suffit.
    let tma = preparer(&corpus().source(corpus().conversation("ia-05").unwrap()), &Limites::default());
    assert!(tma.lots[0].contains("] Thomas\u{a0}: Sur l’allotissement"));
}

/// Une conversation écrite à la main, pour les essais de mise en forme.
fn ecrit(id: &str, auteur: &str, nom: &str, le: &str, texte: &str) -> Message {
    Message {
        id: Some(id.to_owned()),
        auteur: auteur.to_owned(),
        nom: nom.to_owned(),
        le: le.to_owned(),
        texte: texte.to_owned(),
        ..Message::default()
    }
}

/// Une réponse dans un fil dit de quel fil : celui d'un message du lot, ou un plus ancien.
#[test]
fn les_reponses_des_fils_disent_leur_fil() {
    let mut messages = vec![
        ecrit("$1", "@a:s", "Julie Moreau [Direction]", "2026-12-15T10:02", "Qui relit la note ?"),
        ecrit("$2", "@b:s", "Karim Benali", "2026-12-15T10:05", "Autre sujet."),
        ecrit("$3", "@b:s", "Karim Benali", "2026-12-15T10:09", "Moi, ce soir."),
        ecrit("$4", "@c:s", "Sophie Martin", "2026-12-15T10:12", "Suite du point d’hier."),
        ecrit("$5", "@moi:s", "Agent", "2026-12-15T10:15", "Merci Karim."),
    ];
    messages[2].fil = Some("$1".into());
    messages[3].fil = Some("$ancien".into());
    messages[4].fil = Some("$1".into());
    messages[4].lecteur = true;
    let envoi = preparer(&Source { messages, ..Source::default() }, &Limites::default());
    let texte = &envoi.lots[0];
    // Le service entre crochets ne part pas : le prénom seul.
    assert!(texte.contains("[mar. 15/12 10:02] Julie\u{a0}: Qui relit la note ?"), "{texte}");
    assert!(texte.contains("] Karim, dans le fil ouvert par Julie à 10:02\u{a0}: Moi, ce soir."), "{texte}");
    assert!(texte.contains("] Sophie, dans un fil plus ancien\u{a0}: Suite du point d’hier."), "{texte}");
    assert!(texte.contains("] @vous, dans le fil ouvert par Julie à 10:02\u{a0}: Merci Karim."), "{texte}");
    assert_eq!((envoi.fils, envoi.auteurs, envoi.messages), (3, 3, 5));
    assert!(!texte.contains("Direction") && !texte.contains("@a:s") && !texte.contains("$1"));
}

// ---------------------------------------------------------------- le nettoyage

fn personnes() -> Vec<Personne<'static>> {
    vec![
        Personne { id: "jm", nom: "Julie Moreau", etiquette: "Julie".into() },
        Personne {
            id: "@thomas.girard-exemple.invalid:serveur.invalid",
            nom: "Thomas Girard",
            etiquette: "Thomas G.".into(),
        },
        Personne { id: "ml", nom: "Marie Le Goff", etiquette: "Marie".into() },
    ]
}

fn propre(texte: &str) -> (String, Retraits) {
    let mut retraits = Retraits::default();
    (nettoyer(texte, &personnes(), &mut retraits), retraits)
}

#[test]
fn les_identifiants_matrix_deviennent_des_prenoms() {
    assert_eq!(propre("Vu avec @jm:demo ce matin.").0, "Vu avec Julie ce matin.");
    assert_eq!(propre("Demande à @thomas.girard-exemple.invalid:serveur.invalid.").0, "Demande à Thomas G..");
    let (texte, retraits) = propre("(@jm:demo, @inconnu-exemple.invalid:serveur.invalid)");
    assert_eq!(texte, "(Julie, une personne)");
    assert_eq!(retraits, Retraits { identifiants: 2, ..Retraits::default() });
    // Ni « @vous », ni une heure n'ont cette forme.
    for texte in ["@vous peux-tu relire ?", "RDV à 10:30 @ la salle 2", "é@è:ù", "coût : 3 @ 12 €"] {
        assert_eq!(propre(texte), (texte.to_owned(), Retraits::default()));
    }
}

#[test]
fn les_adresses_e_mail_sont_retirees() {
    let (texte, retraits) =
        propre("Écris à prenom.nom@exemple.invalid ou à Contact+Service@sous.domaine.exemple.invalid, merci.");
    assert_eq!(texte, "Écris à [adresse] ou à [adresse], merci.");
    assert_eq!(retraits, Retraits { adresses: 2, ..Retraits::default() });
    assert_eq!(propre("contact@exemple.invalid : à voir").0, "[adresse] : à voir");
    assert_eq!(propre("Fin de phrase : a@b.invalid.").0, "Fin de phrase : [adresse].");
    // Pas une adresse : pas de domaine à point, ou rien avant le « @ ».
    for texte in ["note@serveur", "prix @ 3.5 €", "a@b.c"] {
        assert_eq!(propre(texte).0, texte);
    }
}

/// Numéros fictifs : les plages 01 99 00 et 06 39 98 sont réservées à la fiction.
#[test]
fn les_numeros_de_telephone_sont_retires() {
    for numero in [
        "01 99 00 12 34",
        "0199001234",
        "01.99.00.12.34",
        "06-39-98-12-34",
        "+33 1 99 00 12 34",
        "+33639981234",
        "0033 1 99 00 12 34",
    ] {
        let (texte, retraits) = propre(&format!("Rappelle-moi au {numero}, merci."));
        assert_eq!(texte, "Rappelle-moi au [téléphone], merci.", "{numero}");
        assert_eq!(retraits.telephones, 1, "{numero}");
    }
    // Ni un montant, ni une date, ni un numéro de dossier, ni un nombre plus long.
    for texte in [
        "Budget de 4 200 000 € en AE",
        "Le 15/12/2026 à 10:30",
        "Dossier 2026-0412-0031",
        "Référence 01 99 00 12 34 56",
        "Ticket 0123456789012",
        "Salle 0412, poste 01 23",
        "Version 0.4.12",
    ] {
        assert_eq!(propre(texte), (texte.to_owned(), Retraits::default()), "{texte}");
    }
}

#[test]
fn les_noms_complets_des_personnes_connues_deviennent_des_prenoms() {
    let (texte, retraits) = propre("Julie Moreau valide, MOREAU Julie aussi ; voir avec Mme Moreau et M. Girard.");
    assert_eq!(texte, "Julie valide, Julie aussi ; voir avec Julie et Thomas G..");
    assert_eq!(retraits, Retraits { noms: 4, ..Retraits::default() });
    assert_eq!(propre("Marie Le Goff et madame Le Goff").0, "Marie et Marie");
    // Un nom de famille seul, un mot plus long, une personne inconnue : inchangés.
    for texte in ["Les Moreau sont là", "Julie Moreaux", "Paul Durand arrive", "Girardot"] {
        assert_eq!(propre(texte), (texte.to_owned(), Retraits::default()), "{texte}");
    }
}

/// Dans l'envoi, une personne citée par son nom complet sans avoir écrit est
/// nommée par son prénom, et l'aperçu compte ce qui a été remplacé.
#[test]
fn l_envoi_nettoie_le_texte_et_le_compte() {
    let mut source = Source {
        messages: vec![
            ecrit("$1", "kb", "Karim Benali", "2026-12-15T10:02", "Vu avec Thomas Renard et @jm:demo."),
            ecrit(
                "$2",
                "tg",
                "Thomas Girard",
                "2026-12-15T10:03",
                "Son adresse : t.renard@exemple.invalid, tél. 01 99 00 12 34.",
            ),
        ],
        ..Source::default()
    };
    source.personnes = corpus().source(corpus().conversation("ia-01").unwrap()).personnes;
    let envoi = preparer(&source, &Limites::default());
    let texte = &envoi.lots[0];
    // Deux Thomas dans ce qui part : chacun garde son initiale.
    assert!(texte.contains("] Karim\u{a0}: Vu avec Thomas R. et Julie."), "{texte}");
    assert!(texte.contains("] Thomas G.\u{a0}: Son adresse : [adresse], tél. [téléphone]."), "{texte}");
    assert_eq!(envoi.retraits, Retraits { identifiants: 1, adresses: 1, telephones: 1, noms: 1 });
    assert_eq!(envoi.auteurs, 2);
}

// ---------------------------------------------------------------- la taille

/// Trop de messages : les plus récents seulement. Un message trop long : son début.
#[test]
fn au_dela_du_plafond_les_plus_recents_seulement() {
    let source = corpus().source(corpus().conversation("ia-11").unwrap());
    assert_eq!(source.messages.len(), 14);
    let envoi = preparer(&source, &Limites { messages: 5, par_message: 40, ..Limites::default() });
    assert_eq!((envoi.messages, envoi.ecartes), (5, 9));
    assert_eq!(envoi.debut, "2026-12-15T09:42");
    assert!(envoi.lots[0].starts_with("Messages non lus (5), du mar. 15/12 09:42"));
    assert!(!envoi.lots[0].contains("Deux lieux possibles"));
    // « Pour le déjeuner : plateaux-repas, 14 € par personne… » dépasse 40 caractères.
    assert!(envoi.lots[0].contains("Pour le déjeuner : plateaux-repas, 14 € […]"), "{}", envoi.lots[0]);
    assert_eq!(envoi.raccourcis, 3);
}

/// Plus que la taille d'une demande : plusieurs lots, chacun relevé, puis une
/// synthèse. Aucune ligne n'est coupée, aucun message n'est perdu.
#[tokio::test]
async fn trop_long_pour_une_demande_le_resume_se_fait_en_lots() {
    let limites = Limites { par_lot: 700, ..Limites::default() };
    let source = corpus().source(corpus().conversation("ia-11").unwrap());
    let envoi = preparer(&source, &limites);
    let total = envoi.lots.len();
    assert!(total >= 3, "{total} lots");
    let lignes: usize = envoi.lots.iter().map(|lot| lot.lines().filter(|l| l.starts_with('[')).count()).sum();
    assert_eq!(lignes, 14);
    for (rang, lot) in envoi.lots.iter().enumerate() {
        assert!(lot.starts_with(&format!("Messages non lus, partie {} sur {total} (", rang + 1)), "{lot}");
    }

    let serveur = faux_serveur(flux_de(&["- Séminaire le 28 janvier ", "(mar. 15/12 09:31)"])).await;
    let (session, reglages, cles) = (demo(), actif(), FauxTrousseau::default());
    let journal = dossier("lots");
    let acces = Acces { limites, journal: Some(&journal), ..acces(&session, &reglages, &cles) };
    let (resultat, suivi) = resumer_sur(&serveur, &acces, "ia-11").await;
    resultat.unwrap();
    // Une demande par lot, puis la synthèse ; la page ne reçoit que la synthèse.
    let requetes = serveur.received_requests().await.unwrap();
    assert_eq!(requetes.len(), total + 1);
    assert_eq!(suivi.parties, (1..=total).map(|faite| (faite, total)).collect::<Vec<_>>());
    assert_eq!(suivi.texte, "- Séminaire le 28 janvier (mar. 15/12 09:31)");
    for (rang, lot) in envoi.lots.iter().enumerate() {
        let corps: Value = serde_json::from_slice(&requetes[rang].body).unwrap();
        assert_eq!(corps["messages"][0]["content"], CONSIGNE_PARTIE);
        assert_eq!(corps["messages"][1]["content"], lot.as_str());
    }
    let synthese: Value = serde_json::from_slice(&requetes[total].body).unwrap();
    assert_eq!(synthese["messages"][0]["content"], CONSIGNE_SYNTHESE);
    let releves = synthese["messages"][1]["content"].as_str().unwrap();
    assert!(releves.starts_with(&format!("Relevé de la partie 1 sur {total}\u{a0}:\n- Séminaire le 28 janvier")));
    assert_eq!(releves.matches("Relevé de la partie").count(), total);
    // L'aperçu annonce les lots et montre les deux consignes.
    let vu = apercu(&acces, "ia-11", |_| true).await.unwrap();
    assert_eq!((vu.envoi.lots.len(), vu.consigne, vu.synthese), (total, CONSIGNE_PARTIE, Some(CONSIGNE_SYNTHESE)));
    assert_eq!(journal::lire(&journal)[0].demandes, total + 1);
    std::fs::remove_dir_all(&journal).unwrap();
}

// ---------------------------------------------------------------- le journal

/// Le journal dit qui a reçu combien, jamais quoi : ni texte, ni prénom, ni
/// résumé, ni clé. Sans journal écrit, rien ne part.
#[tokio::test]
async fn le_journal_des_envois_ne_garde_que_des_nombres() {
    let serveur = faux_serveur(flux_de(&["En bref : la MEP est reportée par Julie."])).await;
    let (session, reglages, cles) = (demo(), actif(), FauxTrousseau::default());
    let journal = dossier("journal");
    let ouvert = Acces { journal: Some(&journal), ..acces(&session, &reglages, &cles) };
    resumer_sur(&serveur, &ouvert, "ia-01").await.0.unwrap();

    let lignes = journal::lire(&journal);
    assert_eq!(lignes.len(), 1);
    let ligne = &lignes[0];
    assert_eq!(
        (ligne.salon.as_str(), ligne.fournisseur.as_str(), ligne.hote.as_str()),
        ("ia-01", "Scaleway", "api.scaleway.ai")
    );
    assert_eq!((ligne.messages, ligne.demandes, ligne.issue.as_str(), &ligne.erreur), (10, 1, "ok", &None));
    assert_eq!(ligne.caracteres, contenu(&serveur, 0).await.chars().count() + CONSIGNE.chars().count());
    assert!(ligne.duree_ms.is_some() && ligne.modele == reglages.modele);
    let brut = std::fs::read_to_string(journal.join("ia-envois.jsonl")).unwrap();
    for interdit in ["MEP", "Julie", "Nadia", "COPIL", "reportée", CLE, "@vous"] {
        assert!(!brut.contains(interdit), "« {interdit} » dans le journal : {brut}");
    }

    // Un refus de la garde ne laisse pas de ligne : rien n'est parti.
    let desactive = Reglages::default();
    let ferme = Acces { journal: Some(&journal), ..acces(&session, &desactive, &cles) };
    resumer_sur(&serveur, &ferme, "ia-01").await.0.unwrap_err();
    assert_eq!(journal::lire(&journal).len(), 1);

    // Une erreur du serveur se lit dans le journal, par son code.
    let en_panne = faux_serveur(ResponseTemplate::new(500).set_body_string("corps du serveur")).await;
    resumer_sur(&en_panne, &ouvert, "ia-02").await.0.unwrap_err();
    let lignes = journal::lire(&journal);
    assert_eq!((lignes.len(), lignes[1].issue.as_str()), (2, "erreur"));
    assert!(lignes[1].erreur.as_deref().is_some_and(|e| e.contains("erreur 500") && !e.contains("corps du serveur")));

    journal::effacer(&journal).unwrap();
    assert!(journal::lire(&journal).is_empty());
    journal::effacer(&journal).unwrap();
    std::fs::remove_dir_all(&journal).unwrap();

    // Journal impossible à écrire (son dossier est un fichier) : la demande ne part pas.
    let bouche = std::env::temp_dir().join(format!("alpaga-essai-ia-bouche-{}", std::process::id()));
    std::fs::write(&bouche, b"pas un dossier").unwrap();
    let avant = serveur.received_requests().await.unwrap().len();
    let sans_journal = Acces { journal: Some(&bouche), ..acces(&session, &reglages, &cles) };
    resumer_sur(&serveur, &sans_journal, "ia-01").await.0.unwrap_err();
    assert_eq!(serveur.received_requests().await.unwrap().len(), avant);
    std::fs::remove_file(&bouche).unwrap();
}

// ---------------------------------------------------------------- l'évaluation

/// L'évaluation passe les vingt conversations par chaque modèle et range les
/// réponses à côté des points attendus, à l'aveugle. Une réponse est un texte
/// non sûr : dans la grille, rien n'en est interprété.
#[tokio::test]
async fn l_evaluation_range_les_reponses_a_cote_des_points_attendus() {
    let serveur = faux_serveur(flux_de(&["En bref : <script>alert(1)</script> & \"fin\"."])).await;
    let (session, cles) = (demo(), FauxTrousseau::default());
    // Activé, sans aucun salon chiffré autorisé : le lancement vaut accord pour le corpus.
    let reglages = Reglages { active: true, ..Reglages::default() };
    let (sortie, journal) = (dossier("evaluation"), dossier("evaluation-journal"));
    let acces = Acces { journal: Some(&journal), ..acces(&session, &reglages, &cles) };
    let modeles = evaluation::modeles("modele-un", Some(" modele-deux ")).unwrap();
    assert_eq!((modeles.len(), evaluation::demandes(modeles.len())), (2, 40));
    let base = format!("{}/v1", serveur.uri());
    let mut avancee = Vec::new();
    let rapport = evaluation::evaluer(&acces, &modeles, Some(&base), &sortie, Duration::ZERO, |faite, total| {
        avancee.push((faite, total));
    })
    .await
    .unwrap();
    assert_eq!((rapport.demandes, rapport.erreurs), (40, 0));
    assert_eq!((avancee.len(), avancee.last()), (40, Some(&(40, 40))));

    // Quarante demandes : chaque conversation, une fois par modèle.
    let requetes = serveur.received_requests().await.unwrap();
    assert_eq!(requetes.len(), 40);
    let demandes: Vec<Value> = requetes.iter().map(|r| serde_json::from_slice(&r.body).unwrap()).collect();
    for modele in ["modele-un", "modele-deux"] {
        assert_eq!(demandes.iter().filter(|corps| corps["model"] == modele).count(), 20, "{modele}");
    }
    assert_eq!(journal::lire(&journal).len(), 40);

    // La grille : les points attendus, ce qui a été envoyé, les réponses par lettre.
    let grille = std::fs::read_to_string(&rapport.grille).unwrap();
    for attendu in [
        "ia-01 · #copil-atlas",
        "Nadia demande au lecteur de confirmer que le PV de recette du lot 1 est signé.",
        "[mar. 15/12 10:02] Julie\u{a0}: Point d’étape avant le COPIL",
        "note éliminatoire",
        "Réponse A",
        "Réponse B",
        "En bref : &lt;script&gt;alert(1)&lt;/script&gt; &amp; &quot;fin&quot;.",
        "default-src 'none'",
    ] {
        assert!(grille.contains(attendu), "« {attendu} » absent de la grille");
    }
    assert_eq!(grille.matches("<h2>").count(), 20);
    assert_eq!(grille.matches("<h3>Réponse ").count(), 40);
    // Ni balise venue d'une réponse, ni nom de modèle : la notation est à l'aveugle.
    assert!(!grille.contains("<script") && !grille.contains("modele-un") && !grille.contains("modele-deux"));

    // Les notes à remplir, et la clé qui dit quelle lettre est quel modèle.
    let notes = std::fs::read_to_string(&rapport.notes).unwrap();
    assert_eq!(notes.lines().count(), 41);
    assert!(notes.contains("\"ia-20\";\"instance-janvier\";B;;;;;;") && !notes.contains("modele-"));
    let cle = std::fs::read_to_string(&rapport.cle).unwrap();
    assert_eq!(cle.lines().count(), 41);
    for modele in ["modele-un", "modele-deux"] {
        assert_eq!(cle.matches(&format!("\"{modele}\"")).count(), 20, "{modele}");
    }
    for dossier in [sortie, journal] {
        std::fs::remove_dir_all(dossier).unwrap();
    }
}

/// Le refus que l'évaluation oppose à cet accès.
async fn refus_de_l_evaluation(serveur: &MockServer, acces: &Acces<'_>, sortie: &std::path::Path) -> Option<Refus> {
    let base = format!("{}/v1", serveur.uri());
    let modeles = evaluation::modeles("modele-un", None).unwrap();
    let resultat = evaluation::evaluer(acces, &modeles, Some(&base), sortie, Duration::ZERO, |_, _| {}).await;
    resultat.err().and_then(|e| e.downcast_ref::<Refus>().copied())
}

/// L'évaluation ne contourne rien : hors du mode démo, désactivée ou sans clé,
/// elle refuse comme un résumé, ne demande rien et n'écrit rien.
#[tokio::test]
async fn l_evaluation_passe_par_la_garde() {
    let serveur = faux_serveur(flux_de(&["ne doit jamais être demandé"])).await;
    let sortie = dossier("evaluation-refusee");
    let cles = FauxTrousseau::default();
    let reglages = actif();
    for session in sessions_reelles() {
        let refus = refus_de_l_evaluation(&serveur, &acces(&session, &reglages, &cles), &sortie).await;
        assert_eq!(refus, Some(Refus::SessionOuverte), "{session:?}");
    }
    let session = demo();
    let hors_essai = Acces { essai: false, ..acces(&session, &reglages, &cles) };
    assert_eq!(refus_de_l_evaluation(&serveur, &hors_essai, &sortie).await, Some(Refus::HorsEssai));
    let desactive = Reglages::default();
    let ferme = acces(&session, &desactive, &cles);
    assert_eq!(refus_de_l_evaluation(&serveur, &ferme, &sortie).await, Some(Refus::Desactive));
    assert_eq!(cles.lectures.load(Ordering::SeqCst), 0);
    let vide = FauxTrousseau { vide: true, ..FauxTrousseau::default() };
    let sans_cle = acces(&session, &reglages, &vide);
    assert_eq!(refus_de_l_evaluation(&serveur, &sans_cle, &sortie).await, Some(Refus::CleAbsente));
    assert!(serveur.received_requests().await.unwrap().is_empty());
    assert!(!sortie.exists(), "une grille a été écrite malgré le refus");

    // Deux fois le même modèle, ou un nom qui n'en est pas un : refusé avant tout.
    assert!(evaluation::modeles("modele-un", Some("modele-un")).is_err());
    assert!(evaluation::modeles("modele un", None).is_err());
    assert_eq!(evaluation::modeles("modele-un", Some("  ")).unwrap(), ["modele-un"]);
}

/// Un service qui ne répond pas dès le départ : l'évaluation s'arrête après
/// trois échecs, sans rien écrire. Un échec isolé est noté dans la grille.
#[tokio::test]
async fn l_evaluation_s_arrete_si_le_service_ne_repond_pas() {
    let (session, reglages, cles) = (demo(), actif(), FauxTrousseau::default());
    let acces = acces(&session, &reglages, &cles);
    let modeles = evaluation::modeles("modele-un", None).unwrap();
    let sortie = dossier("evaluation-en-panne");
    let en_panne = faux_serveur(ResponseTemplate::new(500).set_body_string("corps du serveur")).await;
    let base = format!("{}/v1", en_panne.uri());
    let erreur =
        evaluation::evaluer(&acces, &modeles, Some(&base), &sortie, Duration::ZERO, |_, _| {}).await.unwrap_err();
    assert!(format!("{erreur:#}").contains("le service ne répond pas"), "{erreur:#}");
    assert_eq!(en_panne.received_requests().await.unwrap().len(), 3);
    assert!(!sortie.exists());

    // La première demande échoue, les suivantes passent : l'échec est dans la grille et dans la clé.
    let serveur = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/v1/chat/completions"))
        .respond_with(ResponseTemplate::new(429))
        .up_to_n_times(1)
        .mount(&serveur)
        .await;
    Mock::given(method("POST"))
        .and(path("/v1/chat/completions"))
        .respond_with(flux_de(&["Résumé."]))
        .mount(&serveur)
        .await;
    let base = format!("{}/v1", serveur.uri());
    let rapport = evaluation::evaluer(&acces, &modeles, Some(&base), &sortie, Duration::ZERO, |_, _| {}).await.unwrap();
    assert_eq!((rapport.demandes, rapport.erreurs), (20, 1));
    let grille = std::fs::read_to_string(&rapport.grille).unwrap();
    assert!(grille.contains("Pas de réponse\u{a0}: ") && grille.contains("trop de demandes"));
    assert_eq!(grille.matches("<h3>Réponse A</h3>").count(), 20);
    assert!(!grille.contains("Réponse B"));
    assert!(std::fs::read_to_string(&rapport.cle).unwrap().contains("trop de demandes"));
    std::fs::remove_dir_all(&sortie).unwrap();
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
    let acces = acces(&session, &reglages, &cles);
    let (resultat, suivi) = resumer_sur(&serveur, &acces, "ia-01").await;
    resultat.unwrap();
    assert_eq!(suivi.texte, "En bref : la MEP est reportée.\nDécisions :\n- MEP le 26 janvier (Julie).");
    assert!(suivi.parties.is_empty());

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
    let vu = apercu(&acces, "ia-01", |_| true).await.unwrap();
    assert_eq!(corps["messages"][1]["content"], vu.envoi.lots[0].as_str());
    assert_eq!((vu.envoi.messages, vu.fournisseur, vu.hote.as_str()), (10, "Scaleway", "api.scaleway.ai"));
    assert_eq!((vu.consigne, vu.synthese, vu.chiffre, vu.pret), (CONSIGNE, None, true, true));
    assert_eq!(corps["messages"].as_array().unwrap().len(), 2);
}

/// Le faux serveur de l'essai s'appelle sans clé : le trousseau n'est pas lu.
#[cfg(feature = "essai-ia")]
#[tokio::test]
async fn le_faux_serveur_local_ne_recoit_pas_de_cle() {
    let serveur = faux_serveur(flux_de(&["Simulation."])).await;
    let session = demo();
    let reglages = Reglages { fournisseur: "local".into(), modele: "simulation".into(), ..actif() };
    let cles = FauxTrousseau::default();
    let acces = acces(&session, &reglages, &cles);
    let (resultat, suivi) = resumer_sur(&serveur, &acces, "ia-19").await;
    resultat.unwrap();
    assert_eq!(suivi.texte, "Simulation.");
    assert_eq!(cles.lectures.load(Ordering::SeqCst), 0);
    assert!(serveur.received_requests().await.unwrap()[0].headers.get("authorization").is_none());
}

/// Un refus du serveur se dit par son code, sans son corps ni la clé.
#[tokio::test]
async fn un_refus_du_serveur_ne_cite_ni_son_corps_ni_la_cle() {
    let (session, reglages, cles) = (demo(), actif(), FauxTrousseau::default());
    let acces = acces(&session, &reglages, &cles);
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
        let (resultat, suivi) = resumer_sur(&serveur, &acces, "ia-01").await;
        let message = format!("{:#}", resultat.unwrap_err());
        assert!(message.contains(attendu), "{code} : {message}");
        assert!(!message.contains("corps du serveur") && !message.contains(CLE), "{message}");
        assert_eq!(suivi.texte, "");
        // Une redirection n'est pas suivie : une seule requête, ici.
        assert_eq!(serveur.received_requests().await.unwrap().len(), 1);
    }
}

#[tokio::test]
async fn une_reponse_sans_texte_est_une_erreur() {
    let serveur = faux_serveur(flux_de(&[])).await;
    let (session, reglages, cles) = (demo(), actif(), FauxTrousseau::default());
    let acces = acces(&session, &reglages, &cles);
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

/// Ce que la fenêtre de saisie rend n'est rangé que si c'est une clé plausible.
#[test]
fn la_cle_saisie_est_validee_avant_d_etre_rangee() {
    assert_eq!(cle::valider("  cle-fictive_123.ABC\n").unwrap(), Some("cle-fictive_123.ABC".to_owned()));
    // Annulé, ou rien de saisi.
    assert_eq!(cle::valider("").unwrap(), None);
    assert_eq!(cle::valider(" \n").unwrap(), None);
    // Un espace au milieu, un caractère non ASCII, une longueur absurde.
    for saisie in ["deux mots", "clé-accentuée", &"x".repeat(513)] {
        assert!(cle::valider(saisie).is_err(), "{saisie:.20}");
    }
}

/// Le vrai chemin de l'app, de bout en bout, contre le faux serveur de
/// `outils/faux-serveur-ia.mjs` : fournisseur « local » de la liste fermée,
/// vrai flux réseau. À lancer à la main, le faux serveur tournant :
/// `cargo test --lib -- --ignored contre_le_faux_serveur_de_outils`.
#[cfg(feature = "essai-ia")]
#[tokio::test]
#[ignore = "demande « node outils/faux-serveur-ia.mjs » sur ce poste"]
async fn contre_le_faux_serveur_de_outils() {
    let session = demo();
    let reglages = Reglages { fournisseur: "local".into(), modele: "simulation".into(), ..actif() };
    let cles = FauxTrousseau::default();
    let acces = acces(&session, &reglages, &cles);
    let (mut recu, mut morceaux) = (String::new(), 0);
    resumer(&acces, "ia-14", |avance| {
        if let Avance::Texte(texte) = avance {
            recu.push_str(texte);
            morceaux += 1;
        }
    })
    .await
    .unwrap();
    assert!(recu.starts_with("[Simulation"), "{recu}");
    assert!(recu.contains("Thomas G.") && recu.contains("Échéances"), "{recu}");
    assert!(morceaux > 20, "réponse reçue en {morceaux} morceaux : pas au fil de l’eau");
    assert_eq!(cles.lectures.load(Ordering::SeqCst), 0);
}

/// Pour l'essai d'iterion (`outils/essai-iterion`) : la consigne et les vingt
/// textes, tels que ce moteur les enverrait. À relancer à la main si l'un des
/// deux change :
/// `ESSAI_ITERION=outils/essai-iterion/envois.json cargo test --lib -- --ignored ecrire_les_envois`.
#[test]
#[ignore = "écrit outils/essai-iterion/envois.json"]
fn ecrire_les_envois_pour_l_essai_d_iterion() {
    let sortie = std::env::var("ESSAI_ITERION").expect("ESSAI_ITERION : le fichier à écrire");
    let envois: Vec<Value> = corpus()
        .conversations()
        .iter()
        .map(|c| {
            let envoi = preparer(&corpus().source(c), &Limites::default());
            assert_eq!(envoi.lots.len(), 1, "{}", c.id);
            serde_json::json!({ "id": c.id, "texte": envoi.lots[0] })
        })
        .collect();
    let contenu = serde_json::json!({ "consigne": CONSIGNE, "envois": envois });
    std::fs::write(sortie, serde_json::to_string_pretty(&contenu).unwrap() + "\n").unwrap();
}
