//! La liste des canaux, comme la barre latérale de l'app
//! (`buildSections`, `src/components/Navigation.tsx`) : une équipe à la fois,
//! les conversations directes dans toutes ; Invitations, Favoris, les sections
//! dans l'ordre du compte (Canaux, Messages directs, sections personnelles),
//! puis Basse priorité.

use serde::Deserialize;

/// Les canaux de l'équipe « Autres canaux » : rangés dans aucun espace.
pub const AUTRES: &str = "__autres__";

/// La liste des salons, comme le moteur l'envoie (`RoomsUpdate`, événement `rooms`).
#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct Salons {
    pub teams: Vec<Equipe>,
    pub channels: Vec<Canal>,
    pub sections: Vec<SectionPerso>,
    pub section_order: Vec<String>,
}

#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct Equipe {
    pub id: String,
    pub name: String,
}

#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct Canal {
    pub id: String,
    pub team_ids: Vec<String>,
    pub name: String,
    /// `team`, `invite`, `forum`, `dm` ou `group`.
    pub kind: String,
    pub unread: bool,
    pub unread_count: u64,
    pub mentions: u64,
    /// Fils qui ont des réponses non lues.
    pub unread_threads: Vec<String>,
    pub favourite: bool,
    pub low_priority: bool,
    pub invited: bool,
    /// Rang dans l'ordre d'activité récente.
    pub order: u32,
    pub section: Option<String>,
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

    fn dans(&self, equipe: &str) -> bool {
        self.direct()
            || if equipe == AUTRES { self.team_ids.is_empty() } else { self.team_ids.iter().any(|t| t == equipe) }
    }

    /// Non lu : messages, fils ou mentions.
    pub fn non_lu(&self) -> bool {
        self.unread || self.mentions > 0 || !self.unread_threads.is_empty()
    }
}

/// Une section affichée et ses canaux, déjà triés.
#[derive(Debug, PartialEq)]
pub struct Section<'a> {
    pub titre: String,
    pub canaux: Vec<&'a Canal>,
}

impl Salons {
    /// Les équipes à parcourir : les espaces, et « Autres canaux » en tête s'il
    /// y a des canaux rangés nulle part (« Mes canaux » sans aucun espace).
    pub fn equipes(&self) -> Vec<Equipe> {
        let mut liste = self.teams.clone();
        let orphelins = self.channels.iter().any(|c| c.team_ids.is_empty() && !c.direct());
        if orphelins || liste.is_empty() {
            let nom = if self.teams.is_empty() { "Mes canaux" } else { "Autres canaux" };
            liste.insert(0, Equipe { id: AUTRES.to_owned(), name: nom.to_owned() });
        }
        liste
    }

    /// Les sections d'une équipe, vides retirées sauf Canaux et Messages directs.
    pub fn sections(&self, equipe: &str) -> Vec<Section<'_>> {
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
        let de =
            |cle: &str| -> Vec<&Canal> { visibles.iter().copied().filter(|c| !c.invited && place(c) == cle).collect() };
        let ordre: Vec<String> = if self.section_order.is_empty() {
            vec!["channels".into(), "dms".into()]
        } else {
            self.section_order.clone()
        };

        let mut sections = Vec::new();
        let mut invitations: Vec<&Canal> = visibles.iter().copied().filter(|c| c.invited).collect();
        invitations.sort_by_key(|c| c.order);
        sections.push(Section { titre: "Invitations".into(), canaux: invitations });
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

/// Par nom, sans casse ni accents, les canaux « général » en tête, comme l'app.
fn par_nom(mut canaux: Vec<&Canal>) -> Vec<&Canal> {
    canaux.sort_by(|a, b| general(b).cmp(&general(a)).then_with(|| plier(&a.name).cmp(&plier(&b.name))));
    canaux
}

fn general(c: &Canal) -> bool {
    let nom = plier(&c.name);
    let nom = nom.trim_start_matches('#').trim_start();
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
            teams: vec![Equipe { id: "!equipe".into(), name: "Équipe".into() }],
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
        };
        assert_eq!(
            titres(&salons.sections("!equipe")),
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

    #[test]
    fn equipes_et_canaux_ranges_nulle_part() {
        let mut salons = Salons { teams: vec![Equipe { id: "!e".into(), name: "E".into() }], ..Default::default() };
        assert_eq!(salons.equipes().len(), 1);
        salons.channels.push(Canal { kind: "team".into(), ..Default::default() });
        let equipes = salons.equipes();
        assert_eq!((equipes[0].id.as_str(), equipes[0].name.as_str()), (AUTRES, "Autres canaux"));
        assert_eq!(Salons::default().equipes()[0].name, "Mes canaux");
    }

    #[test]
    fn noms_plies() {
        assert_eq!(plier("Écoles Œuvre"), "ecoles oeuvre");
        assert!(general(&canal("!g", "# Général")));
        assert!(!general(&canal("!g", "Généralités")));
    }
}
