//! Dire qu'une version plus récente est publiée (#1978). Rien ne s'installe : la
//! liste des canaux le dit, et la commande s'affiche dans le terminal en quittant.
//!
//! Une seule adresse, celle que lit le bureau (`STABLE`, `src-tauri/src/updates.rs`).
//! Une lecture au lancement, une par jour au plus, même si elle échoue ; un échec ne
//! se dit que dans le journal. La demande ne porte ni compte, ni numéro de version.
//! De la réponse, seul un numéro « x.y.z » est gardé : rien d'autre ne s'affiche.

use std::{
    fmt, io,
    path::Path,
    time::{Duration, SystemTime, UNIX_EPOCH},
};

use anyhow::{Context, Result, bail};
use matrix_sdk::reqwest::{self, redirect};
use ratatui::{style::Stylize, text::Line};
use serde::{Deserialize, Serialize};
use tokio::sync::mpsc::UnboundedSender;
use url::Url;

use crate::{
    etat::{Appli, Zone},
    hote::Evenement,
};

/// L'événement de la TUI qui porte le numéro publié.
pub const VERSION: &str = "tui:version";

/// L'option qui éteint la recherche pour un lancement.
pub const SANS_VERSION: &str = "--sans-recherche-de-version";

const ADRESSE: &str = "https://github.com/SocialGouv-OpenSource/alpaga/releases/latest/download/latest.json";

/// La commande du README.
pub const COMMANDE: &str =
    "curl -fsSL https://raw.githubusercontent.com/SocialGouv-OpenSource/alpaga/main/tui/installer.sh | sh";

const FICHIER: &str = "version-publiee.json";
const UN_JOUR: u64 = 24 * 60 * 60;
const PATIENCE: Duration = Duration::from_secs(20);
/// Il en fait 35 Kio le 2 janvier 2027.
const TAILLE: usize = 1 << 20;
/// GitHub en fait deux : la version, puis là où il range ses fichiers.
const REDIRECTIONS: usize = 4;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
struct Numero(u32, u32, u32);

impl Numero {
    /// « 0.4.37 », et rien d'autre : ni « v », ni essai.
    fn lire(texte: &str) -> Option<Self> {
        let nombre = |t: &str| t.parse().ok().filter(|_| t.bytes().all(|b| b.is_ascii_digit()));
        let parties = texte.split('.').map(nombre).collect::<Option<Vec<u32>>>()?;
        match parties[..] {
            [a, b, c] => Some(Self(a, b, c)),
            _ => None,
        }
    }
}

impl fmt::Display for Numero {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}.{}.{}", self.0, self.1, self.2)
    }
}

/// Ce numéro, s'il est plus récent que celui qui tourne.
fn plus_recent(publie: &str) -> Option<Numero> {
    let ici = Numero::lire(env!("CARGO_PKG_VERSION"))?;
    Numero::lire(publie).filter(|publie| *publie > ici)
}

/// Ce qui est gardé d'un lancement à l'autre.
#[derive(Debug, Default, Deserialize, PartialEq, Serialize)]
struct Garde {
    /// La dernière demande, réussie ou non, en secondes depuis 1970.
    demande: u64,
    publiee: Option<String>,
}

impl Garde {
    fn lire(dossier: &Path) -> Self {
        let lu = std::fs::read(dossier.join(FICHIER)).ok();
        lu.and_then(|lu| serde_json::from_slice(&lu).ok()).unwrap_or_default()
    }

    fn ecrire(&self, dossier: &Path) -> io::Result<()> {
        std::fs::write(dossier.join(FICHIER), serde_json::to_vec(self)?)
    }

    /// Un jour a passé. Une demande datée de demain ne compte pas : l'horloge a reculé.
    fn a_refaire(&self, maintenant: u64) -> bool {
        maintenant.checked_sub(self.demande).is_none_or(|age| age >= UN_JOUR)
    }
}

/// Un binaire que `installer.sh` sait remplacer. Une compilation de développement
/// ne cherche rien, comme le bureau.
const fn cherche_ici() -> bool {
    let mac = cfg!(all(target_os = "macos", target_arch = "aarch64"));
    let linux = cfg!(all(target_os = "linux", target_arch = "x86_64"));
    !cfg!(debug_assertions) && (mac || linux)
}

/// Au lancement, sans rien retenir : ce que l'on sait déjà, puis la demande du jour.
pub async fn chercher(dossier: &Path, retour: &UnboundedSender<Evenement>) {
    if !cherche_ici() {
        return;
    }
    match client(reqwest::Client::builder().https_only(true)) {
        Ok(client) => chercher_a(&client, ADRESSE, dossier, retour).await,
        Err(e) => tracing::warn!("recherche d'une version : {e}"),
    }
}

async fn chercher_a(client: &reqwest::Client, adresse: &str, dossier: &Path, retour: &UnboundedSender<Evenement>) {
    let dire = |publiee: &str| {
        if let Some(numero) = plus_recent(publiee) {
            let _ = retour.send(Evenement { nom: VERSION.to_owned(), json: format!("\"{numero}\"") });
        }
    };
    let mut garde = Garde::lire(dossier);
    if let Some(publiee) = &garde.publiee {
        dire(publiee);
    }
    let maintenant = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs());
    if !garde.a_refaire(maintenant) {
        return;
    }
    // Notée avant de partir : sans cela, un échec se répéterait à chaque lancement.
    garde.demande = maintenant;
    if let Err(e) = garde.ecrire(dossier) {
        tracing::warn!("recherche d'une version abandonnée, sa date ne se garde pas : {e}");
        return;
    }
    match publiee(client, adresse).await {
        Ok(numero) => {
            dire(&numero.to_string());
            garde.publiee = Some(numero.to_string());
            if let Err(e) = garde.ecrire(dossier) {
                tracing::warn!("version publiée non gardée : {e}");
            }
        }
        Err(e) => tracing::info!("recherche d'une version : {e:#}"),
    }
}

/// Les certificats du système. Le mandataire, lui, n'est lu que dans les variables
/// d'environnement (`HTTPS_PROXY`…), pas dans les Réglages Système du Mac.
fn client(base: reqwest::ClientBuilder) -> reqwest::Result<reqwest::Client> {
    base.redirect(redirect::Policy::custom(|essai| {
        if essai.previous().len() > REDIRECTIONS || !chez_github(essai.url()) {
            essai.error("redirection refusée")
        } else {
            essai.follow()
        }
    }))
    .referer(false)
    .timeout(PATIENCE)
    .build()
}

/// Une adresse de GitHub, en HTTPS, comme pour iterion (`from_github`).
fn chez_github(url: &Url) -> bool {
    url.scheme() == "https"
        && url.username().is_empty()
        && url.password().is_none()
        && url.port().is_none()
        && url.host_str().is_some_and(|h| h == "github.com" || h.ends_with(".githubusercontent.com"))
}

async fn publiee(client: &reqwest::Client, adresse: &str) -> Result<Numero> {
    #[derive(Deserialize)]
    struct Publiee {
        version: String,
    }
    // Les adresses de GitHub après redirection portent un jeton : elles restent hors du journal.
    let sans_adresse = reqwest::Error::without_url;
    let mut reponse =
        client.get(adresse).send().await.and_then(reqwest::Response::error_for_status).map_err(sans_adresse)?;
    let mut lu = Vec::new();
    while let Some(morceau) = reponse.chunk().await.map_err(sans_adresse)? {
        if lu.len() + morceau.len() > TAILLE {
            bail!("réponse trop longue");
        }
        lu.extend_from_slice(&morceau);
    }
    let publiee: Publiee = serde_json::from_slice(&lu).context("réponse illisible")?;
    Numero::lire(&publiee.version).context("numéro illisible")
}

impl Appli {
    pub(crate) fn version_recue(&mut self, json: &str) {
        let publiee = serde_json::from_str::<String>(json).ok();
        self.version_publiee = publiee.as_deref().and_then(plus_recent).map(|numero| numero.to_string());
    }

    /// Hors d'un canal : on n'est pas en train d'écrire.
    pub(crate) fn phrase_de_version(&self) -> Option<Line<'static>> {
        let numero = self.version_publiee.as_ref().filter(|_| self.zone == Zone::Liste)?;
        let phrase = format!("La version {numero} est publiée. La commande pour l’installer s’affichera en quittant.");
        Some(Line::from(phrase.green()))
    }
}

/// Ce qui s'écrit dans le terminal, une fois Alpaga quitté.
pub fn en_quittant(publiee: &str) -> String {
    format!(
        "La version {publiee} d’Alpaga est publiée ; vous avez la {}. Pour l’installer :\n\n  {COMMANDE}\n",
        env!("CARGO_PKG_VERSION")
    )
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use ratatui::{Terminal, backend::TestBackend};
    use tokio::{
        io::{AsyncReadExt, AsyncWriteExt},
        net::TcpListener,
        sync::mpsc::unbounded_channel,
        task::JoinHandle,
    };

    use super::*;

    fn dossier(nom: &str) -> PathBuf {
        let dossier = std::env::temp_dir().join(format!("alpaga-tui-version-{nom}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dossier);
        std::fs::create_dir_all(&dossier).unwrap();
        dossier
    }

    /// Un serveur local qui répond une fois, et rend la demande reçue.
    async fn serveur(reponse: String) -> (String, JoinHandle<String>) {
        let ecoute = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let adresse = format!("http://{}/latest.json", ecoute.local_addr().unwrap());
        let demande = tokio::spawn(async move {
            let (mut flux, _) = ecoute.accept().await.unwrap();
            let mut lu = vec![0; 4096];
            let n = flux.read(&mut lu).await.unwrap();
            let _ = flux.write_all(reponse.as_bytes()).await;
            String::from_utf8_lossy(&lu[..n]).to_lowercase()
        });
        (adresse, demande)
    }

    fn repondre(corps: &str) -> String {
        format!("HTTP/1.1 200 OK\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{corps}", corps.len())
    }

    fn essai() -> reqwest::Client {
        client(reqwest::Client::builder().no_proxy()).unwrap()
    }

    #[test]
    fn numeros() {
        assert!(Numero::lire("0.4.10") > Numero::lire("0.4.9"));
        assert!(Numero::lire("1.0.0") > Numero::lire("0.99.99"));
        for texte in ["", "0.4", "0.4.3.1", "v0.4.3", "0.4.31-essai.2", "+1.0.0", "0.4.\u{1b}[31m", "0.4.99999999999"] {
            assert_eq!(Numero::lire(texte), None, "{texte:?}");
        }
        assert_eq!(plus_recent(env!("CARGO_PKG_VERSION")), None);
        assert_eq!(plus_recent("0.0.1"), None);
    }

    #[test]
    fn une_demande_par_jour() {
        let garde = Garde { demande: 1_000_000, publiee: None };
        assert!(!garde.a_refaire(1_000_000) && !garde.a_refaire(1_000_000 + UN_JOUR - 1));
        assert!(garde.a_refaire(1_000_000 + UN_JOUR) && garde.a_refaire(999_999));
        assert!(Garde::default().a_refaire(1_800_000_000));
    }

    #[test]
    fn redirections() {
        let oui = |url: &str| chez_github(&Url::parse(url).unwrap());
        assert!(oui("https://github.com/a") && oui("https://release-assets.githubusercontent.com/a?b"));
        for url in [
            "http://github.com/a",
            "https://github.com.exemple.fr/a",
            "https://githubusercontent.com.exemple.fr/a",
            "https://x@github.com/a",
            "https://github.com:8443/a",
        ] {
            assert!(!oui(url), "{url}");
        }
    }

    #[tokio::test]
    async fn version_lue_puis_gardee() {
        let dossier = dossier("lue");
        let (retour, mut recus) = unbounded_channel();
        let (adresse, demande) = serveur(repondre(r#"{"version": "999.1.2", "notes": "x"}"#)).await;
        chercher_a(&essai(), &adresse, &dossier, &retour).await;
        assert_eq!(recus.try_recv().unwrap().json, "\"999.1.2\"");
        // Rien que la demande : ni programme, ni version, ni provenance.
        let demande = demande.await.unwrap();
        let entetes: Vec<&str> =
            demande.lines().skip(1).filter_map(|l| l.split_once(':')).map(|(nom, _)| nom).collect();
        assert!(entetes.iter().all(|e| ["accept", "accept-encoding", "host"].contains(e)), "{entetes:?}");

        // Relancée une minute après : dite sans rien demander. Une demande, même ratée,
        // changerait la date gardée.
        let garde = Garde { demande: Garde::lire(&dossier).demande - 60, publiee: Some("999.1.2".into()) };
        garde.ecrire(&dossier).unwrap();
        let (adresse, demande) = serveur(repondre(r#"{"version": "999.9.9"}"#)).await;
        chercher_a(&essai(), &adresse, &dossier, &retour).await;
        assert_eq!(recus.try_recv().unwrap().json, "\"999.1.2\"");
        assert!(recus.try_recv().is_err() && !demande.is_finished());
        assert_eq!(Garde::lire(&dossier), garde);
    }

    /// Une redirection hors de GitHub n'est pas suivie, même vers un serveur qui répondrait.
    #[tokio::test]
    async fn redirection_ailleurs() {
        let dossier = dossier("ailleurs");
        let (retour, mut recus) = unbounded_channel();
        let (ailleurs, demande) = serveur(repondre(r#"{"version": "999.0.0"}"#)).await;
        let redirection = format!("HTTP/1.1 302 Found\r\nlocation: {ailleurs}\r\ncontent-length: 0\r\n\r\n");
        let (adresse, premiere) = serveur(redirection).await;
        chercher_a(&essai(), &adresse, &dossier, &retour).await;
        premiere.await.unwrap();
        assert!(recus.try_recv().is_err() && !demande.is_finished());
        assert_eq!(Garde::lire(&dossier).publiee, None);
    }

    /// Un échec ne dit rien, et compte pour la demande du jour.
    #[tokio::test]
    async fn echecs_silencieux() {
        let cas = [
            ("404", "HTTP/1.1 404 Not Found\r\ncontent-length: 0\r\n\r\n".to_owned()),
            ("illisible", repondre("<html>")),
            ("numero", repondre(r#"{"version": "999.0.0\u001b[31m"}"#)),
            ("long", repondre(&format!(r#"{{"version": "999.0.0", "notes": "{}"}}"#, "x".repeat(TAILLE)))),
            ("meme", repondre(&format!(r#"{{"version": "{}"}}"#, env!("CARGO_PKG_VERSION")))),
        ];
        for (nom, reponse) in cas {
            let dossier = dossier(nom);
            let (retour, mut recus) = unbounded_channel();
            let (adresse, _demande) = serveur(reponse).await;
            chercher_a(&essai(), &adresse, &dossier, &retour).await;
            assert!(recus.try_recv().is_err(), "{nom}");
            assert!(Garde::lire(&dossier).demande > 0, "{nom}");
        }
    }

    #[test]
    fn phrase_dans_la_liste_seulement() {
        let ecran = |appli: &Appli| -> String {
            let mut terminal = Terminal::new(TestBackend::new(100, 24)).unwrap();
            terminal.draw(|frame| crate::vue::dessiner(frame, appli)).unwrap();
            terminal.backend().buffer().content().iter().map(|case| case.symbol()).collect()
        };
        let mut appli = Appli::new();
        appli.recevoir(VERSION, "\"0.0.1\"");
        assert!(!ecran(&appli).contains("est publiée"));
        appli.recevoir(VERSION, "\"999.1.2\"");
        assert!(ecran(&appli).contains("La version 999.1.2 est publiée."));
        appli.zone = Zone::Canal;
        assert!(!ecran(&appli).contains("est publiée"));
        assert!(en_quittant("999.1.2").contains(COMMANDE));
        assert!(include_str!("../../README.md").contains(COMMANDE), "la commande du README a changé");
    }

    /// La même adresse que le bureau.
    #[test]
    fn adresse_du_bureau() {
        assert!(
            include_str!("../../../src-tauri/src/updates.rs").contains(&format!("const STABLE: &str = \"{ADRESSE}\""))
        );
    }
}
