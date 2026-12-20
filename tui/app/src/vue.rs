//! Le dessin de l'écran, d'après l'état ([`Appli`]). Rien n'y change l'état :
//! les essais dessinent sur un faux terminal et lisent le texte.

use ratatui::{
    Frame,
    layout::{Constraint, Layout, Rect},
    style::{Modifier, Style, Stylize},
    text::{Line, Span, Text},
    widgets::{Block, Borders, List, ListItem, ListState, Paragraph, Wrap},
};

use crate::{
    canaux::Canal,
    etat::{Appli, Session},
    serveurs::SERVEURS,
};

pub fn dessiner(frame: &mut Frame, appli: &Appli) {
    let [titre, corps, aide] =
        Layout::vertical([Constraint::Length(1), Constraint::Min(1), Constraint::Length(1)]).areas(frame.area());
    frame.render_widget(Line::from("Alpaga · Tchap dans le terminal".bold()), titre);
    let touches = match &appli.session {
        Session::Loading => {
            texte(frame, corps, vec![Line::from("Ouverture de la session…")]);
            "Ctrl+Q : quitter"
        }
        Session::LoggedOut { error, notice, .. } => {
            connexion(frame, corps, appli, error.as_deref(), notice.as_deref());
            "↑ ↓ : choisir   Entrée : se connecter   q : quitter"
        }
        Session::LoggingIn { url, .. } => {
            attente(frame, corps, appli, url.as_deref());
            "Ctrl+V ou Cmd+V : coller le lien   Entrée : valider   Échap : annuler"
        }
        Session::Syncing { user_id } => {
            texte(frame, corps, vec![Line::from(format!("Synchronisation du compte {user_id}…"))]);
            "Ctrl+Q : quitter"
        }
        Session::NeedsRecovery { error, .. } => {
            let mut lignes = vec![
                Line::from("Cette session doit être déverrouillée avec votre clé de récupération."),
                Line::from(
                    "Sa saisie arrive bientôt dans le terminal. En attendant, l’historique chiffré reste illisible.",
                ),
            ];
            if let Some(error) = error {
                lignes.push(Line::from(""));
                lignes.push(Line::from(error.clone().red()));
            }
            texte(frame, corps, lignes);
            "Échap : plus tard   q : quitter"
        }
        Session::Ready { user_id, display_name, verified, .. } => {
            pret(frame, corps, appli, user_id, display_name, *verified);
            "↑ ↓ : canal   Tab : équipe   d : se déconnecter   q : quitter"
        }
    };
    frame.render_widget(Line::from(touches.dim()), aide);
}

fn cadre(titre: &str) -> Block<'_> {
    Block::default().borders(Borders::ALL).title(format!(" {titre} "))
}

fn texte(frame: &mut Frame, zone: Rect, lignes: Vec<Line<'static>>) {
    frame.render_widget(Paragraph::new(Text::from(lignes)).wrap(Wrap { trim: false }).block(cadre("Alpaga")), zone);
}

fn connexion(frame: &mut Frame, zone: Rect, appli: &Appli, erreur: Option<&str>, info: Option<&str>) {
    let mut haut = vec![Line::from("Choisissez votre serveur Tchap, puis appuyez sur Entrée.")];
    if let Some(erreur) = erreur {
        haut.push(Line::from(erreur.to_owned().red()));
    }
    if let Some(info) = info {
        haut.push(Line::from(info.to_owned()));
    }
    let hauteur = u16::try_from(haut.len()).unwrap_or(u16::MAX).saturating_add(1);
    let [message, liste] = Layout::vertical([Constraint::Length(hauteur), Constraint::Min(1)]).areas(zone);
    frame.render_widget(Paragraph::new(Text::from(haut)).wrap(Wrap { trim: false }), message);
    let elements: Vec<ListItem> = SERVEURS.iter().map(|(nom, _)| ListItem::new(*nom)).collect();
    let liste_serveurs = List::new(elements)
        .block(cadre("Serveur"))
        .highlight_symbol("› ")
        .highlight_style(Style::default().add_modifier(Modifier::REVERSED));
    let mut etat = ListState::default().with_selected(Some(appli.serveur));
    frame.render_stateful_widget(liste_serveurs, liste, &mut etat);
}

fn attente(frame: &mut Frame, zone: Rect, appli: &Appli, page: Option<&str>) {
    let mut lignes = vec![
        Line::from("La page de connexion de Tchap s’ouvre dans votre navigateur."),
        Line::from("Si elle ne s’ouvre pas, copiez ce lien dans votre navigateur :"),
    ];
    match page {
        Some(page) => lignes.push(Line::from(page.to_owned().underlined())),
        None => lignes.push(Line::from("(lien en préparation…)".dim())),
    }
    lignes.extend([
        Line::from(""),
        Line::from("Une fois connecté, la page du serveur propose de continuer vers l’app."),
        Line::from("Copiez ce lien de retour (clic droit sur « Continuer », « Copier l’adresse du lien »),"),
        Line::from("puis collez-le ici :"),
        Line::from(""),
        Line::from(vec![Span::raw("› "), Span::raw(appli.saisie.clone())]),
    ]);
    if let Some(erreur) = &appli.erreur {
        lignes.push(Line::from(erreur.clone().red()));
    }
    texte(frame, zone, lignes);
}

/// Session ouverte : les canaux de l'équipe à gauche, le canal choisi à droite.
fn pret(frame: &mut Frame, zone: Rect, appli: &Appli, user_id: &str, nom: &str, verifiee: bool) {
    let [gauche, droite] = Layout::horizontal([Constraint::Length(36), Constraint::Min(20)]).areas(zone);
    let equipe = appli
        .equipe
        .as_ref()
        .and_then(|id| appli.salons.equipes().into_iter().find(|e| &e.id == id))
        .map(|e| e.name)
        .unwrap_or_else(|| "Canaux".to_owned());

    let mut elements = Vec::new();
    let mut choisi = None;
    for section in appli.equipe.as_deref().map(|id| appli.salons.sections(id)).unwrap_or_default() {
        elements.push(ListItem::new(Line::from(section.titre.to_uppercase().dim())));
        for canal in section.canaux {
            if appli.canal.as_deref() == Some(canal.id.as_str()) {
                choisi = Some(elements.len());
            }
            elements.push(ListItem::new(ligne_de_canal(canal)));
        }
    }
    let liste = List::new(elements)
        .block(cadre(&equipe))
        .highlight_symbol("› ")
        .highlight_style(Style::default().add_modifier(Modifier::REVERSED));
    let mut etat = ListState::default().with_selected(choisi);
    frame.render_stateful_widget(liste, gauche, &mut etat);

    let mut lignes = vec![Line::from(vec![
        Span::raw("Connecté : "),
        Span::raw(nom.to_owned()).bold(),
        Span::raw(format!(" ({user_id})")),
    ])];
    if !verifiee {
        lignes.push(Line::from("Cette session n’est pas encore vérifiée.".yellow()));
    }
    lignes.push(Line::from(""));
    match appli.canaux().into_iter().find(|c| appli.canal.as_deref() == Some(c.id.as_str())) {
        Some(canal) => {
            lignes.push(Line::from(canal.name.clone().bold()));
            lignes.push(Line::from("La lecture des messages arrive bientôt dans le terminal."));
        }
        None => lignes.push(Line::from("Aucun canal dans cette équipe.")),
    }
    if appli.confirmer_deconnexion {
        lignes.push(Line::from(""));
        lignes.push(Line::from("Se déconnecter ? o : oui, autre touche : non".bold()));
    }
    frame.render_widget(Paragraph::new(Text::from(lignes)).wrap(Wrap { trim: false }).block(cadre("Canal")), droite);
}

/// Un canal dans la liste : en gras s'il a du non-lu, ses mentions en rouge,
/// « fils » s'il a des réponses non lues dans ses fils.
fn ligne_de_canal(canal: &Canal) -> Line<'static> {
    let prefixe = if canal.direct() { "@ " } else { "# " };
    let nom = format!("{prefixe}{}", canal.name);
    let mut morceaux = vec![if canal.invited {
        Span::raw(nom).italic()
    } else if canal.non_lu() {
        Span::raw(nom).bold()
    } else {
        Span::raw(nom)
    }];
    if canal.mentions > 0 {
        morceaux.push(Span::raw(format!("  {}", canal.mentions)).red().bold());
    }
    if !canal.unread_threads.is_empty() {
        morceaux.push(Span::raw("  fils").dim());
    }
    Line::from(morceaux)
}
