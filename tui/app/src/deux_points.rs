//! Un emoji par son nom dans la saisie (#1977) : « :pou » en propose, dans la
//! liste des mentions (`mentionner.rs`), et un code entier, « :+1: », devient son
//! emoji. Mêmes règles que le bureau (`emojiQuery` et `emojiCodeBefore`,
//! `src/lib/emoji.ts`) : ni dans une heure, ni dans une adresse, ni dans du code.

use crate::{etat::Appli, reactions::du_code};

fn du_nom(c: char) -> bool {
    c.is_alphanumeric() || matches!(c, '_' | '+' | '-')
}

/// Devant les deux-points : rien, un blanc ou une ouverture, hors du code.
fn ouvre(avant: &str) -> bool {
    let libre =
        avant.chars().next_back().is_none_or(|c| c.is_whitespace() || matches!(c, '(' | '[' | '{' | '«' | '"' | '“'));
    libre && !dans_du_code(avant)
}

/// Après ce texte, on est dans un bloc « ``` » ou dans un code en ligne.
fn dans_du_code(avant: &str) -> bool {
    let blocs = avant.lines().filter(|l| l.trim_start_matches([' ', '\t']).starts_with("```")).count();
    let ligne = avant.rsplit('\n').next().unwrap_or_default();
    blocs % 2 == 1 || ligne.matches('`').count() % 2 == 1
}

/// Le nom d'emoji qui se tape à la fin de ce texte, celui d'avant le curseur, et
/// la place de ses deux-points : deux signes au moins, « :po ».
pub(crate) fn en_cours(texte: &str) -> Option<(usize, &str)> {
    let debut = texte.rfind(':')?;
    let nom = &texte[debut + 1..];
    let permis = (2..=40).contains(&nom.chars().count()) && nom.chars().all(du_nom);
    (permis && ouvre(&texte[..debut])).then_some((debut, nom))
}

/// Le code entier qui finit ce texte, « :+1: » : sa place et son emoji.
fn code_entier(texte: &str) -> Option<(usize, &'static str)> {
    let tape = texte.strip_suffix(':')?;
    let debut = tape.rfind(':')?;
    let code = &tape[debut + 1..];
    let permis = !code.is_empty() && code.chars().all(du_nom) && ouvre(&texte[..debut]);
    du_code(code).filter(|_| permis).map(|emoji| (debut, emoji))
}

/// Ce qui reste d'un code après le curseur, deux-points final compris, en octets.
pub(crate) fn fin_du_code(apres: &str) -> usize {
    let nom = apres.find(|c| !du_nom(c)).unwrap_or(apres.len());
    nom + usize::from(apres[nom..].starts_with(':'))
}

impl Appli {
    /// Les deux-points qui ferment un code viennent d'être tapés : son emoji le
    /// remplace. Pas en effaçant ni en collant un texte, ni après Échap.
    pub(crate) fn convertir_le_code(&mut self, avant: &str) {
        let curseur = self.curseur();
        if self.brouillon.len() != avant.len() + 1 {
            return;
        }
        let Some((debut, emoji)) = code_entier(&self.brouillon[..curseur]) else { return };
        if self.proposition.as_ref().is_some_and(|p| p.emoji && p.fermee && p.debut == debut) {
            return;
        }
        self.retirer(debut..curseur);
        self.ecrire_au_curseur(emoji);
    }
}

#[cfg(test)]
mod tests {
    use crossterm::event::KeyCode;
    use ratatui::{Terminal, backend::TestBackend};

    use super::*;
    use crate::{
        etat::{Action, Session},
        mentionner::Choix,
    };

    fn ouvert() -> Appli {
        let mut appli = Appli::new();
        appli.session = Session::Ready {
            user_id: "@agent:serveur".into(),
            display_name: "Agent".into(),
            verified: true,
            keys_missing: false,
        };
        let rooms = serde_json::json!({"channels": [{"id": "!s", "name": "salon", "kind": "team"}]});
        appli.recevoir("rooms", &rooms.to_string());
        appli.touche(KeyCode::Enter.into());
        appli
    }

    fn taper(appli: &mut Appli, texte: &str) -> Vec<Action> {
        texte.chars().filter_map(|c| appli.touche(KeyCode::Char(c).into())).collect()
    }

    fn envoye(appli: &mut Appli) -> Option<String> {
        match appli.touche(KeyCode::Enter.into()) {
            Some(Action::Envoyer { texte, .. }) => Some(texte),
            _ => None,
        }
    }

    #[test]
    fn nom_en_cours() {
        assert_eq!(en_cours("Bravo :pou"), Some((6, "pou")));
        assert_eq!(en_cours("(:+1"), Some((1, "+1")));
        assert_eq!(en_cours("`a` :pou"), Some((4, "pou")));
        for texte in [
            ":p",
            "Objet :",
            "Objet : demain",
            "à 14:30",
            "https://exemple",
            "mot:pou",
            ":pou ",
            "`:pou",
            "```\n:pou",
            ":pou:",
        ] {
            assert_eq!(en_cours(texte), None, "{texte:?}");
        }
    }

    #[test]
    fn emoji_choisi_dans_la_liste() {
        let mut appli = ouvert();
        assert_eq!(taper(&mut appli, "Bravo :pou"), [], "les membres ne se lisent pas");
        let signes: Vec<_> = appli.propositions();
        assert!(matches!(signes[0], Choix::Emoji { signe: "👍", .. }), "{signes:?}");
        let mut terminal = Terminal::new(TestBackend::new(100, 24)).unwrap();
        terminal.draw(|frame| crate::vue::dessiner(frame, &appli)).unwrap();
        let vu: String = terminal.backend().buffer().content().iter().map(|case| case.symbol()).collect();
        for attendu in [" Emoji ", "pouce vers le haut", "Échap : fermer la liste"] {
            assert!(vu.contains(attendu), "« {attendu} » absent : {vu}");
        }
        assert_eq!(envoye(&mut appli), None, "Entrée insère, sans envoyer");
        assert_eq!(appli.brouillon, "Bravo 👍 ");
        assert_eq!(envoye(&mut appli).as_deref(), Some("Bravo 👍"));

        // ↓ et Tab, le curseur au milieu du code : sa fin part aussi.
        taper(&mut appli, ":pouce");
        appli.touche(KeyCode::Left.into());
        appli.touche(KeyCode::Left.into());
        taper(&mut appli, "c");
        appli.touche(KeyCode::Backspace.into());
        let Choix::Emoji { signe, .. } = appli.propositions()[1] else { panic!() };
        appli.touche(KeyCode::Down.into());
        appli.touche(KeyCode::Tab.into());
        assert_eq!(appli.brouillon, format!("{signe} "));
    }

    #[test]
    fn code_entier_converti() {
        let mut appli = ouvert();
        taper(&mut appli, "Merci :+1:");
        assert_eq!(appli.brouillon, "Merci 👍");
        assert!(appli.propositions().is_empty());
        taper(&mut appli, " :ThumbsUp:");
        assert_eq!(appli.brouillon, "Merci 👍 👍");
        // Un mot-clé n'est pas un code.
        taper(&mut appli, " :bas: :inconnu:");
        assert_eq!(appli.brouillon, "Merci 👍 👍 :bas: :inconnu:");
    }

    #[test]
    fn code_laisse_tel_quel() {
        // Après Échap, et sans fermer le canal.
        let mut appli = ouvert();
        taper(&mut appli, ":+1");
        appli.touche(KeyCode::Esc.into());
        taper(&mut appli, ":");
        assert_eq!(appli.brouillon, ":+1:");
        // Collé, ou ce qui reste en effaçant.
        let mut appli = ouvert();
        appli.coller("voir :+1:x");
        appli.touche(KeyCode::Backspace.into());
        assert_eq!(appli.brouillon, "voir :+1:");
        // Dans du code, une heure, une adresse : Entrée envoie ce qui est tapé.
        for texte in ["`:+1:`", "à 14:30", "https://exemple.fr:8080", "Objet :", "Objet : demain"] {
            let mut appli = ouvert();
            taper(&mut appli, texte);
            assert!(appli.propositions().is_empty(), "{texte}");
            assert_eq!(envoye(&mut appli).as_deref(), Some(texte));
        }
    }
}
