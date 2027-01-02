//! La mise en forme d'un message (#1884) : son HTML, mis en lignes pour l'écran.
//!
//! Le SDK l'a déjà nettoyé et borné : balises permises par Matrix, attributs
//! entre guillemets. Il vient pourtant d'un autre compte : il se lit d'un trait,
//! sans récursion, et aucun caractère de contrôle n'en sort.

use ratatui::{
    style::Style,
    text::{Line, Span},
};

use crate::curseur::TABULATION;

/// Éléments ouverts à la fois. Le SDK s'arrête à 100 : au-delà, la suite n'est
/// pas lue, pour que le temps de lecture suive la longueur du message.
const PROFONDEUR: usize = 128;

type Signe = (char, Style);

/// Ce qui précède les lignes d'une citation ou d'un point de liste.
struct Marge {
    balise: String,
    /// Sur la première ligne, tant qu'elle n'est pas écrite.
    premiere: Option<String>,
    suite: String,
}

/// Un élément ouvert, et ce qu'il faut rétablir à sa fermeture.
struct Ouvert {
    balise: String,
    style: Style,
    masque: bool,
    /// Pour une ligne de tableau : une de ses cellules est déjà passée.
    entamee: bool,
}

struct Page {
    largeur: usize,
    devoile: bool,
    lignes: Vec<Line<'static>>,
    /// Le bloc en cours : un retour à la ligne y est un `\n`.
    bloc: Vec<Signe>,
    style: Style,
    ouverts: Vec<Ouvert>,
    marges: Vec<Marge>,
    /// Le prochain numéro de chaque liste ouverte ; rien pour une liste à puces.
    listes: Vec<Option<u32>>,
}

/// Les lignes d'un HTML, sur `largeur` colonnes. Un passage masqué par son
/// auteur ne se lit que `devoile`. Vide s'il n'y a rien à montrer.
pub fn lignes(html: &str, largeur: usize, devoile: bool) -> Vec<Line<'static>> {
    let mut page = Page {
        largeur: largeur.max(8),
        devoile,
        lignes: Vec::new(),
        bloc: Vec::new(),
        style: Style::new(),
        ouverts: Vec::new(),
        marges: Vec::new(),
        listes: Vec::new(),
    };
    let mut reste = html;
    while !reste.is_empty() && page.ouverts.len() < PROFONDEUR {
        let debut = reste.find('<').unwrap_or(reste.len());
        page.texte(&reste[..debut]);
        reste = &reste[debut..];
        if reste.is_empty() {
            break;
        }
        if let Some(suite) = reste.strip_prefix("<!--") {
            reste = suite.split_once("-->").map_or("", |(_, apres)| apres);
            continue;
        }
        let Some(fin) = fin_de_balise(reste) else {
            page.texte(reste);
            break;
        };
        page.balise(&reste[1..fin]);
        reste = &reste[fin + 1..];
    }
    page.finir_le_bloc();
    page.lignes
}

/// Le texte d'un HTML tel que l'écran le montre, sans largeur.
pub fn texte(html: &str, devoile: bool) -> String {
    let lignes = lignes(html, usize::MAX / 4, devoile);
    lignes.iter().map(ToString::to_string).collect::<Vec<_>>().join("\n")
}

/// Le « > » qui ferme la balise : pas celui d'un attribut.
fn fin_de_balise(html: &str) -> Option<usize> {
    let mut guillemet = None;
    for (i, c) in html.char_indices() {
        match (guillemet, c) {
            (None, '>') => return Some(i),
            (None, '"' | '\'') => guillemet = Some(c),
            (Some(g), c) if g == c => guillemet = None,
            _ => {}
        }
    }
    None
}

/// La valeur d'un attribut ; vide s'il est écrit sans valeur.
fn attribut(balise: &str, nom: &str) -> Option<String> {
    let mut reste = balise.split_once(char::is_whitespace)?.1.trim_start();
    while !reste.is_empty() {
        let fin = reste.find(|c: char| c == '=' || c.is_whitespace()).unwrap_or(reste.len());
        let lu = &reste[..fin];
        reste = reste[fin..].trim_start();
        let mut valeur = "";
        if let Some(suite) = reste.strip_prefix('=') {
            let suite = suite.trim_start();
            let guillemet = suite.chars().next().filter(|c| matches!(c, '"' | '\''));
            (valeur, reste) = match guillemet {
                Some(g) => suite[1..].split_once(g).unwrap_or((&suite[1..], "")),
                None => suite.split_at(suite.find(char::is_whitespace).unwrap_or(suite.len())),
            };
            reste = reste.trim_start();
        }
        if lu.eq_ignore_ascii_case(nom) {
            return Some(lisible(valeur));
        }
    }
    None
}

/// Le texte, ses entités décodées et ses caractères de contrôle ôtés.
fn lisible(texte: &str) -> String {
    let mut sortie = String::with_capacity(texte.len());
    let mut reste = texte;
    while let Some(debut) = reste.find('&') {
        sortie.push_str(&reste[..debut]);
        reste = &reste[debut..];
        // Cherchée tout près : des milliers de « & » seuls ne relisent pas tout le message.
        let fin = reste.bytes().take(10).position(|o| o == b';');
        let entite = fin.map(|fin| (&reste[1..fin], &reste[fin + 1..]));
        let signe = entite.and_then(|(nom, _)| match nom {
            "amp" => Some('&'),
            "lt" => Some('<'),
            "gt" => Some('>'),
            "quot" => Some('"'),
            "apos" => Some('\''),
            "nbsp" => Some('\u{a0}'),
            _ => {
                let nombre = nom.strip_prefix('#')?;
                let code = match nombre.strip_prefix(['x', 'X']) {
                    Some(hexa) => u32::from_str_radix(hexa, 16),
                    None => nombre.parse(),
                };
                char::from_u32(code.ok()?)
            }
        });
        match (signe, entite) {
            (Some(signe), Some((_, suite))) => {
                sortie.push(signe);
                reste = suite;
            }
            _ => {
                sortie.push('&');
                reste = &reste[1..];
            }
        }
    }
    sortie.push_str(reste);
    sortie.retain(|c| !c.is_control() || matches!(c, '\n' | '\t'));
    sortie
}

fn est_un_bloc(balise: &str) -> bool {
    matches!(
        balise,
        "p" | "div"
            | "h1"
            | "h2"
            | "h3"
            | "h4"
            | "h5"
            | "h6"
            | "blockquote"
            | "pre"
            | "ul"
            | "ol"
            | "li"
            | "table"
            | "tr"
            | "caption"
            | "details"
            | "summary"
    )
}

/// Les blocs qu'une ligne vide sépare du précédent.
fn est_aere(balise: &str) -> bool {
    matches!(balise, "p" | "h1" | "h2" | "h3" | "h4" | "h5" | "h6" | "blockquote" | "pre" | "table")
}

impl Page {
    fn masque(&self) -> bool {
        self.ouverts.iter().any(|o| o.masque)
    }

    fn dans(&self, balise: &str) -> bool {
        self.ouverts.iter().any(|o| o.balise == balise)
    }

    fn texte(&mut self, html: &str) {
        if html.is_empty() || self.masque() {
            return;
        }
        let texte = lisible(html);
        if self.dans("pre") {
            let style = self.style;
            self.bloc.extend(texte.replace('\t', TABULATION).chars().map(|c| (c, style)));
            return;
        }
        for c in texte.chars() {
            // Comme dans une page : les blancs qui se suivent n'en font qu'un.
            if matches!(c, ' ' | '\n' | '\t') {
                if self.bloc.last().is_some_and(|(avant, _)| !matches!(avant, ' ' | '\n')) {
                    self.bloc.push((' ', self.style));
                }
            } else {
                self.bloc.push((c, self.style));
            }
        }
    }

    fn ecrire(&mut self, texte: &str, style: Style) {
        if !self.masque() {
            self.bloc.extend(texte.chars().map(|c| (c, style)));
        }
    }

    /// Une balise, sans ses chevrons.
    fn balise(&mut self, balise: &str) {
        let (ferme, balise) = balise.strip_prefix('/').map_or((false, balise), |b| (true, b));
        let fin = balise.find(|c: char| c.is_whitespace() || c == '/').unwrap_or(balise.len());
        let nom = balise[..fin].to_ascii_lowercase();
        if ferme {
            self.fermer(&nom);
        } else {
            self.ouvrir(nom, balise);
        }
    }

    fn ouvrir(&mut self, nom: String, balise: &str) {
        match nom.as_str() {
            "br" => return self.ecrire("\n", self.style),
            "hr" => {
                self.finir_le_bloc();
                self.ecrire("────────", Style::new().dim());
                return self.finir_le_bloc();
            }
            "img" => {
                let dit = attribut(balise, "alt").or_else(|| attribut(balise, "title")).unwrap_or_default();
                return self.ecrire(&dit.replace(['\n', '\t'], " "), self.style);
            }
            _ => {}
        }
        if est_un_bloc(&nom) {
            self.finir_le_bloc();
            if est_aere(&nom) && self.marges.is_empty() && !self.lignes.is_empty() && !self.masque() {
                self.lignes.push(Line::default());
            }
        }
        let avant = self.style;
        let mut masque = false;
        match nom.as_str() {
            "b" | "strong" | "h3" | "h4" | "h5" | "h6" | "th" | "summary" => self.style = avant.bold(),
            "h1" | "h2" => self.style = avant.bold().underlined(),
            "i" | "em" => self.style = avant.italic(),
            "u" => self.style = avant.underlined(),
            "s" | "del" | "strike" => self.style = avant.crossed_out(),
            "code" | "pre" => self.style = avant.green(),
            "a" => {
                let cible = attribut(balise, "href").unwrap_or_default();
                let personne =
                    ["https://matrix.to/#/@", "https://matrix.to/#/%40"].iter().any(|m| cible.starts_with(m));
                self.style = if personne { avant.cyan().bold() } else { avant.underlined() };
            }
            "mx-reply" => masque = true,
            "span" => {
                if let Some(raison) = attribut(balise, "data-mx-spoiler").filter(|_| !self.devoile) {
                    let raison = raison.split_whitespace().collect::<Vec<_>>().join(" ");
                    let dit = if raison.is_empty() { "[masqué]".into() } else { format!("[masqué : {raison}]") };
                    self.ecrire(&dit, Style::new().dim().italic());
                    masque = true;
                }
            }
            "ul" => self.listes.push(None),
            "ol" => {
                let depart = attribut(balise, "start").and_then(|n| n.parse().ok()).unwrap_or(1);
                self.listes.push(Some(depart));
            }
            "li" if !self.masque() => {
                let puce = match self.listes.last_mut() {
                    Some(Some(n)) => {
                        let puce = format!("{n}. ");
                        *n = n.saturating_add(1);
                        puce
                    }
                    _ => "• ".to_owned(),
                };
                let suite = " ".repeat(puce.chars().count());
                self.ajouter_une_marge(&nom, Some(puce), suite);
            }
            "blockquote" if !self.masque() => self.ajouter_une_marge(&nom, None, "│ ".into()),
            _ => {}
        }
        if matches!(nom.as_str(), "td" | "th") {
            self.separer_les_cellules();
        }
        self.ouverts.push(Ouvert { balise: nom, style: avant, masque, entamee: false });
    }

    /// Un trait avant chaque cellule qui n'est pas la première de sa ligne, même
    /// après une cellule vide : les autres gardent leur colonne.
    fn separer_les_cellules(&mut self) {
        let Some(rangee) = self.ouverts.iter_mut().rev().find(|o| o.balise == "tr") else { return };
        if std::mem::replace(&mut rangee.entamee, true) {
            // Le retour à la ligne entre deux cellules a laissé un espace.
            self.bloc.pop_if(|(c, _)| *c == ' ');
            self.ecrire(" │ ", Style::new().dim());
        }
    }

    /// Trop de niveaux pour la largeur : les suivants ne se décalent plus.
    fn ajouter_une_marge(&mut self, balise: &str, premiere: Option<String>, suite: String) {
        let prise: usize = self.marges.iter().map(|m| m.suite.chars().count()).sum();
        let tient = prise + suite.chars().count() <= self.largeur / 2;
        let (premiere, suite) = if tient { (premiere, suite) } else { (None, String::new()) };
        self.marges.push(Marge { balise: balise.to_owned(), premiere, suite });
    }

    /// Ferme l'élément, et ceux restés ouverts dedans. Une fermeture seule ne fait rien.
    fn fermer(&mut self, nom: &str) {
        let Some(place) = self.ouverts.iter().rposition(|o| o.balise == nom) else { return };
        while self.ouverts.len() > place {
            let Some(ouvert) = self.ouverts.last() else { return };
            let (balise, style, masque) = (ouvert.balise.clone(), ouvert.style, self.masque());
            if est_un_bloc(&balise) {
                self.finir_le_bloc();
            }
            match balise.as_str() {
                "ul" | "ol" => {
                    self.listes.pop();
                }
                "li" | "blockquote" if !masque => {
                    // Un point vide garde sa puce.
                    if self.marges.last().is_some_and(|m| m.balise == balise && m.premiere.is_some()) {
                        self.poser(&[]);
                    }
                    self.marges.pop();
                }
                _ => {}
            }
            self.style = style;
            self.ouverts.pop();
        }
    }

    /// Le bloc en cours passe à l'écran, coupé à la largeur.
    fn finir_le_bloc(&mut self) {
        let mut bloc = std::mem::take(&mut self.bloc);
        while bloc.last().is_some_and(|(c, _)| matches!(c, ' ' | '\n')) {
            bloc.pop();
        }
        if bloc.is_empty() {
            return;
        }
        let marge: usize = self.marges.iter().map(|m| m.suite.chars().count()).sum();
        let largeur = (self.largeur - marge.min(self.largeur)).max(4);
        for ligne in bloc.split(|(c, _)| *c == '\n') {
            for morceau in plier(ligne, largeur) {
                self.poser(morceau);
            }
        }
    }

    fn poser(&mut self, signes: &[Signe]) {
        let mut ligne = Line::default();
        for marge in &mut self.marges {
            let avant = marge.premiere.take().unwrap_or_else(|| marge.suite.clone());
            ligne.push_span(Span::styled(avant, Style::new().dim()));
        }
        for suite in signes.chunk_by(|a, b| a.1 == b.1) {
            ligne.push_span(Span::styled(suite.iter().map(|(c, _)| c).collect::<String>(), suite[0].1));
        }
        self.lignes.push(ligne);
    }
}

/// Coupe une ligne aux espaces, ou où il faut si un mot est trop long.
fn plier(ligne: &[Signe], largeur: usize) -> Vec<&[Signe]> {
    let mut morceaux = Vec::new();
    let mut reste = ligne;
    while reste.len() > largeur {
        let retrait = reste.iter().take_while(|(c, _)| *c == ' ').count();
        let espace = reste[..=largeur].iter().rposition(|(c, _)| *c == ' ').filter(|i| *i > retrait);
        let (coupe, suite) = espace.map_or((largeur, largeur), |i| (i, i + 1));
        morceaux.push(&reste[..coupe]);
        reste = &reste[suite..];
    }
    morceaux.push(reste);
    morceaux
}

#[cfg(test)]
mod tests {
    use ratatui::style::{Color, Modifier};

    use super::*;

    fn vu(html: &str, largeur: usize) -> Vec<String> {
        lignes(html, largeur, false).iter().map(ToString::to_string).collect()
    }

    fn style(html: &str, mot: &str) -> Style {
        let lignes = lignes(html, 80, false);
        let span = lignes.iter().flat_map(|l| &l.spans).find(|s| s.content.contains(mot));
        span.unwrap_or_else(|| panic!("« {mot} » absent")).style
    }

    #[test]
    fn un_compte_rendu() {
        let html = "<h3>Décisions</h3>\n<p>Vu <strong>ensemble</strong> :</p>\n<ol start=\"3\">\n<li>geler\n<ul>\n\
                    <li>le canal</li>\n</ul>\n</li>\n<li><p>rouvrir</p></li>\n</ol>\n<blockquote>\n<p>D'accord<br>pour \
                    moi</p>\n</blockquote>\n<pre><code class=\"language-sh\">if a &amp;&amp; b; then\n\techo &lt;ok&gt;\n\nfi\n</code></pre>\n<p>Fin</p>";
        assert_eq!(
            vu(html, 60),
            [
                "Décisions",
                "",
                "Vu ensemble :",
                "3. geler",
                "   • le canal",
                "4. rouvrir",
                "",
                "│ D'accord",
                "│ pour moi",
                "",
                "if a && b; then",
                "    echo <ok>",
                "",
                "fi",
                "",
                "Fin",
            ]
        );
    }

    #[test]
    fn styles() {
        let a = |html: &str, mot: &str, m: Modifier| assert!(style(html, mot).add_modifier.contains(m), "{html}");
        a("<h1>Titre</h1>", "Titre", Modifier::BOLD | Modifier::UNDERLINED);
        a("un <b>mot <em>fort</em></b>", "fort", Modifier::BOLD | Modifier::ITALIC);
        a("<del>non</del>", "non", Modifier::CROSSED_OUT);
        a("<a href=\"https://exemple.fr\">ici</a>", "ici", Modifier::UNDERLINED);
        assert_eq!(style("<code>ls</code>", "ls").fg, Some(Color::Green));
        assert_eq!(style("<a href=\"https://matrix.to/#/@c:exemple.fr\">Camille</a>", "Camille").fg, Some(Color::Cyan));
        // Ce qui suit retrouve son style, même si une balise n'est pas fermée.
        assert_eq!(style("<p><b>gras</p><p>plat</p>", "plat"), Style::new());
        assert_eq!(style("plat</b> encore", "encore"), Style::new());
    }

    /// Chaque ligne tient dans la largeur, et rien ne se perd.
    #[test]
    fn coupure() {
        let html = "<ul><li>un point assez long pour deux lignes</li><li></li></ul>";
        assert_eq!(vu(html, 20), ["• un point assez", "  long pour deux", "  lignes", "• "]);
        assert_eq!(vu("<pre>    abcdefghijklmnop</pre>", 12), ["    abcdefgh", "ijklmnop"]);
        let profond = format!("{}fond{}", "<blockquote>".repeat(90), "</blockquote>".repeat(90));
        let ligne = vu(&profond, 20).concat();
        assert!(ligne.ends_with("fond") && ligne.chars().count() <= 20, "{ligne}");
        // Au-delà, rien ne se lit : pas même ce qu'un élément trop profond masquerait.
        assert!(vu(&format!("{}fond", "<b>".repeat(40_000)), 20).is_empty());
        assert_eq!(vu(&"&".repeat(60_000), 60_000)[0].len(), 60_000);
    }

    #[test]
    fn un_tableau() {
        let html = "<table><thead><tr><th>Jour</th><th>Qui</th></tr></thead><tbody><tr><td>Lundi</td><td>Camille</td></tr></tbody></table>";
        assert_eq!(vu(html, 40), ["Jour │ Qui", "Lundi │ Camille"]);
        // Une cellule vide garde sa colonne ; un vrai tableau va à la ligne entre ses cellules.
        let html = "<table>\n<tr>\n<th>Site</th>\n<th>Postes</th>\n<th></th>\n</tr>\n<tr>\n<td></td>\n<td>12</td>\n<td>vu</td>\n</tr>\n\
                    <tr><td></td><td></td><td>3</td></tr>\n</table>";
        assert_eq!(vu(html, 40), ["Site │ Postes │", " │ 12 │ vu", " │ │ 3"]);
    }

    #[test]
    fn passage_masque() {
        let html =
            "Fin : <span data-mx-spoiler=\"film\">il <b>gagne</b></span>, <span data-mx-spoiler>et voilà</span>.";
        assert_eq!(vu(html, 60), ["Fin : [masqué : film], [masqué]."]);
        assert_eq!(texte(html, true), "Fin : il gagne, et voilà.");
        // Un bloc entier, ou une liste, reste masqué ; la suite se lit.
        let bloc =
            "<span data-mx-spoiler><ul><li>secret</li></ul><hr><blockquote>secret</blockquote></span><p>la suite</p>";
        assert_eq!(vu(bloc, 60), ["[masqué]", "", "la suite"]);
    }

    /// Aucun caractère de contrôle n'atteint le terminal, même écrit en entité.
    #[test]
    fn aucune_commande_au_terminal() {
        let html = "a&#27;]0;titre&#7;\u{1b}[2J<img alt=\"b&#x1b;[31m\"><span data-mx-spoiler=\"c&#27;\">d</span><pre>e&#155;\r</pre>";
        let tout = vu(html, 60).concat();
        assert!(!tout.contains(char::is_control), "{tout:?}");
        assert!(tout.starts_with("a]0;titre[2Jb[31m[masqué : c]"), "{tout:?}");
    }

    #[test]
    fn ce_qui_n_est_pas_du_html() {
        assert_eq!(vu("1 &lt; 2 &amp; 3 &inconnu; &", 60), ["1 < 2 & 3 &inconnu; &"]);
        assert_eq!(vu("a <b title=\"x > y\">b</b> <!-- non --> c", 60), ["a b c"]);
        assert_eq!(vu("fin <b", 60), ["fin <b"]);
        assert_eq!(vu("<mx-reply><blockquote>cité</blockquote></mx-reply>réponse", 60), ["réponse"]);
        assert!(vu("<p> </p>", 60).is_empty());
    }
}
