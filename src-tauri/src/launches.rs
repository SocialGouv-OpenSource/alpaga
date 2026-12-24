//! Alpaga se ferme plusieurs fois de suite à l'ouverture (#1186) : il s'ouvre
//! alors sans lancer le moteur, et propose la mise à jour.
//!
//! Avant d'ouvrir la session, chaque lancement ajoute un à la note : un petit
//! fichier, avec la version et le nombre d'ouvertures mal finies. La note
//! revient à zéro après `STEADY` de marche, ou à la sortie normale de l'app
//! (`RunEvent::Exit`) : « Quitter », l'arrêt du système sur Mac et sous
//! Windows, une relance pour mise à jour. Un arrêt brutal n'y passe pas : la
//! note reste. À `LIMIT`, le moteur attend, sans trousseau, ni base, ni
//! synchronisation, que l'agent choisisse « Ouvrir quand même ».
//!
//! Ce code ne doit jamais empêcher Alpaga de s'ouvrir :
//! - une note absente, illisible ou d'une autre version compte pour zéro ;
//! - si la note ne peut pas s'écrire, le moteur est lancé comme d'habitude :
//!   elle ne pourrait pas non plus revenir à zéro ;
//! - rien d'autre que la note n'est écrit, et rien n'est effacé.
//!
//! Au téléphone (#1187), un lancement ne compte que si l'app arrive au premier
//! plan : iOS la réveille aussi en arrière-plan, sans que personne l'ouvre. Et
//! la quitter pour une autre app est une sortie normale : le système peut la
//! fermer ensuite, pour libérer de la mémoire.

use std::{
    path::{Path, PathBuf},
    sync::atomic::{AtomicBool, Ordering},
    time::Duration,
};

/// La note, dans le dossier de données de l'app.
pub const FILE: &str = "ouvertures.txt";
/// Ouvertures mal finies, de suite, avant de retenir le moteur.
const LIMIT: u32 = 2;
/// Au bout de ce temps de marche, l'ouverture s'est bien passée.
pub const STEADY: Duration = Duration::from_secs(60);

/// Les ouvertures de cette version, et si le moteur est lancé.
pub struct Launches {
    /// Rien : ce lancement ne compte pas.
    note: Option<PathBuf>,
    version: String,
    /// Les ouvertures mal finies avant ce lancement.
    failed: u32,
    /// Ce lancement est déjà compté, ou déjà réussi.
    noted: AtomicBool,
    started: AtomicBool,
}

impl Launches {
    /// Lit la note et dit s'il faut retenir le moteur (`held`). Ce lancement ne
    /// compte pas encore (`count`). `note` : le fichier, ou rien pour un
    /// lancement qui ne compte pas.
    pub fn begin(note: Option<PathBuf>, version: &str) -> Self {
        let failed = note.as_deref().map_or(0, |note| read(note, version));
        // La note est réécrite telle quelle, pour savoir qu'elle pourra revenir à zéro.
        let held = failed >= LIMIT && note.as_deref().is_some_and(|note| save(note, version, failed));
        if held {
            // Lu par l'essai de l'app construite (`outils/essai-ouvertures.sh`, #1189).
            tracing::warn!("{failed} ouvertures de suite mal finies : le moteur attend");
        }
        Self {
            note,
            version: version.to_owned(),
            failed,
            noted: AtomicBool::new(false),
            started: AtomicBool::new(!held),
        }
    }

    /// L'app s'ouvre devant l'agent : ce lancement compte, une fois. À la limite,
    /// ce n'est pas une ouverture de plus : la note y reste.
    pub fn count(&self) {
        let Some(note) = self.note.as_deref().filter(|_| self.failed < LIMIT) else { return };
        if !self.noted.swap(true, Ordering::SeqCst) {
            save(note, &self.version, self.failed + 1);
        }
    }

    /// Le moteur attend le choix de l'agent.
    pub fn held(&self) -> bool {
        !self.started.load(Ordering::SeqCst)
    }

    /// « Ouvrir quand même » : vrai une seule fois, pour lancer le moteur. La
    /// note reste : si l'app s'arrête encore, le lancement suivant attendra aussi.
    pub fn release(&self) -> bool {
        !self.started.swap(true, Ordering::SeqCst)
    }

    /// L'ouverture s'est bien passée, ou l'app se ferme normalement : retour à
    /// zéro. Sauf si le moteur attend encore : rien ne dit qu'il s'ouvrirait.
    pub fn settle(&self) {
        let Some(note) = self.note.as_deref().filter(|_| !self.held()) else { return };
        self.noted.store(true, Ordering::SeqCst);
        save(note, &self.version, 0);
    }
}

/// « 0.4.24 2 » : deux ouvertures mal finies de la 0.4.24.
fn read(note: &Path, version: &str) -> u32 {
    std::fs::read_to_string(note)
        .ok()
        .and_then(|text| text.trim().strip_prefix(version)?.strip_prefix(' ')?.parse().ok())
        // Une note abîmée ne retient pas Alpaga : elle ne dépasse jamais la limite.
        .filter(|count| *count <= LIMIT)
        .unwrap_or(0)
}

/// Écrit la note. Faux si elle ne s'écrit pas : le journal le dit, et l'app continue.
fn save(note: &Path, version: &str, count: u32) -> bool {
    let written = note
        .parent()
        .map_or(Ok(()), std::fs::create_dir_all)
        .and_then(|()| std::fs::write(note, format!("{version} {count}\n")));
    if let Err(e) = &written {
        tracing::warn!("note des ouvertures non écrite : {e}");
    }
    written.is_ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    const VERSION: &str = "0.4.24";

    /// Une note dans un dossier propre à l'essai, effacé à la fin.
    struct Bench(PathBuf);

    impl Bench {
        fn new(name: &str) -> Self {
            let dir = std::env::temp_dir().join(format!("alpaga-ouvertures-{}-{name}", std::process::id()));
            let _ = std::fs::remove_dir_all(&dir);
            Self(dir)
        }

        fn note(&self) -> PathBuf {
            self.0.join(FILE)
        }

        /// Un lancement devant l'agent.
        fn begin(&self) -> Launches {
            let launch = self.wake();
            launch.count();
            launch
        }

        /// Un lancement en arrière-plan : iOS réveille l'app, personne ne l'ouvre.
        fn wake(&self) -> Launches {
            Launches::begin(Some(self.note()), VERSION)
        }

        /// Un lancement qui s'arrête brutalement : rien ne remet la note à zéro.
        fn cut_short(&self) {
            assert!(!self.begin().held(), "le moteur devait être lancé");
        }
    }

    impl Drop for Bench {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn deux_ouvertures_mal_finies_retiennent_le_moteur() {
        let bench = Bench::new("deux");
        bench.cut_short();
        bench.cut_short();
        assert!(bench.begin().held());
        // Tant que l'agent n'a rien choisi, les lancements suivants attendent aussi.
        assert!(bench.begin().held());
    }

    #[test]
    fn une_ouverture_reussie_remet_a_zero() {
        let bench = Bench::new("reussie");
        bench.cut_short();
        bench.begin().settle();
        bench.cut_short();
        bench.cut_short();
        assert!(bench.begin().held());
    }

    #[test]
    fn quitter_l_ecran_ne_remet_pas_a_zero() {
        let bench = Bench::new("quitter");
        bench.cut_short();
        bench.cut_short();
        bench.begin().settle();
        assert!(bench.begin().held());
    }

    #[test]
    fn un_reveil_en_arriere_plan_ne_compte_pas() {
        let bench = Bench::new("reveil");
        for _ in 0..4 {
            assert!(!bench.wake().held());
        }
        bench.cut_short();
        bench.wake();
        bench.cut_short();
        // Deux ouvertures mal finies, malgré le réveil entre elles : même réveillée, l'app attend.
        assert!(bench.wake().held());
        assert!(bench.begin().held());
    }

    #[test]
    fn une_app_reveillee_puis_ouverte_compte_une_fois() {
        let bench = Bench::new("reveil-ouvert");
        bench.cut_short();
        let launch = bench.wake();
        launch.count();
        launch.count();
        assert!(bench.begin().held());
    }

    /// Quittée pour une autre app, elle peut être fermée par le système ; et y
    /// revenir n'est pas une nouvelle ouverture.
    #[test]
    fn une_app_quittee_puis_fermee_par_le_systeme_ne_compte_pas() {
        let bench = Bench::new("quittee");
        bench.cut_short();
        for _ in 0..4 {
            let launch = bench.begin();
            assert!(!launch.held());
            launch.settle();
            launch.count();
        }
    }

    /// Après « Ouvrir quand même », l'app revenue au premier plan garde la limite.
    #[test]
    fn revenir_apres_ouvrir_quand_meme_garde_la_limite() {
        let bench = Bench::new("revenir");
        bench.cut_short();
        bench.cut_short();
        let launch = bench.begin();
        assert!(launch.release());
        launch.count();
        assert!(bench.begin().held());
    }

    #[test]
    fn ouvrir_quand_meme_lance_le_moteur_une_fois() {
        let bench = Bench::new("quand-meme");
        bench.cut_short();
        bench.cut_short();
        let launch = bench.begin();
        assert!(launch.release());
        assert!(!launch.held());
        assert!(!launch.release(), "un double clic ne lance pas deux moteurs");
        // Arrêté encore : le lancement suivant attend.
        let launch = bench.begin();
        assert!(launch.held());
        // Cette fois l'ouverture tient.
        assert!(launch.release());
        launch.settle();
        bench.cut_short();
    }

    #[test]
    fn une_nouvelle_version_repart_de_zero() {
        let bench = Bench::new("version");
        bench.cut_short();
        bench.cut_short();
        let launch = Launches::begin(Some(bench.note()), "0.4.25");
        launch.count();
        assert!(!launch.held());
        // Un numéro qui commence pareil est une autre version.
        std::fs::write(bench.note(), "0.4.240 2\n").unwrap();
        assert!(!bench.begin().held());
    }

    #[test]
    fn une_note_illisible_ne_retient_rien() {
        let bench = Bench::new("illisible");
        std::fs::create_dir_all(&bench.0).unwrap();
        for text in ["", "\n", "0.4.24", "0.4.24 ", "0.4.24 -1", "0.4.24 deux", "0.4.24 99", "0.4.24 2 2"] {
            std::fs::write(bench.note(), text).unwrap();
            assert!(!bench.begin().held(), "{text:?}");
        }
        std::fs::write(bench.note(), [0xff, 0xfe, 0x00]).unwrap();
        assert!(!bench.begin().held());
    }

    #[test]
    fn une_note_impossible_a_ecrire_ne_retient_rien() {
        let bench = Bench::new("ecriture");
        // Un dossier à la place du fichier : ni lecture, ni écriture.
        std::fs::create_dir_all(bench.note()).unwrap();
        for _ in 0..4 {
            assert!(!bench.begin().held());
        }
        // Lisible, à la limite, mais plus modifiable : elle ne pourrait plus revenir à zéro.
        let bench = Bench::new("lecture-seule");
        bench.cut_short();
        bench.cut_short();
        let open = std::fs::metadata(bench.note()).unwrap().permissions();
        let mut locked = open.clone();
        locked.set_readonly(true);
        std::fs::set_permissions(bench.note(), locked).unwrap();
        // L'administrateur écrit partout : le refus n'existe pas pour lui.
        if std::fs::write(bench.note(), "0.4.24 2\n").is_err() {
            assert!(!bench.begin().held());
        }
        std::fs::set_permissions(bench.note(), open).unwrap();
    }

    #[test]
    fn un_lancement_qui_ne_compte_pas() {
        for _ in 0..4 {
            let launch = Launches::begin(None, VERSION);
            launch.count();
            assert!(!launch.held());
            launch.settle();
        }
    }
}
