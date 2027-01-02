//! La TUI contre un vrai Synapse (#1074) : ses touches, le vrai moteur, un vrai
//! serveur et le chiffrement de bout en bout. Alice est dans la TUI ; bob est un
//! simple client Matrix, qui regarde ce qui arrive vraiment chez les autres.
//!
//! Marqués `#[ignore]` : ils ne tournent que dans `tui.yml`, après
//! `outils/synapse-essai.sh demarrer`, qui donne le serveur et des comptes
//! jetables dans ALPAGA_ESSAI_*. Jamais de compte réel.
//!
//! Pas couvert ici : télécharger une pièce jointe (Synapse n'a pas l'antivirus
//! de Tchap, sans lequel le moteur ne télécharge rien) et la connexion par le
//! navigateur (`connexion.rs`, sur le faux serveur).

use std::{
    path::PathBuf,
    sync::Arc,
    time::{Duration, Instant},
};

use alpaga_moteur::{
    Host, MatrixService,
    model::NotifyMode,
    storage::{StoredSession, random_hex},
};
use alpaga_tui::{
    brouillons::{brouillons_ecrits, garder_brouillon},
    canaux::{AUTRES, Canal},
    etat::{Appli, Brouillon, Session, Zone, executer},
    hote::{Evenement, Hote},
};
use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use matrix_sdk::{
    Client, Room, RoomState,
    config::SyncSettings,
    room::MessagesOptions,
    ruma::{
        RoomId, RoomVersionId,
        api::client::{
            membership::joined_rooms,
            receipt::create_receipt::v3::ReceiptType,
            room::{
                create_room::v3::{Request as NouveauSalon, RoomPreset},
                upgrade_room::v3::Request as Remplacer,
            },
        },
        events::{
            Mentions,
            receipt::ReceiptThread,
            room::{join_rules::JoinRule, message::RoomMessageEventContent},
        },
        serde::Raw,
    },
};
use ratatui::{Terminal, backend::TestBackend};
use serde_json::{Value, json};
use tokio::sync::mpsc::{UnboundedReceiver, UnboundedSender};

/// Un vrai serveur peut prendre son temps : au-delà, l'essai échoue.
const PATIENCE: Duration = Duration::from_secs(90);

fn variable(nom: &str) -> String {
    std::env::var(nom).unwrap_or_else(|_| panic!("{nom} manque : lancer d'abord outils/synapse-essai.sh demarrer"))
}

async fn connecter(compte: &str) -> Client {
    let client = Client::builder().homeserver_url(variable("ALPAGA_ESSAI_SERVEUR")).build().await.unwrap();
    let connexion = client.matrix_auth().login_username(compte, &variable("ALPAGA_ESSAI_MOT_DE_PASSE"));
    connexion.initial_device_display_name("Essai de la TUI").send().await.expect("connexion");
    client
}

/// Alice devant la TUI : l'écran, le moteur, et ce qui va de l'un à l'autre
/// comme dans `main.rs`.
struct Tui {
    service: Arc<MatrixService>,
    recus: UnboundedReceiver<Evenement>,
    retour: UnboundedSender<Evenement>,
    appli: Appli,
    dossier: PathBuf,
}

impl Tui {
    /// Une session reprise au lancement, avec une base locale neuve : la page
    /// de connexion de Tchap n'existe pas ici.
    async fn ouvrir(compte: &str) -> Self {
        let session = connecter(compte).await.matrix_auth().session().expect("session");
        let dossier = std::env::temp_dir().join(format!("alpaga-tui-synapse-{}", random_hex(8).unwrap()));
        std::fs::create_dir_all(&dossier).unwrap();
        let (hote, recus) = Hote::essai(dossier.clone());
        let gardee = StoredSession {
            homeserver: variable("ALPAGA_ESSAI_SERVEUR"),
            session,
            passphrase: random_hex(32).unwrap(),
            store_id: random_hex(8).unwrap(),
            other_server: false,
        };
        hote.save_session(&gardee).unwrap();
        let retour = hote.emetteur();
        let service = Arc::new(MatrixService::with_host(Box::new(hote), None));
        tokio::spawn(service.clone().restore());
        let mut tui = Self { service, recus, retour, appli: Appli::new(), dossier };
        tui.attendre("session ouverte", |appli| matches!(appli.session, Session::Ready { .. })).await;
        tui
    }

    /// Passe les événements du moteur à l'écran jusqu'à l'état voulu.
    async fn attendre(&mut self, quoi: &str, pret: impl Fn(&Appli) -> bool) {
        let limite = Instant::now() + PATIENCE;
        while !pret(&self.appli) {
            let reste = limite.saturating_duration_since(Instant::now());
            let Ok(evenement) = tokio::time::timeout(reste, self.recus.recv()).await else {
                let (avis, zone, parcours) = (&self.appli.avis, self.appli.zone, &self.appli.parcours);
                panic!(
                    "{quoi} : attente trop longue ; avis {avis:?}, zone {zone:?}, parcours {parcours:?}, canaux {:#?}",
                    self.appli.salons.channels
                );
            };
            let Evenement { nom, json } = evenement.expect("moteur arrêté");
            if let Some(action) = self.appli.recevoir(&nom, &json) {
                executer(&self.service, &self.retour, action);
            }
        }
    }

    fn touche(&mut self, touche: impl Into<KeyEvent>) {
        if let Some(action) = self.appli.touche(touche.into()) {
            executer(&self.service, &self.retour, action);
        }
    }

    fn ctrl(&mut self, lettre: char) {
        self.touche(KeyEvent::new(KeyCode::Char(lettre), KeyModifiers::CONTROL));
    }

    fn taper(&mut self, texte: &str) {
        for c in texte.chars() {
            self.touche(KeyCode::Char(c));
        }
    }

    fn envoyer(&mut self, texte: &str) {
        self.taper(texte);
        self.touche(KeyCode::Enter);
    }

    fn canal(&self, id: &str) -> &Canal {
        canal(&self.appli, id).expect("canal dans la liste")
    }

    /// Met le curseur de la liste sur un canal.
    fn aller_sur(&mut self, equipe: &str, id: &str) {
        self.appli.equipe = Some(equipe.to_owned());
        self.appli.canal = Some(id.to_owned());
    }

    /// Attend un message parti, puis remonte dessus avec ↑.
    async fn choisir(&mut self, corps: &str) {
        let voulu = |appli: &Appli| {
            let vue = appli.vue_active()?;
            vue.timeline
                .items
                .iter()
                .find(|m| m.body == corps && m.event_id.is_some() && m.send_state.is_none())?
                .event_id
                .clone()
        };
        self.attendre(corps, |appli| voulu(appli).is_some()).await;
        for _ in 0..50 {
            self.touche(KeyCode::Up);
            if self.appli.message_choisi().and_then(|m| m.event_id.clone()) == voulu(&self.appli) {
                return;
            }
        }
        panic!("« {corps} » introuvable avec ↑");
    }
}

impl Drop for Tui {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.dossier);
    }
}

fn canal<'a>(appli: &'a Appli, id: &str) -> Option<&'a Canal> {
    appli.salons.channels.iter().find(|c| c.id == id)
}

async fn synchroniser(bob: &Client) {
    bob.sync_once(SyncSettings::default().timeout(Duration::from_secs(1))).await.expect("synchronisation de bob");
}

/// Ce que bob reçoit, déchiffré : le premier événement du salon qui convient.
async fn chez_bob(bob: &Client, salon: &Room, quoi: &str, voulu: impl Fn(&Value) -> bool) -> Value {
    recu_par_bob(bob, salon, quoi, voulu).await.0
}

/// Le même, et si les règles d'alerte de bob le comptent comme une mention.
async fn recu_par_bob(bob: &Client, salon: &Room, quoi: &str, voulu: impl Fn(&Value) -> bool) -> (Value, bool) {
    let limite = Instant::now() + PATIENCE;
    loop {
        synchroniser(bob).await;
        let mut options = MessagesOptions::backward();
        options.limit = 50_u32.into();
        let vus: Vec<(Value, bool)> = salon
            .messages(options)
            .await
            .expect("messages lus par bob")
            .chunk
            .iter()
            .filter_map(|e| {
                let alerte = e.push_actions().is_some_and(|actions| actions.iter().any(|a| a.is_highlight()));
                Some((serde_json::from_str(e.raw().json().get()).ok()?, alerte))
            })
            .collect();
        if let Some(trouve) = vus.iter().find(|(e, _)| voulu(e)) {
            return trouve.clone();
        }
        assert!(Instant::now() < limite, "{quoi} : pas chez bob, qui voit {vus:#?}");
    }
}

/// Ce que l'écran montre.
fn ecran(appli: &Appli) -> String {
    let mut terminal = Terminal::new(TestBackend::new(140, 40)).unwrap();
    terminal.draw(|frame| alpaga_tui::vue::dessiner(frame, appli)).unwrap();
    let cases: Vec<&str> = terminal.backend().buffer().content().iter().map(|c| c.symbol()).collect();
    cases.chunks(140).map(|l| l.concat()).collect::<Vec<_>>().join("\n").replace('\u{a0}', " ")
}

/// Les messages « suite n » à l'écran, de haut en bas.
fn suites(appli: &Appli) -> Vec<usize> {
    let ecran = ecran(appli);
    ecran.split("suite ").skip(1).filter_map(|s| s.split_whitespace().next()?.parse().ok()).collect()
}

fn nom(quoi: &str) -> String {
    format!("{quoi} {}", random_hex(4).unwrap())
}

/// Un canal chiffré de bob, où il invite alice.
async fn invitation_de_bob(bob: &Client, alice: &str) -> Room {
    suite_de_bob(bob, alice, None).await
}

/// Le même, nouvelle version de `ancien`.
async fn suite_de_bob(bob: &Client, alice: &str, ancien: Option<&str>) -> Room {
    let mut demande = NouveauSalon::new();
    if let Some(ancien) = ancien {
        let creation = json!({ "predecessor": { "room_id": ancien, "event_id": "$fin" } });
        demande.creation_content = Some(Raw::new(&creation).unwrap().cast_unchecked());
    }
    demande.name = Some(nom("Projet"));
    demande.invite = vec![alice.try_into().unwrap()];
    let chiffrement =
        json!({"type": "m.room.encryption", "state_key": "", "content": {"algorithm": "m.megolm.v1.aes-sha2"}});
    demande.initial_state = vec![Raw::new(&chiffrement).unwrap().cast_unchecked()];
    bob.create_room(demande).await.expect("canal de bob")
}

fn identifiant(tui: &Tui) -> String {
    let Session::Ready { user_id, .. } = &tui.appli.session else { panic!("session fermée") };
    user_id.clone()
}

/// Dans un canal chiffré : accepter l'invitation (#936), écrire, `/me` (#948),
/// modifier et supprimer (#932), joindre un fichier (#937), voter (#948),
/// membres et « écrit » (#947). Bob vérifie ce qui lui arrive.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
#[ignore = "vrai Synapse : outils/synapse-essai.sh, job tui.yml"]
async fn reel_messages_fichier_et_sondage() {
    let mut tui = Tui::ouvrir(&variable("ALPAGA_ESSAI_UTILISATEUR_A")).await;
    let bob = connecter(&variable("ALPAGA_ESSAI_UTILISATEUR_B")).await;
    // Bob publie les clés de son appareil : sans elles, personne à qui chiffrer.
    synchroniser(&bob).await;
    let salon = invitation_de_bob(&bob, &identifiant(&tui)).await;
    let id = salon.room_id().to_string();

    tui.attendre("invitation", |a| canal(a, &id).is_some_and(|c| c.invited)).await;
    tui.aller_sur(AUTRES, &id);
    tui.touche(KeyCode::Enter);
    assert!(tui.appli.invitation.is_some(), "Entrée propose l'invitation");
    tui.touche(KeyCode::Char('o'));
    tui.attendre("canal rejoint et ouvert", |a| a.zone == Zone::Canal).await;

    // Écrire, puis une action. Sans l'avoir activé, rien ne dit à bob qu'alice écrit (#1076).
    let (_suivi, mut ecrivent) = salon.subscribe_to_typing_notifications();
    tui.envoyer("Bonjour à tous");
    let texte = |corps: &'static str| move |e: &Value| e["content"]["body"] == corps;
    let bonjour = chez_bob(&bob, &salon, "message", texte("Bonjour à tous")).await;
    assert_eq!(bonjour["type"], "m.room.message", "bob le lit déchiffré");
    tui.envoyer("/me arrive");
    let action = chez_bob(&bob, &salon, "/me", texte("arrive")).await;
    assert_eq!(action["content"]["msgtype"], "m.emote");

    // Modifier.
    tui.choisir("Bonjour à tous").await;
    tui.touche(KeyCode::Char('e'));
    tui.envoyer(" !");
    let modifie = |e: &Value| e["content"]["m.new_content"]["body"] == "Bonjour à tous !";
    let modification = chez_bob(&bob, &salon, "modification", modifie).await;
    assert_eq!(modification["content"]["m.relates_to"]["event_id"], bonjour["event_id"]);
    tui.touche(KeyCode::Esc);

    // Supprimer, après confirmation.
    tui.envoyer("À supprimer");
    let condamne = chez_bob(&bob, &salon, "message à supprimer", texte("À supprimer")).await;
    tui.choisir("À supprimer").await;
    tui.touche(KeyCode::Delete);
    tui.touche(KeyCode::Char('o'));
    let supprime = |e: &Value| e["event_id"] == condamne["event_id"] && e["content"]["body"].is_null();
    chez_bob(&bob, &salon, "suppression", supprime).await;
    assert_eq!(tui.appli.avis, None);
    tui.touche(KeyCode::Esc);

    // Joindre un fichier, par son chemin.
    let fichier = tui.dossier.join("note de réunion.txt");
    std::fs::write(&fichier, "Ordre du jour").unwrap();
    tui.ctrl('f');
    tui.appli.coller(&fichier.to_string_lossy());
    tui.touche(KeyCode::Enter);
    tui.attendre("fichier envoyé", |a| a.info.as_deref() == Some("note de réunion.txt est envoyé.")).await;
    let recu = chez_bob(&bob, &salon, "fichier", |e| e["content"]["msgtype"] == "m.file").await;
    assert_eq!(recu["content"]["info"]["mimetype"], "text/plain");
    assert!(recu["content"]["file"]["url"].is_string(), "fichier chiffré : {recu:#}");

    // Le retrouver dans les fichiers du canal (#1587). Synapse n'a pas l'antivirus
    // de Tchap : sans feu vert, la vue le dit et rien ne se télécharge.
    tui.ctrl('o');
    tui.attendre("fichier retrouvé", |a| {
        let trouves = a.partages.as_ref().map(|p| &p.trouves).filter(|t| t.files.len() == 1);
        trouves.is_some_and(|t| t.files[0].message.attachment.as_ref().is_some_and(|p| p.name == "note de réunion.txt"))
            && ecran(a).contains("analyse antivirus impossible")
    })
    .await;
    tui.touche(KeyCode::Char('s'));
    tui.attendre("refus", |a| a.avis.as_deref().is_some_and(|avis| avis.starts_with("Fichier non enregistré"))).await;
    tui.touche(KeyCode::Enter);
    assert_eq!(tui.appli.message_choisi().map(|m| m.kind.as_str()), Some("file"));
    tui.touche(KeyCode::Esc);

    // Créer un sondage (#1075), voter, puis changer d'avis.
    tui.ctrl('p');
    for ligne in ["Quel jour ?", "Lundi", "Mardi"] {
        tui.taper(ligne);
        tui.touche(KeyCode::Enter);
    }
    for _ in 0..3 {
        tui.touche(KeyCode::Down);
    }
    tui.touche(KeyCode::Enter);
    tui.attendre("sondage envoyé", |a| a.info.as_deref() == Some("Sondage envoyé.")).await;
    let finit_par = |fin: &'static str| move |e: &Value| e["type"].as_str().is_some_and(|t| t.ends_with(fin));
    let sondage = chez_bob(&bob, &salon, "sondage", finit_par("poll.start")).await;
    let corps = sondage["content"].to_string();
    assert!(["Quel jour ?", "Lundi", "Mardi"].iter().all(|t| corps.contains(t)), "{corps}");
    let votes = |appli: &Appli| -> Option<Vec<(usize, bool)>> {
        let sondage = appli.vue_active()?.timeline.items.iter().find_map(|m| m.poll.as_ref())?;
        Some(sondage.answers.iter().map(|r| (r.votes, r.mine)).collect())
    };
    tui.choisir("Quel jour ?").await;
    tui.touche(KeyCode::Char('v'));
    tui.touche(KeyCode::Enter);
    tui.attendre("vote compté", |a| votes(a) == Some(vec![(1, true), (0, false)])).await;
    tui.touche(KeyCode::Char('v'));
    tui.touche(KeyCode::Down);
    tui.touche(KeyCode::Enter);
    tui.attendre("vote changé", |a| votes(a) == Some(vec![(0, false), (1, true)])).await;
    chez_bob(&bob, &salon, "vote", finit_par("poll.response")).await;
    // Le clore, après confirmation.
    tui.touche(KeyCode::Char('c'));
    tui.touche(KeyCode::Char('o'));
    let clos = |appli: &Appli| {
        let messages = appli.vue_active().map(|v| v.timeline.items.clone()).unwrap_or_default();
        messages.iter().any(|m| m.poll.as_ref().is_some_and(|p| p.ended))
    };
    tui.attendre("sondage clos", clos).await;
    chez_bob(&bob, &salon, "clôture", finit_par("poll.end")).await;
    tui.touche(KeyCode::Esc);

    // Qui est là, qui écrit.
    tui.ctrl('l');
    tui.attendre("deux membres", |a| a.membres.as_ref().is_some_and(|m| m.visibles().len() == 2)).await;
    tui.touche(KeyCode::Esc);
    salon.typing_notice(true).await.expect("bob écrit");
    tui.attendre("bob écrit", |a| a.qui_ecrit(&id).is_some_and(|qui| qui.contains("écrit"))).await;

    // Le signal d'alice : rien jusqu'ici, puis bob la voit écrire, et s'arrêter.
    synchroniser(&bob).await;
    let mut vus = Vec::new();
    while let Ok(noms) = ecrivent.try_recv() {
        vus.extend(noms);
    }
    assert!(!vus.iter().any(|qui| qui.as_str() == identifiant(&tui)), "signalé sans accord : {vus:?}");
    tui.touche(KeyCode::Esc);
    assert_eq!(tui.appli.zone, Zone::Liste);
    tui.touche(KeyCode::Char('t'));
    tui.touche(KeyCode::Enter);
    let alice = identifiant(&tui);
    for (ecrit, geste) in [(true, "a"), (false, "")] {
        if ecrit {
            tui.taper(geste)
        } else {
            tui.ctrl('u')
        }
        let limite = Instant::now() + PATIENCE;
        'vu: loop {
            synchroniser(&bob).await;
            while let Ok(noms) = ecrivent.try_recv() {
                if noms.iter().any(|qui| qui.as_str() == alice) == ecrit {
                    break 'vu;
                }
            }
            assert!(Instant::now() < limite, "bob ne voit pas le signal (écrit : {ecrit})");
        }
    }
}

/// Mentionner (#1118), dans un canal chiffré d'alice : bob est prévenu, dans le
/// canal, dans un fil et par `@room` ; une modification et un brouillon gardent
/// la mention.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
#[ignore = "vrai Synapse : outils/synapse-essai.sh, job tui.yml"]
async fn reel_mentionner() {
    let mut tui = Tui::ouvrir(&variable("ALPAGA_ESSAI_UTILISATEUR_A")).await;
    let bob = connecter(&variable("ALPAGA_ESSAI_UTILISATEUR_B")).await;
    let carole = connecter(&variable("ALPAGA_ESSAI_UTILISATEUR_C")).await;
    let id_de_bob = bob.user_id().unwrap().to_owned();
    synchroniser(&bob).await;
    synchroniser(&carole).await;
    let mut demande = NouveauSalon::new();
    demande.name = Some(nom("Mentions"));
    demande.invite = vec![id_de_bob.clone(), carole.user_id().unwrap().to_owned()];
    let chiffrement =
        json!({"type": "m.room.encryption", "state_key": "", "content": {"algorithm": "m.megolm.v1.aes-sha2"}});
    demande.initial_state = vec![Raw::new(&chiffrement).unwrap().cast_unchecked()];
    let alice = connecter(&variable("ALPAGA_ESSAI_UTILISATEUR_A")).await;
    let salon = alice.create_room(demande).await.expect("canal d'alice").room_id().to_owned();
    let id = salon.to_string();
    let salon = bob.join_room_by_id(&salon).await.expect("bob entre");
    carole.join_room_by_id(salon.room_id()).await.expect("carole entre");

    tui.attendre("canal d'alice", |a| canal(a, &id).is_some_and(|c| !c.invited)).await;
    tui.aller_sur(AUTRES, &id);
    tui.touche(KeyCode::Enter);
    // Le début du nom, puis Tab.
    let debut = &variable("ALPAGA_ESSAI_UTILISATEUR_B")[..2];
    let propose = |a: &Appli| !a.propositions().is_empty();
    tui.taper(&format!("@{debut}"));
    tui.attendre("bob proposé", propose).await;
    tui.touche(KeyCode::Tab);
    tui.envoyer("tu relis ?");
    let finit_par = |fin: &'static str| {
        move |e: &Value| {
            let relation = &e["content"]["m.relates_to"]["rel_type"];
            *relation != "m.replace" && e["content"]["body"].as_str().is_some_and(|b| b.ends_with(fin))
        }
    };
    let cite_bob = |contenu: &Value| contenu["m.mentions"]["user_ids"] == json!([id_de_bob]);
    let (recu, alerte) = recu_par_bob(&bob, &salon, "mention", finit_par("tu relis ?")).await;
    assert!(alerte && cite_bob(&recu["content"]), "bob n'est pas prévenu : {recu:#}");
    assert!(recu["content"]["formatted_body"].as_str().is_some_and(|h| h.contains("https://matrix.to/#/@")));

    // Modifier le message garde la mention.
    let corps = recu["content"]["body"].as_str().unwrap().to_owned();
    tui.choisir(&corps).await;
    tui.touche(KeyCode::Char('e'));
    tui.envoyer(" Merci");
    let modifie = |e: &Value| e["content"]["m.new_content"]["body"].as_str().is_some_and(|b| b.ends_with("? Merci"));
    let modification = chez_bob(&bob, &salon, "modification", modifie).await;
    assert!(cite_bob(&modification["content"]["m.new_content"]), "{modification:#}");

    // Dans le fil du message.
    tui.touche(KeyCode::Enter);
    assert_eq!(tui.appli.zone, Zone::Fil);
    tui.taper(&format!("@{debut}"));
    tui.attendre("bob proposé dans le fil", propose).await;
    tui.touche(KeyCode::Enter);
    tui.envoyer("dans le fil");
    let (recu, alerte) = recu_par_bob(&bob, &salon, "mention dans un fil", finit_par("dans le fil")).await;
    assert_eq!(recu["content"]["m.relates_to"]["rel_type"], "m.thread");
    assert!(alerte && cite_bob(&recu["content"]), "bob n'est pas prévenu : {recu:#}");
    tui.touche(KeyCode::Esc);
    tui.touche(KeyCode::Esc);

    // Un brouillon la garde aussi, jusque dans la base du moteur.
    tui.taper(&format!("@{debut}"));
    tui.touche(KeyCode::Tab);
    tui.touche(KeyCode::Esc);
    assert_eq!(tui.appli.zone, Zone::Liste);
    let limite = Instant::now() + PATIENCE;
    while tui.service.clone().draft_load(id.clone(), None).await.unwrap().is_none_or(|b| b.html.is_none()) {
        assert!(Instant::now() < limite, "mention du brouillon pas gardée");
        tokio::time::sleep(Duration::from_millis(200)).await;
    }
    tui.touche(KeyCode::Enter);
    assert_eq!(tui.appli.citees.len(), 1);
    tui.ctrl('u');

    // Alice administre ce canal : elle peut prévenir tout le monde.
    tui.taper("@roo");
    tui.attendre("@room proposé", propose).await;
    tui.touche(KeyCode::Enter);
    tui.envoyer("réunion à 14 h");
    let (recu, alerte) = recu_par_bob(&bob, &salon, "@room", finit_par("réunion à 14 h")).await;
    assert!(alerte && recu["content"]["m.mentions"]["room"] == true, "bob n'est pas prévenu : {recu:#}");
}

/// Quitter un canal (#1119) : le seul administrateur est prévenu, et bob voit
/// alice partir du sien.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
#[ignore = "vrai Synapse : outils/synapse-essai.sh, job tui.yml"]
async fn reel_quitter_un_canal() {
    let mut tui = Tui::ouvrir(&variable("ALPAGA_ESSAI_UTILISATEUR_A")).await;
    let bob = connecter(&variable("ALPAGA_ESSAI_UTILISATEUR_B")).await;
    synchroniser(&bob).await;
    let lus = |a: &Appli| a.depart.as_ref().and_then(|d| d.seul_admin);

    // Un canal d'alice, seule à l'administrer : elle renonce.
    let mut demande = NouveauSalon::new();
    demande.name = Some(nom("Seule"));
    let alice = connecter(&variable("ALPAGA_ESSAI_UTILISATEUR_A")).await;
    let sien = alice.create_room(demande).await.expect("canal d'alice").room_id().to_string();
    tui.attendre("canal d'alice", |a| canal(a, &sien).is_some()).await;
    tui.aller_sur(AUTRES, &sien);
    tui.touche(KeyCode::Char('x'));
    tui.attendre("membres lus", |a| lus(a).is_some()).await;
    assert_eq!(lus(&tui.appli), Some(true), "seule administratrice");
    tui.touche(KeyCode::Esc);
    assert!(tui.appli.depart.is_none());

    // Celui de bob, sur invitation, nouvelle version du précédent : elle part de
    // celui-là seulement (#1153).
    let alice = identifiant(&tui);
    let salon = suite_de_bob(&bob, &alice, Some(&sien)).await;
    let id = salon.room_id().to_string();
    tui.attendre("invitation", |a| canal(a, &id).is_some_and(|c| c.invited)).await;
    tui.aller_sur(AUTRES, &id);
    tui.touche(KeyCode::Enter);
    tui.touche(KeyCode::Char('o'));
    tui.attendre("canal rejoint et ouvert", |a| a.zone == Zone::Canal).await;
    tui.touche(KeyCode::Esc);
    tui.aller_sur(AUTRES, &id);
    tui.touche(KeyCode::Char('x'));
    tui.attendre("membres lus", |a| lus(a).is_some()).await;
    assert_eq!(lus(&tui.appli), Some(false), "bob l'administre");
    tui.touche(KeyCode::Char('o'));
    tui.attendre("canal quitté", |a| canal(a, &id).is_none()).await;
    assert_eq!(tui.appli.avis, None);
    let partie = |e: &Value| {
        e["type"] == "m.room.member" && e["state_key"] == alice.as_str() && e["content"]["membership"] == "leave"
    };
    chez_bob(&bob, &salon, "départ d'alice", partie).await;
    assert!(canal(&tui.appli, &sien).is_some(), "l'autre canal est resté");
}

/// Un canal remplacé par une nouvelle version (#1150), par la vraie demande
/// `/upgrade` : le bandeau mène à la nouvelle, l'ancien sort de la liste sans être
/// quitté, et ses messages s'ouvrent encore depuis la recherche et les mentions.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
#[ignore = "vrai Synapse : outils/synapse-essai.sh, job tui.yml"]
async fn reel_canal_remplace() {
    let mut tui = Tui::ouvrir(&variable("ALPAGA_ESSAI_UTILISATEUR_A")).await;
    let bob = connecter(&variable("ALPAGA_ESSAI_UTILISATEUR_B")).await;
    synchroniser(&bob).await;
    let alice = identifiant(&tui);
    let ouvert = |a: &Appli, id: &str| a.canal_ouvert.as_ref().is_some_and(|vue| vue.room_id == id);
    let affiche = |a: &Appli, corps: &str| {
        a.canal_ouvert.as_ref().is_some_and(|vue| vue.timeline.items.iter().any(|m| m.body == corps))
    };

    // Public, pour qu'alice entre dans la suite sans invitation ; chiffré.
    let mut demande = NouveauSalon::new();
    demande.name = Some(nom("Remplacé"));
    demande.preset = Some(RoomPreset::PublicChat);
    let chiffrement =
        json!({"type": "m.room.encryption", "state_key": "", "content": {"algorithm": "m.megolm.v1.aes-sha2"}});
    demande.initial_state = vec![Raw::new(&chiffrement).unwrap().cast_unchecked()];
    demande.invite = vec![alice.as_str().try_into().unwrap()];
    let salon = bob.create_room(demande).await.expect("canal de bob");
    let ancien = salon.room_id().to_string();
    tui.attendre("invitation", |a| canal(a, &ancien).is_some_and(|c| c.invited)).await;
    tui.aller_sur(AUTRES, &ancien);
    tui.touche(KeyCode::Enter);
    tui.touche(KeyCode::Char('o'));
    tui.attendre("ancien canal ouvert", |a| ouvert(a, &ancien)).await;
    let entree = |e: &Value| {
        e["type"] == "m.room.member" && e["state_key"] == alice.as_str() && e["content"]["membership"] == "join"
    };
    chez_bob(&bob, &salon, "arrivée d'alice", entree).await;

    // Un mot rare, à chercher, dans un message qui mentionne alice.
    let mot = format!("girafe{}", random_hex(4).unwrap());
    let corps = format!("Alice, regarde la {mot}");
    let mut message = RoomMessageEventContent::text_plain(&corps);
    message.mentions = Some(Mentions::with_user_ids([alice.as_str().try_into().unwrap()]));
    salon.send(message).await.expect("message de bob");
    tui.attendre("message de bob", |a| affiche(a, &corps)).await;
    assert!(canal(&tui.appli, &ancien).unwrap().replaced_by.is_none());

    let demande = Remplacer::new(salon.room_id().to_owned(), RoomVersionId::V11);
    let nouveau = bob.send(demande).await.expect("canal remplacé").replacement_room.to_string();
    // Pas rejointe : l'ancien reste dans la liste, et dit où aller.
    tui.attendre("canal annoncé remplacé", |a| {
        canal(a, &ancien).is_some_and(|c| c.replaced_by.as_ref() == Some(&nouveau))
    })
    .await;
    assert!(canal(&tui.appli, &nouveau).is_none(), "déjà dans la nouvelle version : l'essai ne prouve rien");
    assert!(ouvert(&tui.appli, &ancien) && ecran(&tui.appli).contains("Ctrl+N : y aller"), "{}", ecran(&tui.appli));

    tui.ctrl('n');
    tui.attendre("nouvelle version ouverte", |a| ouvert(a, &nouveau)).await;
    tui.attendre("ancien canal hors de la liste", |a| canal(a, &ancien).is_none()).await;
    assert_eq!(tui.appli.avis, None);
    assert!(!ecran(&tui.appli).contains("Ctrl+N"), "{}", ecran(&tui.appli));
    let serveur = connecter(&variable("ALPAGA_ESSAI_UTILISATEUR_A")).await;
    let rejoints = serveur.send(joined_rooms::v3::Request::new()).await.expect("salons rejoints").joined_rooms;
    assert!(rejoints.iter().any(|id| id == salon.room_id()), "ancien canal quitté");

    // Par la recherche, puis par les mentions : l'ancien canal, sur son message.
    for par in ["recherche", "mentions"] {
        tui.touche(KeyCode::Esc);
        assert_eq!(tui.appli.zone, Zone::Liste);
        if par == "recherche" {
            // L'index suit les messages avec un peu de retard : chercher de nouveau.
            let limite = Instant::now() + PATIENCE;
            loop {
                tui.touche(KeyCode::Char('/'));
                tui.envoyer(&mot);
                tui.attendre("réponse", |a| a.recherche.as_ref().is_some_and(|r| r.en_cours.is_none())).await;
                if !tui.appli.recherche.as_ref().unwrap().resultats.is_empty() {
                    break;
                }
                assert!(Instant::now() < limite, "message de l'ancien canal introuvable");
                tui.touche(KeyCode::Esc);
                tokio::time::sleep(Duration::from_millis(500)).await;
            }
        } else {
            tui.touche(KeyCode::Char('m'));
            tui.attendre("mentions", |a| a.mentions.as_ref().is_some_and(|m| m.recue)).await;
            let liste = tui.appli.mentions.as_mut().unwrap();
            liste.choisi = liste.mentions.iter().position(|m| m.room_id == ancien).expect("mention de l'ancien canal");
        }
        assert!(!ecran(&tui.appli).contains("Canal inconnu"), "{}", ecran(&tui.appli));
        tui.touche(KeyCode::Enter);
        assert!(ouvert(&tui.appli, &ancien), "{par}");
        tui.attendre(par, |a| affiche(a, &corps)).await;
        assert!(ecran(&tui.appli).contains(&mot), "{par} : {}", ecran(&tui.appli));
        // Le curseur de la liste est sur la suite, et Ctrl+N y mène sans rien rejoindre.
        assert_eq!(tui.appli.canal.as_ref(), Some(&nouveau), "{par}");
        tui.ctrl('n');
        assert!(ouvert(&tui.appli, &nouveau), "{par}");
    }

    // Dans le nouveau canal seul (#1887), le message n'y est pas ; élargie, la recherche le trouve.
    tui.ctrl('s');
    tui.envoyer(&mot);
    let trouves = |a: &Appli| {
        a.recherche.as_ref().filter(|r| r.en_cours.is_none() && !r.erreur).map(|r| (r.partout, r.resultats.len()))
    };
    tui.attendre("réponse du canal", |a| trouves(a) == Some((false, 0))).await;
    tui.touche(KeyCode::Tab);
    tui.attendre("réponse de partout", |a| trouves(a).is_some_and(|(partout, n)| partout && n > 0)).await;
    tui.touche(KeyCode::Esc);
    assert!(ouvert(&tui.appli, &nouveau));
}

/// Répondre en citant (#1216), dans un canal chiffré puis dans un fil : bob voit
/// quel message est cité, et il est prévenu.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
#[ignore = "vrai Synapse : outils/synapse-essai.sh, job tui.yml"]
async fn reel_repondre_en_citant() {
    let mut tui = Tui::ouvrir(&variable("ALPAGA_ESSAI_UTILISATEUR_A")).await;
    let bob = connecter(&variable("ALPAGA_ESSAI_UTILISATEUR_B")).await;
    synchroniser(&bob).await;
    let salon = invitation_de_bob(&bob, &identifiant(&tui)).await;
    let id = salon.room_id().to_string();
    tui.attendre("invitation", |a| canal(a, &id).is_some_and(|c| c.invited)).await;
    tui.aller_sur(AUTRES, &id);
    tui.touche(KeyCode::Enter);
    tui.touche(KeyCode::Char('o'));
    tui.attendre("canal ouvert", |a| a.zone == Zone::Canal).await;
    tui.envoyer("Me voilà");
    chez_bob(&bob, &salon, "message", |e| e["content"]["body"] == "Me voilà").await;

    let question = "On se voit à 14 h ?";
    let cite = salon.send(RoomMessageEventContent::text_plain(question)).await.expect("question de bob");
    let cite = json!(cite.response.event_id);
    let finit_par =
        |fin: &'static str| move |e: &Value| e["content"]["body"].as_str().is_some_and(|b| b.ends_with(fin));
    tui.choisir(question).await;
    tui.touche(KeyCode::Char('a'));
    tui.envoyer("Oui, à 14 h");
    let (recu, alerte) = recu_par_bob(&bob, &salon, "réponse", finit_par("Oui, à 14 h")).await;
    let relation = &recu["content"]["m.relates_to"];
    assert_eq!(relation["m.in_reply_to"]["event_id"], cite, "{recu:#}");
    assert!(relation["rel_type"].is_null() && alerte, "{recu:#}");
    // La réponse s'affiche avec sa citation.
    let citee = |a: &Appli| {
        let vue = a.vue_active()?;
        vue.timeline.items.iter().find(|m| m.body.ends_with("Oui, à 14 h"))?.reply_to.clone()
    };
    tui.attendre("citation à l'écran", |a| citee(a).is_some_and(|c| c.excerpt.as_deref() == Some(question))).await;

    // Dans le fil de la question, la réponse y reste.
    tui.choisir(question).await;
    tui.touche(KeyCode::Enter);
    assert_eq!(tui.appli.zone, Zone::Fil);
    tui.choisir(question).await;
    tui.touche(KeyCode::Char('a'));
    tui.envoyer("Salle 3");
    let recu = chez_bob(&bob, &salon, "réponse dans le fil", finit_par("Salle 3")).await;
    let relation = &recu["content"]["m.relates_to"];
    assert_eq!((&relation["rel_type"], &relation["event_id"]), (&json!("m.thread"), &cite), "{recu:#}");
    assert_eq!(relation["m.in_reply_to"]["event_id"], cite, "{recu:#}");
    assert_ne!(relation["is_falling_back"], true, "une vraie citation : {recu:#}");
    assert_eq!(tui.appli.avis, None);
}

/// Transférer (#1404) d'un canal chiffré à un autre : bob y reçoit le même texte,
/// sans lien avec l'original, et il n'est pas prévenu de nouveau.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
#[ignore = "vrai Synapse : outils/synapse-essai.sh, job tui.yml"]
async fn reel_transferer() {
    let mut tui = Tui::ouvrir(&variable("ALPAGA_ESSAI_UTILISATEUR_A")).await;
    let bob = connecter(&variable("ALPAGA_ESSAI_UTILISATEUR_B")).await;
    synchroniser(&bob).await;
    let (depart, arrivee) =
        (invitation_de_bob(&bob, &identifiant(&tui)).await, invitation_de_bob(&bob, &identifiant(&tui)).await);
    // Le canal de départ en dernier : il reste ouvert.
    for salon in [&arrivee, &depart] {
        let id = salon.room_id().to_string();
        tui.attendre("invitation", |a| canal(a, &id).is_some_and(|c| c.invited)).await;
        tui.appli.zone = Zone::Liste;
        tui.aller_sur(AUTRES, &id);
        tui.touche(KeyCode::Enter);
        tui.touche(KeyCode::Char('o'));
        tui.attendre("canal ouvert", |a| a.zone == Zone::Canal && !canal(a, &id).is_some_and(|c| c.invited)).await;
    }
    // Bob apprend le nom de ses canaux, et qu'alice y est.
    synchroniser(&bob).await;
    let texte = nom("Réunion à 14 h");
    let contenu = RoomMessageEventContent::text_plain(texte.as_str())
        .add_mentions(Mentions::with_user_ids([bob.user_id().unwrap().to_owned()]));
    depart.send(contenu).await.expect("message de bob");

    let vers = arrivee.name().expect("nom du canal");
    tui.choisir(&texte).await;
    tui.touche(KeyCode::Char('t'));
    tui.taper(&vers);
    tui.touche(KeyCode::Enter);
    assert!(ecran(&tui.appli).contains(&format!("Il partira dans {vers}")), "{}", ecran(&tui.appli));
    tui.touche(KeyCode::Char('o'));
    let (recu, alerte) = recu_par_bob(&bob, &arrivee, "transfert", |e| e["content"]["body"] == texte).await;
    assert_eq!(recu["sender"], json!(identifiant(&tui)), "{recu:#}");
    assert!(recu["content"]["m.relates_to"].is_null() && recu["content"]["m.mentions"] == json!({}), "{recu:#}");
    assert!(!alerte, "bob est prévenu de nouveau : {recu:#}");
    tui.attendre("transfert dit", |a| a.info.as_deref() == Some(&format!("Message transféré dans {vers}."))).await;
    assert_eq!(tui.appli.avis, None);
}

/// Qui a lu (#1430) : bob figure sur le message qu'il a lu, puis sur le suivant.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
#[ignore = "vrai Synapse : outils/synapse-essai.sh, job tui.yml"]
async fn reel_qui_a_lu() {
    let mut tui = Tui::ouvrir(&variable("ALPAGA_ESSAI_UTILISATEUR_A")).await;
    let bob = connecter(&variable("ALPAGA_ESSAI_UTILISATEUR_B")).await;
    synchroniser(&bob).await;
    let salon = invitation_de_bob(&bob, &identifiant(&tui)).await;
    let id = salon.room_id().to_string();
    tui.attendre("invitation", |a| canal(a, &id).is_some_and(|c| c.invited)).await;
    tui.aller_sur(AUTRES, &id);
    tui.touche(KeyCode::Enter);
    tui.touche(KeyCode::Char('o'));
    tui.attendre("canal ouvert", |a| a.zone == Zone::Canal).await;

    let lecteurs = |a: &Appli, corps: &str| {
        let vue = a.vue_active()?;
        Some(vue.timeline.items.iter().find(|m| m.body == corps)?.readers_count)
    };
    let mut avant = None;
    for corps in ["Premier message", "Second message"] {
        tui.envoyer(corps);
        let recu = chez_bob(&bob, &salon, corps, |e| e["content"]["body"] == corps).await;
        assert_eq!(lecteurs(&tui.appli, corps).unwrap_or(0), 0, "{corps} : pas encore lu");
        let lu = recu["event_id"].as_str().unwrap().try_into().unwrap();
        salon.send_single_receipt(ReceiptType::Read, ReceiptThread::Main, lu).await.expect("accusé de bob");
        // Il a lu plus loin : son nom quitte le message d'avant.
        tui.attendre("lecture de bob", |a| {
            lecteurs(a, corps) == Some(1) && avant.is_none_or(|avant| lecteurs(a, avant) == Some(0))
        })
        .await;
        avant = Some(corps);
        assert_eq!(ecran(&tui.appli).matches("lu par ").count(), 1, "{}", ecran(&tui.appli));
    }
}

/// Les messages de bob après sa mention. Au-delà d'une centaine, le moteur ne la retrouverait
/// plus : il relit les cent dernières notifications.
const APRES: usize = 90;

/// Le canal est-il ouvert autour d'un message, plutôt que sur les derniers ?
fn autour(appli: &Appli) -> bool {
    appli.canal_ouvert.as_ref().is_some_and(|v| v.timeline.focus.is_some())
}

/// Bob mentionne alice dans un canal neuf, puis écrit `APRES` messages. Alice ouvre la TUI et
/// choisit la mention dans sa liste : le canal s'ouvre autour d'elle. Une session neuve à chaque
/// fois : une fois un canal ouvert, le moteur en remonte l'historique tout seul. La mention est
/// alors chargée, et le canal ne s'ouvre plus autour d'elle (#1280).
async fn ouvrir_autour_d_une_mention(alice: &Client, bob: &Client) -> (Tui, Room, String) {
    let id_alice = alice.user_id().unwrap().to_owned();
    let mut demande = NouveauSalon::new();
    demande.name = Some(nom("Ancien"));
    demande.invite = vec![id_alice.clone()];
    let salon = bob.create_room(demande).await.expect("canal de bob");
    alice.join_room_by_id(salon.room_id()).await.expect("alice entre");
    synchroniser(bob).await;
    let mention = nom("Alice, tu peux relire ?");
    let contenu =
        RoomMessageEventContent::text_plain(mention.as_str()).add_mentions(Mentions::with_user_ids([id_alice]));
    salon.send(contenu).await.expect("mention de bob");
    for i in 1..=APRES {
        salon.send(RoomMessageEventContent::text_plain(format!("suite {i}"))).await.expect("suite de bob");
    }

    let mut tui = Tui::ouvrir(&variable("ALPAGA_ESSAI_UTILISATEUR_A")).await;
    let id = salon.room_id().to_string();
    tui.attendre("canal de bob", |a| canal(a, &id).is_some_and(|c| !c.invited)).await;
    let place = |a: &Appli| a.mentions.as_ref()?.mentions.iter().position(|m| m.body == mention);
    tui.touche(KeyCode::Char('m'));
    tui.attendre("mention dans la liste", |a| place(a).is_some()).await;
    for _ in 0..place(&tui.appli).unwrap() {
        tui.touche(KeyCode::Down);
    }
    tui.touche(KeyCode::Enter);
    tui.attendre("mention choisie", |a| a.message_choisi().is_some_and(|m| m.body == mention)).await;
    assert!(autour(&tui.appli), "la mention était déjà chargée");
    assert!(ecran(&tui.appli).contains("Vous lisez d’anciens messages."), "{}", ecran(&tui.appli));
    (tui, salon, mention)
}

/// Une mention d'il y a longtemps (#1215) : le canal s'ouvre sur elle, PgSuiv
/// montre la suite, et un message envoyé de là ramène aux derniers. Alice
/// n'était pas connectée : elle n'a reçu que la fin de la conversation. Sans
/// chiffrement, sinon son appareil neuf ne lirait rien.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
#[ignore = "vrai Synapse : outils/synapse-essai.sh, job tui.yml"]
async fn reel_message_trouve() {
    let alice = connecter(&variable("ALPAGA_ESSAI_UTILISATEUR_A")).await;
    let bob = connecter(&variable("ALPAGA_ESSAI_UTILISATEUR_B")).await;
    let dernier = |a: &Appli| Some(a.canal_ouvert.as_ref()?.timeline.items.last()?.body.clone());

    let (mut tui, _, mention) = ouvrir_autour_d_une_mention(&alice, &bob).await;
    // Jusqu'au bout, une page par pression, sans trou à l'écran (#1236).
    let mut page = suites(&tui.appli);
    while page.last() != Some(&APRES) {
        let lu = *page.last().unwrap();
        tui.touche(KeyCode::PageDown);
        tui.attendre("page suivante", |a| suites(a).last().is_some_and(|n| *n > lu)).await;
        page = suites(&tui.appli);
        assert!(page[0] <= lu + 1, "sauté entre {lu} et {} :\n{}", page[0], ecran(&tui.appli));
    }
    assert_eq!(dernier(&tui.appli).as_deref(), Some(format!("suite {APRES}").as_str()));
    // Et retour, jusqu'à la mention.
    while !ecran(&tui.appli).contains(&mention) {
        let page = suites(&tui.appli);
        tui.touche(KeyCode::PageUp);
        let plus_haut = |a: &Appli| ecran(a).contains(&mention) || suites(a).first().is_some_and(|n| *n < page[0]);
        tui.attendre("page précédente", plus_haut).await;
        let suite = suites(&tui.appli);
        assert!(suite[suite.len() - 1] + 1 >= page[0], "sauté entre {suite:?} et {page:?}");
    }
    tui.ctrl('d');
    assert!(!autour(&tui.appli));
    tui.touche(KeyCode::Esc);
    assert_eq!(tui.appli.zone, Zone::Liste);
    drop(tui);

    // Un message envoyé de là : bob le reçoit, et le canal revient aux derniers.
    let (mut tui, salon, _) = ouvrir_autour_d_une_mention(&alice, &bob).await;
    let reponse = nom("Bien vu");
    tui.envoyer(&reponse);
    chez_bob(&bob, &salon, "réponse", |e| e["content"]["body"] == reponse).await;
    tui.attendre("réponse à l'écran", |a| dernier(a).as_deref() == Some(reponse.as_str())).await;
    assert!(!autour(&tui.appli));
}

/// Autour de la liste : une mention (#949), non lu, favori et basse priorité
/// (#942), notifications et mots-clés (#933), messages enregistrés et rappels
/// (#944), et le brouillon gardé (#940).
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
#[ignore = "vrai Synapse : outils/synapse-essai.sh, job tui.yml"]
async fn reel_liste_notifications_et_brouillon() {
    let mut tui = Tui::ouvrir(&variable("ALPAGA_ESSAI_UTILISATEUR_A")).await;
    let bob = connecter(&variable("ALPAGA_ESSAI_UTILISATEUR_B")).await;
    synchroniser(&bob).await;
    let alice = identifiant(&tui);
    let salon = invitation_de_bob(&bob, &alice).await;
    let id = salon.room_id().to_string();
    tui.attendre("invitation", |a| canal(a, &id).is_some_and(|c| c.invited)).await;
    tui.aller_sur(AUTRES, &id);
    tui.touche(KeyCode::Enter);
    tui.touche(KeyCode::Char('o'));
    tui.attendre("canal ouvert", |a| a.zone == Zone::Canal).await;
    tui.envoyer("Me voilà");
    chez_bob(&bob, &salon, "message", |e| e["content"]["body"] == "Me voilà").await;

    // Le brouillon : gardé dans la base du moteur, rendu au retour.
    tui.taper("à finir");
    tui.touche(KeyCode::Esc);
    assert_eq!(tui.appli.zone, Zone::Liste);
    let limite = Instant::now() + PATIENCE;
    while tui.service.clone().draft_load(id.clone(), None).await.unwrap().is_none_or(|b| b.text != "à finir") {
        assert!(Instant::now() < limite, "brouillon pas gardé");
        tokio::time::sleep(Duration::from_millis(200)).await;
    }
    tui.touche(KeyCode::Enter);
    assert_eq!(tui.appli.brouillon, "à finir");
    tui.ctrl('u');
    tui.touche(KeyCode::Esc);

    // Gardé pendant la frappe, puis effacé à l'envoi (#1821) : même si la seconde
    // écriture passe la première, rien ne revient. Et la fermeture les attend.
    let ecrire = |texte: &str| {
        let brouillon = Brouillon { room_id: id.clone(), texte: texte.into(), ..Default::default() };
        garder_brouillon(tui.service.clone(), brouillon)
    };
    let garde = async || tui.service.clone().draft_load(id.clone(), None).await.unwrap().map(|b| b.text);
    tokio::spawn(ecrire("pendant la frappe"));
    brouillons_ecrits().await;
    assert_eq!(garde().await.as_deref(), Some("pendant la frappe"));
    let (texte, efface) = (ecrire("en retard"), ecrire(""));
    efface.await;
    texte.await;
    assert_eq!(garde().await, None);

    // Une mention de bob : le terminal sonne, le titre la compte.
    let mention = RoomMessageEventContent::text_plain("Alice, tu peux relire ?")
        .add_mentions(Mentions::with_user_ids([alice.as_str().try_into().unwrap()]));
    salon.send(mention).await.expect("mention de bob");
    tui.attendre("mention comptée", |a| canal(a, &id).is_some_and(|c| c.mentions == 1)).await;
    assert!(tui.appli.titre().starts_with('('), "titre : {}", tui.appli.titre());
    let limite = Instant::now() + PATIENCE;
    while !tui.appli.sonner() {
        assert!(Instant::now() < limite, "la mention ne sonne pas");
        if let Ok(Some(Evenement { nom, json })) =
            tokio::time::timeout(Duration::from_millis(500), tui.recus.recv()).await
        {
            tui.appli.recevoir(&nom, &json);
        }
    }

    // « u » lit, puis marque non lu ; « + » et « - » rangent.
    tui.aller_sur(AUTRES, &id);
    tui.touche(KeyCode::Char('u'));
    tui.attendre("marqué lu", |a| canal(a, &id).is_some_and(|c| !c.unread && c.mentions == 0)).await;
    tui.touche(KeyCode::Char('u'));
    tui.attendre("marqué non lu", |a| canal(a, &id).is_some_and(|c| c.unread)).await;
    tui.touche(KeyCode::Char('+'));
    tui.attendre("favori", |a| canal(a, &id).is_some_and(|c| c.favourite)).await;
    tui.touche(KeyCode::Char('-'));
    tui.attendre("basse priorité", |a| canal(a, &id).is_some_and(|c| c.low_priority && !c.favourite)).await;
    tui.touche(KeyCode::Char('-'));
    tui.attendre("rangement retiré", |a| canal(a, &id).is_some_and(|c| !c.low_priority)).await;

    // La sourdine, puis un mot-clé du compte.
    tui.touche(KeyCode::Char('a'));
    for _ in 0..3 {
        tui.touche(KeyCode::Down);
    }
    tui.touche(KeyCode::Enter);
    tui.attendre("sourdine", |a| canal(a, &id).is_some_and(|c| c.notify == Some(NotifyMode::Mute))).await;
    let mot = nom("astreinte");
    tui.envoyer(&mot);
    let suivi = |appli: &Appli| appli.alertes.as_ref().and_then(|a| a.mots.clone()).is_some_and(|m| m.contains(&mot));
    tui.attendre("mot-clé ajouté", suivi).await;
    let place = tui.appli.alertes.as_ref().unwrap().mots.as_ref().unwrap().iter().position(|m| *m == mot).unwrap();
    tui.appli.alertes.as_mut().unwrap().choisi = 4 + place;
    tui.touche(KeyCode::Delete);
    tui.attendre("mot-clé retiré", |a| !suivi(a)).await;
    tui.touche(KeyCode::Esc);

    // Enregistrer un message, se le faire rappeler, puis les retrouver.
    tui.touche(KeyCode::Enter);
    tui.choisir("Alice, tu peux relire ?").await;
    tui.touche(KeyCode::Char('g'));
    tui.attendre("message enregistré", |a| a.info.as_deref().is_some_and(|i| i.starts_with("Message enregistré")))
        .await;
    tui.touche(KeyCode::Char('r'));
    tui.touche(KeyCode::Enter);
    tui.attendre("rappel posé", |a| a.info.as_deref().is_some_and(|i| i.starts_with("Rappel"))).await;
    tui.touche(KeyCode::Esc);
    tui.touche(KeyCode::Esc);
    tui.touche(KeyCode::Char('g'));
    let les_deux = |appli: &Appli| {
        appli.gardes.as_ref().is_some_and(|g| {
            let ici = |l: &[alpaga_tui::gardes::Garde]| {
                l.iter().any(|m| m.room_id == id && m.body == "Alice, tu peux relire ?")
            };
            ici(&g.rappels) && g.enregistres.as_deref().is_some_and(ici)
        })
    };
    tui.attendre("les deux dans la vue", les_deux).await;
    assert!(!tui.canal(&id).invited);
}

/// Parcourir une équipe et rejoindre un de ses canaux (#936), puis écrire à
/// quelqu'un depuis la liste des membres (#947, #934).
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
#[ignore = "vrai Synapse : outils/synapse-essai.sh, job tui.yml"]
async fn reel_rejoindre_un_canal_de_l_equipe() {
    let mut tui = Tui::ouvrir(&variable("ALPAGA_ESSAI_UTILISATEUR_A")).await;
    let bob = connecter(&variable("ALPAGA_ESSAI_UTILISATEUR_B")).await;
    synchroniser(&bob).await;

    // Une équipe (un espace) de bob, avec un canal ouvert et un sur invitation.
    let etat = |evenement: Value| Raw::new(&evenement).unwrap().cast_unchecked();
    let mut enfants = Vec::new();
    for (quoi, regle) in [("Ouvert", "public"), ("Privé", "invite")] {
        let mut demande = NouveauSalon::new();
        demande.name = Some(nom(quoi));
        demande.initial_state =
            vec![etat(json!({"type": "m.room.join_rules", "state_key": "", "content": {"join_rule": regle}}))];
        enfants.push(bob.create_room(demande).await.expect("canal de l'équipe"));
    }
    let mut demande = NouveauSalon::new();
    demande.name = Some(nom("Équipe"));
    demande.invite = vec![identifiant(&tui).as_str().try_into().unwrap()];
    demande.creation_content = Some(Raw::new(&json!({"type": "m.space"})).unwrap().cast_unchecked());
    demande.initial_state = enfants
        .iter()
        .map(|c| etat(json!({"type": "m.space.child", "state_key": c.room_id(), "content": {"via": ["localhost"]}})))
        .collect();
    let equipe = bob.create_room(demande).await.expect("équipe de bob");
    let (equipe, ouvert) = (equipe.room_id().to_string(), enfants[0].room_id().to_string());

    // Refuser une première équipe (#1080), prendre la seconde : la liste y passe.
    let mut autre = NouveauSalon::new();
    autre.name = Some(nom("Refusée"));
    autre.invite = vec![identifiant(&tui).as_str().try_into().unwrap()];
    autre.creation_content = Some(Raw::new(&json!({"type": "m.space"})).unwrap().cast_unchecked());
    let refusee = bob.create_room(autre).await.expect("autre équipe de bob").room_id().to_string();
    for (id, reponse) in [(&refusee, 'r'), (&equipe, 'o')] {
        tui.attendre("invitation à une équipe", |a| canal(a, id).is_some_and(|c| c.invited && c.est_une_equipe()))
            .await;
        tui.appli.canal = Some(id.clone());
        tui.touche(KeyCode::Enter);
        assert!(tui.appli.invitation.as_ref().is_some_and(|i| i.equipe.is_some()), "Entrée propose l'invitation");
        tui.touche(KeyCode::Char(reponse));
        tui.attendre("invitation traitée", |a| canal(a, id).is_none()).await;
    }
    tui.attendre("équipe affichée", |a| a.equipe.as_deref() == Some(equipe.as_str())).await;
    assert!(tui.appli.salons.teams.iter().all(|e| e.id != refusee));

    tui.touche(KeyCode::Char('p'));
    // Le serveur ne montre pas à alice le canal sur invitation : elle ne peut pas y entrer.
    let montres = |a: &Appli| -> Vec<String> {
        let canaux = a.parcours.as_ref().and_then(|p| p.canaux.as_ref());
        canaux.into_iter().flatten().map(|c| c.id.clone()).collect()
    };
    tui.attendre("canaux de l'équipe", |a| !montres(a).is_empty()).await;
    assert_eq!(montres(&tui.appli), [ouvert.as_str()]);
    tui.taper("ouvert");
    tui.touche(KeyCode::Enter);
    let est_ouvert = |a: &Appli| a.zone == Zone::Canal && a.canal_ouvert.as_ref().is_some_and(|v| v.room_id == ouvert);
    tui.attendre("canal rejoint et ouvert", est_ouvert).await;
    tui.envoyer("Bonjour l’équipe");
    chez_bob(&bob, &enfants[0], "message dans le canal rejoint", |e| e["content"]["body"] == "Bonjour l’équipe").await;

    // Écrire à bob depuis les membres : la conversation se crée au premier message.
    tui.ctrl('l');
    tui.attendre("membres", |a| a.membres.as_ref().is_some_and(|m| m.visibles().len() == 2)).await;
    tui.taper(&variable("ALPAGA_ESSAI_UTILISATEUR_B"));
    tui.touche(KeyCode::Enter);
    let demande = |a: &Appli| a.direct.as_ref().is_some_and(|d| d.a.is_some());
    tui.attendre("conversation cherchée", |a| demande(a) || (a.direct.is_none() && a.zone == Zone::Canal)).await;
    if demande(&tui.appli) {
        tui.envoyer("Bonjour bob");
        tui.attendre("conversation créée et ouverte", |a| a.direct.is_none() && a.zone == Zone::Canal).await;
    } else {
        tui.envoyer("Bonjour bob");
    }
    let direct = tui.appli.canal_ouvert.as_ref().unwrap().room_id.clone();
    assert_ne!(direct, ouvert);
    let direct = RoomId::parse(&direct).unwrap();
    let limite = Instant::now() + PATIENCE;
    let salon = loop {
        synchroniser(&bob).await;
        if let Some(salon) = bob.get_room(&direct) {
            break salon;
        }
        assert!(Instant::now() < limite, "bob n'est pas invité");
    };
    if salon.state() == RoomState::Invited {
        salon.join().await.expect("bob entre dans la conversation");
    }
    tui.attendre("conversation directe dans la liste", |a| canal(a, direct.as_str()).is_some_and(Canal::direct)).await;
}

/// Épingler un message (#1602), dans un canal chiffré d'alice : bob le voit
/// épinglé ; elle le retrouve dans la liste, y va, puis le retire.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
#[ignore = "vrai Synapse : outils/synapse-essai.sh, job tui.yml"]
async fn reel_epingler() {
    let mut tui = Tui::ouvrir(&variable("ALPAGA_ESSAI_UTILISATEUR_A")).await;
    let bob = connecter(&variable("ALPAGA_ESSAI_UTILISATEUR_B")).await;
    synchroniser(&bob).await;
    let mut demande = NouveauSalon::new();
    demande.name = Some(nom("Épingles"));
    demande.invite = vec![bob.user_id().unwrap().to_owned()];
    let chiffrement =
        json!({"type": "m.room.encryption", "state_key": "", "content": {"algorithm": "m.megolm.v1.aes-sha2"}});
    demande.initial_state = vec![Raw::new(&chiffrement).unwrap().cast_unchecked()];
    let alice = connecter(&variable("ALPAGA_ESSAI_UTILISATEUR_A")).await;
    let salon = alice.create_room(demande).await.expect("canal d'alice").room_id().to_owned();
    let id = salon.to_string();
    let salon = bob.join_room_by_id(&salon).await.expect("bob entre");

    tui.attendre("canal d'alice", |a| canal(a, &id).is_some_and(|c| !c.invited)).await;
    tui.aller_sur(AUTRES, &id);
    tui.touche(KeyCode::Enter);
    tui.envoyer("Ordre du jour");
    let ordre = chez_bob(&bob, &salon, "message", |e| e["content"]["body"] == "Ordre du jour").await;
    // Le second est de bob : quand il arrive, la synchronisation a déjà rapporté le
    // premier. Jusque-là, le SDK peut l'afficher un instant sous un autre envoi d'alice.
    salon.send(RoomMessageEventContent::text_plain("Autre chose")).await.expect("message de bob");
    tui.choisir("Autre chose").await;
    tui.choisir("Ordre du jour").await;
    tui.attendre("droit d'épingler", |a| ecran(a).contains("p : épingler")).await;
    tui.touche(KeyCode::Char('p'));
    tui.attendre("épinglé", |a| a.info.as_deref() == Some("Message épinglé.")).await;
    tui.attendre("compte dans le titre", |a| ecran(a).contains("· 1 épinglé")).await;

    let etat = |voulu: usize| {
        move |e: &Value| {
            e["type"] == "m.room.pinned_events" && e["content"]["pinned"].as_array().is_some_and(|l| l.len() == voulu)
        }
    };
    let epingles = chez_bob(&bob, &salon, "épinglé", etat(1)).await;
    assert_eq!(epingles["content"]["pinned"][0], ordre["event_id"]);

    // La liste, puis le message ; la conversation repart de son dernier message.
    tui.touche(KeyCode::Esc);
    tui.ctrl('e');
    tui.attendre("dans la liste", |a| {
        let vu = ecran(a);
        vu.contains("1 message épinglé.") && vu.contains("Ordre du jour") && !vu.contains("Autre chose")
    })
    .await;
    tui.touche(KeyCode::Enter);
    assert_eq!(tui.appli.message_choisi().map(|m| m.body.as_str()), Some("Ordre du jour"));

    // Retiré depuis la liste ; il reste dans le canal.
    tui.ctrl('e');
    tui.touche(KeyCode::Char('p'));
    tui.attendre("liste vide", |a| ecran(a).contains("Aucun message épinglé")).await;
    chez_bob(&bob, &salon, "retiré", etat(0)).await;
    tui.touche(KeyCode::Esc);
    tui.attendre("toujours là", |a| ecran(a).contains("Ordre du jour") && !ecran(a).contains("· 1 épinglé")).await;
}

/// Inviter quelqu'un (#1625) dans un canal d'alice : bob, connu par un autre
/// canal, est proposé sans rien demander à l'annuaire ; david se trouve par son
/// identifiant. Les deux reçoivent l'invitation.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
#[ignore = "vrai Synapse : outils/synapse-essai.sh, job tui.yml"]
async fn reel_inviter() {
    let mut tui = Tui::ouvrir(&variable("ALPAGA_ESSAI_UTILISATEUR_A")).await;
    let bob = connecter(&variable("ALPAGA_ESSAI_UTILISATEUR_B")).await;
    let david = connecter(&variable("ALPAGA_ESSAI_UTILISATEUR_D")).await;
    let (id_de_bob, id_de_david) = (bob.user_id().unwrap().to_owned(), david.user_id().unwrap().to_owned());
    synchroniser(&bob).await;
    let alice = connecter(&variable("ALPAGA_ESSAI_UTILISATEUR_A")).await;
    let mut demande = NouveauSalon::new();
    demande.name = Some(nom("Connu"));
    demande.invite = vec![id_de_bob.clone()];
    let connu = alice.create_room(demande).await.expect("canal partagé").room_id().to_owned();
    let salon_connu = bob.join_room_by_id(&connu).await.expect("bob entre");
    let mut demande = NouveauSalon::new();
    demande.name = Some(nom("Cible"));
    let cible = alice.create_room(demande).await.expect("canal d'alice").room_id().to_owned();

    // Un message de bob, lu par alice : la base locale le connaît.
    salon_connu.send(RoomMessageEventContent::text_plain("Bonjour alice")).await.expect("message de bob");
    let (connu, id) = (connu.to_string(), cible.to_string());
    let ouvert = |a: &Appli, id: &str| canal(a, id).is_some_and(|c| !c.invited);
    tui.attendre("les deux canaux", |a| ouvert(a, &connu) && ouvert(a, &id)).await;
    tui.aller_sur(AUTRES, &connu);
    tui.touche(KeyCode::Enter);
    tui.attendre("message de bob", |a| ecran(a).contains("Bonjour alice")).await;
    tui.touche(KeyCode::Esc);

    tui.aller_sur(AUTRES, &id);
    tui.touche(KeyCode::Char('i'));
    tui.taper(id_de_bob.as_str());
    let choisi = |a: &Appli, qui: &str| ecran(a).lines().any(|l| l.contains("› ") && l.contains(&format!("  {qui}")));
    tui.attendre("bob connu", |a| {
        let vu = ecran(a);
        vu.contains("Personnes que vous connaissez") && !vu.contains("Annuaire Tchap") && choisi(a, id_de_bob.as_str())
    })
    .await;
    // Les droits du canal arrivent à part : Entrée ne demande rien avant.
    let demande = |a: &Appli| ecran(a).contains("Inviter cette personne ?");
    let limite = Instant::now() + PATIENCE;
    while !demande(&tui.appli) {
        assert!(Instant::now() < limite, "droits jamais lus : {}", ecran(&tui.appli));
        tui.touche(KeyCode::Enter);
        tokio::time::sleep(Duration::from_millis(100)).await;
        while let Ok(Evenement { nom, json }) = tui.recus.try_recv() {
            if let Some(action) = tui.appli.recevoir(&nom, &json) {
                executer(&tui.service, &tui.retour, action);
            }
        }
    }
    tui.touche(KeyCode::Char('o'));
    let envoyee = |a: &Appli| a.info.as_deref().is_some_and(|i| i.starts_with("Invitation envoyée à "));
    tui.attendre("invitation de bob", envoyee).await;

    // David, par l'annuaire.
    for _ in 0..id_de_bob.as_str().chars().count() {
        tui.touche(KeyCode::Backspace);
    }
    tui.taper(id_de_david.as_str());
    tui.touche(KeyCode::Tab);
    tui.attendre("david trouvé", |a| choisi(a, id_de_david.as_str())).await;
    tui.touche(KeyCode::Enter);
    assert!(demande(&tui.appli), "{}", ecran(&tui.appli));
    tui.touche(KeyCode::Char('o'));
    tui.attendre("invitation de david", envoyee).await;

    for client in [&bob, &david] {
        let limite = Instant::now() + PATIENCE;
        while client.get_room(&cible).is_none_or(|r| r.state() != RoomState::Invited) {
            assert!(Instant::now() < limite, "invitation jamais reçue");
            synchroniser(client).await;
        }
    }
    // Bob est maintenant parmi les invités du canal.
    tui.touche(KeyCode::Esc);
    tui.touche(KeyCode::Char('l'));
    tui.attendre("bob invité", |a| ecran(a).contains("invitation en attente")).await;
}

/// Cinq messages écrits sans attendre (#1627), dès l'entrée dans un canal
/// chiffré, puis une réponse citée et sa suite : bob les reçoit dans l'ordre.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
#[ignore = "vrai Synapse : outils/synapse-essai.sh, job tui.yml"]
async fn reel_ordre_des_messages() {
    let mut tui = Tui::ouvrir(&variable("ALPAGA_ESSAI_UTILISATEUR_A")).await;
    let bob = connecter(&variable("ALPAGA_ESSAI_UTILISATEUR_B")).await;
    synchroniser(&bob).await;
    let mut demande = NouveauSalon::new();
    demande.name = Some(nom("Ordre"));
    demande.invite = vec![bob.user_id().unwrap().to_owned()];
    let chiffrement =
        json!({"type": "m.room.encryption", "state_key": "", "content": {"algorithm": "m.megolm.v1.aes-sha2"}});
    demande.initial_state = vec![Raw::new(&chiffrement).unwrap().cast_unchecked()];
    let alice = connecter(&variable("ALPAGA_ESSAI_UTILISATEUR_A")).await;
    let salon = alice.create_room(demande).await.expect("canal d'alice").room_id().to_owned();
    let id = salon.to_string();
    let salon = bob.join_room_by_id(&salon).await.expect("bob entre");

    tui.attendre("canal d'alice", |a| canal(a, &id).is_some_and(|c| !c.invited)).await;
    tui.aller_sur(AUTRES, &id);
    tui.touche(KeyCode::Enter);
    for n in 1..=5 {
        // Le troisième est une action : elle prend la même file.
        tui.envoyer(&format!("{}suite {n}", if n == 3 { "/me " } else { "" }));
    }
    tui.choisir("suite 5").await;
    // Le message cité se lit avant l'envoi : la suite ne le double pas.
    tui.touche(KeyCode::Char('a'));
    tui.envoyer("suite 6");
    tui.envoyer("suite 7");

    chez_bob(&bob, &salon, "dernier message", |e| e["content"]["body"] == "suite 7").await;
    let mut options = MessagesOptions::backward();
    options.limit = 50_u32.into();
    let recus = salon.messages(options).await.expect("messages lus par bob").chunk;
    let corps = |e: &Value| e["content"]["body"].as_str().filter(|b| b.starts_with("suite ")).map(str::to_owned);
    let mut ordre: Vec<String> =
        recus.iter().filter_map(|e| corps(&serde_json::from_str(e.raw().json().get()).ok()?)).collect();
    ordre.reverse();
    assert_eq!(ordre, (1..=7).map(|n| format!("suite {n}")).collect::<Vec<_>>());
}

/// Créer un canal dans une équipe dont alice est administratrice (#1808) : il s'y
/// range, s'ouvre, et le serveur a bien reçu les choix de la fenêtre.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
#[ignore = "vrai Synapse : outils/synapse-essai.sh, job tui.yml"]
async fn reel_creer_un_canal() {
    let mut tui = Tui::ouvrir(&variable("ALPAGA_ESSAI_UTILISATEUR_A")).await;
    let alice = connecter(&variable("ALPAGA_ESSAI_UTILISATEUR_A")).await;
    let mut demande = NouveauSalon::new();
    demande.name = Some(nom("Atelier"));
    demande.creation_content = Some(Raw::new(&json!({"type": "m.space"})).unwrap().cast_unchecked());
    let equipe = alice.create_room(demande).await.expect("équipe d'alice").room_id().to_string();
    tui.attendre("équipe d'alice", |a| {
        a.salons.teams.iter().any(|e| e.id == equipe && e.can_add_channels == Some(true))
    })
    .await;

    tui.appli.equipe = Some(equipe.clone());
    tui.touche(KeyCode::Char('N'));
    let titre = nom("Créé");
    tui.taper(&titre);
    tui.touche(KeyCode::Enter);
    tui.taper("Le suivi");
    // L'accès et les externes gardent leur premier choix : toute l'équipe, sans externes.
    for _ in 0..3 {
        tui.touche(KeyCode::Down);
    }
    tui.touche(KeyCode::Enter);
    tui.attendre("canal créé et ouvert", |a| {
        a.zone == Zone::Canal || a.nouveau_canal.as_ref().is_some_and(|n| n.erreur.is_some())
    })
    .await;
    assert_eq!(tui.appli.nouveau_canal, None, "refusé");
    assert_eq!(tui.appli.equipe.as_deref(), Some(equipe.as_str()));
    let id = tui.appli.canal_ouvert.as_ref().unwrap().room_id.clone();
    assert!(tui.canal(&id).team_ids.contains(&equipe));

    synchroniser(&alice).await;
    let salon = alice.get_room(&RoomId::parse(&id).unwrap()).expect("canal chez le serveur");
    assert_eq!((salon.name(), salon.topic().as_deref()), (Some(titre), Some("Le suivi")));
    assert!(salon.latest_encryption_state().await.unwrap().is_encrypted());
    assert!(matches!(salon.join_rule(), Some(JoinRule::Restricted(_))), "{:?}", salon.join_rule());
    tui.envoyer("Premier message");
    tui.attendre("message envoyé", |a| ecran(a).contains("Premier message")).await;
}
