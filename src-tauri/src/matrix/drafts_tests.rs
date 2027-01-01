//! Brouillons des zones de saisie (#317) : un par canal et par fil, gardés dans
//! la base du compte, chiffrés, effacés quand le texte est vide. Sur le banc
//! d'essai de `session_tests`, avec le salon de `messages_tests`.

use crate::matrix::session_tests::mock_server;
use std::{fs, path::Path};

use crate::model::Person;

use super::{
    drafts::{DIRECT_KEY, DirectDraft, Draft},
    messages_tests::{ROOM, session_with_room},
    saved::failure,
};

/// Racine d'un fil du salon : le SDK range son brouillon à part de celui du canal.
const THREAD: &str = "$racine-du-fil";

fn draft(text: &str, html: Option<&str>) -> Draft {
    Draft { text: text.to_owned(), html: html.map(str::to_owned) }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn un_brouillon_par_canal_et_par_fil() {
    let server = mock_server().await;
    let bench = session_with_room(&server).await;
    let service = &bench.service;
    let load = |root: Option<&str>| service.clone().draft_load(ROOM.to_owned(), root.map(str::to_owned));
    let save = |root: Option<&str>, kept: Option<Draft>| {
        service.clone().draft_save(ROOM.to_owned(), root.map(str::to_owned), kept)
    };
    assert_eq!(load(None).await.unwrap(), None, "aucun brouillon au départ");

    // Le texte, et le HTML qui garde les mentions choisies.
    let channel = draft(
        "Bonjour @Autre Membre",
        Some(r#"Bonjour <a href="https://matrix.to/#/@autre:localhost">@Autre Membre</a>"#),
    );
    let thread = draft("Réponse dans le fil", None);
    save(None, Some(channel.clone())).await.unwrap();
    save(Some(THREAD), Some(thread.clone())).await.unwrap();
    assert_eq!(load(None).await.unwrap(), Some(channel));
    assert_eq!(load(Some(THREAD)).await.unwrap(), Some(thread.clone()));

    // Un texte vide (message envoyé) efface le brouillon ; celui du fil reste.
    save(None, Some(draft("  \n", None))).await.unwrap();
    assert_eq!(load(None).await.unwrap(), None);
    assert_eq!(load(Some(THREAD)).await.unwrap(), Some(thread));
    save(Some(THREAD), None).await.unwrap();
    assert_eq!(load(Some(THREAD)).await.unwrap(), None);

    // Un salon inconnu, ou une racine de fil qui n'en est pas une : refusés.
    let unknown = service.clone().draft_load("!inconnu:localhost".to_owned(), None).await;
    assert!(unknown.unwrap_err().to_string().contains("salon introuvable"));
    assert!(load(Some("pas-un-evenement")).await.is_err());
}

fn person(user_id: Option<&str>) -> Person {
    Person {
        user_id: user_id.map(str::to_owned),
        name: "Léa Exemple".to_owned(),
        avatar: None,
        email: None,
        external: false,
    }
}

/// Conversation directe pas encore créée (#1655) : pas de salon, le brouillon est gardé
/// avec la personne.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn un_premier_message_se_garde_avec_la_personne() {
    let server = mock_server().await;
    let bench = session_with_room(&server).await;
    let service = &bench.service;
    let (lea, paul) = (person(Some("@lea:localhost")), person(Some("@paul:localhost")));
    let kept = |person: &Person, text: &str| DirectDraft { person: person.clone(), text: text.to_owned() };
    let save = |person: &Person, text: Option<&str>| {
        service.clone().direct_draft_save(person.clone(), text.map(str::to_owned))
    };
    assert_eq!(service.clone().direct_drafts().await.unwrap(), []);

    // Un par personne : le dernier texte remplace le précédent.
    save(&lea, Some("Bonj")).await.unwrap();
    save(&paul, Some("Salut")).await.unwrap();
    save(&lea, Some("Bonjour")).await.unwrap();
    assert_eq!(service.clone().direct_drafts().await.unwrap(), [kept(&paul, "Salut"), kept(&lea, "Bonjour")]);

    // Envoyé, ou vidé : effacé.
    save(&paul, None).await.unwrap();
    save(&lea, Some(" \n")).await.unwrap();
    assert_eq!(service.clone().direct_drafts().await.unwrap(), []);

    // Une liste illisible n'empêche pas de garder la suite.
    let client = service.client().await.unwrap();
    client.state_store().set_custom_value_no_read(DIRECT_KEY, b"illisible".to_vec()).await.unwrap();
    assert!(service.clone().direct_drafts().await.is_err());
    save(&lea, Some("De nouveau")).await.unwrap();
    assert_eq!(service.clone().direct_drafts().await.unwrap(), [kept(&lea, "De nouveau")]);

    // La base ne répond pas à la lecture : l'écriture échoue, sans effacer celui des autres.
    let failure = failure::on_read(service, DIRECT_KEY);
    assert!(save(&paul, Some("Salut")).await.is_err());
    drop(failure);
    assert_eq!(service.clone().direct_drafts().await.unwrap(), [kept(&lea, "De nouveau")]);

    // Une adresse sans compte, ou un identifiant qui n'en est pas un : refusés.
    assert!(save(&person(None), Some("Bonjour")).await.is_err());
    assert!(save(&person(Some("lea")), Some("Bonjour")).await.is_err());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn le_brouillon_est_chiffre_dans_la_base() {
    let server = mock_server().await;
    let bench = session_with_room(&server).await;
    let text = "Brouillon confidentiel du ticket 317";
    bench.service.clone().draft_save(ROOM.to_owned(), None, Some(draft(text, None))).await.unwrap();
    assert_eq!(bench.service.clone().draft_load(ROOM.to_owned(), None).await.unwrap(), Some(draft(text, None)));
    // Celui d'une conversation pas encore créée (#1655), que la base ne chiffre pas d'elle-même.
    bench.service.clone().direct_draft_save(person(Some("@lea:localhost")), Some(text.to_owned())).await.unwrap();

    // Aucun fichier de la base, journal et index de recherche compris, ne
    // contient le texte en clair. L'index (#677) écrit et retire des fichiers
    // temporaires à tout moment, SQLite ses journaux : un fichier disparu
    // entre la liste et sa lecture n'avait plus rien à montrer (#722). Les
    // bases SQLite elles-mêmes doivent avoir été lues.
    let store_dir = bench.service.active.lock().await.as_ref().unwrap().store_dir.clone();
    let files = files_in(&store_dir);
    assert!(!files.is_empty(), "base vide : {store_dir:?}");
    let mut sqlite_read = 0;
    for file in files {
        let bytes = match fs::read(&file) {
            Ok(bytes) => bytes,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => continue,
            Err(e) => panic!("{file:?} illisible : {e}"),
        };
        if is_sqlite(&file) {
            sqlite_read += 1;
        }
        assert!(!bytes.windows(text.len()).any(|part| part == text.as_bytes()), "texte en clair dans {file:?}");
    }
    assert!(sqlite_read > 0, "aucune base SQLite lue dans {store_dir:?}");
}

/// Une base SQLite du SDK (`matrix-sdk-state.sqlite3`…), sans ses journaux.
fn is_sqlite(path: &Path) -> bool {
    path.file_name().and_then(|name| name.to_str()).is_some_and(|name| name.ends_with(".sqlite3"))
}

/// Fichiers du dossier, sous-dossiers compris. Un sous-dossier ou une entrée
/// disparus pendant la lecture (fichiers temporaires de l'index) sont passés.
pub(super) fn files_in(dir: &Path) -> Vec<std::path::PathBuf> {
    let mut found = Vec::new();
    let entries = match fs::read_dir(dir) {
        Ok(entries) => entries,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return found,
        Err(e) => panic!("{dir:?} illisible : {e}"),
    };
    for entry in entries {
        let Ok(entry) = entry else { continue };
        let path = entry.path();
        if path.is_dir() {
            found.extend(files_in(&path));
        } else {
            found.push(path);
        }
    }
    found
}
