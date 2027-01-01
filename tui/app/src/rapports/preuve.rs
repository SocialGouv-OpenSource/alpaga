//! La preuve qu'une panique de la TUI n'envoie aucune donnée personnelle (#1699), pendant
//! de `src-tauri/src/rapports/preuve_tests.rs`. Écrite par une autre personne que l'auteur
//! du réglage.
//!
//! **Le témoin** est un processus à part. Il plante avec des valeurs inventées et
//! reconnaissables ([`MARQUES`]) ; un second, le lancement suivant, envoie ce qui attend. Un
//! faux serveur garde chaque octet, et l'événement reçu est comparé en entier.
//!
//! **L'adresse** est celle de la compilation, comme dans le binaire livré. Sans elle, l'essai
//! vérifie que rien ne s'écrit ; avec elle, que rien de personnel ne part :
//! `ALPAGA_RAPPORTS_ADRESSE=http://clepublique@127.0.0.1:14317/7 cargo test -p alpaga-tui preuve`.
//! `outils/verifier.sh tui` lance les deux.

use std::{
    fs,
    io::{Read, Write},
    net::{Ipv4Addr, SocketAddrV4, TcpListener, TcpStream},
    path::{Path, PathBuf},
    process::{Command, Output},
    sync::{Arc, Mutex},
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

use serde_json::{Value, json};
use url::{Host, Url};

/// Ce qui trahirait une donnée : chaque valeur inventée ici contient l'un de ces mots.
const MARQUES: [&str; 3] = ["camille", "temoin", "exemple.fr"];
/// Nom, adresse, identifiants, texte, chemin et jeton, comme un message de panique en a.
const SECRET: &str = "Camille Temoin <camille.temoin@exemple.fr> @camille.temoin:exemple.fr !salon-temoin:exemple.fr \
    « texte du message temoin » /Users/camille/note-temoin.odt https://exemple.fr/?jeton=jeton-temoin";
const ROLE: &str = "ALPAGA_TUI_PREUVE_ROLE";
const DOSSIER: &str = "ALPAGA_TUI_PREUVE_DOSSIER";
/// Le moteur attend 10 s après le lancement pour envoyer.
const APRES_LE_DEPART: Duration = Duration::from_secs(13);

/// Le processus que lance l'essai suivant : seul, il ne fait rien.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn processus_temoin() {
    let (Ok(role), Some(dossier)) = (std::env::var(ROLE), std::env::var_os(DOSSIER)) else { return };
    // Dans l'ordre de `main.rs`.
    alpaga_moteur::rapports::start(dossier.as_ref());
    super::rendre_la_fenetre_en_cas_de_panique();
    if role == "plante" {
        let fil = std::thread::Builder::new().name("fil-temoin".into());
        assert!(fil.spawn(|| panic!("{SECRET}")).unwrap().join().is_err());
        // Celle-ci, c'est une bibliothèque qui en écrit le message : elle y cite le texte reçu.
        let lire = async { serde_json::from_value::<u8>(json!(SECRET)).unwrap() };
        assert!(tokio::spawn(lire).await.is_err());
        // Comme le binaire livré (`panic = "abort"`).
        std::process::abort();
    }
    let debut = Instant::now();
    while debut.elapsed() < APRES_LE_DEPART || !en_attente(dossier.as_ref()).is_empty() {
        assert!(debut.elapsed() < Duration::from_secs(60), "des rapports attendent encore");
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
}

fn en_attente(donnees: &Path) -> Vec<PathBuf> {
    let fichiers = fs::read_dir(donnees.join("rapports")).into_iter().flatten().flatten().map(|f| f.path());
    fichiers.filter(|f| f.extension().is_some_and(|e| e == "json")).collect()
}

/// Le dossier d'un essai, effacé à la fin. Il porte un nom de personne, comme un vrai.
struct Poste(PathBuf);

impl Poste {
    fn nouveau(nom: &str, choix: Option<&str>) -> Self {
        let poste = Self(std::env::temp_dir().join(format!("alpaga-tui-preuve-{}-{nom}", std::process::id())));
        let _ = fs::remove_dir_all(&poste.0);
        fs::create_dir_all(poste.donnees()).unwrap();
        if let Some(choix) = choix {
            fs::write(poste.donnees().join("rapports-choix.txt"), choix).unwrap();
        }
        poste
    }

    fn donnees(&self) -> PathBuf {
        self.0.join("Camille Témoin").join("donnees-temoin")
    }

    fn temoin(&self, role: &str) -> Output {
        let mut commande = Command::new(std::env::current_exe().unwrap());
        commande.args(["--exact", "rapports::preuve::processus_temoin", "--nocapture"]);
        commande.env(ROLE, role).env(DOSSIER, self.donnees());
        for nom in ["USER", "LOGNAME", "USERNAME", "HOSTNAME", "COMPUTERNAME"] {
            commande.env(nom, "camille-temoin");
        }
        commande.output().unwrap()
    }

    /// Plante, avec les deux messages.
    fn planter(&self) {
        let plante = self.temoin("plante");
        let dit = String::from_utf8_lossy(&plante.stderr);
        assert!(!plante.status.success());
        // Les deux messages portaient bien les marques.
        assert_eq!(dit.matches(SECRET).count(), 2, "{dit}");
    }

    fn planter_puis_relancer(&self) {
        self.planter();
        let relance = self.temoin("relance");
        assert!(relance.status.success(), "{}", String::from_utf8_lossy(&relance.stderr));
    }

    /// Ce que le dossier des rapports contient.
    fn rapports(&self) -> Vec<(PathBuf, String)> {
        let fichiers = fs::read_dir(self.donnees().join("rapports")).into_iter().flatten().flatten();
        fichiers.map(|f| (f.path(), fs::read_to_string(f.path()).unwrap())).collect()
    }
}

impl Drop for Poste {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// L'adresse de la compilation, si elle en a une. Jamais un vrai serveur : cet essai y
/// enverrait de faux rapports.
fn adresse() -> Option<SocketAddrV4> {
    let adresse = Url::parse(option_env!("ALPAGA_RAPPORTS_ADRESSE").filter(|a| !a.is_empty())?).unwrap();
    assert_eq!(adresse.host(), Some(Host::Ipv4(Ipv4Addr::LOCALHOST)), "une adresse de ce poste");
    assert_eq!((adresse.username(), adresse.path()), ("clepublique", "/7"));
    Some(SocketAddrV4::new(Ipv4Addr::LOCALHOST, adresse.port().expect("un port")))
}

type Recues = Arc<Mutex<Vec<Vec<u8>>>>;

/// Un faux serveur, qui garde chaque connexion, même muette, avec tous ses octets.
fn ecouter(ou: SocketAddrV4) -> Recues {
    let serveur = TcpListener::bind(ou).unwrap();
    let recues = Recues::default();
    let gardees = recues.clone();
    std::thread::spawn(move || {
        for connexion in serveur.incoming() {
            let mut connexion = connexion.unwrap();
            let octets = requete(&mut connexion);
            gardees.lock().unwrap().push(octets);
            let _ = connexion.write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 0\r\nConnection: close\r\n\r\n");
        }
    });
    recues
}

/// Une requête entière : jusqu'à la longueur annoncée, ou la fin de la connexion.
fn requete(connexion: &mut TcpStream) -> Vec<u8> {
    let (mut octets, mut morceau) = (Vec::new(), [0; 4096]);
    loop {
        let lus = connexion.read(&mut morceau).unwrap_or(0);
        octets.extend_from_slice(&morceau[..lus]);
        let texte = String::from_utf8_lossy(&octets).to_lowercase();
        let complete = texte.split_once("\r\n\r\n").is_some_and(|(tete, corps)| {
            let longueur = tete.lines().find_map(|ligne| ligne.strip_prefix("content-length: ")?.parse().ok());
            corps.len() >= longueur.unwrap_or(0)
        });
        if lus == 0 || complete {
            return octets;
        }
    }
}

fn sans_marque(texte: &str) {
    let bas = texte.to_lowercase();
    assert!(!MARQUES.iter().any(|marque| bas.contains(marque)), "{texte}");
}

/// Juge une requête entière, et rend son corps et la ligne de code où la TUI a planté.
fn juger(octets: &[u8], ou: SocketAddrV4) -> (String, &'static str) {
    let requete = std::str::from_utf8(octets).expect("une requête en texte clair");
    sans_marque(requete);
    let version = env!("CARGO_PKG_VERSION");
    let (tete, corps) = requete.split_once("\r\n\r\n").unwrap();
    let mut entetes = tete.lines();
    assert_eq!(entetes.next(), Some("POST /api/7/envelope/ HTTP/1.1"));
    for entete in entetes {
        let (nom, valeur) = entete.split_once(": ").unwrap();
        let attendu = match nom.to_lowercase().as_str() {
            "host" => valeur == ou.to_string(),
            "user-agent" => valeur == format!("Alpaga/{version}"),
            "x-sentry-auth" => valeur == "Sentry sentry_version=7, sentry_key=clepublique",
            "content-type" => valeur == "application/x-sentry-envelope",
            "content-length" => valeur == corps.len().to_string(),
            "accept" => valeur == "*/*",
            "accept-encoding" => valeur.split(", ").all(|mot| ["gzip", "br", "zstd", "deflate"].contains(&mot)),
            _ => false,
        };
        assert!(attendu, "en-tête inattendu : {entete}");
    }

    let lignes: Vec<&str> = corps.lines().collect();
    let [tete, element, evenement] = lignes[..] else { panic!("trois lignes attendues : {corps}") };
    let [tete, element, lu] = [tete, element, evenement].map(|l| serde_json::from_str::<Value>(l).unwrap());

    // Les seules valeurs qui changent d'un rapport à l'autre : chacune a sa forme.
    let id = lu["event_id"].as_str().unwrap();
    assert!(id.len() == 32 && id.bytes().all(|b| b.is_ascii_hexdigit()), "{id}");
    let heure = lu["timestamp"].as_u64().unwrap();
    let maintenant = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_secs();
    assert!(heure.is_multiple_of(3600) && maintenant.abs_diff(heure) < 7200, "{heure}");
    let systeme = lu["contexts"]["os"]["version"].as_str().unwrap();
    assert!(systeme.split('.').count() == 3 && systeme.split('.').all(|n| n.parse::<u16>().is_ok()), "{systeme}");
    let place = &lu["exception"]["values"][0]["stacktrace"]["frames"][0];
    let (ligne, colonne) = (place["lineno"].as_u64().unwrap(), place["colno"].as_u64().unwrap());
    assert!(colonne <= 120, "{colonne}");

    // Tout le reste, mot pour mot : un champ de plus se voit ici.
    let fichier = "tui/app/src/rapports/preuve.rs";
    let os = if cfg!(target_os = "macos") { "macos" } else { "linux" };
    let arch = if cfg!(target_arch = "aarch64") { "arm64" } else { "x64" };
    assert_eq!(tete, json!({ "event_id": id }));
    assert_eq!(element, json!({ "type": "event", "length": evenement.len() }));
    assert_eq!(
        lu,
        json!({
            "event_id": id,
            "timestamp": heure,
            "platform": "other",
            "level": "fatal",
            "release": format!("alpaga@{version}"),
            "contexts": { "os": { "name": os, "version": systeme }, "device": { "arch": arch } },
            "exception": { "values": [{
                "type": "panic",
                "stacktrace": { "frames": [{ "filename": fichier, "lineno": ligne, "colno": colonne }] },
            }] },
            "fingerprint": ["panic", fichier, ligne.to_string()],
        })
    );
    let code = include_str!("preuve.rs").lines().nth(usize::try_from(ligne).unwrap() - 1).unwrap();
    (corps.to_owned(), code)
}

/// Un seul essai : l'adresse, donc le port, est la même pour tous les cas.
#[test]
fn une_panique_de_la_tui_n_envoie_rien_de_personnel() {
    let Some(ou) = adresse() else {
        let poste = Poste::nouveau("sans-adresse", Some("oui\n"));
        poste.planter();
        assert_eq!(poste.rapports(), []);
        return;
    };
    let recues = ecouter(ou);

    // Sans accord, rien ne s'écrit et personne n'appelle.
    std::thread::scope(|fils| {
        for (nom, choix) in [("sans-reponse", None), ("refuse", Some("non\n"))] {
            fils.spawn(move || {
                let poste = Poste::nouveau(nom, choix);
                poste.planter_puis_relancer();
                assert_eq!(poste.rapports(), [], "{nom}");
            });
        }
    });
    assert_eq!(recues.lock().unwrap().len(), 0);

    let poste = Poste::nouveau("accepte", Some("oui\n"));
    poste.planter_puis_relancer();
    let recues = recues.lock().unwrap().clone();
    let (corps, codes): (Vec<_>, Vec<_>) = recues.iter().map(|octets| juger(octets, ou)).unzip();
    // Une requête par panique, dans l'ordre, et rien d'autre.
    let [message, cite] = codes[..] else { panic!("deux rapports attendus : {codes:?}") };
    assert!(message.contains(r#"panic!("{SECRET}")"#), "{message}");
    assert!(cite.contains("from_value::<u8>(json!(SECRET))"), "{cite}");

    // Sur le disque : le dernier parti, tel quel, que l'agent peut lire, et le compte du jour.
    let rapports = poste.rapports();
    assert!(rapports.iter().any(|(_, contenu)| Some(contenu) == corps.last()), "{rapports:?}");
    rapports.iter().for_each(|(_, contenu)| sans_marque(contenu));
}
