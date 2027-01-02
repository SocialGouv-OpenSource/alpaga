//! Le dessin de l'écran, d'après l'état ([`Appli`]). Rien n'y change l'état :
//! les essais dessinent sur un faux terminal et lisent le texte.

use alpaga_moteur::model::NotifyMode;
use chrono::Local;
use ratatui::{
    Frame,
    buffer::Buffer,
    layout::{Constraint, Layout, Rect},
    style::{Modifier, Style, Stylize},
    text::{Line, Span, Text},
    widgets::{Block, Borders, Clear, List, ListItem, ListState, Paragraph, Wrap},
};

use crate::{
    canaux::Canal,
    etat::{
        Aller, Appli, Direct, Jointe, ListeFils, ListeMentions, Parcours, Recherche, Resultat, Session, Verification,
        Vue, Zone,
    },
    messages, sas,
    serveurs::SERVEURS,
};

/// Tout ce qui s'affiche passe ici.
pub fn dessiner(frame: &mut Frame, appli: &Appli) {
    ecran(frame, appli);
    sans_commande_de_sens(frame.buffer_mut());
}

/// La liste est plus courte que `is_direction_control` du moteur, exprès : U+061C,
/// U+200E et U+200F ne marquent qu'une lettre, et des textes en ont besoin.
pub(crate) fn commande_de_sens(c: char) -> bool {
    matches!(c, '\u{202A}'..='\u{202E}' | '\u{2066}'..='\u{2069}')
}

/// Retire de l'écran les commandes de sens d'écriture (U+202A à U+202E, U+2066 à
/// U+2069) : invisibles, elles dérangent l'affichage d'une ligne. Les lettres
/// restent toutes, en arabe et en hébreu aussi. Une fois l'écran dessiné : aucun
/// texte, d'où qu'il vienne, n'a à y penser.
fn sans_commande_de_sens(ecran: &mut Buffer) {
    for case in &mut ecran.content {
        if case.symbol().contains(commande_de_sens) {
            let reste = case.symbol().replace(commande_de_sens, "");
            case.set_symbol(if reste.is_empty() { " " } else { &reste });
        }
    }
}

fn ecran(frame: &mut Frame, appli: &Appli) {
    // Un avis se lit en entier : il prend les lignes qu'il lui faut, trois au plus.
    let bas = appli.avis.as_ref().map_or(1, |a| repliees(&Line::from(a.as_str()), frame.area().width).min(3));
    // La synchronisation coupée se dit au-dessus, jusqu'au retour (#1764).
    let panne = appli.panne.phrase(&appli.session).map(|phrase| Line::from(phrase.yellow().bold()));
    let place = panne.as_ref().map_or(0, |p| repliees(p, frame.area().width).min(3));
    // Un refus arrivé après coup aussi, sans prendre la place de l'aide (#1949).
    let tardif = appli.tardifs.phrase().map(|phrase| Line::from(phrase.to_owned().red()));
    let place_du_tardif = tardif.as_ref().map_or(0, |t| repliees(t, frame.area().width).min(3));
    // Une version plus récente se dit dans la liste (#1978).
    let version = appli.phrase_de_version();
    let place_de_la_version = version.as_ref().map_or(0, |v| repliees(v, frame.area().width).min(2));
    let [titre, corps, publiee, refus, coupure, aide] = Layout::vertical([
        Constraint::Length(1),
        Constraint::Min(1),
        Constraint::Length(place_de_la_version),
        Constraint::Length(place_du_tardif),
        Constraint::Length(place),
        Constraint::Length(bas),
    ])
    .areas(frame.area());
    if let Some(version) = version {
        frame.render_widget(Paragraph::new(version).wrap(Wrap { trim: false }), publiee);
    }
    if let Some(tardif) = tardif {
        frame.render_widget(Paragraph::new(tardif).wrap(Wrap { trim: false }), refus);
    }
    if let Some(panne) = panne {
        frame.render_widget(Paragraph::new(panne).wrap(Wrap { trim: false }), coupure);
    }
    let mut entete = vec![Span::raw("Alpaga · Tchap dans le terminal").bold()];
    entete.extend(crate::gardes::entete(appli));
    if appli.silence {
        entete.push(Span::raw("   Ne pas déranger (z)").yellow());
    }
    frame.render_widget(Line::from(entete), titre);
    let aide_message;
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
                Line::from("Cette session doit être déverrouillée pour lire l’historique chiffré."),
                Line::from("Tapez ou collez votre clé de récupération, puis appuyez sur Entrée."),
                Line::from("Ou vérifiez cette session depuis un autre appareil déjà connecté (Ctrl+E)."),
                Line::from(""),
                ligne_de_cle(appli),
            ];
            if let Some(error) = error {
                lignes.push(Line::from(""));
                lignes.push(Line::from(error.clone().red()));
            }
            texte(frame, corps, lignes);
            "Entrée : déverrouiller   Ctrl+E : vérifier par emojis   Échap : plus tard   Ctrl+Q : quitter"
        }
        Session::Ready { user_id, display_name, verified, .. } => {
            pret(frame, corps, appli, user_id, display_name, *verified);
            aide_message = aide_du_message(appli);
            match appli.zone {
                _ if appli.fils.is_some() => {
                    "Entrée : ouvrir le fil   ↑ ↓ : choisir   Tab : équipe   Échap : fermer les fils"
                }
                _ if appli.gardes.is_some() => {
                    if cfg!(target_os = "macos") {
                        "Entrée : ouvrir   fn+⌫ : retirer   ↑ ↓ : choisir   Échap : fermer"
                    } else {
                        "Entrée : ouvrir   Suppr : retirer   ↑ ↓ : choisir   Échap : fermer"
                    }
                }
                _ if appli.vue_epingles.is_some() => {
                    appli.vue_epingles.as_ref().map_or("", |vue| appli.aide_des_epingles(vue))
                }
                _ if appli.partages.is_some() => {
                    "Entrée : aller au message   f : ouvrir   s : télécharger   p : chercher plus loin   ↑ ↓ : choisir   Échap : fermer"
                }
                _ if appli.mentions.is_some() => {
                    "Entrée : ouvrir le message   ↑ ↓ : choisir   Échap : fermer les mentions"
                }
                _ if appli.recherche.is_some() => match &appli.recherche {
                    Some(r) if r.portee().is_some() => {
                        "Entrée : chercher, puis ouvrir le résultat choisi   Tab : tous les canaux   ↑ ↓ : choisir   Échap : revenir au canal"
                    }
                    Some(r) if r.canal.is_some() => {
                        "Entrée : chercher, puis ouvrir le résultat choisi   Tab : ce canal seul   ↑ ↓ : choisir   Échap : revenir au canal"
                    }
                    _ => {
                        "Entrée : chercher, puis ouvrir le résultat choisi   ↑ ↓ : choisir   Échap : fermer la recherche"
                    }
                },
                Zone::Liste => {
                    "↑ ↓ : canal   Entrée : ouvrir   Ctrl+K : aller à   / : rechercher   Tab : équipe   ? : toutes les touches   q : quitter"
                }
                _ if !appli.propositions().is_empty() => {
                    "Entrée ou Tab : insérer   ↑ ↓ : choisir   Échap : fermer la liste"
                }
                _ if appli.edition.is_some() => {
                    "Entrée : enregistrer la modification   Ctrl+J : à la ligne   Échap : annuler"
                }
                _ if appli.cite().is_some() => {
                    "Entrée : envoyer la réponse   Ctrl+J : à la ligne   Échap : ne plus citer"
                }
                _ if appli.en_main().is_some() => &aide_message,
                _ if appli.brouillon.contains('\n') => {
                    "Entrée : envoyer   Ctrl+J : à la ligne   ↑ ↓ : changer de ligne   Ctrl+U : effacer   Échap : retour"
                }
                Zone::Canal => {
                    "Entrée : envoyer   Ctrl+J : à la ligne   ↑ ↓ : choisir un message   PgPréc : plus anciens   Ctrl+G : non lu suivant   Ctrl+F : joindre   Ctrl+P : sondage   Ctrl+L : membres   Ctrl+O : fichiers   Ctrl+S : rechercher   Ctrl+E : épinglés   Ctrl+U : effacer   Échap : retour   Ctrl+Q : quitter"
                }
                Zone::Fil => {
                    "Entrée : répondre dans le fil   Ctrl+J : à la ligne   ↑ ↓ : choisir   PgPréc : plus anciens   Ctrl+F : joindre   Ctrl+U : effacer   Échap : fermer le fil"
                }
            }
        }
    };
    // Un refus du moteur, ou une nouvelle, prend la place de l'aide jusqu'à la touche suivante.
    let derniere = match (&appli.avis, &appli.info) {
        (Some(avis), _) => Line::from(avis.clone().red()),
        (None, Some(info)) => Line::from(info.clone().green()),
        (None, None) => Line::from(touches.dim()),
    };
    if appli.avis.is_some() {
        frame.render_widget(Paragraph::new(derniere).wrap(Wrap { trim: false }), aide);
    } else {
        frame.render_widget(derniere, aide);
    }

    if let Some(etape) = &appli.verification {
        fenetre_verification(frame, etape);
    } else if let (Some(transfert), Session::Ready { .. }) = (&appli.transfert, &appli.session) {
        crate::transferer::dessiner(frame, appli, transfert);
    } else if let (Some(choix), Session::Ready { .. }) = (&appli.reaction, &appli.session) {
        crate::reactions::dessiner(frame, choix);
    } else if let (Some(aller), Session::Ready { .. }) = (&appli.aller, &appli.session) {
        fenetre_aller(frame, appli, aller);
    } else if let (Some(direct), Session::Ready { .. }) = (&appli.direct, &appli.session) {
        fenetre_direct(frame, direct);
    } else if let Some(envoi) = &appli.position {
        let lignes = vec![
            Line::from(envoi.nom().bold()),
            Line::from(
                "Cette photo ou cette vidéo contient peut-être le lieu où elle a été prise, et Alpaga n’a pas pu le retirer. Rien n’est parti.",
            ),
        ];
        let consigne = groupes(&["Ctrl+E : envoyer quand même", "Échap : ne pas envoyer"]).bold();
        fenetre(frame, "Envoyer ce fichier ?", lignes, Line::from(consigne));
    } else if let Some(jointe) = &appli.jointe {
        fenetre_jointe(frame, jointe);
    } else if appli.aide {
        fenetre_aide(frame, appli.rapports.disponibles());
    } else if let Some(invitation) = &appli.invitation {
        let mut lignes = vec![Line::from(invitation.nom.clone().bold())];
        match &invitation.equipe {
            None => lignes.push(Line::from("On vous invite dans ce canal.")),
            Some((inviter, sujet)) => {
                let qui = inviter.as_deref().unwrap_or("On");
                lignes.push(Line::from(format!("{qui} vous invite dans cette équipe.")));
                if !sujet.is_empty() {
                    lignes.push(Line::from(extrait(sujet, 200).dim()));
                }
            }
        }
        let consigne = groupes(&["o : rejoindre", "r : refuser", "Échap : plus tard"]).bold();
        fenetre(frame, "Invitation", lignes, Line::from(consigne));
    } else if let Some(depart) = &appli.depart {
        crate::depart::dessiner(frame, depart);
    } else if let Some(rappel) = &appli.rappel {
        crate::gardes::fenetre_rappel(frame, rappel);
    } else if let Some(creation) = &appli.creation {
        crate::sondages::dessiner_la_creation(frame, creation);
    } else if let Some(nouveau) = &appli.nouveau_canal {
        crate::creer::dessiner(frame, nouveau);
    } else if let Some(cloture) = &appli.cloture {
        crate::sondages::dessiner_la_cloture(frame, cloture);
    } else if let Some(adresses) = &appli.adresses {
        crate::adresses::dessiner(frame, adresses);
    } else if let Some(vote) = &appli.vote {
        crate::sondages::dessiner(frame, vote);
    } else if let Some(inviter) = &appli.inviter {
        crate::inviter::dessiner(frame, appli, inviter);
    } else if let Some(membres) = &appli.membres {
        crate::membres::dessiner(frame, appli, membres);
    } else if let Some(alertes) = &appli.alertes {
        crate::alertes::dessiner(frame, appli, alertes);
    } else if appli.rapports.ouverte {
        crate::rapports::dessiner(frame, &appli.rapports);
    } else if let Some(parcours) = &appli.parcours {
        fenetre_parcours(frame, parcours, appli.on_rejoint());
    } else if let Some(suppression) = &appli.suppression {
        let corps = extrait(&suppression.corps, 200).italic();
        let suite = if suppression.jamais_parti {
            "Il n’est jamais parti : il disparaît de cet appareil."
        } else {
            "Il disparaît pour tout le monde."
        };
        let lignes = vec![Line::from(suite), Line::from(""), Line::from(corps)];
        let consigne = groupes(&["o : supprimer", "Une autre touche : annuler"]).bold();
        fenetre(frame, "Supprimer ce message ?", lignes, Line::from(consigne));
    } else if appli.saisir_cle && matches!(appli.session, Session::Ready { .. }) {
        let lignes = vec![
            Line::from("Tapez ou collez votre clé de récupération, puis appuyez sur Entrée."),
            Line::from(""),
            ligne_de_cle(appli),
        ];
        fenetre(frame, "Clé de récupération", lignes, Line::from("Échap : annuler".dim()));
    }
}

/// La clé tapée, en points : elle ne s'affiche jamais en clair.
fn ligne_de_cle(appli: &Appli) -> Line<'static> {
    let points = "•".repeat(appli.cle.0.chars().filter(|c| !c.is_whitespace()).count());
    Line::from(vec![Span::raw("Clé : "), Span::raw(points).bold(), Span::raw("▏")])
}

/// Une fenêtre au milieu de l'écran, par-dessus le reste. Sa hauteur compte
/// les lignes une fois repliées à sa largeur, et la consigne des touches a sa
/// place réservée en bas : elle reste visible même si le texte est coupé (#769).
pub(crate) fn fenetre(frame: &mut Frame, titre: &str, lignes: Vec<Line<'static>>, consigne: Line<'static>) {
    let ecran = frame.area();
    let largeur = ecran.width.saturating_sub(4).min(76);
    let interieur = largeur.saturating_sub(2);
    let corps: u16 = lignes.iter().map(|l| repliees(l, interieur)).sum();
    let bas = repliees(&consigne, interieur);
    let hauteur = corps.saturating_add(1 + bas + 2).min(ecran.height);
    let zone = Rect {
        x: ecran.x + (ecran.width - largeur) / 2,
        y: ecran.y + (ecran.height - hauteur) / 2,
        width: largeur,
        height: hauteur,
    };
    frame.render_widget(Clear, zone);
    let bloc = cadre(titre);
    let dedans = bloc.inner(zone);
    frame.render_widget(bloc, zone);
    let [haut, touches] = Layout::vertical([Constraint::Min(0), Constraint::Length(bas)]).areas(dedans);
    frame.render_widget(Paragraph::new(Text::from(lignes)).wrap(Wrap { trim: false }), haut);
    frame.render_widget(Paragraph::new(consigne).wrap(Wrap { trim: false }), touches);
}

/// Une consigne de touches dont chaque groupe (« Échap : annuler ») ne se
/// coupe jamais en fin de ligne : ses espaces sont insécables (#769).
pub(crate) fn groupes(touches: &[&str]) -> String {
    touches.iter().map(|g| g.replace(' ', "\u{a0}")).collect::<Vec<_>>().join("   ")
}

/// Le nombre de lignes qu'occupe `ligne` repliée mot à mot à `largeur`.
pub(crate) fn repliees(ligne: &Line, largeur: u16) -> u16 {
    let largeur = usize::from(largeur.max(1));
    let texte: String = ligne.spans.iter().map(|s| s.content.as_ref()).collect();
    let (mut lignes, mut courante) = (1usize, 0usize);
    for mot in texte.split(' ') {
        let mot = Line::from(mot).width();
        let place = if courante == 0 { mot } else { courante + 1 + mot };
        if place <= largeur {
            courante = place;
        } else {
            if courante > 0 {
                lignes += 1;
            }
            // Un mot plus large que la fenêtre est coupé.
            lignes += mot.saturating_sub(1) / largeur;
            courante = (mot.saturating_sub(1) % largeur) + 1;
        }
    }
    u16::try_from(lignes).unwrap_or(u16::MAX)
}

/// Les touches de la liste des canaux : toutes ne tiennent pas sur la ligne d'aide.
const TOUCHES_DE_LA_LISTE: [(&str, &str); 20] = [
    ("Entrée", "ouvrir le canal choisi avec ↑ ↓"),
    ("Tab", "équipe suivante"),
    ("Ctrl+K", "aller à un canal par son nom"),
    ("Ctrl+G", "ouvrir le canal non lu suivant ; Ctrl+T : le canal d’avant"),
    ("/", "rechercher dans les messages"),
    ("p", "parcourir les canaux de l’équipe, en rejoindre un"),
    ("n et N", "nouveau message direct, et nouveau canal"),
    ("m et f", "vos mentions, et vos fils"),
    ("l", "liste des membres du canal"),
    ("i", "inviter quelqu’un dans le canal"),
    ("o", "fichiers du canal"),
    ("g", "vos rappels et messages enregistrés"),
    ("u", "marquer le canal comme non lu, ou comme lu"),
    ("+ et -", "mettre en favori, ou en basse priorité ; de nouveau : l’en retirer"),
    ("x", "quitter le canal, après confirmation"),
    ("a", "notifications du canal, et vos mots-clés"),
    ("z", "ne pas déranger : une mention ne sonne plus"),
    ("t", "montrer aux autres quand vous écrivez, ou non"),
    ("v et c", "vérifier cette session, et donner la clé de récupération"),
    ("d et q", "se déconnecter, et quitter la TUI"),
];

/// « Joindre un fichier » (Ctrl+F, #937) : la fin du chemin, s'il est long.
fn fenetre_jointe(frame: &mut Frame, jointe: &Jointe) {
    let place = usize::from(frame.area().width.saturating_sub(10).min(70)).max(1);
    let total = jointe.texte.chars().count();
    let visible: String = jointe.texte.chars().skip(total.saturating_sub(place)).collect();
    let mut lignes = vec![
        Line::from("Tapez le chemin du fichier, ou glissez-le dans le terminal.".dim()),
        Line::from(""),
        Line::from(vec![Span::raw("› "), Span::raw(visible), Span::raw("▏")]),
    ];
    if let Some(erreur) = &jointe.erreur {
        lignes.push(Line::from(erreur.clone().red()));
    }
    let consigne = Line::from(groupes(&["Entrée : envoyer", "Tab : compléter", "Échap : annuler"]).dim());
    fenetre(frame, "Joindre un fichier", lignes, consigne);
}

/// Les canaux de l'équipe (#936) : dix au plus autour du choisi, avec leur
/// nombre de membres et leur sujet.
fn fenetre_parcours(frame: &mut Frame, parcours: &Parcours, on_rejoint: bool) {
    let mut lignes =
        vec![Line::from(vec![Span::raw("› "), Span::raw(parcours.texte.clone()), Span::raw("▏")]), Line::from("")];
    let visibles = parcours.visibles();
    let etat = match &parcours.canaux {
        _ if parcours.erreur => Some("Les canaux de l’équipe n’ont pas pu être lus."),
        None => Some("Lecture des canaux…"),
        Some(_) if on_rejoint => Some("Entrée dans le canal…"),
        Some(tous) if tous.is_empty() => Some("Aucun canal dans cette équipe."),
        Some(_) if visibles.is_empty() => Some("Aucun canal ne porte ce nom."),
        Some(_) => None,
    };
    if let Some(etat) = etat {
        lignes.push(Line::from(etat.dim()));
    }
    let largeur = usize::from(frame.area().width.saturating_sub(6).min(74));
    let debut = parcours.choisi.saturating_sub(9);
    for (i, canal) in visibles.iter().enumerate().skip(debut).take(10) {
        let choisi = i == parcours.choisi;
        let ou = if canal.joined {
            "vous y êtes".to_owned()
        } else if !canal.ouvert() {
            "sur invitation".to_owned()
        } else {
            format!("{} membre{}", canal.member_count, if canal.member_count > 1 { "s" } else { "" })
        };
        // Une ligne par canal : le sujet est coupé à ce qui reste.
        let debut_de_ligne = format!("{} {}  {ou}", if choisi { "›" } else { " " }, canal.name);
        let reste = largeur.saturating_sub(Line::from(debut_de_ligne.as_str()).width() + 3);
        let sujet: String = canal.topic.split_whitespace().collect::<Vec<_>>().join(" ").chars().take(reste).collect();
        let suite = if sujet.is_empty() { ou } else { format!("{ou} · {sujet}") };
        let nom = Span::raw(format!("{} {}", if choisi { "›" } else { " " }, canal.name));
        let ligne = Line::from(vec![nom, Span::raw(format!("  {suite}")).dim()]);
        lignes.push(if choisi { ligne.reversed() } else { ligne });
    }
    let consigne = Line::from(groupes(&["Entrée : rejoindre ou ouvrir", "↑ ↓ : choisir", "Échap : fermer"]).dim());
    fenetre(frame, &format!("Canaux : {}", parcours.nom), lignes, consigne);
}

/// Celle des rapports d'erreur, dans une version qui peut en envoyer (#1697). Avec
/// elle, la liste remplit un terminal de 24 lignes.
const TOUCHE_DES_RAPPORTS: (&str, &str) = ("r", "rapports d’erreur : ce qui part, accepter ou couper");

fn fenetre_aide(frame: &mut Frame, rapports: bool) {
    let lignes = TOUCHES_DE_LA_LISTE
        .iter()
        .chain(rapports.then_some(&TOUCHE_DES_RAPPORTS))
        .map(|(touche, effet)| Line::from(vec![Span::raw(format!("{touche:<8}")).bold(), Span::raw(*effet)]))
        .collect();
    let titre = concat!("Touches · alpaga-tui ", env!("CARGO_PKG_VERSION"));
    fenetre(frame, titre, lignes, Line::from("Une touche pour fermer".dim()));
}

/// « Aller à » (Ctrl+K, #950).
fn fenetre_aller(frame: &mut Frame, appli: &Appli, aller: &Aller) {
    let lignes = liste_de_canaux(appli, aller, &appli.destinations(), |_| None);
    let consigne = Line::from(groupes(&["Entrée : ouvrir", "↑ ↓ : choisir", "Échap : fermer"]).dim());
    fenetre(frame, "Aller à un canal", lignes, consigne);
}

/// Le nom tapé, puis dix canaux au plus autour du choisi, avec leur équipe, ou
/// `refus` : pourquoi celui-ci ne peut pas être pris.
pub(crate) fn liste_de_canaux(
    appli: &Appli,
    aller: &Aller,
    canaux: &[&Canal],
    refus: impl Fn(&Canal) -> Option<&'static str>,
) -> Vec<Line<'static>> {
    let mut lignes =
        vec![Line::from(vec![Span::raw("› "), Span::raw(aller.texte.clone()), Span::raw("▏")]), Line::from("")];
    if canaux.is_empty() {
        lignes.push(Line::from("Aucun canal ne porte ce nom.".dim()));
    }
    let debut = aller.choisi.saturating_sub(9);
    for (i, canal) in canaux.iter().enumerate().skip(debut).take(10) {
        let ou = if let Some(refus) = refus(canal) {
            refus.to_owned()
        } else if canal.direct() {
            "message direct".to_owned()
        } else {
            canal
                .team_ids
                .first()
                .and_then(|id| appli.salons.teams.iter().find(|e| &e.id == id))
                .map_or_else(|| "autres canaux".to_owned(), |e| e.name.clone())
        };
        let nom = Span::raw(format!("{} {}", if i == aller.choisi { "›" } else { " " }, canal.name));
        let nom = if canal.non_lu() { nom.bold() } else { nom };
        let mut ligne = Line::from(vec![nom, Span::raw(format!("  {ou}")).dim()]);
        if i == aller.choisi {
            ligne = ligne.reversed();
        }
        lignes.push(ligne);
    }
    lignes
}

/// Une nouvelle conversation directe (#934) : la personne cherchée, puis le
/// premier message s'il n'y a pas encore de conversation avec elle.
fn fenetre_direct(frame: &mut Frame, direct: &Direct) {
    let mut lignes = Vec::new();
    let consigne = if let Some(personne) = &direct.a {
        lignes.push(Line::from(vec![Span::raw("À : "), Span::raw(personne.name.clone()).bold()]));
        lignes.push(Line::from("Aucune conversation avec cette personne : votre premier message la crée.".dim()));
        lignes.push(Line::from(""));
        lignes.push(Line::from(vec![Span::raw("› "), Span::raw(direct.message.clone()), Span::raw("▏")]));
        if direct.en_cours {
            lignes.push(Line::from("Envoi…".dim()));
        }
        groupes(&["Entrée : envoyer", "Échap : choisir une autre personne"])
    } else {
        lignes.push(Line::from(vec![Span::raw("› "), Span::raw(direct.texte.clone()), Span::raw("▏")]));
        lignes.push(Line::from(""));
        let etat = if direct.en_cours {
            Some("Recherche…")
        } else if direct.cherche.is_none() {
            Some("Tapez le nom ou l’adresse e-mail de la personne, puis Entrée.")
        } else if direct.personnes.is_empty() {
            Some("Aucune personne trouvée. Essayez l’adresse e-mail.")
        } else {
            None
        };
        if let Some(etat) = etat {
            lignes.push(Line::from(etat.dim()));
        }
        let debut = direct.choisi.saturating_sub(9);
        for (i, personne) in direct.personnes.iter().enumerate().skip(debut).take(10) {
            let choisie = i == direct.choisi;
            let mut spans = vec![Span::raw(format!("{} {}", if choisie { "›" } else { " " }, personne.name))];
            if personne.external {
                spans.push(Span::raw("  externe").dim());
            }
            let ligne = Line::from(spans);
            lignes.push(if choisie { ligne.reversed() } else { ligne });
        }
        groupes(&["Entrée : chercher, puis ouvrir", "↑ ↓ : choisir", "Échap : fermer"])
    };
    if let Some(erreur) = &direct.erreur {
        lignes.push(Line::from(""));
        lignes.push(Line::from(erreur.clone().red()));
    }
    fenetre(frame, "Nouvelle conversation directe", lignes, Line::from(consigne.dim()));
}

/// La vérification de cette session depuis un autre appareil.
fn fenetre_verification(frame: &mut Frame, etape: &Verification) {
    let lignes: Vec<Line<'static>> = match etape {
        Verification::Requested => vec![
            Line::from("Demande envoyée. Acceptez-la sur un autre appareil connecté à votre compte"),
            Line::from("(Alpaga, Tchap sur votre téléphone ou dans le navigateur)."),
        ],
        Verification::Accepted => vec![Line::from("Demande acceptée : la comparaison se prépare…")],
        Verification::Emojis { emojis } => {
            let mut l = vec![
                Line::from("Vérifiez que l’autre appareil affiche les mêmes emojis, dans le même ordre :"),
                Line::from(""),
            ];
            for emoji in emojis {
                l.push(Line::from(format!("  {}  {}", emoji.symbol, sas::nom(emoji.index, &emoji.description))));
            }
            l
        }
        Verification::Confirmed => vec![Line::from("Confirmé ici. En attente de l’autre appareil…")],
        Verification::Done => vec![Line::from("Session vérifiée. Les clés de l’historique arrivent.".green())],
        Verification::Cancelled { reason } => vec![Line::from(format!("Vérification arrêtée : {reason}").red())],
    };
    let consigne = match etape {
        Verification::Emojis { .. } => {
            Line::from(groupes(&["o : ils sont identiques", "n : ils diffèrent", "Échap : annuler"]).bold())
        }
        Verification::Done | Verification::Cancelled { .. } => Line::from("Une touche pour continuer".dim()),
        _ => Line::from("Échap : annuler".dim()),
    };
    fenetre(frame, "Vérification de cette session", lignes, consigne);
}

pub(crate) fn cadre(titre: &str) -> Block<'_> {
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
        Line::from("À la fin, cliquez sur « Continuer » si la page du serveur le demande."),
        Line::from("Le navigateur affiche « Connexion reçue » : la suite se fait ici."),
        Line::from("En secours, collez ici le lien de retour (fr.gouv.social.alpaga://…) :"),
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
    for section in appli.equipe.as_deref().map(|id| appli.sections(id)).unwrap_or_default() {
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

    if let Some(r) = &appli.recherche {
        recherche(frame, droite, appli, r);
        return;
    }
    if let Some(liste) = &appli.fils {
        fils(frame, droite, appli, liste);
        return;
    }
    if let Some(gardes) = &appli.gardes {
        crate::gardes::dessiner(frame, droite, appli, gardes);
        return;
    }
    if let Some(vue) = &appli.vue_epingles {
        crate::epingles::dessiner(frame, droite, appli, vue);
        return;
    }
    if let Some(partages) = &appli.partages {
        crate::partages::dessiner(frame, droite, appli, partages);
        return;
    }
    if let Some(liste) = &appli.mentions {
        mentions(frame, droite, appli, liste);
        return;
    }
    match (&appli.canal_ouvert, &appli.fil_ouvert) {
        (Some(canal), Some(fil)) => {
            let [gauche, droite] =
                Layout::horizontal([Constraint::Percentage(55), Constraint::Percentage(45)]).areas(droite);
            panneau(frame, gauche, appli, canal, appli.zone == Zone::Canal);
            panneau(frame, droite, appli, fil, appli.zone == Zone::Fil);
        }
        (Some(canal), None) => panneau(frame, droite, appli, canal, appli.zone == Zone::Canal),
        _ => accueil(frame, droite, appli, user_id, nom, verifiee),
    }
}

/// La recherche dans tout l'historique : le champ, puis les messages trouvés,
/// les plus récents d'abord, avec leur canal.
/// Le nom d'un canal, d'après la liste des salons.
pub(crate) fn nom_du_canal(appli: &Appli, room_id: &str) -> String {
    appli.salons.canal(room_id).map(|c| c.name.clone()).unwrap_or_else(|| "Canal inconnu".to_owned())
}

/// La vue « Fils » (#930) : les fils où l'on participe dans l'équipe ouverte
/// (#1650), non lus d'abord.
fn fils(frame: &mut Frame, zone: Rect, appli: &Appli, liste: &ListeFils) {
    let equipe = appli.equipe_des_fils().map(|e| format!(" : {}", e.name)).unwrap_or_default();
    let ailleurs = appli.equipes_aux_fils_non_lus();
    let bord = |titre: String| {
        let bord = Block::default().borders(Borders::ALL).title(format!(" {titre} "));
        if ailleurs.is_empty() {
            return bord;
        }
        bord.title_bottom(Line::from(format!(" ● Non lus aussi : {} ", ailleurs.join(", ")).bold()))
    };
    let affiches = appli.fils_affiches();
    if affiches.is_empty() {
        let etat = if !liste.recue || liste.en_cours {
            "Recherche des fils où vous participez…".to_owned()
        } else {
            appli.aucun_fil()
        };
        frame.render_widget(
            Paragraph::new(Line::from(etat.dim())).wrap(Wrap { trim: false }).block(bord(format!("Fils{equipe}"))),
            zone,
        );
        return;
    }
    let largeur = usize::from(zone.width.saturating_sub(6)).max(10);
    let maintenant = Local::now();
    let elements: Vec<ListItem> = affiches
        .iter()
        .map(|f| {
            let n = f.root.thread.as_ref().map_or(0, |t| t.count);
            let reponses = format!("{n} réponse{}", if n > 1 { "s" } else { "" });
            let marque = if f.unread { Span::raw("● ").bold() } else { Span::raw("  ") };
            let canal = Span::raw(nom_du_canal(appli, &f.room_id));
            let extrait: String = f
                .root
                .texte_lisible(false)
                .split_whitespace()
                .collect::<Vec<_>>()
                .join(" ")
                .chars()
                .take(largeur)
                .collect();
            ListItem::new(vec![
                Line::from(vec![
                    marque,
                    if f.unread { canal.bold() } else { canal },
                    Span::raw(format!("  {}  {reponses}", messages::heure(f.root.ts, maintenant))).dim(),
                ]),
                Line::from(vec![Span::raw(format!("  {} : ", f.root.sender_name)).dim(), Span::raw(extrait)]),
            ])
        })
        .collect();
    let titre = format!("Fils{equipe}{}", if liste.en_cours { " (recherche en cours…)" } else { "" });
    let liste_w = List::new(elements)
        .block(bord(titre))
        .highlight_symbol("› ")
        .highlight_style(Style::default().add_modifier(Modifier::REVERSED));
    let mut choix = ListState::default().with_selected(Some(liste.choisi.min(affiches.len() - 1)));
    frame.render_stateful_widget(liste_w, zone, &mut choix);
}

fn recherche(frame: &mut Frame, zone: Rect, appli: &Appli, r: &Recherche) {
    let [champ, liste] = Layout::vertical([Constraint::Length(3), Constraint::Min(1)]).areas(zone);
    let saisie = Line::from(vec![Span::raw(r.texte.clone()), Span::raw("▏")]);
    let ou = match r.portee() {
        Some(canal) => format!("Rechercher dans «\u{a0}{}\u{a0}»", nom_du_canal(appli, canal)),
        None => "Rechercher dans tous les canaux".to_owned(),
    };
    frame.render_widget(Paragraph::new(saisie).block(cadre(&ou)), champ);

    let etat = if r.en_cours.is_some() {
        Some("Recherche…".to_owned())
    } else if r.erreur {
        Some("La recherche a échoué. Réessayez avec Entrée.".to_owned())
    } else if r.cherche.is_none() {
        Some("Tapez un ou plusieurs mots, puis Entrée. Seuls les messages déjà lus ou remontés par cet appareil sont trouvés.".to_owned())
    } else if r.resultats.is_empty() {
        Some("Aucun message trouvé.".to_owned())
    } else {
        None
    };
    if let Some(etat) = etat {
        let lignes = vec![Line::from(etat.dim())];
        frame.render_widget(
            Paragraph::new(Text::from(lignes)).wrap(Wrap { trim: false }).block(cadre("Résultats")),
            liste,
        );
        return;
    }

    let nombre = r.resultats.len();
    let titre = if r.partiel {
        format!("Les {nombre} plus récents ; ajoutez un mot pour préciser")
    } else {
        format!("{nombre} résultat{}", if nombre > 1 { "s" } else { "" })
    };
    liste_de_messages(frame, liste, appli, &r.resultats, r.choisi, &titre);
}

/// Des messages d'un peu partout (résultats, mentions) : l'heure, l'auteur, le
/// canal, et le début du texte.
fn liste_de_messages(frame: &mut Frame, zone: Rect, appli: &Appli, liste: &[Resultat], choisi: usize, titre: &str) {
    let largeur = usize::from(zone.width.saturating_sub(6)).max(10);
    let maintenant = Local::now();
    let elements: Vec<ListItem> = liste
        .iter()
        .map(|m| {
            let canal = nom_du_canal(appli, &m.room_id);
            let lieu = if m.thread_root.is_some() { format!("{canal} · fil") } else { canal };
            let extrait: String =
                m.body.split_whitespace().collect::<Vec<_>>().join(" ").chars().take(largeur).collect();
            ListItem::new(vec![
                Line::from(vec![
                    Span::raw(messages::heure(m.ts, maintenant)).dim(),
                    Span::raw("  "),
                    Span::raw(m.sender_name.clone()).bold(),
                    Span::raw(format!("  {lieu}")).dim(),
                ]),
                Line::from(format!("  {extrait}")),
            ])
        })
        .collect();
    let liste_w = List::new(elements)
        .block(cadre(titre))
        .highlight_symbol("› ")
        .highlight_style(Style::default().add_modifier(Modifier::REVERSED));
    let mut choix = ListState::default().with_selected(Some(choisi));
    frame.render_stateful_widget(liste_w, zone, &mut choix);
}

/// La vue « Mentions » (#931) : les messages qui vous mentionnent, les plus
/// récents d'abord.
fn mentions(frame: &mut Frame, zone: Rect, appli: &Appli, liste: &ListeMentions) {
    let etat = if liste.erreur {
        Some("Les mentions n’ont pas pu être lues.")
    } else if !liste.recue {
        Some("Lecture des mentions…")
    } else if liste.mentions.is_empty() {
        Some("Aucune mention. Les messages qui vous mentionnent s’afficheront ici.")
    } else {
        None
    };
    match etat {
        Some(etat) => frame.render_widget(
            Paragraph::new(Line::from(etat.dim())).wrap(Wrap { trim: false }).block(cadre("Mentions")),
            zone,
        ),
        None => liste_de_messages(frame, zone, appli, &liste.mentions, liste.choisi, "Mentions"),
    }
}

/// Aucun canal ouvert : qui est connecté, et le canal choisi.
fn accueil(frame: &mut Frame, zone: Rect, appli: &Appli, user_id: &str, nom: &str, verifiee: bool) {
    let mut lignes = vec![Line::from(vec![
        Span::raw("Connecté : "),
        Span::raw(nom.to_owned()).bold(),
        Span::raw(format!(" ({user_id})")),
    ])];
    if !verifiee {
        lignes.push(Line::from("Cette session n’est pas encore vérifiée : v pour la vérifier par emojis.".yellow()));
    }
    if matches!(appli.session, Session::Ready { keys_missing: true, .. }) {
        lignes.push(Line::from(
            "Une partie de l’historique chiffré reste illisible : c pour saisir votre clé de récupération.".yellow(),
        ));
    }
    lignes.push(Line::from(""));
    match appli.canaux().into_iter().find(|c| appli.canal.as_deref() == Some(c.id.as_str())) {
        Some(canal) => {
            lignes.push(Line::from(vec![Span::raw(canal.name.clone()).bold(), Span::raw("  Entrée pour l’ouvrir")]));
        }
        None => lignes.push(Line::from("Aucun canal dans cette équipe.")),
    }
    if appli.confirmer_deconnexion {
        lignes.push(Line::from(""));
        lignes.push(Line::from("Se déconnecter ? o : oui, autre touche : non".bold()));
    }
    frame.render_widget(Paragraph::new(Text::from(lignes)).wrap(Wrap { trim: false }).block(cadre("Alpaga")), zone);
}

/// Un canal ou un fil ouvert : ses messages, du plus ancien au plus récent, et
/// la zone de saisie. Les derniers messages restent en bas ; un message choisi
/// au-dessus reste visible.
fn panneau(frame: &mut Frame, zone: Rect, appli: &Appli, vue: &Vue, actif: bool) {
    let titre = match &vue.thread_root {
        Some(_) => "Fil".to_owned(),
        None => {
            let nom = appli.salons.canal(&vue.room_id).map(|c| c.name.clone()).unwrap_or_else(|| "Canal".to_owned());
            appli.epingles.compte(&vue.room_id).map_or(nom.clone(), |compte| format!("{nom} · {compte}"))
        }
    };
    let mut bloc = cadre(&titre);
    if actif {
        bloc = bloc.border_style(Style::default().add_modifier(Modifier::BOLD));
    }
    let interieur = bloc.inner(zone);
    frame.render_widget(bloc, zone);
    let bandeau = appli.bandeau_autour(vue).or_else(|| appli.bandeau(vue));
    let place = bandeau.as_ref().map_or(0, |l| repliees(l, interieur.width));
    // La saisie grandit avec le texte (#1766), jusqu'à un tiers de l'écran, son bord compris.
    let ecrite = actif.then(|| {
        let largeur = usize::from(interieur.width);
        appli.largeur_de_saisie.set(largeur);
        let hauteur = usize::from(frame.area().height / 3).saturating_sub(1);
        crate::curseur::saisie(&appli.brouillon, appli.curseur(), largeur, hauteur)
    });
    let rangees = ecrite.as_ref().map_or(1, |s| u16::try_from(s.rangees.len()).unwrap_or(1));
    let [annonce, haut, bas] =
        Layout::vertical([Constraint::Length(place), Constraint::Min(1), Constraint::Length(rangees + 1)])
            .areas(interieur);
    if let Some(bandeau) = bandeau {
        frame.render_widget(Paragraph::new(bandeau).wrap(Wrap { trim: false }), annonce);
    }

    let largeur = usize::from(haut.width.saturating_sub(1));
    let visibles = crate::page::lignes_visibles(vue, largeur, usize::from(haut.height));
    frame.render_widget(Paragraph::new(Text::from(visibles)), haut);

    let consigne = if actif && appli.edition.is_some() {
        "Modifier le message".to_owned()
    } else if let Some(cite) = appli.cite().filter(|_| actif) {
        format!("Répondre à {} : {}", cite.nom, cite.extrait)
    } else if vue.thread_root.is_some() {
        "Répondre dans le fil".to_owned()
    } else {
        "Message".to_owned()
    };
    let mut saisie = Block::default().borders(Borders::TOP).title(format!(" {consigne} "));
    if let Some(texte) = appli.a_dire_sur_la_saisie(&vue.room_id, vue.thread_root.as_deref()) {
        saisie = saisie.title(Line::from(format!(" {texte} ").italic()).right_aligned());
    }
    let zone_saisie = saisie.inner(bas);
    frame.render_widget(saisie, bas);
    if let Some(ecrite) = ecrite {
        // Une personne citée est en couleur : elle sera prévenue (#1118).
        let citees = appli.edition.as_ref().map_or(&appli.citees, |e| &e.citees);
        let places = crate::citations::places(&appli.brouillon, citees);
        let montrer = |(i, signe)| {
            let signe = Span::raw(signe);
            if places.iter().any(|p| p.contains(&i)) { signe.cyan().bold() } else { signe }
        };
        let visible: Vec<Line> =
            ecrite.rangees.into_iter().map(|r| r.into_iter().map(montrer).collect::<Line>()).collect();
        let case = |n: usize| u16::try_from(n).unwrap_or(0);
        frame.render_widget(Paragraph::new(visible), zone_saisie);
        frame.set_cursor_position((zone_saisie.x + case(ecrite.colonne), zone_saisie.y + case(ecrite.rangee)));
        crate::mentionner::dessiner(frame, haut, appli);
    }
}

/// Le début d'un texte, sur une seule ligne.
pub(crate) fn extrait(texte: &str, longueur: usize) -> String {
    let texte = texte.split_whitespace().collect::<Vec<_>>().join(" ");
    if texte.chars().count() <= longueur {
        return texte;
    }
    format!("{}…", texte.chars().take(longueur.saturating_sub(1)).collect::<String>())
}

/// Les touches du message choisi : modifier et supprimer si c'est le sien
/// (#932), les réactions rapides (#929), son fil.
fn aide_du_message(appli: &Appli) -> String {
    let Some(message) = appli.en_main() else { return String::new() };
    // Le clavier d'un Mac portable n'a pas de touche Suppr.
    let supprimer = if cfg!(target_os = "macos") { "fn+⌫ : supprimer" } else { "Suppr : supprimer" };
    if message.en_echec() {
        return ["r : renvoyer", supprimer].join("   ");
    }
    let mut touches = Vec::new();
    if appli.zone == Zone::Canal {
        touches.push("Entrée : son fil");
    }
    if message.gardable() {
        touches.push("a : répondre");
    }
    if message.transferable() {
        touches.push("t : transférer");
    }
    if message.a_un_lien() {
        touches.push("o : ouvrir le lien");
    }
    if message.copiable() {
        touches.push("c : copier");
    }
    if let Some(epingler) = appli.epinglage() {
        touches.push(if epingler { "p : épingler" } else { "p : retirer des épinglés" });
    }
    if message.votable() {
        touches.push("v : voter");
    }
    if message.cloturable() {
        touches.push("c : clore");
    }
    if message.enregistrable() {
        if message.attachment.as_ref().is_some_and(|a| crate::ouverture::ouvrable(&a.name)) {
            touches.push("f : ouvrir le fichier");
        }
        touches.push("s : télécharger");
    }
    if message.modifiable() {
        touches.push("e : modifier");
    }
    if message.supprimable() {
        touches.push(supprimer);
    }
    if message.gardable() {
        touches.extend(["g : enregistrer", "r : rappel", "l : copier le lien du message"]);
    }
    touches.push("1 👍  2 ❤️  3 😂  4 🎉  5 👀  6 ✅");
    if message.gardable() {
        touches.push("+ : autre réaction");
    }
    touches.join("   ")
}

/// Un canal dans la liste : en gras s'il a du non-lu, ses mentions en rouge,
/// « fils » s'il a des réponses non lues dans ses fils.
fn ligne_de_canal(canal: &Canal) -> Line<'static> {
    let prefixe = match canal {
        c if c.est_une_equipe() => "Équipe ",
        c if c.direct() => "@ ",
        _ => "# ",
    };
    let nom = format!("{prefixe}{}", canal.name);
    let mut morceaux = vec![if canal.invited {
        Span::raw(nom).italic()
    } else if canal.non_lu() {
        Span::raw(nom).bold()
    } else {
        Span::raw(nom)
    }];
    // En sourdine, il passe en retrait, comme sur le bureau.
    if canal.notify == Some(NotifyMode::Mute) {
        morceaux = morceaux.into_iter().map(|m| m.dim()).collect();
    }
    if canal.mentions > 0 {
        morceaux.push(Span::raw(format!("  {}", canal.mentions)).red().bold());
    }
    if !canal.unread_threads.is_empty() {
        morceaux.push(Span::raw("  fils").dim());
    }
    Line::from(morceaux)
}

#[cfg(test)]
mod tests {
    use ratatui::{Terminal, backend::TestBackend};

    use super::*;
    use crate::etat::Emoji;

    /// Un terminal étroit (#769) : l'en-tête se replie, la consigne des
    /// touches reste dans la fenêtre.
    #[test]
    fn consigne_visible_en_largeur_etroite() {
        let mut appli = Appli::new();
        let emojis = (0..7).map(|i| Emoji { index: i, symbol: "🐶".into(), description: "Dog".into() }).collect();
        appli.verification = Some(Verification::Emojis { emojis });
        for (largeur, hauteur) in [(60, 24), (44, 24), (30, 24), (80, 16)] {
            let mut terminal = Terminal::new(TestBackend::new(largeur, hauteur)).unwrap();
            terminal.draw(|frame| dessiner(frame, &appli)).unwrap();
            let tampon = terminal.backend().buffer();
            let cases: Vec<&str> = tampon.content().iter().map(|case| case.symbol()).collect();
            let ecran = cases.chunks(usize::from(largeur)).map(|l| l.concat()).collect::<Vec<_>>().join("\n");
            let ecran = ecran.replace('\u{a0}', " ");
            for groupe in ["o : ils sont identiques", "n : ils diffèrent", "Échap : annuler"] {
                assert!(ecran.contains(groupe), "« {groupe} » absent ou coupé en {largeur}×{hauteur} :\n{ecran}");
            }
        }
    }

    fn ecran(appli: &Appli) -> String {
        let mut terminal = Terminal::new(TestBackend::new(120, 30)).unwrap();
        terminal.draw(|frame| dessiner(frame, appli)).unwrap();
        let cases: Vec<&str> = terminal.backend().buffer().content().iter().map(|case| case.symbol()).collect();
        cases.chunks(120).map(|l| l.concat()).collect::<Vec<_>>().join("\n").replace('\u{a0}', " ")
    }

    /// Un message refusé (#1997) se renvoie ou se retire, dans un canal et dans un fil.
    #[test]
    fn message_en_echec() {
        use crate::etat::Action;
        use crossterm::event::{KeyCode, KeyEvent};

        for fil in [None, Some("$racine".to_owned())] {
            let mut appli = Appli::new();
            appli.session = Session::Ready {
                user_id: "@agent:serveur".into(),
                display_name: "Agent".into(),
                verified: true,
                keys_missing: false,
            };
            appli.recevoir("rooms", r#"{"channels": [{"id": "!s", "name": "salon", "kind": "team"}]}"#);
            appli.touche(KeyEvent::from(KeyCode::Enter));
            let messages = |appli: &mut Appli, fil: &Option<String>, etat: Option<&str>| {
                let timeline = serde_json::json!({"roomId": "!s", "threadRoot": fil, "items": [
                    {"id": "r", "eventId": "$racine", "kind": "text", "body": "racine"},
                    {"id": "m", "own": true, "kind": "text", "body": "Trop tard", "sendState": etat}]});
                appli.recevoir("timeline", &timeline.to_string());
            };
            if fil.is_some() {
                messages(&mut appli, &None, None);
                appli.touche(KeyEvent::from(KeyCode::Up));
                appli.touche(KeyEvent::from(KeyCode::Up));
                appli.touche(KeyEvent::from(KeyCode::Enter));
                assert_eq!(appli.zone, Zone::Fil);
            }
            messages(&mut appli, &fil, Some("failed"));
            appli.touche(KeyEvent::from(KeyCode::Up));
            let vu = ecran(&appli);
            assert!(vu.contains("r : renvoyer") && vu.contains(": supprimer") && !vu.contains("son fil"), "{vu}");
            let renvoi = Action::Renvoyer { room_id: "!s".into(), thread_root: fil.clone(), id: "m".into() };
            assert_eq!(appli.touche(KeyEvent::from(KeyCode::Char('r'))), Some(renvoi));

            appli.touche(KeyEvent::from(KeyCode::Delete));
            let vu = ecran(&appli);
            assert!(vu.contains("Il n’est jamais parti") && !vu.contains("tout le monde"), "{vu}");
            let action = appli.touche(KeyEvent::from(KeyCode::Char('o')));
            let Some(Action::Supprimer(retrait)) = action else { panic!("{action:?}") };
            assert!(retrait.jamais_parti);
            assert_eq!((retrait.event_id.as_str(), &retrait.thread_root), ("m", &fil));

            // En train de partir, il n'y a rien à en faire : « r » s'écrit.
            messages(&mut appli, &fil, Some("sending"));
            assert_eq!(appli.touche(KeyEvent::from(KeyCode::Delete)), None);
            assert!(appli.suppression.is_none());
            appli.touche(KeyEvent::from(KeyCode::Char('r')));
            assert_eq!(appli.brouillon, "r");
        }
    }

    /// « f » n'est proposé que pour un fichier qui peut s'ouvrir (#1890).
    #[test]
    fn ouvrir_dans_l_aide() {
        use crossterm::event::{KeyCode, KeyEvent};

        for (nom, ouvrable) in [("note.pdf", true), ("photo.jpg", true), ("note.odt", false)] {
            let mut appli = Appli::new();
            appli.session = Session::Ready {
                user_id: "@agent:serveur".into(),
                display_name: "Agent".into(),
                verified: true,
                keys_missing: false,
            };
            appli.recevoir("rooms", r#"{"channels": [{"id": "!s", "name": "salon", "kind": "team"}]}"#);
            appli.touche(KeyEvent::from(KeyCode::Enter));
            let timeline = serde_json::json!({"roomId": "!s", "items": [{"id": "f", "eventId": "$f",
                "kind": "file", "body": nom, "attachment": {"name": nom}}]});
            appli.recevoir("timeline", &timeline.to_string());
            appli.touche(KeyEvent::from(KeyCode::Up));
            let vu = ecran(&appli);
            assert!(vu.contains("s : télécharger"), "{nom} : {vu}");
            assert_eq!(vu.contains("f : ouvrir le fichier"), ouvrable, "{nom} : {vu}");
        }
    }

    /// Son message choisi (#932) : les touches, la saisie qui le modifie, la
    /// demande avant de le supprimer, puis un refus du moteur.
    #[test]
    fn modification_et_suppression_a_l_ecran() {
        use crossterm::event::{KeyCode, KeyEvent};

        let mut appli = Appli::new();
        appli.session = Session::Ready {
            user_id: "@agent:serveur".into(),
            display_name: "Agent".into(),
            verified: true,
            keys_missing: false,
        };
        let rooms = r#"{"channels": [{"id": "!s", "name": "salon", "kind": "team"}]}"#;
        appli.recevoir("rooms", rooms);
        appli.touche(KeyEvent::from(KeyCode::Enter));
        let timeline = r#"{"roomId": "!s", "items": [{"id": "m", "eventId": "$m", "own": true, "kind": "text",
            "senderName": "Agent", "body": "Bonjour\nà tous"}]}"#;
        appli.recevoir("timeline", timeline);
        appli.touche(KeyEvent::from(KeyCode::Up));
        assert!(ecran(&appli).contains("e : modifier"), "{}", ecran(&appli));
        appli.touche(KeyEvent::from(KeyCode::Char('e')));
        let vu = ecran(&appli);
        assert!(vu.contains("Modifier le message") && vu.matches("à tous").count() == 2, "{vu}");
        appli.touche(KeyEvent::from(KeyCode::Esc));
        appli.touche(KeyEvent::from(KeyCode::Delete));
        let vu = ecran(&appli);
        assert!(vu.contains("Supprimer ce message ?") && vu.contains("o : supprimer"), "{vu}");
        appli.recevoir(crate::etat::AVIS, r#"{"avis": "Message non supprimé : refus"}"#);
        assert!(ecran(&appli).contains("Message non supprimé : refus"));
    }

    /// Certains caractères invisibles (#1621) : aucun ne reste à l'écran, d'où que
    /// vienne le texte, et les lettres y sont toutes.
    #[test]
    fn caracteres_invisibles() {
        use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
        use serde_json::json;

        let commandes: Vec<char> = ('\u{202A}'..='\u{202E}').chain('\u{2066}'..='\u{2069}').collect();
        // Une devant chaque lettre, à tour de rôle, et une à la fin.
        let seme = |mot: &str| -> String {
            let lettres: String = commandes.iter().cycle().zip(mot.chars()).flat_map(|(x, c)| [*x, c]).collect();
            format!("{lettres}{}", commandes[4])
        };
        let voir = |appli: &Appli, attendus: &[&str]| {
            let mut terminal = Terminal::new(TestBackend::new(140, 40)).unwrap();
            terminal.draw(|frame| dessiner(frame, appli)).unwrap();
            let vu: String = terminal.backend().buffer().content().iter().map(|case| case.symbol()).collect();
            assert!(!vu.contains(commandes.as_slice()), "{vu:?}");
            for attendu in attendus {
                assert!(vu.contains(attendu), "« {attendu} » absent : {vu}");
            }
        };
        let mut appli = Appli::new();
        appli.session = Session::Ready {
            user_id: "@agent:serveur".into(),
            display_name: "Agent".into(),
            verified: true,
            keys_missing: false,
        };
        let salons = json!({ "teams": [{ "id": "!e", "name": seme("Cabinet") }], "channels": [
            { "id": "!s", "teamIds": ["!e"], "name": seme("projet"), "kind": "team", "section": "perso" },
            { "id": "!i", "name": seme("Atelier"), "kind": "equipe", "invited": true, "topic": seme("Sujet"),
              "inviter": seme("Dominique") }],
            "sections": [{ "id": "perso", "name": seme("RANGE") }], "sectionOrder": ["perso"] });
        appli.recevoir("rooms", &salons.to_string());
        appli.equipe = Some("!e".into());
        appli.canal = Some("!s".into());
        appli.touche(KeyCode::Enter.into());
        let message = |id: &str, corps: &str| {
            json!({ "id": id, "eventId": id, "kind": "text", "sender": "@c:s", "senderName": seme("Camille"),
                    "ts": 1_766_000_000_000u64, "body": corps })
        };
        let mut cite = message("$b", &seme("réponse"));
        cite["replyTo"] = json!({ "senderName": seme("Sacha"), "excerpt": seme("extrait") });
        let mut fichier = message("$c", "");
        fichier["kind"] = "file".into();
        fichier["attachment"] = json!({ "name": "note.pdf" });
        let items = [message("$a", &seme("مرحبا שלום")), cite, fichier];
        appli.recevoir("timeline", &json!({ "roomId": "!s", "items": items }).to_string());
        voir(
            &appli,
            &[
                "Cabinet",
                "projet",
                "RANGE",
                "Atelier",
                "Camille",
                "مرحبا שלום",
                "Sacha",
                "extrait",
                "réponse",
                "note.pdf",
            ],
        );
        // Un avis, ce qu'on tape, une fenêtre, les épinglés.
        appli.recevoir(crate::etat::AVIS, &json!({ "avis": seme("refusé") }).to_string());
        voir(&appli, &["refusé"]);
        appli.coller(&seme("brouillon"));
        appli.recevoir("pins", &json!({ "roomId": "!s", "items": [message("$a", &seme("épingle"))] }).to_string());
        appli.touche(KeyEvent::new(KeyCode::Char('e'), KeyModifiers::CONTROL));
        voir(&appli, &["épingle", "Camille"]);
        appli.touche(KeyCode::Esc.into());
        voir(&appli, &["brouillon"]);
        appli.touche(KeyCode::Esc.into());
        appli.canal = Some("!i".into());
        appli.touche(KeyCode::Enter.into());
        voir(&appli, &["Dominique", "Sujet"]);
    }

    /// Les canaux de l'équipe et une invitation (#936), dans un petit terminal.
    #[test]
    fn parcours_et_invitation() {
        let mut appli = Appli::new();
        appli.session = Session::Ready {
            user_id: "@agent:serveur".into(),
            display_name: "Agent".into(),
            verified: true,
            keys_missing: false,
        };
        let rooms = r#"{"teams": [{"id": "!e", "name": "Équipe"}],
            "channels": [{"id": "!i", "teamIds": ["!e"], "name": "Projet", "kind": "team", "invited": true}]}"#;
        appli.recevoir("rooms", rooms);
        let voir = |appli: &Appli| {
            let mut terminal = Terminal::new(TestBackend::new(60, 20)).unwrap();
            terminal.draw(|frame| dessiner(frame, appli)).unwrap();
            let vu: String = terminal.backend().buffer().content().iter().map(|case| case.symbol()).collect();
            vu.replace('\u{a0}', " ")
        };
        appli.touche(crossterm::event::KeyCode::Enter.into());
        let vu = voir(&appli);
        assert!(vu.contains("On vous invite dans ce canal") && vu.contains("r : refuser"), "{vu}");
        appli.touche(crossterm::event::KeyCode::Esc.into());
        appli.touche(crossterm::event::KeyCode::Char('p').into());
        assert!(voir(&appli).contains("Lecture des canaux…"));
        let sujet = "Un sujet bien trop long pour tenir sur la ligne de son canal";
        let canaux =
            serde_json::json!([{"id": "!z", "name": "Écoles", "topic": sujet, "memberCount": 12, "kind": "team"}]);
        appli.recevoir(crate::etat::PARCOURS, &serde_json::json!({"equipe": "!e", "canaux": canaux}).to_string());
        let vu = voir(&appli);
        assert!(vu.contains("› Écoles  12 membres · Un sujet") && !vu.contains("son canal"), "{vu}");
    }

    /// « ? » : chaque touche de la liste a sa ligne, dans un petit terminal aussi.
    #[test]
    fn aide_de_la_liste() {
        let mut appli = Appli::new();
        appli.session = Session::Ready {
            user_id: "@agent:serveur".into(),
            display_name: "Agent".into(),
            verified: true,
            keys_missing: false,
        };
        appli.aide = true;
        let mut terminal = Terminal::new(TestBackend::new(80, 24)).unwrap();
        terminal.draw(|frame| dessiner(frame, &appli)).unwrap();
        let vu: String = terminal.backend().buffer().content().iter().map(|case| case.symbol()).collect();
        for (_, effet) in TOUCHES_DE_LA_LISTE {
            assert!(vu.contains(effet), "« {effet} » absent");
        }
        assert!(vu.contains("Une touche pour fermer"));
    }

    /// Chaque saisie donne la touche qui va à la ligne partout (#1835) : le
    /// Terminal du Mac, sans réglage, prend Alt+Entrée pour Entrée, qui envoie.
    #[test]
    fn aide_de_la_saisie() {
        use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
        let mut appli = Appli::new();
        appli.recevoir("session", r#"{"kind": "ready", "userId": "@agent:exemple.fr", "displayName": "Agent"}"#);
        appli.recevoir("rooms", r#"{"channels": [{"id": "!a", "name": "alpha", "kind": "team"}]}"#);
        appli.touche(KeyCode::Enter.into());
        let timeline =
            r#"{"roomId": "!a", "items": [{"id": "m", "eventId": "$m", "kind": "text", "body": "x", "own": true}]}"#;
        appli.recevoir("timeline", timeline);
        let verifier = |appli: &Appli, entree: &str| {
            let mut terminal = Terminal::new(TestBackend::new(80, 24)).unwrap();
            terminal.draw(|frame| dessiner(frame, appli)).unwrap();
            let vu: String = terminal.backend().buffer().content().iter().map(|case| case.symbol()).collect();
            assert!(vu.contains(&format!("Entrée : {entree}   Ctrl+J : à la ligne")) && !vu.contains("Alt+"), "{vu}");
        };
        verifier(&appli, "envoyer");
        appli.coller("un\ndeux");
        verifier(&appli, "envoyer");
        appli.touche(KeyEvent::new(KeyCode::Char('u'), KeyModifiers::CONTROL));

        appli.touche(KeyCode::Up.into());
        appli.touche(KeyCode::Char('a').into());
        verifier(&appli, "envoyer la réponse");
        appli.touche(KeyCode::Esc.into());
        appli.touche(KeyCode::Up.into());
        appli.touche(KeyCode::Char('e').into());
        verifier(&appli, "enregistrer la modification");
        appli.touche(KeyCode::Esc.into());
        appli.touche(KeyCode::Up.into());
        appli.touche(KeyCode::Enter.into());
        assert_eq!(appli.zone, Zone::Fil);
        verifier(&appli, "répondre dans le fil");
    }

    /// Un extrait de code reçu garde son retrait à l'écran (#1840).
    #[test]
    fn tabulations_recues() {
        let mut appli = Appli::new();
        appli.recevoir("session", r#"{"kind": "ready", "userId": "@agent:exemple.fr", "displayName": "Agent"}"#);
        appli.recevoir("rooms", r#"{"channels": [{"id": "!a", "name": "alpha", "kind": "team"}]}"#);
        appli.touche(crossterm::event::KeyCode::Enter.into());
        let code =
            r#"{"roomId": "!a", "items": [{"id": "m", "kind": "text", "body": "un\tdeux\n\tfin\n  deux espaces"}]}"#;
        appli.recevoir("timeline", code);
        let mut terminal = Terminal::new(TestBackend::new(80, 24)).unwrap();
        terminal.draw(|frame| dessiner(frame, &appli)).unwrap();
        let ecran = terminal.backend().to_string();
        // Le cadre, puis les deux colonnes de tout message.
        for ligne in ["│  un    deux ", "│      fin ", "│    deux espaces "] {
            assert!(ecran.contains(ligne), "{ligne:?} manque :\n{ecran}");
        }
    }

    #[test]
    fn lignes_repliees() {
        assert_eq!(repliees(&Line::from("abc def"), 10), 1);
        assert_eq!(repliees(&Line::from("abc def"), 5), 2);
        assert_eq!(repliees(&Line::from(""), 5), 1);
        assert_eq!(repliees(&Line::from("abcdefghij"), 4), 3);
        assert_eq!(repliees(&Line::from("ab abcdefghij"), 4), 4);
        // Les groupes d'une consigne passent à la ligne d'un bloc.
        let consigne = Line::from(groupes(&["o : ils sont identiques", "n : ils diffèrent", "Échap : annuler"]));
        assert_eq!(repliees(&consigne, 54), 2);
        assert_eq!(repliees(&consigne, 30), 3);
    }
}
