//! Le lien de retour de la connexion, transmis à la TUI ouverte (#643).
//!
//! À la fin de la connexion, le navigateur ouvre `fr.gouv.social.alpaga://sso?…`.
//! Sous Linux, `alpaga-tui installer-lien` fait de `alpaga-tui lien <url>` le
//! programme de ce schéma : il passe le lien à la TUI ouverte par une socket
//! locale (`lien.sock`, dans le dossier de données, en 0600). La TUI le donne
//! au moteur, qui ne l'accepte que s'il porte le code de la connexion en
//! attente (`sso.rs`) : un lien forgé ne fait rien. Ailleurs, et toujours, le
//! lien peut aussi être collé dans la TUI.

use std::path::{Path, PathBuf};

use anyhow::{Context, Result, anyhow};

/// Au-delà, ce n'est pas un lien de retour.
const LONGUEUR_MAX: usize = 4096;

pub fn socket(dossier: &Path) -> PathBuf {
    dossier.join("lien.sock")
}

/// `alpaga-tui lien <url>` : envoie le lien à la TUI ouverte.
#[cfg(unix)]
pub async fn envoyer(dossier: &Path, lien: &str) -> Result<()> {
    use tokio::io::AsyncWriteExt;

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

    use tokio::io::AsyncReadExt;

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
