//! La liste des canaux, comme la barre latérale de l'app
//! (`buildSections`, `src/components/Navigation.tsx`) : une équipe à la fois,
//! les conversations directes dans toutes ; Invitations, Favoris, les sections
//! dans l'ordre du compte (Canaux, Messages directs, sections personnelles),
//! puis Basse priorité. Comme le bureau depuis #766, les canaux non lus sont
//! regroupés en tête, dans « Non lus » (#649, #928).

use alpaga_moteur::model::NotifyMode;
use serde::Deserialize;

/// Les canaux de l'équipe « Autres canaux » : rangés dans aucun espace.
pub const AUTRES: &str = "__autres__";

/// La liste des salons, comme le moteur l'envoie (`RoomsUpdate`, événement `rooms`).
#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct Salons {
    pub teams: Vec<Equipe>,
    /// Les invitations à une équipe, telles que le moteur les donne (#1080) ;
    /// [`Salons::ranger_les_equipes`] les met parmi les invitations.
    team_invites: Vec<InvitationDEquipe>,
    pub channels: Vec<Canal>,
    /// Les canaux remplacés par une nouvelle version où l'on est (#1150) : hors de
    /// la liste, mais leurs messages s'ouvrent encore.
    pub replaced: Vec<Canal>,
    pub sections: Vec<SectionPerso>,
    pub section_order: Vec<String>,
}

#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct Equipe {
    pub id: String,
    pub name: String,
    /// La personne peut y ranger un nouveau canal (#1808).
    pub can_add_channels: Option<bool>,
}

/// Une invitation à une équipe (`TeamInvite`).
#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", default)]
struct InvitationDEquipe {
    id: String,
    name: String,
    topic: String,
    inviter: Option<String>,
}

/// Le genre d'une invitation à une équipe, parmi les canaux.
const EQUIPE: &str = "equipe";

#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct Canal {
    pub id: String,
    pub team_ids: Vec<String>,
    pub name: String,
    /// `team`, `invite`, `forum`, `dm` ou `group` ; `equipe` pour une
    /// invitation à une équipe.
    pub kind: String,
    pub topic: String,
    /// L'autre personne d'une conversation privée.
    pub peer: Option<String>,
    /// Les adresses publiques du canal, la principale d'abord.
    pub aliases: Vec<String>,
    /// Qui invite dans une équipe, si l'invitation le dit.
    pub inviter: Option<String>,
    pub unread: bool,
    pub unread_count: u64,
    pub mentions: u64,
    pub encrypted: bool,
    /// Fils qui ont des réponses non lues.
    pub unread_threads: Vec<String>,
    pub favourite: bool,
    pub low_priority: bool,
    /// Ce qui notifie dans ce canal ; absent : le réglage par défaut du compte.
    pub notify: Option<NotifyMode>,
    pub invited: bool,
    /// Rang dans l'ordre d'activité récente.
    pub order: u32,
    pub section: Option<String>,
    /// La nouvelle version de ce canal, s'il a été remplacé (#1150).
    pub replaced_by: Option<String>,
}

#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct SectionPerso {
    pub id: String,
    pub name: String,
}

impl Canal {
    pub fn direct(&self) -> bool {
        self.kind == "dm" || self.kind == "group"
    }

    /// Une invitation à une équipe : elle n'est d'aucune, et se voit dans toutes.
    pub fn est_une_equipe(&self) -> bool {
        self.kind == EQUIPE
    }

    pub(crate) fn dans(&self, equipe: &str) -> bool {
        self.direct()
            || self.est_une_equipe()
            || if equipe == AUTRES { self.team_ids.is_empty() } else { self.team_ids.iter().any(|t| t == equipe) }
    }

    /// Non lu : messages, fils ou mentions.
    pub fn non_lu(&self) -> bool {
        self.unread || self.mentions > 0 || !self.unread_threads.is_empty()
    }
}

/// Où le canal ouvert reste le temps de sa lecture (#649, #857) : la place
/// qu'il avait à l'ouverture. Lu, il ne quitte pas « Non lus » sous le
/// curseur ; devenu non lu, il ne quitte pas sa section.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Place {
    Section,
    NonLu,
    Mention,
}

impl Place {
    pub fn de(canal: &Canal) -> Self {
        if canal.mentions > 0 {
            Self::Mention
        } else if canal.unread {
            Self::NonLu
        } else {
            Self::Section
        }
    }
}

/// Le canal ouvert et sa place gelée.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Tenu {
    pub room_id: String,
    pub place: Place,
}

/// Une section affichée et ses canaux, déjà triés.
#[derive(Debug, PartialEq)]
pub struct Section<'a> {
    pub titre: String,
    pub canaux: Vec<&'a Canal>,
}

impl Salons {
    /// Un canal par son identifiant, dans la liste ou remplacé et sorti d'elle.
    pub fn canal(&self, id: &str) -> Option<&Canal> {
        self.channels.iter().chain(&self.replaced).find(|c| c.id == id)
    }

    /// Le canal qui a pris la place de celui-ci dans la liste (#1150), ou lui-même.
    pub fn a_sa_place<'a>(&'a self, id: &'a str) -> &'a str {
        self.replaced.iter().find(|c| c.id == id).and_then(|c| c.replaced_by.as_deref()).unwrap_or(id)
    }

    /// Met les invitations à une équipe avec celles à un canal (#1080) : elles
    /// se prennent et se refusent par le même geste.
    pub fn ranger_les_equipes(&mut self) {
        let invitations = std::mem::take(&mut self.team_invites);
        self.channels.extend(invitations.into_iter().map(|i| Canal {
            id: i.id,
            name: i.name,
            topic: i.topic,
            inviter: i.inviter,
            kind: EQUIPE.into(),
            invited: true,
            ..Default::default()
        }));
    }

    /// Les équipes à parcourir : les espaces, et « Autres canaux » en tête s'il
    /// y a des canaux rangés nulle part (« Mes canaux » sans aucun espace).
    pub fn equipes(&self) -> Vec<Equipe> {
        let mut liste = self.teams.clone();
        let orphelins = self.channels.iter().any(|c| c.team_ids.is_empty() && !c.direct() && !c.est_une_equipe());
        if orphelins || liste.is_empty() {
            let nom = if self.teams.is_empty() { "Mes canaux" } else { "Autres canaux" };
            liste.insert(0, Equipe { id: AUTRES.to_owned(), name: nom.to_owned(), ..Default::default() });
        }
        liste
    }

    /// Les sections d'une équipe, vides retirées sauf Canaux et Messages directs.
    /// Les canaux non lus (un non-lu ou une mention, comme le bureau) sont dans
    /// « Non lus », sous les Invitations : les mentions d'abord, puis le plus
    /// récent. `tenu` : le canal ouvert garde sa place.
    pub fn sections(&self, equipe: &str, tenu: Option<&Tenu>) -> Vec<Section<'_>> {
        let perso = |id: &str| self.sections.iter().find(|s| s.id == id);
        // Comme Element : les Favoris l'emportent sur la section, la section sur la Basse priorité.
        let place = |c: &Canal| -> String {
            if c.favourite {
                "fav".into()
            } else if let Some(section) = c.section.as_deref().filter(|id| perso(id).is_some()) {
                section.to_owned()
            } else if c.low_priority {
                "low".into()
            } else if c.direct() {
                "dms".into()
            } else {
                "channels".into()
            }
        };
        let visibles: Vec<&Canal> = self.channels.iter().filter(|c| c.dans(equipe)).collect();
        let gelee = |c: &Canal| match tenu {
            Some(t) if t.room_id == c.id => t.place,
            _ => Place::de(c),
        };
        let a_part = |c: &Canal| !c.invited && gelee(c) != Place::Section;
        let de = |cle: &str| -> Vec<&Canal> {
            visibles.iter().copied().filter(|c| !c.invited && !a_part(c) && place(c) == cle).collect()
        };
        let ordre: Vec<String> = if self.section_order.is_empty() {
            vec!["channels".into(), "dms".into()]
        } else {
            self.section_order.clone()
        };

        let mut sections = Vec::new();
        let mut invitations: Vec<&Canal> = visibles.iter().copied().filter(|c| c.invited).collect();
        invitations.sort_by_key(|c| c.order);
        sections.push(Section { titre: "Invitations".into(), canaux: invitations });
        let mut non_lus: Vec<&Canal> = visibles.iter().copied().filter(|c| a_part(c)).collect();
        non_lus.sort_by_key(|c| (gelee(c) != Place::Mention, c.order));
        sections.push(Section { titre: "Non lus".into(), canaux: non_lus });
        sections.push(Section { titre: "Favoris".into(), canaux: par_nom(de("fav")) });
        for id in &ordre {
            match id.as_str() {
                "channels" => sections.push(Section { titre: "Canaux".into(), canaux: par_nom(de("channels")) }),
                "dms" => {
                    let mut directs = de("dms");
                    directs.sort_by_key(|c| c.order);
                    sections.push(Section { titre: "Messages directs".into(), canaux: directs });
                }
                autre => {
                    if let Some(section) = perso(autre) {
                        sections.push(Section { titre: section.name.clone(), canaux: par_nom(de(autre)) });
                    }
                }
            }
        }
        sections.push(Section { titre: "Basse priorité".into(), canaux: par_nom(de("low")) });
        sections.retain(|s| !s.canaux.is_empty() || s.titre == "Canaux" || s.titre == "Messages directs");
        sections
    }
}

/// Par nom, partie par partie, comme l'app (`byName`, #1585) : un canal vient avant
/// ceux qu'il contient, puis « Général », puis l'ordre alphabétique.
fn par_nom(mut canaux: Vec<&Canal>) -> Vec<&Canal> {
    canaux.sort_by_cached_key(|c| rang(&c.name));
    canaux
}

/// Ce qui range un nom : pour chaque partie de « Projet / Général », « Général »
/// d'abord (`false` avant `true`), puis ses signes.
fn rang(nom: &str) -> Vec<(bool, Vec<Signe>)> {
    let parties = nom.split('/').map(|p| plier(p.trim())).filter(|p| !p.is_empty());
    parties.map(|p| (!general(&p), signes(&p))).collect()
}

/// Dans l'ordre de l'app : la ponctuation et les symboles, les nombres, les lettres.
#[derive(PartialEq, Eq, PartialOrd, Ord)]
enum Signe {
    Autre(char),
    /// Sa longueur puis ses chiffres, sans zéro devant : « 2 » avant « 10 ».
    Nombre(usize, String),
    Lettre(char),
}

fn signes(partie: &str) -> Vec<Signe> {
    let mut signes = Vec::new();
    let mut reste = partie;
    while let Some(c) = reste.chars().next() {
        if c.is_ascii_digit() {
            let fin = reste.find(|c: char| !c.is_ascii_digit()).unwrap_or(reste.len());
            let nombre = reste[..fin].trim_start_matches('0');
            signes.push(Signe::Nombre(nombre.len(), nombre.to_owned()));
            reste = &reste[fin..];
        } else {
            signes.push(if c.is_alphabetic() { Signe::Lettre(c) } else { Signe::Autre(c) });
            reste = &reste[c.len_utf8()..];
        }
    }
    signes
}

/// « Général », avec ou sans « # » devant ; le nom est déjà plié.
fn general(partie: &str) -> bool {
    let nom = partie.trim_start_matches('#').trim_start();
    nom.strip_prefix("general").is_some_and(|reste| !reste.starts_with(|ch: char| ch.is_alphanumeric() || ch == '_'))
}

/// Minuscules sans accents, pour trier comme on lit.
pub fn plier(texte: &str) -> String {
    let mut plie = String::with_capacity(texte.len());
    for c in texte.chars().flat_map(char::to_lowercase) {
        match c {
            'à' | 'â' | 'ä' | 'á' | 'ã' | 'å' => plie.push('a'),
            'ç' => plie.push('c'),
            'é' | 'è' | 'ê' | 'ë' => plie.push('e'),
            'î' | 'ï' | 'í' | 'ì' => plie.push('i'),
            'ô' | 'ö' | 'ó' | 'ò' | 'õ' => plie.push('o'),
            'ù' | 'û' | 'ü' | 'ú' => plie.push('u'),
            'ÿ' => plie.push('y'),
            'œ' => plie.push_str("oe"),
            'æ' => plie.push_str("ae"),
            autre => plie.push(autre),
        }
    }
    plie
}

#[cfg(test)]
mod tests {
    use super::*;

    fn canal(id: &str, nom: &str) -> Canal {
        Canal {
            id: id.into(),
            name: nom.into(),
            kind: "team".into(),
            team_ids: vec!["!equipe".into()],
            ..Default::default()
        }
    }

    fn titres(sections: &[Section]) -> Vec<String> {
        sections
            .iter()
            .map(|s| {
                format!("{} : {}", s.titre, s.canaux.iter().map(|c| c.name.as_str()).collect::<Vec<_>>().join(", "))
            })
            .collect()
    }

    #[test]
    fn sections_comme_la_barre_laterale() {
        let mut fav = canal("!fav", "Zèbre");
        fav.favourite = true;
        let mut bas = canal("!bas", "Archives");
        bas.low_priority = true;
        let mut range = canal("!range", "Projet");
        range.section = Some("element.io.section.x".into());
        range.favourite = false;
        let mut invite = canal("!inv", "Invitation");
        invite.invited = true;
        let mut dm = canal("!dm", "Camille");
        dm.kind = "dm".into();
        dm.team_ids.clear();
        let ailleurs = Canal { team_ids: vec!["!autre".into()], ..canal("!ailleurs", "Ailleurs") };
        let salons = Salons {
            teams: vec![Equipe { id: "!equipe".into(), name: "Équipe".into(), ..Default::default() }],
            channels: vec![
                canal("!b", "Écoles"),
                canal("!a", "agenda"),
                canal("!g", "Général"),
                fav,
                bas,
                range,
                invite,
                dm,
                ailleurs,
            ],
            sections: vec![SectionPerso { id: "element.io.section.x".into(), name: "Suivi".into() }],
            section_order: vec!["element.io.section.x".into(), "channels".into(), "dms".into()],
            ..Default::default()
        };
        assert_eq!(
            titres(&salons.sections("!equipe", None)),
            [
                "Invitations : Invitation",
                "Favoris : Zèbre",
                "Suivi : Projet",
                "Canaux : Général, agenda, Écoles",
                "Messages directs : Camille",
                "Basse priorité : Archives",
            ]
        );
    }

    /// Comme le bureau (#649, #766) : les non-lus en tête, les mentions
    /// d'abord ; le canal ouvert garde sa place le temps de sa lecture (#857).
    #[test]
    fn non_lus_en_tete() {
        let mut recent = canal("!recent", "Récent");
        recent.unread = true;
        recent.order = 1;
        let mut ancien = canal("!ancien", "Ancien");
        ancien.unread = true;
        ancien.order = 5;
        let mut mention = canal("!mention", "Mention");
        mention.unread = true;
        mention.mentions = 1;
        mention.order = 9;
        let mut fav = canal("!fav", "Favori");
        fav.favourite = true;
        fav.unread = true;
        fav.order = 3;
        let mut invite = canal("!inv", "Invitation");
        invite.invited = true;
        invite.unread = true;
        let mut fil = canal("!fil", "Fil seul");
        fil.unread_threads = vec!["$racine".into()];
        let salons = Salons {
            channels: vec![canal("!lu", "Lu"), recent, ancien, mention, fav, invite, fil],
            ..Default::default()
        };
        assert_eq!(
            titres(&salons.sections("!equipe", None)),
            [
                "Invitations : Invitation",
                "Non lus : Mention, Récent, Favori, Ancien",
                "Canaux : Fil seul, Lu",
                "Messages directs : ",
            ]
        );

        // Lu pendant qu'on y est : « Récent » reste dans « Non lus ».
        let mut lu = salons.clone();
        lu.channels.iter_mut().find(|c| c.id == "!recent").unwrap().unread = false;
        let tenu = Tenu { room_id: "!recent".into(), place: Place::NonLu };
        assert_eq!(titres(&lu.sections("!equipe", Some(&tenu)))[1], "Non lus : Mention, Récent, Favori, Ancien");
        assert_eq!(titres(&lu.sections("!equipe", None))[1], "Non lus : Mention, Favori, Ancien");

        // Ouvert lu, il ne part pas dans « Non lus » à un nouveau message.
        let tenu = Tenu { room_id: "!lu".into(), place: Place::Section };
        let mut nouveau = salons.clone();
        nouveau.channels.iter_mut().find(|c| c.id == "!lu").unwrap().unread = true;
        assert_eq!(titres(&nouveau.sections("!equipe", Some(&tenu)))[2], "Canaux : Fil seul, Lu");
    }

    /// Une invitation à une équipe (#1080), telle que le moteur l'écrit : dans
    /// « Invitations » de chaque équipe, sans faire naître « Autres canaux ».
    #[test]
    fn invitation_a_une_equipe() {
        use alpaga_moteur::model::{RoomsUpdate, TeamInvite};
        let invitation = TeamInvite {
            id: "!nouvelle".into(),
            name: "Atelier".into(),
            avatar: None,
            topic: "Le sujet".into(),
            inviter: Some("Camille".into()),
        };
        let envoye = RoomsUpdate { team_invites: vec![invitation], ..Default::default() };
        let mut salons: Salons = serde_json::from_str(&serde_json::to_string(&envoye).unwrap()).unwrap();
        salons.teams =
            ["!e1", "!e2"].map(|id| Equipe { id: id.into(), name: id.into(), ..Default::default() }).to_vec();
        salons.ranger_les_equipes();
        for equipe in ["!e1", "!e2"] {
            assert_eq!(titres(&salons.sections(equipe, None))[0], "Invitations : Atelier");
        }
        assert_eq!(salons.equipes().len(), 2);
        let canal = &salons.channels[0];
        assert!(canal.est_une_equipe() && canal.invited);
        assert_eq!((canal.topic.as_str(), canal.inviter.as_deref()), ("Le sujet", Some("Camille")));
    }

    #[test]
    fn equipes_et_canaux_ranges_nulle_part() {
        let mut salons = Salons {
            teams: vec![Equipe { id: "!e".into(), name: "E".into(), ..Default::default() }],
            ..Default::default()
        };
        assert_eq!(salons.equipes().len(), 1);
        salons.channels.push(Canal { kind: "team".into(), ..Default::default() });
        let equipes = salons.equipes();
        assert_eq!((equipes[0].id.as_str(), equipes[0].name.as_str()), (AUTRES, "Autres canaux"));
        assert_eq!(Salons::default().equipes()[0].name, "Mes canaux");
    }

    #[test]
    fn noms_plies() {
        assert_eq!(plier("Écoles Œuvre"), "ecoles oeuvre");
        assert!(general(&plier("# Général")));
        assert!(!general(&plier("Généralités")));
    }

    /// Les exemples de l'app (`store.test.ts`, #1581) : la TUI donne le même ordre.
    #[test]
    fn noms_en_plusieurs_parties() {
        let ranger = |noms: &[&str]| -> Vec<String> {
            let canaux: Vec<Canal> = noms.iter().map(|nom| canal("!c", nom)).collect();
            par_nom(canaux.iter().collect()).into_iter().map(|c| c.name.clone()).collect()
        };
        let ordre = [
            "Général",
            "Achats",
            "Projet",
            "Projet / Général",
            "Projet / Achats",
            "Projet / Équipe",
            "Projet / Équipe / Général",
            "Projet / Équipe / Budget",
            "Projet / Équipe - externes",
            "Zone",
        ];
        assert_eq!(ranger(&[9, 8, 7, 6, 5, 4, 3, 2, 1, 0].map(|i| ordre[i])), ordre);
        assert_eq!(ranger(&[6, 3, 9, 0, 8, 1, 5, 2, 7, 4].map(|i| ordre[i])), ordre);
        // Avec ou sans espaces autour de « / », sans tenir compte des accents ni de la casse.
        assert_eq!(
            ranger(&["projet/Budget", "Projet / achats", "PROJET/GÉNÉRAL", "Projet"]),
            ["Projet", "PROJET/GÉNÉRAL", "Projet / achats", "projet/Budget"]
        );
        assert_eq!(ranger(&["Projet / Achats", "Projet /general"]), ["Projet /general", "Projet / Achats"]);
        // « Généralités » n'est pas « Général ».
        assert_eq!(ranger(&["Projet / Généralités", "Projet / Achats"]), ["Projet / Achats", "Projet / Généralités"]);
        // Les nombres dans leur ordre, et l'emoji avant les lettres.
        assert_eq!(
            ranger(&["zèbre", "Éco", "canal 10", "canal 2", "alpha", "Général", "🚀 Lancement"]),
            ["Général", "🚀 Lancement", "alpha", "canal 2", "canal 10", "Éco", "zèbre"]
        );
    }
}
