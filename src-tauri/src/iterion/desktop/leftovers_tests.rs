use std::{
    fs::{self, Permissions},
    os::unix::fs::{PermissionsExt, symlink},
};

use super::{
    super::workflow::{sweep, tests::Dir},
    thorough::clear,
    *,
};

fn erase(folder: &Path) -> Result<()> {
    super::erase(&[folder.to_owned()])
}

/// Un dossier de travail à effacer, et un témoin à côté.
struct Bench {
    _dir: Dir,
    folder: PathBuf,
    witness: PathBuf,
}

impl Bench {
    fn new() -> Self {
        let dir = Dir::new();
        let (folder, witness) = (dir.0.join("lancements").join("reste"), dir.0.join("ailleurs"));
        fs::create_dir_all(&folder).unwrap();
        fs::create_dir(&witness).unwrap();
        fs::write(witness.join("garde"), "à l'agent").unwrap();
        fs::set_permissions(&witness, Permissions::from_mode(0o500)).unwrap();
        Self { _dir: dir, folder, witness }
    }

    /// Effacé en entier, et rien d'autre n'a bougé.
    fn erased(&self) {
        erase(&self.folder).unwrap();
        assert_eq!(fs::read_dir(self.folder.parent().unwrap()).unwrap().count(), 0, "rien ne reste");
        assert_eq!(fs::read_to_string(self.witness.join("garde")).unwrap(), "à l'agent");
        assert_eq!(fs::metadata(&self.witness).unwrap().permissions().mode() & 0o777, 0o500, "droits du témoin");
        fs::set_permissions(&self.witness, Permissions::from_mode(0o700)).unwrap();
    }
}

fn closed(path: &Path, mode: u32) {
    fs::create_dir(path).unwrap();
    fs::write(path.join("message"), "en clair").unwrap();
    fs::create_dir(path.join("dedans")).unwrap();
    fs::set_permissions(path, Permissions::from_mode(mode)).unwrap();
}

#[test]
fn un_dossier_ferme_s_efface() {
    let bench = Bench::new();
    for (name, mode) in [("sans-liste", 0o300), ("fermé", 0o000), ("sans-écriture", 0o500)] {
        closed(&bench.folder.join(name), mode);
    }
    fs::create_dir(bench.folder.join("plus-bas")).unwrap();
    closed(&bench.folder.join("plus-bas").join("fermé"), 0o000);
    fs::set_permissions(&bench.folder, Permissions::from_mode(0o000)).unwrap();
    bench.erased();
}

/// Sur Mac, une liste d'accès peut interdire à l'agent d'ôter son propre fichier. iterion
/// ne peut en poser qu'en le créant.
#[cfg(target_os = "macos")]
#[test]
fn ce_qu_une_liste_d_acces_garde_s_efface() {
    let bench = Bench::new();
    let folder = bench.folder.join("dossier");
    fs::create_dir(&folder).unwrap();
    for (place, denied) in [
        (folder.join("message"), "delete,read,write"),
        (folder.clone(), "delete,list,search,delete_child"),
        (bench.folder.join("seul"), "delete"),
    ] {
        if !place.exists() {
            fs::write(&place, "en clair").unwrap();
        }
        let mut chmod = std::process::Command::new("/bin/chmod");
        assert!(chmod.args(["+a", &format!("everyone deny {denied}")]).arg(&place).status().unwrap().success());
    }
    assert!(fs::remove_dir_all(&bench.folder).is_err(), "témoin : l'effacement ordinaire n'y arrive pas");
    bench.erased();
}

/// Un lien part, pas ce qu'il montre, où qu'il soit.
#[test]
fn un_lien_ne_se_suit_pas() {
    let bench = Bench::new();
    fs::create_dir_all(bench.folder.join("a").join("b")).unwrap();
    for place in [bench.folder.clone(), bench.folder.join("a"), bench.folder.join("a").join("b")] {
        symlink(&bench.witness, place.join("dossier")).unwrap();
        symlink(bench.witness.join("garde"), place.join("fichier")).unwrap();
        symlink("/nulle/part", place.join("rompu")).unwrap();
    }
    bench.erased();
}

/// Bien plus profond qu'un fil n'a de pile, qu'un chemin n'a de longueur et
/// qu'un programme n'a de fichiers ouverts.
#[test]
fn une_arborescence_sans_fond_s_efface() {
    let bench = Bench::new();
    let (deep, above) = (bench.folder.join("fond"), bench.folder.join("au-dessus"));
    fs::create_dir(&deep).unwrap();
    for _ in 0..20_000 {
        fs::create_dir(&above).unwrap();
        fs::rename(&deep, above.join("d")).unwrap();
        fs::rename(&above, &deep).unwrap();
    }
    bench.erased();
}

/// Chaque essai avance, même sans temps : un iterion piégé ne peut pas rendre son
/// dossier si long à vider qu'il ne parte jamais. Un dossier trop profond se coupe, et le
/// morceau reste à côté pour le ménage suivant.
#[test]
fn un_essai_trop_court_est_une_erreur_mais_il_avance() {
    let bench = Bench::new();
    let runs = bench.folder.parent().unwrap();
    for name in ["un", "deux", "trois"] {
        fs::write(bench.folder.join(name), "en clair").unwrap();
    }
    fs::create_dir_all(bench.folder.join("a").join("b").join("c").join("d")).unwrap();
    let (mut tries, mut pieces) = (0, 0);
    loop {
        let left: Vec<_> = fs::read_dir(runs).unwrap().map(|entry| entry.unwrap().path()).collect();
        let Some(folder) = left.first() else { break };
        pieces += usize::from(*folder != bench.folder);
        if let Err(refused) = clear(folder, Duration::ZERO) {
            assert!(refused.to_string().contains("trop long"), "{refused:#}");
        }
        tries += 1;
        assert!(tries < 50, "les essais n'avancent pas");
    }
    assert!(tries > 5 && pieces > 0, "témoin : {tries} essais, {pieces} morceaux");
    bench.erased();
}

/// Rien ne se coupe, comme sur un disque plein : un dossier profond part sur place.
#[test]
fn ce_qui_ne_se_coupe_pas_part_sur_place() {
    let bench = Bench::new();
    let runs = bench.folder.parent().unwrap();
    let deep = (0..300).fold(bench.folder.join("fond"), |path, _| path.join("d"));
    fs::create_dir_all(&deep).unwrap();
    fs::write(deep.join("message"), "en clair").unwrap();
    fs::set_permissions(runs, Permissions::from_mode(0o500)).unwrap();
    // Sans temps, un essai couperait dès le deuxième niveau : il descend, et ôte le fond.
    assert!(clear(&bench.folder, Duration::ZERO).is_err());
    assert!(!deep.join("message").exists() && deep.is_dir());
    fs::set_permissions(runs, Permissions::from_mode(0o700)).unwrap();
    bench.erased();
}

/// Ce que le système refuse d'ôter n'arrête pas le reste, et se dit.
#[test]
fn ce_qui_resiste_n_arrete_pas_le_reste() {
    let bench = Bench::new();
    let (stays, goes) = (bench.folder.join("reste"), bench.folder.join("part"));
    for place in [&stays, &goes] {
        fs::create_dir_all(place.join("dedans")).unwrap();
        fs::write(place.join("dedans").join("message"), "en clair").unwrap();
    }
    fs::write(bench.folder.join("devant"), "x").unwrap();
    let message = stays.join("dedans").join("message");
    let refused = resisting(&message, &goes, || clear(&bench.folder, PATIENCE).unwrap_err());
    assert_eq!(refused.downcast::<std::io::Error>().unwrap().kind(), ErrorKind::PermissionDenied);
    assert!(message.exists(), "témoin : il résiste");
    assert!(!goes.join("dedans").join("message").exists(), "le reste devait partir");
    bench.erased();
}

/// `work`, dans un fil qui n'ôte de fichier que dans `goes`.
#[cfg(target_os = "linux")]
fn resisting<T: Send>(_message: &Path, goes: &Path, work: impl FnOnce() -> T + Send) -> T {
    use landlock::{AccessFs, PathBeneath, PathFd, Ruleset, RulesetAttr, RulesetCreatedAttr};
    let rules = Ruleset::default().handle_access(AccessFs::RemoveFile).unwrap().create().unwrap();
    let rules = rules.add_rule(PathBeneath::new(PathFd::new(goes).unwrap(), AccessFs::RemoveFile)).unwrap();
    let confined = || {
        rules.restrict_self().unwrap();
        work()
    };
    std::thread::scope(|scope| scope.spawn(confined).join().unwrap())
}

/// `work`, pendant que `message` est verrouillé.
#[cfg(target_os = "macos")]
fn resisting<T>(message: &Path, _goes: &Path, work: impl FnOnce() -> T) -> T {
    let lock = |flag| std::process::Command::new("/usr/bin/chflags").arg(flag).arg(message).status().unwrap().success();
    assert!(lock("uchg"));
    let done = work();
    assert!(lock("nouchg"));
    done
}

/// Un dossier changé en lien entre sa lecture et son ouverture.
#[test]
fn un_dossier_change_en_lien_ne_s_ouvre_pas() {
    let bench = Bench::new();
    symlink(&bench.witness, bench.folder.join("dossier")).unwrap();
    assert!(thorough::Held::hold(&bench.folder).unwrap().open("dossier".as_ref()).is_err());
    bench.erased();
}

/// Un dossier déplacé pendant qu'on le vide : on ne remonte pas là où il est allé.
#[test]
fn un_dossier_deplace_ne_fait_pas_remonter_ailleurs() {
    let bench = Bench::new();
    let from = bench.folder.join("départ");
    fs::create_dir_all(from.join("dedans")).unwrap();
    let above = thorough::Held::hold(&from).unwrap();
    let (id, inside) = (above.id().unwrap(), above.open("dedans".as_ref()).unwrap());
    assert_eq!(inside.above(id).unwrap().expect("témoin : pas encore déplacé").id().unwrap(), id);
    fs::rename(from.join("dedans"), bench.folder.join("ailleurs")).unwrap();
    assert!(inside.above(id).unwrap().is_none());
    bench.erased();
}

/// Un programme qui vit encore déplace sans cesse des dossiers, et met à leur place un
/// lien ou un fichier.
#[test]
fn un_dossier_qui_change_sans_cesse_s_efface() {
    let bench = Bench::new();
    let (here, there) = (bench.folder.join("ici"), bench.folder.join("là").join("bas"));
    let stop = std::sync::atomic::AtomicBool::new(false);
    std::thread::scope(|scope| {
        scope.spawn(|| {
            // Tout peut échouer : l'effacement passe par là aussi.
            while !stop.load(std::sync::atomic::Ordering::Relaxed) {
                let _ = fs::create_dir_all(here.join("a").join("b").join("c"));
                let _ = fs::create_dir_all(there.parent().unwrap());
                let _ = fs::rename(&here, &there);
                let _ = symlink(&bench.witness, &here);
                let _ = fs::remove_file(&here);
                let _ = fs::write(&here, "en clair");
                let _ = fs::remove_file(&here);
                let _ = fs::rename(&there, &here);
            }
        });
        // Aboutir ou non dépend du moment ; rien d'autre ne doit bouger.
        for _ in 0..200 {
            let _ = clear(&bench.folder, PATIENCE);
        }
        stop.store(true, std::sync::atomic::Ordering::Relaxed);
    });
    bench.erased();
}

/// Un fichier arrive dans un dossier déjà lu : l'effacement refait un tour.
#[test]
fn ce_qui_arrive_pendant_l_effacement_part_aussi() {
    let late = (0..20).any(|_| {
        let bench = Bench::new();
        let (big, late) = (bench.folder.join("gros"), bench.folder.join("tardif"));
        fs::create_dir(&big).unwrap();
        for name in 0..5_000 {
            fs::write(big.join(name.to_string()), "").unwrap();
        }
        let written = std::thread::scope(|scope| {
            // « gros » se vide : la lecture du dossier au-dessus est finie, pas son retrait.
            let writing = scope.spawn(|| {
                let begun = Instant::now();
                while (0..10).all(|name| big.join(name.to_string()).exists()) && begun.elapsed() < PATIENCE {}
                fs::write(&late, "en clair").is_ok()
            });
            clear(&bench.folder, PATIENCE).unwrap();
            writing.join().unwrap()
        });
        bench.erased();
        written
    });
    assert!(late, "témoin : aucun fichier n'est arrivé à temps");
}

/// Le reste d'un iterion piégé ne protège pas celui d'un lancement ordinaire.
#[test]
fn un_reste_qui_resiste_n_empeche_pas_d_effacer_les_autres() {
    let bench = Bench::new();
    let runs = bench.folder.parent().unwrap().to_owned();
    let messages = ["reste", "autre", "dernier"].map(|name| runs.join(name).join("message"));
    for message in &messages {
        fs::create_dir_all(message.parent().unwrap()).unwrap();
        fs::write(message, "en clair").unwrap();
    }
    // Chacun se vide, et aucun ne se retire.
    fs::set_permissions(&runs, Permissions::from_mode(0o500)).unwrap();
    assert!(erase(&runs.join("reste")).is_err(), "un succès doit dire vrai");
    assert!(sweep(&runs).is_err());
    assert_eq!(messages.map(|message| message.exists()), [false; 3]);
    fs::set_permissions(&runs, Permissions::from_mode(0o700)).unwrap();
    sweep(&runs).unwrap();
    assert_eq!(fs::read_dir(&runs).unwrap().count(), 0);
}

/// iterion choisit combien de dossiers il laisse : au-delà d'un temps, on s'arrête là.
#[test]
fn des_milliers_de_restes_ne_retiennent_pas_alpaga() {
    let bench = Bench::new();
    let left = ["un", "deux", "trois"].map(|name| bench.folder.join(name));
    for folder in &left {
        fs::create_dir(folder).unwrap();
    }
    assert!(erase_within(&left, Duration::ZERO).unwrap_err().to_string().contains("trop long"));
    assert_eq!(left.map(|folder| folder.exists()), [false, true, true], "le premier part quand même");
}

/// La déconnexion n'attend qu'un temps la fin d'un lancement : les deux effacent
/// alors le même dossier.
#[test]
fn deux_effacements_a_la_fois_aboutissent() {
    for _ in 0..20 {
        let bench = Bench::new();
        let both = || {
            std::thread::scope(|scope| {
                for done in [0, 1].map(|_| scope.spawn(|| erase(&bench.folder))) {
                    done.join().unwrap().unwrap();
                }
            });
            assert_eq!(fs::read_dir(bench.folder.parent().unwrap()).unwrap().count(), 0, "rien ne reste");
        };
        for name in 0..400 {
            let folder = bench.folder.join((name % 10).to_string());
            fs::create_dir_all(&folder).unwrap();
            fs::write(folder.join(name.to_string()), "en clair").unwrap();
        }
        // Les dossiers que l'un remonte apparaissent derrière la lecture de l'autre.
        fs::create_dir_all((0..400).fold(bench.folder.join("fond"), |path, _| path.join("d"))).unwrap();
        both();
        // Tout parti entre-temps n'est pas une erreur non plus, même avec la base du compte.
        clear(&bench.folder, PATIENCE).unwrap();
        clear(&bench.folder.join("dossier"), PATIENCE).unwrap();
        // Ici, l'un ôte sans cesse le dossier que l'autre vient d'ouvrir.
        for name in 0..1_000 {
            fs::create_dir_all(bench.folder.join(name.to_string())).unwrap();
        }
        both();
        // Ici, tous deux veulent couper le même dossier, et rien d'autre n'avance.
        fs::create_dir_all((1..=DEPTH).fold(bench.folder.clone(), |path, _| path.join("d"))).unwrap();
        both();
        bench.erased();
    }
}

#[test]
fn seul_un_vrai_fichier_se_lit_et_pas_trop_long() {
    let bench = Bench::new();
    let path = bench.folder.join("run.json");
    fs::write(&path, "12345678").unwrap();
    let read = |limit| read(&bench.folder, &path, limit);
    assert_eq!(read(8).unwrap(), b"12345678");
    assert!(read(7).unwrap_err().to_string().contains("plus long"));
    for target in ["/dev/zero", "/dev/ptmx", bench.witness.join("garde").to_str().unwrap()] {
        fs::remove_file(&path).unwrap();
        symlink(target, &path).unwrap();
        assert!(read(8).unwrap_err().to_string().contains("pas un fichier"), "{target}");
    }
    fs::remove_file(&path).unwrap();
    fs::create_dir(&path).unwrap();
    assert!(read(8).unwrap_err().to_string().contains("pas un fichier"), "un dossier");
    fs::set_permissions(&bench.witness, Permissions::from_mode(0o700)).unwrap();
}

/// Un lien au milieu du chemin, ou un nom qui remonte : iterion ne pourrait pas lire ce
/// fichier, Alpaga ne le lit pas pour lui.
#[test]
fn un_chemin_detourne_ne_mene_pas_dehors() {
    let bench = Bench::new();
    symlink(&bench.witness, bench.folder.join("runs")).unwrap();
    for (path, why) in [("runs/garde", "Not a directory"), ("../../ailleurs/garde", "hors du dossier")] {
        let path = bench.folder.join(path);
        assert_eq!(fs::read(&path).unwrap(), "à l'agent".as_bytes(), "témoin");
        let refused = read(&bench.folder, &path, 99).unwrap_err();
        assert!(refused.to_string().contains(why), "{refused:#}");
    }
    fs::set_permissions(&bench.witness, Permissions::from_mode(0o700)).unwrap();
}
