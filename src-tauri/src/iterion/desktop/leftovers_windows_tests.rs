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

/// Des messages dans des dossiers fermés l'un dans l'autre, et un à côté.
pub(crate) fn trap(folder: &Path) {
    let (above, below) = (folder.join("0-fermé"), folder.join("0-fermé").join("dedans"));
    closed(&above, || {
        fs::write(above.join("message"), "en clair").unwrap();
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
