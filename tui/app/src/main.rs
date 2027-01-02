//! `alpaga-tui` : Alpaga dans le terminal (#635).

use std::{fs::OpenOptions, io, path::Path, path::PathBuf, sync::Arc, sync::Mutex, time::Duration, time::Instant};

use alpaga_moteur::MatrixService;
use alpaga_tui::{
    brouillons::{brouillons_ecrits, garder_brouillon},
    copier, endroit,
    etat::{Appli, executer},
    hote::{self, Evenement, Hote, Reglage},
    liens, notification, panne,
    rapports::{self, SANS_RAPPORTS},
    version::{self, SANS_VERSION},
    vue,
};
use anyhow::{Context, Result};
use crossterm::{
    event::{EnableBracketedPaste, EnableFocusChange, Event, EventStream, KeyEventKind},
    execute,
    style::Print,
    terminal::SetTitle,
};
use futures_util::StreamExt;
use tokio::sync::mpsc::{UnboundedReceiver, UnboundedSender};

const AIDE: &str = concat!(
    "alpaga-tui ",
    env!("CARGO_PKG_VERSION"),
    " : Alpaga, client Tchap, dans le terminal.

Usage :
  alpaga-tui                  ouvre Alpaga
  alpaga-tui lien <url>       passe le lien de retour de la connexion à Alpaga ouvert
  alpaga-tui installer-lien   (Linux) le navigateur renvoie la connexion à alpaga-tui
  alpaga-tui --sans-recherche-de-version
                              ne demande pas à GitHub, pour ce lancement, si une version
                              plus récente est publiée (sinon, une fois par jour au plus)
  alpaga-tui --version"
);

/// Ajouté à l'aide d'une version qui peut envoyer des rapports d'erreur (#1697).
const AIDE_DES_RAPPORTS: &str =
    "  alpaga-tui --sans-rapports  ne relève ni n'envoie aucun rapport d'erreur, pour ce lancement";

/// Les fils ont une pile de 8 Mio, comme dans l'app (`engine_threads`).
fn main() -> Result<()> {
    tokio::runtime::Builder::new_multi_thread().enable_all().thread_stack_size(8 << 20).build()?.block_on(lancer())
}

async fn lancer() -> Result<()> {
    // Les options d'abord : derrière un alias qui en porte une, « lien » et « --version » marchent encore.
    let (options, reste): (Vec<String>, Vec<String>) =
        std::env::args().skip(1).partition(|a| [SANS_RAPPORTS, SANS_VERSION].contains(&a.as_str()));
    let avec = |option: &str| !options.iter().any(|o| o == option);
    match reste.iter().map(String::as_str).collect::<Vec<_>>().as_slice() {
        [] => ouvrir(avec(SANS_RAPPORTS), avec(SANS_VERSION)).await,
        ["lien", lien] => {
            #[cfg(unix)]
            liens::envoyer(&hote::dossier_de_donnees()?, lien).await?;
            #[cfg(not(unix))]
            let _ = lien;
            Ok(())
        }
        #[cfg(target_os = "linux")]
        ["installer-lien"] => {
            println!("{}", liens::installer()?);
            Ok(())
        }
        ["--version" | "-V"] => {
            println!("alpaga-tui {}", env!("CARGO_PKG_VERSION"));
            Ok(())
        }
        _ => {
            println!("{AIDE}");
            if rapports::CONSTRUITS {
                println!("{AIDE_DES_RAPPORTS}");
            }
            Ok(())
        }
    }
}

async fn ouvrir(avec_rapports: bool, avec_version: bool) -> Result<()> {
    // Avant d'ouvrir quoi que ce soit : la limite douce des fichiers ouverts
    // (256 sur Mac) est trop basse pour la première connexion d'un compte
    // chargé (#858, `open_files.rs`).
    #[cfg(any(target_os = "macos", target_os = "linux"))]
    let fichiers_ouverts = alpaga_moteur::open_files::raise();
    let (hote, mut evenements) = Hote::systeme()?;
    journal(hote.dossier())?;
    // Avant la base locale, dont un échec se relève ; éteint sans adresse de serveur.
    if avec_rapports {
        alpaga_moteur::rapports::start(hote.dossier());
    }
    rapports::rendre_la_fenetre_en_cas_de_panique();
    #[cfg(any(target_os = "macos", target_os = "linux"))]
    fichiers_ouverts.log();
    let dossier = hote.dossier().to_owned();
    let donnees = dossier.clone();
    let retour = hote.emetteur();
    let mut retours = hote.retours();
    let service = Arc::new(MatrixService::with_host(Box::new(hote), None));
    tokio::spawn(service.clone().restore());
    if avec_version {
        let (donnees, retour) = (donnees.clone(), retour.clone());
        tokio::spawn(async move { version::chercher(&donnees, &retour).await });
    }
    // Le retour de la connexion, reçu à l'adresse locale (#762).
    {
        let recepteur = service.clone();
        tokio::spawn(async move {
            while let Some(lien) = retours.recv().await {
                recepteur.open_url(lien);
            }
        });
    }
    // En secours, le lien de l'app, par `alpaga-tui lien` (Linux).
    #[cfg(unix)]
    {
        let recepteur = service.clone();
        tokio::spawn(async move {
            if let Err(e) = liens::ecouter(dossier, move |lien| recepteur.open_url(lien)).await {
                tracing::warn!("liens de retour : {e:#}");
            }
        });
    }

    let mut terminal = ratatui::init();
    // Un lien collé arrive d'un bloc, et non touche par touche. Le titre de la
    // fenêtre est mis de côté (`CSI 22 t`), puis rendu (`CSI 23 t`).
    let _ = execute!(io::stdout(), EnableBracketedPaste, EnableFocusChange, Print("\x1b[22;0t"));
    let resultat = boucle(&mut terminal, &service, &retour, &mut evenements, donnees).await;
    let _ = rapports::rendre_la_fenetre(&mut io::stdout());
    ratatui::restore();
    // Ici, la commande se copie et se lance (#1978).
    if let Some(publiee) = resultat? {
        println!("{}", version::en_quittant(&publiee));
    }
    Ok(())
}

async fn boucle(
    terminal: &mut ratatui::DefaultTerminal,
    service: &Arc<MatrixService>,
    retour: &UnboundedSender<Evenement>,
    evenements: &mut UnboundedReceiver<Evenement>,
    donnees: PathBuf,
) -> Result<Option<String>> {
    let mut appli = Appli::new();
    appli.silence = Reglage::Silence.lire(&donnees);
    appli.signal.actif = Reglage::SignalerLaSaisie.lire(&donnees);
    let (mut silence, mut signaler) = (appli.silence, appli.signal.actif);
    appli.rapports_recus(&rapports::lire());
    appli.rapports.annonces = Reglage::RapportsAnnonces.lire(&donnees);
    let mut annonces = appli.rapports.annonces;
    let mut garde = endroit::lire(&donnees);
    appli.endroit = garde.clone();
    let mut titre = String::new();
    let notifie = notification::prise_en_charge(|nom| std::env::var(nom).ok());
    let mut touches = EventStream::new();
    while !appli.quitter {
        terminal.draw(|frame| vue::dessiner(frame, &appli))?;
        // L'alerte à une mention (#949) : la cloche, et le titre de la fenêtre.
        if appli.sonner() {
            let _ = execute!(io::stdout(), Print('\x07'));
        }
        // Et une notification du système, si le terminal sait en montrer (#1888).
        if let Some(texte) = appli.a_notifier.take().filter(|_| notifie) {
            let _ = execute!(io::stdout(), Print(notification::sequence(&texte)));
        }
        if titre != appli.titre() {
            titre = appli.titre();
            let _ = execute!(io::stdout(), SetTitle(&titre));
        }
        let pause = appli.signal.echeance();
        let panne = appli.panne.echeance();
        let endroit = appli.echeance_de_l_endroit();
        let brouillon = appli.echeance_du_brouillon();
        let action = tokio::select! {
            Some(evenement) = evenements.recv() => appli.recevoir(&evenement.nom, &evenement.json),
            Some(lu) = touches.next() => match lu? {
                Event::Key(cle) if cle.kind == KeyEventKind::Press => appli.touche(cle),
                Event::Paste(texte) => appli.coller(&texte),
                Event::FocusGained => {
                    appli.au_premier_plan = true;
                    None
                }
                Event::FocusLost => {
                    appli.au_premier_plan = false;
                    None
                }
                _ => None,
            },
            // Plus de frappe depuis un moment : on n'écrit plus (#1076).
            () = tokio::time::sleep_until(pause.unwrap_or_else(Instant::now).into()), if pause.is_some() => {
                appli.saisie_en_pause(Instant::now())
            }
            // Une coupure qui dure se dit, et sa cause se revoit (#1764).
            () = tokio::time::sleep_until(panne.unwrap_or_else(Instant::now).into()), if panne.is_some() => {
                appli.panne.avancer(Instant::now(), panne::sans_reseau);
                None
            }
            // L'endroit rouvert et le texte qui se tape se gardent, plus bas (#1821).
            () = tokio::time::sleep_until(endroit.unwrap_or_else(Instant::now).into()), if endroit.is_some() => None,
            () = tokio::time::sleep_until(brouillon.unwrap_or_else(Instant::now).into()), if brouillon.is_some() => None,
            else => break,
        };
        if let Some(action) = action {
            executer(service, retour, action);
        }
        // En quittant, le brouillon s'écrit plus bas, et s'attend.
        if !appli.quitter
            && let Some(garder) = appli.garder_la_saisie(Instant::now())
        {
            executer(service, retour, garder);
        }
        // Ici, et pas dans une tâche : la séquence couperait un écran en cours (#1765).
        if let Some(copie) = appli.copie.take() {
            match copier::copier(&copie, &mut io::stdout()) {
                Ok(dit) => appli.info = Some(dit),
                Err(e) => appli.avis = Some(format!("Rien n’est copié : {e}")),
            }
        }
        if silence != appli.silence {
            silence = appli.silence;
            Reglage::Silence.garder(&donnees, silence);
        }
        if signaler != appli.signal.actif {
            signaler = appli.signal.actif;
            Reglage::SignalerLaSaisie.garder(&donnees, signaler);
        }
        appli.annoncer_les_rapports();
        if annonces != appli.rapports.annonces {
            annonces = appli.rapports.annonces;
            Reglage::RapportsAnnonces.garder(&donnees, annonces);
        }
        appli.noter_l_endroit(Instant::now(), appli.quitter);
        if garde != appli.endroit {
            garde = appli.endroit.clone();
            endroit::garder(&donnees, garde.as_ref());
        }
    }
    // Le brouillon affiché survit à la fermeture (#940).
    let brouillons = async {
        if let Some(brouillon) = appli.brouillon_en_cours() {
            garder_brouillon(service.clone(), brouillon).await;
        }
        brouillons_ecrits().await;
    };
    let _ = tokio::time::timeout(Duration::from_secs(2), brouillons).await;
    Ok(appli.version_publiee)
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
