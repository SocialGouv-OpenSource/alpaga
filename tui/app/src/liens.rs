//! Le retour de la connexion, rendu à la TUI ouverte (#643, #762).
//!
//! D'abord par une adresse locale ([`RetourLocal`]) : la TUI demande au serveur
//! de rendre la connexion à `http://127.0.0.1:<port>/sso?state=…`, écoute ce
//! port pour une seule réponse, puis passe la requête au moteur réécrite en
//! `fr.gouv.social.alpaga://sso?…`. Sur un Mac où l'app de bureau est
//! installée, le navigateur lui confiait ce lien directement, et la TUI ne le
//! recevait jamais.
//!
//! En secours, le lien `fr.gouv.social.alpaga://sso?…` lui-même. Sous Linux, `alpaga-tui installer-lien` fait de `alpaga-tui lien <url>` le
//! programme de ce schéma : il passe le lien à la TUI ouverte par une socket
//! locale (`lien.sock`, dans le dossier de données, en 0600). La TUI le donne
//! au moteur, qui ne l'accepte que s'il porte le code de la connexion en
//! attente (`sso.rs`) : un lien forgé ne fait rien. Ailleurs, et toujours, le
//! lien peut aussi être collé dans la TUI.

use std::{
    path::{Path, PathBuf},
    time::Duration,
};

use anyhow::{Context, Result, anyhow};
use tokio::io::{AsyncReadExt, AsyncWriteExt};

/// Au-delà, ce n'est pas un lien de retour.
const LONGUEUR_MAX: usize = 4096;

/// Le temps laissé pour se connecter dans le navigateur.
pub const DELAI_RETOUR: Duration = Duration::from_secs(15 * 60);

/// La page que montre le navigateur une fois la connexion rendue.
const PAGE_RECUE: &str = "<!doctype html><html lang=\"fr\"><head><meta charset=\"utf-8\"><title>Alpaga</title></head><body><p>Connexion reçue, vous pouvez revenir au terminal.</p></body></html>";
const PAGE_INCONNUE: &str = "<!doctype html><html lang=\"fr\"><head><meta charset=\"utf-8\"><title>Alpaga</title></head><body><p>Ce lien ne correspond à aucune connexion en attente dans le terminal.</p></body></html>";

/// Le retour de la connexion par une adresse locale (#762) : `127.0.0.1`,
/// un port libre, une seule réponse, dans un délai.
pub struct RetourLocal {
    ecoute: tokio::net::TcpListener,
    state: String,
}

impl RetourLocal {
    /// Ouvre un port libre de `127.0.0.1`, pour la connexion de code `state`.
    /// À appeler dans le runtime tokio.
    pub fn ouvrir(state: &str) -> Result<Self> {
        let ecoute = std::net::TcpListener::bind(("127.0.0.1", 0)).context("port local du retour de connexion")?;
        ecoute.set_nonblocking(true)?;
        Ok(Self { ecoute: tokio::net::TcpListener::from_std(ecoute)?, state: state.to_owned() })
    }

    /// L'adresse de retour à donner au serveur.
    pub fn adresse(&self) -> Result<String> {
        Ok(format!("http://127.0.0.1:{}/sso?state={}", self.ecoute.local_addr()?.port(), self.state))
    }

    /// Attend la réponse du navigateur et la rend en lien de l'app, que le
    /// moteur contrôle comme les autres (`sso::check`). Une requête sans le bon
    /// code reçoit une page d'erreur, et l'écoute continue.
    pub async fn attendre(self, delai: Duration) -> Result<url::Url> {
        tokio::time::timeout(delai, self.premier_retour())
            .await
            .map_err(|_| anyhow!("aucun retour de connexion dans le délai"))?
    }

    async fn premier_retour(&self) -> Result<url::Url> {
        loop {
            let (flux, _) = self.ecoute.accept().await?;
            if let Some(lien) = self.repondre(flux).await {
                return Ok(lien);
            }
        }
    }

    async fn repondre(&self, mut flux: tokio::net::TcpStream) -> Option<url::Url> {
        let mut tampon = Vec::new();
        let lu = tokio::time::timeout(Duration::from_secs(5), async {
            let mut morceau = [0u8; 1024];
            while tampon.len() < 2 * LONGUEUR_MAX && !tampon.windows(4).any(|f| f == b"\r\n\r\n") {
                let n = flux.read(&mut morceau).await.ok()?;
                if n == 0 {
                    break;
                }
                tampon.extend_from_slice(&morceau[..n]);
            }
            Some(())
        })
        .await;
        if !matches!(lu, Ok(Some(()))) {
            return None;
        }
        let lien = lien_de_requete(&String::from_utf8_lossy(&tampon), &self.state);
        let (statut, page) = if lien.is_some() { ("200 OK", PAGE_RECUE) } else { ("404 Not Found", PAGE_INCONNUE) };
        let reponse = format!(
            "HTTP/1.1 {statut}\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nCache-Control: no-store\r\nConnection: close\r\n\r\n{page}",
            page.len()
        );
        let _ = flux.write_all(reponse.as_bytes()).await;
        let _ = flux.shutdown().await;
        lien
    }
}

/// `GET /sso?state=…&loginToken=… HTTP/1.1` → `fr.gouv.social.alpaga://sso?…`,
/// si le code est celui de la connexion en attente.
fn lien_de_requete(requete: &str, state: &str) -> Option<url::Url> {
    let cible = requete.lines().next()?.strip_prefix("GET ")?.split(' ').next()?;
    let requete = cible.strip_prefix("/sso?")?;
    if requete.len() > LONGUEUR_MAX {
        return None;
    }
    let lien = url::Url::parse(&format!("{}://sso?{requete}", alpaga_moteur::matrix::URL_SCHEME)).ok()?;
    let code = lien.query_pairs().find(|(cle, _)| cle == "state").map(|(_, valeur)| valeur.into_owned());
    (code.as_deref() == Some(state)).then_some(lien)
}

pub fn socket(dossier: &Path) -> PathBuf {
    dossier.join("lien.sock")
}

/// `alpaga-tui lien <url>` : envoie le lien à la TUI ouverte.
#[cfg(unix)]
pub async fn envoyer(dossier: &Path, lien: &str) -> Result<()> {
    if lien.len() > LONGUEUR_MAX {
        return Err(anyhow!("lien trop long"));
    }
    let mut flux = tokio::net::UnixStream::connect(socket(dossier))
        .await
        .context("aucune TUI Alpaga n’est ouverte pour recevoir ce lien")?;
    flux.write_all(lien.trim().as_bytes()).await?;
    flux.write_all(b"\n").await?;
    flux.shutdown().await?;
    Ok(())
}

/// Écoute les liens envoyés par `alpaga-tui lien`, et les passe à `recu`.
#[cfg(unix)]
pub async fn ecouter(dossier: PathBuf, recu: impl Fn(url::Url) + Send + 'static) -> Result<()> {
    use std::os::unix::fs::PermissionsExt;

    std::fs::create_dir_all(&dossier)?;
    let chemin = socket(&dossier);
    // Une socket laissée par une TUI fermée sans ménage.
    let _ = std::fs::remove_file(&chemin);
    let ecoute = tokio::net::UnixListener::bind(&chemin).context("socket des liens")?;
    std::fs::set_permissions(&chemin, std::fs::Permissions::from_mode(0o600))?;
    loop {
        let (flux, _) = ecoute.accept().await?;
        let mut texte = String::new();
        if flux.take(LONGUEUR_MAX as u64).read_to_string(&mut texte).await.is_err() {
            continue;
        }
        match url::Url::parse(texte.trim()) {
            Ok(lien) => recu(lien),
            Err(_) => tracing::warn!("lien reçu illisible"),
        }
    }
}

/// `alpaga-tui installer-lien` (Linux) : `alpaga-tui lien` devient le
/// programme du schéma de retour de la connexion, pour cet utilisateur.
#[cfg(target_os = "linux")]
pub fn installer() -> Result<String> {
    use std::process::Command;

    let programme = std::env::current_exe().context("chemin de alpaga-tui")?;
    let applications = dirs::data_dir().context("dossier de données introuvable")?.join("applications");
    std::fs::create_dir_all(&applications)?;
    let fichier = applications.join("alpaga-tui-lien.desktop");
    let schema = alpaga_moteur::matrix::URL_SCHEME;
    std::fs::write(
        &fichier,
        format!(
            "[Desktop Entry]\nType=Application\nName=Alpaga (terminal)\nComment=Retour de la connexion à Tchap vers alpaga-tui\nExec=\"{}\" lien %u\nNoDisplay=true\nTerminal=false\nMimeType=x-scheme-handler/{schema};\n",
            programme.display()
        ),
    )?;
    let fait = Command::new("xdg-mime")
        .args(["default", "alpaga-tui-lien.desktop", &format!("x-scheme-handler/{schema}")])
        .status()
        .context("xdg-mime introuvable")?;
    if !fait.success() {
        return Err(anyhow!("xdg-mime a échoué"));
    }
    Ok(format!(
        "Les liens {schema}:// iront désormais à alpaga-tui ({}).\nSi l’app de bureau Alpaga est installée sur cet ordinateur, elle ne les recevra plus : pour la rétablir, réinstallez-la.",
        fichier.display()
    ))
}

#[cfg(test)]
mod retour_local {
    use super::*;

    /// Une requête au port local, et la réponse lue en entier.
    async fn demander(adresse: &str, chemin: &str) -> String {
        let hote = adresse.trim_start_matches("http://").split('/').next().unwrap().to_owned();
        let mut flux = tokio::net::TcpStream::connect(hote).await.unwrap();
        flux.write_all(format!("GET {chemin} HTTP/1.1\r\nHost: 127.0.0.1\r\n\r\n").as_bytes()).await.unwrap();
        let mut reponse = String::new();
        flux.read_to_string(&mut reponse).await.unwrap();
        reponse
    }

    #[test]
    fn lecture_de_la_requete() {
        let lien = lien_de_requete("GET /sso?state=abc&loginToken=jeton-fictif HTTP/1.1\r\nHost: x\r\n\r\n", "abc");
        assert_eq!(lien.unwrap().as_str(), "fr.gouv.social.alpaga://sso?state=abc&loginToken=jeton-fictif");
        assert!(lien_de_requete("GET /sso?state=faux&loginToken=x HTTP/1.1\r\n", "abc").is_none());
        assert!(lien_de_requete("GET /sso?loginToken=x HTTP/1.1\r\n", "abc").is_none());
        assert!(lien_de_requete("GET /favicon.ico HTTP/1.1\r\n", "abc").is_none());
        assert!(lien_de_requete("POST /sso?state=abc HTTP/1.1\r\n", "abc").is_none());
    }

    /// Un code faux reçoit une page d'erreur, l'écoute continue ; le bon
    /// code reçoit la page « Connexion reçue » et rend le lien de l'app.
    #[tokio::test]
    async fn un_state_faux_puis_le_bon() {
        let retour = RetourLocal::ouvrir("abc").unwrap();
        let adresse = retour.adresse().unwrap();
        assert!(adresse.starts_with("http://127.0.0.1:") && adresse.ends_with("/sso?state=abc"), "{adresse}");
        let attente = tokio::spawn(retour.attendre(Duration::from_secs(10)));

        let refus = demander(&adresse, "/sso?state=faux&loginToken=jeton-fictif").await;
        assert!(refus.starts_with("HTTP/1.1 404"), "{refus}");
        assert!(!attente.is_finished());

        let page = demander(&adresse, "/sso?state=abc&loginToken=jeton-fictif").await;
        assert!(page.starts_with("HTTP/1.1 200"), "{page}");
        assert!(page.contains("Connexion reçue, vous pouvez revenir au terminal"), "{page}");
        let lien = attente.await.unwrap().unwrap();
        assert_eq!(lien.as_str(), "fr.gouv.social.alpaga://sso?state=abc&loginToken=jeton-fictif");
    }

    /// Sans réponse dans le délai, l'écoute s'arrête et ferme le port.
    #[tokio::test]
    async fn le_delai() {
        let retour = RetourLocal::ouvrir("abc").unwrap();
        let hote = retour.adresse().unwrap().trim_start_matches("http://").split('/').next().unwrap().to_owned();
        let erreur = retour.attendre(Duration::from_millis(50)).await.unwrap_err();
        assert!(erreur.to_string().contains("délai"), "{erreur}");
        assert!(tokio::net::TcpStream::connect(hote).await.is_err());
    }
}

#[cfg(all(test, unix))]
mod tests {
    use std::sync::{Arc, Mutex};

    use super::*;

    #[tokio::test]
    async fn lien_transmis_par_la_socket() {
        let dossier = std::env::temp_dir().join(format!("alpaga-tui-lien-{}", std::process::id()));
        let recus: Arc<Mutex<Vec<String>>> = Arc::default();
        let garde = recus.clone();
        let ecoute = tokio::spawn(ecouter(dossier.clone(), move |lien| garde.lock().unwrap().push(lien.to_string())));
        // La socket existe une fois l'écoute prête.
        for _ in 0..200 {
            if socket(&dossier).exists() {
                break;
            }
            tokio::time::sleep(std::time::Duration::from_millis(10)).await;
        }
        let mode = std::os::unix::fs::PermissionsExt::mode(&std::fs::metadata(socket(&dossier)).unwrap().permissions());
        assert_eq!(mode & 0o077, 0, "socket lisible par d'autres : {mode:o}");

        let lien = "fr.gouv.social.alpaga://sso?state=abc&loginToken=jeton-fictif";
        envoyer(&dossier, lien).await.unwrap();
        for _ in 0..200 {
            if !recus.lock().unwrap().is_empty() {
                break;
            }
            tokio::time::sleep(std::time::Duration::from_millis(10)).await;
        }
        assert_eq!(*recus.lock().unwrap(), [lien]);
        ecoute.abort();
        let _ = std::fs::remove_dir_all(&dossier);
    }

    #[tokio::test]
    async fn sans_tui_ouverte() {
        let dossier = std::env::temp_dir().join(format!("alpaga-tui-sans-{}", std::process::id()));
        let erreur = envoyer(&dossier, "fr.gouv.social.alpaga://sso").await.unwrap_err();
        assert!(erreur.to_string().contains("aucune TUI"), "{erreur}");
    }
}
