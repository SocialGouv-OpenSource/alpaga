//! Lire page par page (#1236) : PgPréc et PgSuiv déplacent l'écran, dans un canal
//! comme dans un fil, et chargent les messages qui manquent. Aucun message n'est
//! alors choisi : on peut écrire sans revenir en bas. Une page commence au début
//! d'un message ; elle ne coupe que ceux qui sont plus longs qu'une demi-page.

use ratatui::{style::Stylize, text::Line};

use crate::{
    etat::{Action, Appli, Vue},
    messages,
};

/// Le haut de l'écran : une ligne d'un message. Les lignes qui précèdent le
/// message (« Début de la conversation ») sont négatives : elles disparaissent
/// quand des messages plus anciens arrivent.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Haut {
    id: String,
    ligne: isize,
}

/// La page demandée, dont les messages se chargent.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Attente {
    /// La page au-dessus de cette place.
    Avant(Haut),
    /// La page qui suit ce message.
    Apres(String),
}

/// Les lignes d'un message, avec celles qui le précèdent (`avant`).
pub(crate) struct Bloc {
    id: String,
    est_un_message: bool,
    avant: usize,
    pub(crate) lignes: Vec<Line<'static>>,
}

/// La conversation de haut en bas, sur `largeur` colonnes.
pub(crate) fn blocs(vue: &Vue, largeur: usize) -> Vec<Bloc> {
    let maintenant = chrono::Local::now();
    let marque = vue.timeline.read_marker.as_deref();
    let mut entete = vec![entete(vue)];
    let en_blocs = vue.timeline.items.iter().map(|message| {
        let mut lignes = std::mem::take(&mut entete);
        if vue.thread_root.is_none()
            && marque.is_some()
            && (marque == Some(message.id.as_str()) || marque == message.event_id.as_deref())
        {
            lignes.push(Line::from("── Nouveaux messages ──".red()));
        }
        let avant = lignes.len();
        let choisi = vue.choisi.as_deref() == Some(message.id.as_str());
        lignes.extend(messages::lignes(message, largeur, maintenant, vue.thread_root.is_some(), choisi));
        if choisi && let Some(premiere) = lignes.get_mut(avant) {
            *premiere = premiere.clone().reversed();
        }
        Bloc { id: message.id.clone(), est_un_message: message.est_un_message(), avant, lignes }
    });
    en_blocs.collect()
}

/// La première ligne de la conversation.
pub(crate) fn entete(vue: &Vue) -> Line<'static> {
    let texte = if vue.timeline.at_start { "Début de la conversation" } else { "PgPréc : messages plus anciens" };
    Line::from(texte.dim())
}

/// La conversation mesurée : où commence chaque bloc, et la hauteur de l'écran.
struct Mesure {
    blocs: Vec<Bloc>,
    debuts: Vec<usize>,
    total: usize,
    hauteur: usize,
}

impl Mesure {
    fn new(blocs: Vec<Bloc>, hauteur: usize) -> Self {
        let mut total = 0;
        let mut debuts = Vec::with_capacity(blocs.len());
        for bloc in &blocs {
            debuts.push(total);
            total += bloc.lignes.len();
        }
        Self { blocs, debuts, total, hauteur }
    }

    fn en_bas(&self) -> usize {
        self.total.saturating_sub(self.hauteur)
    }

    fn debut(&self, id: &str) -> Option<usize> {
        self.blocs.iter().position(|bloc| bloc.id == id).map(|i| self.debuts[i])
    }

    fn ligne(&self, place: &Haut) -> Option<usize> {
        let i = self.blocs.iter().position(|bloc| bloc.id == place.id)?;
        let bloc = &self.blocs[i];
        let ligne = bloc.avant.saturating_add_signed(place.ligne).min(bloc.lignes.len().saturating_sub(1));
        Some(self.debuts[i] + ligne)
    }

    fn place(&self, ligne: usize) -> Option<Haut> {
        let i = self.debuts.iter().rposition(|debut| *debut <= ligne)?;
        let ligne = (ligne - self.debuts[i]).cast_signed() - self.blocs[i].avant.cast_signed();
        Some(Haut { id: self.blocs[i].id.clone(), ligne })
    }

    /// La première ligne à l'écran : celle de la page, sinon le message choisi ;
    /// jamais plus bas que la fin de la conversation.
    fn depart(&self, vue: &Vue) -> usize {
        let page = vue.page.as_ref().and_then(|place| self.ligne(place));
        let haut = page.or_else(|| vue.choisi.as_ref().and_then(|id| self.debut(id)));
        haut.unwrap_or(usize::MAX).min(self.en_bas())
    }

    /// La page au-dessus de la ligne `depart`.
    fn au_dessus(&self, depart: usize) -> usize {
        let Some(ligne) = depart.checked_sub(self.hauteur) else { return 0 };
        let entier = self.debuts.iter().copied().find(|debut| (ligne..depart).contains(debut));
        entier.filter(|debut| debut - ligne <= self.hauteur / 2).unwrap_or(ligne)
    }

    /// La page qui suit celle qui commence à la ligne `depart`.
    fn en_dessous(&self, depart: usize) -> usize {
        let fin = depart + self.hauteur;
        let entier = self.debuts.iter().copied().rfind(|debut| *debut <= fin);
        entier.filter(|debut| fin - debut <= self.hauteur / 2).unwrap_or(fin)
    }
}

/// Ce que l'écran montre de la conversation. Sa taille est notée : c'est elle
/// que PgPréc et PgSuiv avancent.
pub(crate) fn lignes_visibles(vue: &Vue, largeur: usize, hauteur: usize) -> Vec<Line<'static>> {
    vue.taille.set((largeur, hauteur));
    if vue.timeline.items.is_empty() {
        return vec![entete(vue)];
    }
    let mesure = Mesure::new(blocs(vue, largeur), hauteur);
    let depart = mesure.depart(vue);
    mesure.blocs.into_iter().flat_map(|bloc| bloc.lignes).skip(depart).take(hauteur).collect()
}

impl Vue {
    fn mesure(&self) -> Mesure {
        // Pas encore dessinée : un terminal ordinaire.
        let (largeur, hauteur) = match self.taille.get() {
            (_, 0) => (80, 20),
            taille => taille,
        };
        Mesure::new(blocs(self, largeur), hauteur)
    }

    /// Le bas de la conversation, ou le message choisi : plus de page.
    pub(crate) fn quitter_la_page(&mut self) {
        self.page = None;
        self.attente = None;
    }

    /// PgPréc : recule d'une page. Vrai s'il faut charger des messages plus anciens.
    pub(crate) fn page_precedente(&mut self) -> bool {
        self.attente = None;
        let mesure = self.mesure();
        let depart = mesure.depart(self);
        let manque = depart < mesure.hauteur && !self.timeline.at_start;
        if depart > 0 {
            self.page = mesure.place(mesure.au_dessus(depart));
            self.choisi = None;
        }
        if manque {
            self.attente = mesure.place(depart).map(Attente::Avant);
        }
        manque
    }

    /// PgSuiv : avance d'une page. Vrai s'il faut charger la suite.
    pub(crate) fn page_suivante(&mut self) -> bool {
        self.attente = None;
        let mesure = self.mesure();
        let depart = mesure.depart(self);
        let suite = self.a_une_suite();
        if depart + mesure.hauteur >= mesure.total {
            if suite {
                self.attente = mesure.blocs.last().map(|bloc| Attente::Apres(bloc.id.clone()));
            } else {
                // En bas : l'écran suit de nouveau les messages qui arrivent.
                self.page = None;
            }
            return suite;
        }
        let haut = mesure.en_dessous(depart);
        let incomplete = haut + mesure.hauteur >= mesure.total;
        self.page = if incomplete && !suite { None } else { mesure.place(haut) };
        self.choisi = None;
        incomplete && suite
    }

    /// Des messages sont arrivés : la page demandée se montre, ou se complète.
    pub(crate) fn montrer_la_page_attendue(&mut self) {
        let Some(attente) = &self.attente else { return };
        let mesure = self.mesure();
        let (page, finie) = match attente {
            Attente::Avant(place) => {
                let Some(depart) = mesure.ligne(place) else { return self.attente = None };
                if depart == 0 {
                    return;
                }
                (mesure.place(mesure.au_dessus(depart)), depart >= mesure.hauteur || self.timeline.at_start)
            }
            Attente::Apres(id) => {
                let Some(i) = mesure.blocs.iter().position(|bloc| &bloc.id == id) else { return self.attente = None };
                let Some(debut) = mesure.debuts.get(i + 1) else { return };
                (mesure.place(*debut), true)
            }
        };
        self.page = page;
        self.choisi = None;
        if finie {
            self.attente = None;
        }
    }

    /// Le premier choix au clavier dans une page : son dernier message par ↑, son
    /// premier par ↓. La page ne bouge pas.
    pub(crate) fn choisir_dans_la_page(&self, vers_le_haut: bool) -> Option<String> {
        self.page.as_ref()?;
        let mesure = self.mesure();
        let depart = mesure.depart(self);
        let mut montres = mesure
            .blocs
            .iter()
            .zip(&mesure.debuts)
            .filter(|(bloc, debut)| bloc.est_un_message && **debut >= depart && **debut < depart + mesure.hauteur);
        let montre = if vers_le_haut { montres.next_back() } else { montres.next() };
        // Un seul message, plus long que l'écran : lui.
        montre.map(|(bloc, _)| bloc.id.clone()).or_else(|| mesure.place(depart).map(|place| place.id))
    }

    /// Après ↑ ou ↓ : la page reste tant que le message choisi y commence.
    pub(crate) fn suivre_le_choisi(&mut self) {
        self.attente = None;
        let mesure = self.mesure();
        let depart = mesure.depart(self);
        let debut = self.choisi.as_ref().and_then(|id| mesure.debut(id));
        if debut.is_none_or(|debut| debut < depart || debut >= depart + mesure.hauteur) {
            self.page = None;
        }
    }
}

impl Appli {
    /// PgPréc et PgSuiv. Pendant une modification, le message modifié reste à l'écran.
    pub(crate) fn tourner_la_page(&mut self, vers_le_haut: bool) -> Option<Action> {
        if self.edition.is_some() {
            return None;
        }
        let vue = self.vue_active_mut()?;
        let (room_id, thread_root) = (vue.room_id.clone(), vue.thread_root.clone());
        if vers_le_haut {
            vue.page_precedente().then_some(Action::Remonter { room_id, thread_root })
        } else {
            vue.page_suivante().then_some(Action::Avancer { room_id })
        }
    }
}

#[cfg(test)]
mod tests {
    use crossterm::event::KeyCode;
    use ratatui::{Terminal, backend::TestBackend};
    use serde_json::{Value, json};

    use crate::etat::{Action, Appli, Session, Vue, Zone};

    const HAUTEUR: u16 = 24;

    /// Une conversation où `n` est le message « texte n » ; un canal, ou un fil.
    struct Banc {
        appli: Appli,
        fil: Option<&'static str>,
        long: Option<i32>,
    }

    impl Banc {
        fn ouvrir(fil: Option<&'static str>) -> Self {
            let mut appli = Appli::new();
            appli.session = Session::Ready {
                user_id: "@agent:serveur".into(),
                display_name: "Agent".into(),
                verified: true,
                keys_missing: false,
            };
            appli.canal_ouvert = Some(Vue::new("!s".into(), None));
            appli.zone = Zone::Canal;
            if fil.is_some() {
                appli.fil_ouvert = Some(Vue::new("!s".into(), fil.map(str::to_owned)));
                appli.zone = Zone::Fil;
            }
            Self { appli, fil, long: None }
        }

        fn charger(&mut self, numeros: std::ops::RangeInclusive<i32>, au_debut: bool, focus: Value) {
            let items: Vec<Value> = numeros
                .map(|n| {
                    // Le message long fait 60 lignes, bien plus que l'écran.
                    let corps = if self.long == Some(n) {
                        (0..60).map(|l| format!("ligne {l}.")).collect::<Vec<_>>().join("\n")
                    } else {
                        format!("texte {n}.")
                    };
                    json!({ "id": format!("m{n}"), "eventId": format!("${n}"), "sender": "@x:s",
                            "senderName": "Camille", "body": corps, "ts": 1_766_000_000_000u64, "kind": "text" })
                })
                .collect();
            let timeline = json!({ "roomId": "!s", "threadRoot": self.fil, "items": items, "atStart": au_debut,
                                   "focus": focus });
            self.appli.recevoir("timeline", &timeline.to_string());
        }

        fn ecran(&self) -> String {
            let mut terminal = Terminal::new(TestBackend::new(100, HAUTEUR)).unwrap();
            terminal.draw(|frame| crate::vue::dessiner(frame, &self.appli)).unwrap();
            let tampon = terminal.backend().buffer();
            let cases: Vec<&str> = tampon.content().iter().map(|case| case.symbol()).collect();
            cases.chunks(100).map(|l| l.concat()).collect::<Vec<_>>().join("\n")
        }

        /// Les numéros qui suivent `mot` à l'écran, de haut en bas.
        fn vus(&self, mot: &str) -> Vec<i32> {
            let (ecran, mot) = (self.ecran(), format!("{mot} "));
            let suites = ecran.split(&mot).skip(1);
            suites.filter_map(|s| s.split_once('.')?.0.parse().ok()).collect()
        }

        /// Appuie, puis dessine, comme le fait la boucle.
        fn touche(&mut self, code: KeyCode) -> Option<Action> {
            self.ecran();
            self.appli.touche(code.into())
        }

        fn remonter(&self) -> Option<Action> {
            Some(Action::Remonter { room_id: "!s".into(), thread_root: self.fil.map(str::to_owned) })
        }
    }

    fn suite() -> Option<Action> {
        Some(Action::Avancer { room_id: "!s".into() })
    }

    /// La page `apres` commence au plus tard juste après la page `avant`, et va plus loin.
    fn sans_trou(avant: &[i32], apres: &[i32]) {
        let (Some(fin), Some(debut)) = (avant.last(), apres.first()) else { panic!("{avant:?} puis {apres:?}") };
        assert!(*debut <= fin + 1, "messages sautés : {avant:?} puis {apres:?}");
        assert!(apres.last() > avant.last(), "l'écran n'avance pas : {avant:?} puis {apres:?}");
    }

    /// Dans un canal et dans un fil, tout chargé : jusqu'en haut, puis jusqu'en bas.
    #[test]
    fn une_page_a_la_fois_dans_les_deux_sens() {
        for fil in [None, Some("$1")] {
            let mut banc = Banc::ouvrir(fil);
            banc.charger(1..=60, true, Value::Null);
            let bas = banc.vus("texte");
            assert_eq!(bas.last(), Some(&60));
            let mut page = bas.clone();
            let mut pages = 1;
            while page[0] != 1 {
                assert_eq!(banc.touche(KeyCode::PageUp), None);
                let vue = banc.vus("texte");
                sans_trou(&vue, &page);
                (page, pages) = (vue, pages + 1);
            }
            assert!((6..=8).contains(&pages), "{pages} pages");
            assert!(banc.ecran().contains("Début de la conversation"));
            assert_eq!(banc.touche(KeyCode::PageUp), None);
            assert_eq!(banc.vus("texte"), page);
            while page != bas {
                assert_eq!(banc.touche(KeyCode::PageDown), None);
                let vue = banc.vus("texte");
                sans_trou(&page, &vue);
                page = vue;
            }
            // En bas, l'écran suit de nouveau les messages qui arrivent.
            banc.charger(1..=61, true, Value::Null);
            assert_eq!(banc.vus("texte").last(), Some(&61));
        }
    }

    /// Une seule pression charge les messages plus anciens et recule d'une page ;
    /// ce qui arrive pendant la lecture ne déplace rien.
    #[test]
    fn pgprec_charge_et_recule_en_une_pression() {
        for fil in [None, Some("$1")] {
            let mut banc = Banc::ouvrir(fil);
            banc.charger(50..=60, false, Value::Null);
            let bas = banc.vus("texte");
            assert_eq!(banc.touche(KeyCode::PageUp), banc.remonter());
            // Ce qui est déjà là se voit tout de suite, puis la page se complète.
            assert_eq!(banc.vus("texte")[0], 50);
            banc.charger(46..=60, false, Value::Null);
            banc.charger(20..=60, false, Value::Null);
            let page = banc.vus("texte");
            sans_trou(&page, &bas);
            assert!(page[0] < 46 && page.len() >= 8, "{page:?}");
            banc.charger(20..=65, false, Value::Null);
            assert_eq!(banc.vus("texte"), page);
        }
    }

    /// Sur un message trouvé (#1215) : la suite se charge et se montre.
    #[test]
    fn pgsuiv_charge_et_avance_en_une_pression() {
        let autour = |fin: bool| json!({ "eventId": "$1", "atEnd": fin });
        let mut banc = Banc::ouvrir(None);
        banc.charger(1..=9, false, autour(false));
        let mut page = banc.vus("texte");
        assert_eq!(page.last(), Some(&9));
        // Tout est à l'écran : la page suivante arrive avec le chargement.
        assert_eq!(banc.touche(KeyCode::PageDown), suite());
        banc.charger(1..=25, false, autour(false));
        let vue = banc.vus("texte");
        assert_eq!(vue[0], 10);
        page = vue;
        // Il reste moins d'une page : elle se complète.
        assert_eq!(banc.touche(KeyCode::PageDown), suite());
        sans_trou(&page, &banc.vus("texte"));
        banc.charger(1..=40, false, autour(true));
        let vue = banc.vus("texte");
        sans_trou(&page, &vue);
        assert!(vue[0] >= page[page.len() - 1], "une page entière : {page:?} puis {vue:?}");
        for _ in 0..5 {
            assert_eq!(banc.touche(KeyCode::PageDown), None);
        }
        assert_eq!(banc.vus("texte").last(), Some(&40));
    }

    /// Un message plus long que l'écran se lit en entier, dans les deux sens.
    #[test]
    fn un_message_plus_long_que_l_ecran() {
        let mut banc = Banc::ouvrir(None);
        banc.long = Some(10);
        banc.charger(1..=20, true, Value::Null);
        let mut lues = std::collections::BTreeSet::new();
        for _ in 0..10 {
            banc.touche(KeyCode::PageUp);
            lues.extend(banc.vus("ligne"));
        }
        assert_eq!(banc.vus("texte")[0], 1);
        assert_eq!(lues.len(), 60, "en remontant : {lues:?}");
        lues.clear();
        for _ in 0..10 {
            banc.touche(KeyCode::PageDown);
            lues.extend(banc.vus("ligne"));
        }
        assert_eq!(banc.vus("texte").last(), Some(&20));
        assert_eq!(lues.len(), 60, "en descendant : {lues:?}");
    }

    /// Lire par pages ne choisit aucun message : on peut écrire. ↑ et ↓
    /// choisissent dans la page affichée, sans la déplacer.
    #[test]
    fn choisir_dans_la_page_affichee() {
        let mut banc = Banc::ouvrir(None);
        banc.charger(1..=60, true, Value::Null);
        banc.touche(KeyCode::Up);
        banc.touche(KeyCode::PageUp);
        banc.touche(KeyCode::PageUp);
        assert_eq!(banc.appli.message_choisi(), None);
        let page = banc.vus("texte");
        let choisi = |banc: &Banc| banc.appli.message_choisi().map(|m| m.body.clone());
        banc.touche(KeyCode::Down);
        assert_eq!(choisi(&banc), Some(format!("texte {}.", page[0])));
        banc.touche(KeyCode::Down);
        assert_eq!(choisi(&banc), Some(format!("texte {}.", page[1])));
        assert_eq!(banc.vus("texte"), page);
        banc.touche(KeyCode::Esc);
        assert_eq!((choisi(&banc), banc.vus("texte")), (None, page.clone()));
        banc.touche(KeyCode::Up);
        assert_eq!(choisi(&banc), Some(format!("texte {}.", page[page.len() - 1])));
        assert_eq!(banc.vus("texte"), page);
        banc.touche(KeyCode::Esc);
        // Un message envoyé ramène en bas.
        banc.appli.coller("bonjour");
        banc.touche(KeyCode::Enter);
        assert_eq!(banc.vus("texte").last(), Some(&60));
    }
}
