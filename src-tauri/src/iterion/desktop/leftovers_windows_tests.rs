use std::{os::windows::fs::OpenOptionsExt, process::Command};

use windows::{
    Win32::{
        Foundation::{HLOCAL, LocalFree},
        Security::{
            Authorization::{ConvertStringSecurityDescriptorToSecurityDescriptorW, SDDL_REVISION_1},
            DACL_SECURITY_INFORMATION, PSECURITY_DESCRIPTOR, SECURITY_ATTRIBUTES, SetFileSecurityW,
        },
        Storage::FileSystem::CreateDirectoryW,
    },
    core::HSTRING,
};

use super::{super::workflow::tests::Dir, *};

/// Fait `folder` avec les droits qu'il faut pour les changer, le remplit, puis le ferme à tous.
/// Un conteneur le peut aussi, pour ce qu'il crée.
pub(crate) fn closed(folder: &Path, fill: impl FnOnce()) {
    let with = |rights: &str, use_them: &dyn Fn(PSECURITY_DESCRIPTOR)| {
        let mut read = PSECURITY_DESCRIPTOR::default();
        // SAFETY : une chaîne qui vit jusqu'au retour ; `read` est rendu après son dernier usage.
        unsafe {
            let rights = HSTRING::from(rights);
            ConvertStringSecurityDescriptorToSecurityDescriptorW(&rights, SDDL_REVISION_1, &mut read, None).unwrap();
            use_them(read);
            LocalFree(Some(HLOCAL(read.0)));
        }
    };
    let path = HSTRING::from(folder);
    with("D:P(A;OICI;FA;;;WD)(A;OICI;FA;;;AC)", &|rights| {
        let nlength = u32::try_from(size_of::<SECURITY_ATTRIBUTES>()).unwrap();
        let attributes =
            SECURITY_ATTRIBUTES { nLength: nlength, lpSecurityDescriptor: rights.0, bInheritHandle: false.into() };
        // SAFETY : une chaîne et des droits qui vivent jusqu'au retour.
        unsafe { CreateDirectoryW(&path, Some(&raw const attributes)) }.unwrap();
    });
    fill();
    with("D:P(D;OICI;FA;;;WD)", &|rights| {
        // SAFETY : une chaîne et des droits qui vivent jusqu'au retour.
        unsafe { SetFileSecurityW(&path, DACL_SECURITY_INFORMATION, rights) }.unwrap()
    });
}

/// Des messages dans des dossiers fermés l'un dans l'autre, et un à côté ; un fichier et un
/// dossier en lecture seule.
pub(crate) fn trap(folder: &Path) {
    let (above, below) = (folder.join("0-fermé"), folder.join("0-fermé").join("dedans"));
    closed(&above, || {
        fs::write(above.join("message"), "en clair").unwrap();
        fs::create_dir(above.join("gardé")).unwrap();
        for name in ["message", "gardé"] {
            let mut kept = fs::metadata(above.join(name)).unwrap().permissions();
            kept.set_readonly(true);
            fs::set_permissions(above.join(name), kept).unwrap();
        }
        closed(&below, || fs::write(below.join("message"), "en clair").unwrap());
    });
    fs::write(folder.join("message"), "en clair").unwrap();
}

#[test]
fn un_dossier_ferme_s_efface() {
    let dir = Dir::new();
    let folder = dir.0.join("reste");
    fs::create_dir(&folder).unwrap();
    trap(&folder);
    // Et sous un chemin de plus de 260 caractères.
    let deep = [(); 3].iter().fold(fs::canonicalize(&folder).unwrap(), |path, ()| path.join("x".repeat(100)));
    fs::create_dir_all(&deep).unwrap();
    trap(&deep);
    assert!(fs::remove_dir_all(&folder).is_err(), "témoin : l'effacement ordinaire n'y arrive pas");
    erase(std::slice::from_ref(&folder)).unwrap();
    assert!(!folder.exists());
}

/// Ce qui résiste, ici des fichiers tenus, est une erreur et n'arrête pas le reste, où que ce
/// soit dans l'ordre.
#[test]
fn ce_qui_resiste_n_arrete_pas_le_reste() {
    let dir = Dir::new();
    let folder = dir.0.join("reste");
    for name in ["0", "1", "2"] {
        fs::create_dir_all(folder.join(name)).unwrap();
        fs::write(folder.join(name).join("message"), "en clair").unwrap();
    }
    let held = ["0", "2"]
        .map(|name| fs::File::options().read(true).share_mode(0).open(folder.join(name).join("message")).unwrap());
    assert!(erase(std::slice::from_ref(&folder)).is_err());
    let left: Vec<_> = fs::read_dir(&folder).unwrap().map(|entry| entry.unwrap().file_name()).collect();
    assert_eq!(left, ["0", "2"]);
    drop(held);
    erase(std::slice::from_ref(&folder)).unwrap();
    assert!(!folder.exists());
}

/// Fait à `place` une arborescence plus profonde que Windows n'en parcourt à temps par des
/// chemins complets. Assemblée par tranches : renommer un dossier y est lent.
fn bottomless(dir: &Dir, place: &Path) {
    let (slices, above) = (dir.0.join("tranches"), dir.0.join("au-dessus"));
    fs::create_dir(&slices).unwrap();
    for _ in 0..40 {
        let bottom = (0..200).fold(above.clone(), |path, _| path.join("d"));
        fs::create_dir_all(&bottom).unwrap();
        fs::rename(&slices, bottom.join("d")).unwrap();
        fs::rename(&above, &slices).unwrap();
    }
    fs::rename(slices, place).unwrap();
}

/// Un dossier de `folder` assez loin pour devoir remonter, et parcouru en premier.
fn far(folder: &Path) -> PathBuf {
    let above = folder.join("z".repeat(255));
    fs::create_dir_all(&above).unwrap();
    fs::canonicalize(above).unwrap().join("f".repeat(250))
}

/// Et le refus d'un dossier de remonter n'arrête pas les autres.
#[test]
fn une_arborescence_sans_fond_s_efface() {
    let dir = Dir::new();
    let folder = dir.0.join("reste");
    let far = far(&folder);
    fs::create_dir(&far).unwrap();
    fs::write(far.join("message"), "en clair").unwrap();
    let held = fs::File::options().read(true).share_mode(0).open(far.join("message")).unwrap();
    bottomless(&dir, &folder.join("a"));
    assert!(erase(std::slice::from_ref(&folder)).is_err());
    assert_eq!((far.exists(), folder.join("a").exists()), (true, false));
    drop(held);
    erase(std::slice::from_ref(&folder)).unwrap();
    assert!(!folder.exists());
}

#[test]
fn une_arborescence_sans_fond_sous_un_dossier_ferme_s_efface() {
    let dir = Dir::new();
    let folder = dir.0.join("reste");
    let far = far(&folder);
    closed(&far, || bottomless(&dir, &far.join("a")));
    erase(std::slice::from_ref(&folder)).unwrap();
    assert!(!folder.exists());
}

/// Un dossier qu'un autre effacement a ôté n'est pas une erreur.
#[test]
fn un_dossier_deja_parti_n_est_pas_une_erreur() {
    let dir = Dir::new();
    clear(&dir.0.join("absent"), PATIENCE).unwrap();
}

#[test]
fn un_chemin_qui_ne_se_resout_pas_se_lit_tel_quel() {
    for (path, expected) in [(r"C:\a. ", r"\\?\C:\a. "), (r"\\?\C:\a", r"\\?\C:\a"), (r"\\hôte\a", r"\\hôte\a")] {
        assert_eq!(thorough::verbatim(path.into()), Path::new(expected));
    }
}

/// Le reste d'un Alpaga lancé en administrateur est aux administrateurs, pas à l'agent : le
/// rouvrir ne le lui ferme pas. Seul un administrateur peut faire cet essai.
#[test]
fn le_dossier_d_un_autre_proprietaire_s_efface() {
    let dir = Dir::new();
    let folder = dir.0.join("reste");
    fs::create_dir_all(folder.join("dedans")).unwrap();
    let given = Command::new("icacls").arg(&folder).args(["/setowner", "*S-1-5-18", "/T"]).output().unwrap();
    if given.status.success() {
        erase(std::slice::from_ref(&folder)).unwrap();
        assert!(!folder.exists());
    }
}

/// Un fond qui résiste sous des milliers de dossiers : l'ouverture de la session attend, donc
/// chacun ne se tente qu'une fois.
#[test]
fn un_fond_qui_resiste_ne_fait_pas_attendre() {
    let dir = Dir::new();
    let folder = dir.0.join("reste");
    fs::create_dir(&folder).unwrap();
    let mut bottom = fs::canonicalize(&folder).unwrap();
    for _ in 0..2_000 {
        bottom.push("d");
        fs::create_dir(&bottom).unwrap();
    }
    fs::write(bottom.join("message"), "en clair").unwrap();
    let held = fs::File::options().read(true).share_mode(0).open(bottom.join("message")).unwrap();
    let started = Instant::now();
    assert!(erase(std::slice::from_ref(&folder)).is_err());
    assert!(started.elapsed() < Duration::from_secs(20), "{:?}", started.elapsed());
    drop(held);
    erase(std::slice::from_ref(&folder)).unwrap();
    assert!(!folder.exists());
}

/// iterion choisit combien il laisse : un essai a une fin, et le suivant reprend.
#[test]
fn un_essai_a_une_fin() {
    let dir = Dir::new();
    let folder = dir.0.join("reste");
    fs::create_dir_all(folder.join("dedans")).unwrap();
    assert!(thorough::clear_until(&folder, Instant::now()).unwrap_err().to_string().contains("trop long"));
    assert!(folder.exists());
    clear(&folder, Duration::ZERO).unwrap();
    assert!(!folder.exists());
}

/// Un lien vers un dossier part, pas ce qu'il montre, et ne mène pas la lecture dehors.
#[test]
fn un_lien_ne_se_suit_pas() {
    let dir = Dir::new();
    let (folder, witness) = (dir.0.join("reste"), dir.0.join("ailleurs"));
    for place in [&folder, &witness] {
        fs::create_dir(place).unwrap();
        fs::write(place.join("garde"), "à l'agent").unwrap();
    }
    let link = folder.join("lien");
    let mut made = Command::new("cmd");
    assert!(made.args(["/c", "mklink", "/J"]).args([&link, &witness]).output().unwrap().status.success());
    assert_eq!(fs::read(link.join("garde")).unwrap(), "à l'agent".as_bytes(), "témoin : le lien mène dehors");
    assert_eq!(read(&folder, &folder.join("garde"), 100).unwrap(), "à l'agent".as_bytes());
    assert!(read(&folder, &link.join("garde"), 100).is_err());
    // Fermé, il fait passer par l'effacement qui rouvre.
    trap(&folder);
    erase(std::slice::from_ref(&folder)).unwrap();
    assert!(!folder.exists());
    assert_eq!(fs::read(witness.join("garde")).unwrap(), "à l'agent".as_bytes());
}
