//! `alpaga-tui` : Alpaga dans le terminal (#635).

use std::{fs::OpenOptions, io, path::Path, sync::Arc, sync::Mutex};

use alpaga_moteur::MatrixService;
use alpaga_tui::{
    etat::{Appli, executer},
    hote::{Evenement, Hote},
    vue,
};
use anyhow::{Context, Result};
use crossterm::{
    event::{DisableBracketedPaste, EnableBracketedPaste, Event, EventStream, KeyEventKind},
    execute,
};
use futures_util::StreamExt;
use tokio::sync::mpsc::UnboundedReceiver;

#[tokio::main]
async fn main() -> Result<()> {
    let (hote, mut evenements) = Hote::systeme()?;
    journal(hote.dossier())?;
    let service = Arc::new(MatrixService::with_host(Box::new(hote), None));
    tokio::spawn(service.clone().restore());

    let mut terminal = ratatui::init();
    // Un lien collé arrive d'un bloc, et non touche par touche.
    let _ = execute!(io::stdout(), EnableBracketedPaste);
    let resultat = boucle(&mut terminal, &service, &mut evenements).await;
    let _ = execute!(io::stdout(), DisableBracketedPaste);
    ratatui::restore();
    resultat
}

async fn boucle(
    terminal: &mut ratatui::DefaultTerminal,
    service: &Arc<MatrixService>,
    evenements: &mut UnboundedReceiver<Evenement>,
) -> Result<()> {
    let mut appli = Appli::new();
    let mut touches = EventStream::new();
    while !appli.quitter {
        terminal.draw(|frame| vue::dessiner(frame, &appli))?;
        let action = tokio::select! {
            Some(evenement) = evenements.recv() => {
                appli.recevoir(&evenement.nom, &evenement.json);
                None
            }
            Some(lu) = touches.next() => match lu? {
                Event::Key(cle) if cle.kind == KeyEventKind::Press => appli.touche(cle),
                Event::Paste(texte) => appli.coller(&texte),
                _ => None,
            },
            else => break,
        };
        if let Some(action) = action {
            executer(service, action);
        }
    }
    Ok(())
}

/// Journal dans le dossier de données, jamais sur l'écran : `alpaga-tui.log`,
/// refait à chaque lancement, lisible par la seule session de l'agent. Comme
/// celui de l'app (`logs.rs`), il note des identifiants de salons et de
/// personnes, mais ni jeton, ni clé, ni texte de message au niveau par défaut.
fn journal(dossier: &Path) -> Result<()> {
    std::fs::create_dir_all(dossier).context("création du dossier de données")?;
    let mut options = OpenOptions::new();
    options.create(true).write(true).truncate(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
    let fichier = options.open(dossier.join("alpaga-tui.log")).context("ouverture du journal")?;
    let filtre = tracing_subscriber::EnvFilter::try_from_default_env()
        .unwrap_or_else(|_| tracing_subscriber::EnvFilter::new("info,matrix_sdk=warn,matrix_sdk_ui=warn"));
    tracing_subscriber::fmt().with_env_filter(filtre).with_ansi(false).with_writer(Mutex::new(fichier)).init();
    Ok(())
}
