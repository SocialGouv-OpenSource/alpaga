"""Remet des défauts dans les bacs, un par un : l'essai nommé doit rougir. Restaure toujours le fichier."""
import pathlib, subprocess, sys
D = pathlib.Path(__file__).parents[2] / "src-tauri/src/iterion/desktop"
BAC = "dans_le_bac_rien_ne_se_touche"
MAC = [
    ("un dossier changé en lien s'ouvre", "leftovers.rs", "flags | NO_LINK | OURS", "(flags & !NO_LINK) | OURS", "un_dossier_change_en_lien"),
    ("un lien suivi au milieu du chemin", "leftovers.rs", "flags | NO_LINK | OURS", "(flags & !NO_LINK) | OURS", "un_chemin_detourne"),
    ("un dossier fermé pas rouvert", "leftovers.rs", "fchmodat(folder, name, 0o700, LINK_ITSELF)", "fchmodat(folder, name, 0o000, LINK_ITSELF)", "un_dossier_ferme"),
    ("on remonte n'importe où", "leftovers.rs", "Ok((above.id()? == id).then_some(above))", "Ok((above.id()? == id || true).then_some(above))", "un_dossier_deplace"),
    ("tout permis", "seatbelt.sb", "(deny default)", "(allow default)", BAC),
    ("tout se lance", "seatbelt.sb", '(allow process-exec (literal (param "MOTEUR")))', "(allow process-exec)", "iterion_ne_devient_pas"),
    ("signaux à tous", "seatbelt.sb", "(allow signal (target self))", "(allow signal)", BAC),
    ("les autres programmes se voient", "seatbelt.sb", "(deny process-info* ", "(deny ", BAC),
    ("tout du système se lit", "seatbelt.sb", '  (sysctl-name-prefix "kern.os")\n', '  (sysctl-name-prefix "kern.")\n', BAC),
    ("tout se lit", "seatbelt.sb", "(allow file-read-metadata\n", "(allow file-read*)\n(allow file-read-metadata\n", BAC),
    ("les noms de fichiers se lisent", "seatbelt.sb", "(allow file-read-metadata\n", "(allow file-read-metadata)\n(allow file-read-metadata\n", BAC),
    ("un chemin par son numéro", "seatbelt.sb", "(syscall-number 18 217 220 225 228 347 426 427 476)", "(syscall-number 18 217 220 225 228 347 426 476)", BAC),
    ("un chemin par son numéro, par l'autre appel", "seatbelt.sb", "(syscall-number 18 217 220 225 228 347 426 427 476)", "(syscall-number 18 220 225 228 347 426 427 476)", BAC),
    ("les disques montés se lisent", "seatbelt.sb", "(syscall-number 18 217 220 225 228 347 426 427 476)", "(syscall-number 217 220 225 228 426 427 476)", BAC),
    ("les disques montés se lisent, par l'autre appel", "seatbelt.sb", "(syscall-number 18 217 220 225 228 347 426 427 476)", "(syscall-number 18 217 220 225 228 347 427 476)", BAC),
    ("tout un disque se fouille", "seatbelt.sb", "(syscall-number 18 217 220 225 228 347 426 427 476)", "(syscall-number 18 217 220 228 347 426 427 476)", BAC),
    ("un chemin par getattrlist (macOS 26)", "seatbelt.sb", "(syscall-number 18 217 220 225 228 347 426 427 476)", "(syscall-number 18 217 225 228 347 426 427 476)", BAC),
    ("un chemin par getattrlistat (macOS 26)", "seatbelt.sb", "(syscall-number 18 217 220 225 228 347 426 427 476)", "(syscall-number 18 217 220 225 228 347 426 427)", BAC),
    ("un chemin par fgetattrlist (macOS 26)", "seatbelt.sb", "(syscall-number 18 217 220 225 228 347 426 427 476)", "(syscall-number 18 217 220 225 347 426 427 476)", BAC),
    ("le chemin d'un dossier ouvert", "seatbelt.sb", "(fcntl-command 50 71 102)", "(fcntl-command 71 102)", BAC),
    ("le chemin d'un dossier ouvert, avec sa date", "seatbelt.sb", "(fcntl-command 50 71 102)", "(fcntl-command 50 102)", BAC),
    ("le chemin d'un dossier ouvert, sans raccourci", "seatbelt.sb", "(fcntl-command 50 71 102)", "(fcntl-command 50 71)", BAC),
    ("le chemin d'un dossier ouvert, par proc_pidfdinfo", "seatbelt.sb", "(deny process-info-pidfdinfo)\n", "", BAC),
    ("un clone vient de dehors", "seatbelt-workflow.sb", "(deny file-link file-clone)\n", "", BAC),
    ("les signatures des autres programmes se lisent", "seatbelt.sb", "(deny process-info* process-info-codesignature ", "(deny process-info* ", BAC),
    ("un dossier trop profond ne se coupe pas", "leftovers.rs", "if late || levels.len() > DEPTH {", "if late && DEPTH > 0 {", "une_arborescence_sans_fond"),
    ("iterion a des enfants", "seatbelt.sb", "(allow signal (target self))", "(allow signal (target self))\n(allow process-fork)", BAC),
    ("son dossier se retire", "seatbelt-workflow.sb", "(deny file-write-create file-write-unlink (literal (param \"DOSSIER\")))\n", "", "le_dossier_de_travail"),
    ("la liste d'un dossier reste", "leftovers.rs", "                let _ = self.unlist(name);\n", "", "ce_qu_une_liste"),
    ("la liste d'un fichier reste", "leftovers.rs", "&& self.unlist(name).is_ok() => remove(),", "&& self.unlist(name).is_err() => remove(),", "ce_qu_une_liste"),
    ("fichiers verrouillés", "seatbelt-workflow.sb", "(deny file-write-flags file-write-acl)\n", "", BAC),
    ("tout se joint", "seatbelt-workflow.sb", '(remote tcp (param "SERVICE"))', "(remote ip)", BAC),
    ("tous les ports", "seatbelt.rs", 'format!("*:{port}")', 'format!("*:*{}", if port == 0 { "0" } else { "" })', BAC),
    ("tous les services", "seatbelt-workflow.sb", "(allow mach-lookup\n", "(allow mach-lookup)\n(allow mach-lookup\n", BAC),
    ("lien non suivi", "seatbelt.rs", "path.canonicalize()", "std::path::absolute(path)", BAC),
    ("sans bac", "seatbelt.rs", '    ensure!(command.get_program() == SANDBOX, "iterion ne se lance pas hors de son bac");\n',
     '    ensure!(!command.get_program().is_empty(), "rien");\n', "une_commande_sans_bac"),
    ("la version a les droits d'un workflow", "seatbelt.rs", "Self::new(engine, VERSION,", "let _ = VERSION;\n        Self::new(engine, WORKFLOW,", "les_bornes_disent"),
]
BAC_W = "dans_le_conteneur_rien_ne_se_touche"
WINDOWS = [
    ("sans conteneur", "appcontainer.rs", "        attributes.set(PROC_THREAD_ATTRIBUTE_SECURITY_CAPABILITIES, &security)?;\n",
     "        let _ = (PROC_THREAD_ATTRIBUTE_SECURITY_CAPABILITIES, &security);\n", BAC_W),
    ("droits du dossier ouverts", "appcontainer.rs", "(FILE_GENERIC_READ | FILE_GENERIC_WRITE | DELETE | FILE_DELETE_CHILD)",
     "(windows::Win32::Storage::FileSystem::FILE_ALL_ACCESS | DELETE | FILE_DELETE_CHILD)", BAC_W),
    ("lancer dans le dossier", "appcontainer.rs", "FILE_GENERIC_READ | FILE_GENERIC_WRITE | DELETE | FILE_DELETE_CHILD",
     "FILE_GENERIC_READ | FILE_GENERIC_WRITE | FILE_GENERIC_EXECUTE | DELETE | FILE_DELETE_CHILD", BAC_W),
    ("écrire à côté d'iterion", "appcontainer.rs", "FILE_GENERIC_READ.0 | FILE_GENERIC_EXECUTE.0)", "FILE_GENERIC_READ.0 | FILE_GENERIC_WRITE.0 | FILE_GENERIC_EXECUTE.0)", BAC_W),
    ("le conteneur reste", "appcontainer.rs", "        if let Err(e) = erase(&self.name) {",
     "        if let Err(e) = Ok::<(), anyhow::Error>(()) {", "le_conteneur_part"),
    ("le conteneur d'un plantage reste", "appcontainer.rs", "super::leftovers::erase_within(&folders, ENDING)", "super::leftovers::erase_within(&folders[..0], ENDING)", "un_ancien_conteneur"),
    ("hors du travail", "appcontainer.rs", "        attributes.set(PROC_THREAD_ATTRIBUTE_JOB_LIST, &jobs)?;\n",
     "        let _ = (PROC_THREAD_ATTRIBUTE_JOB_LIST, &jobs);\n", "l_arret_emporte"),
    ("la lettre reste", "appcontainer.rs", "        if let Err(e) = unsafe { DefineDosDeviceW(flags, &self.name, &self.target) } {",
     "        if let Err(e) = unsafe { DefineDosDeviceW(flags, &self.name, &HSTRING::from(\"ailleurs\")) } {", "la_lettre_montre"),
    ("la lettre d'un plantage reste", "appcontainer.rs", "work.parent().is_some_and(|runs| below(&target, runs))",
     "work.parent().is_some_and(|runs| below(&target, runs) && false)", "la_lettre_montre"),
    ("sans internet", "appcontainer.rs", "        CapabilityCount: u32::try_from(capabilities.len())?,\n", "        CapabilityCount: 0,\n", BAC_W),
    ("le compte de l'agent ouvre encore", "appcontainer.rs", "            Some(handle(&nobody.token)),\n", "            None,\n", BAC_W),
    ("ce qu'iterion crée lui est fermé", "appcontainer.rs", "        nobody.keep_its_own()?;\n", "", BAC_W),
    ("appels graphiques permis", "appcontainer.rs", "const SILENT: u64 = 1 << 28;", "const SILENT: u64 = 0;", "un_programme_graphique"),
    ("la première lettre libre", "appcontainer.rs", "None if free.is_none() => free = Some(name),", "None => free = Some(name),", "la_lettre_montre"),
    ("un dossier fermé pas rouvert", "leftovers.rs", "            self.after(open(here, &self.rights));\n", "", "un_dossier_ferme_s_efface"),
    ("ce qui résiste arrête le reste", "leftovers.rs", "                Err(e) => self.first = self.first.take().or(Some(e)),\n            }\n            None\n", "                Err(e) => panic!(\"{e}\"),\n            }\n            None\n", "ce_qui_resiste"),
    ("un dossier trop profond ne remonte pas", "leftovers.rs", "top.as_os_str().len() + LONG {", "top.as_os_str().len() + LONG * 1_000 {", "une_arborescence_sans_fond_s_efface"),
    ("un refus arrête toutes les remontées", "leftovers.rs", "                refused = refused.filter(|&depth| levels.len() > depth);\n", "", "une_arborescence_sans_fond_s_efface"),
    ("fermé, un dossier ne remonte pas", "leftovers.rs", "                let _ = open(&here, &clearing.rights);\n", "", "une_arborescence_sans_fond_sous_un_dossier_ferme"),
    ("déjà parti, une erreur", "leftovers.rs", "            // Un autre effacement a tout ôté : ce qui résistait aussi.\n            Err(e) if e.kind() == ErrorKind::NotFound => Ok(()),\n", "", "un_dossier_deja_parti"),
    ("rouvert au seul propriétaire", "leftovers.rs", 'format!("D:P(A;OICI;FA;;;OW)(A;OICI;FA;;;{})", confine::account()?)', '{ let _ = confine::account()?; "D:P(A;OICI;FA;;;OW)".to_owned() }', "le_dossier_d_un_autre"),
    ("chaque niveau redescend", "leftovers.rs", "clearing.after(fs::remove_dir(&here));", "clearing.after(fs::remove_dir_all(&here));", "un_fond_qui_resiste"),
    ("chemin long pas résolu", "leftovers.rs", "let top = match fs::canonicalize(folder) {", "let top = match Ok::<_, io::Error>(folder.to_owned()) {", "un_dossier_ferme_s_efface"),
    ("lecture seule gardée", "leftovers.rs", "            Ok(SetFileAttributesW(&folder, FILE_ATTRIBUTE_NORMAL)?)\n", "            let _ = (&folder, FILE_ATTRIBUTE_NORMAL);\n            Ok(())\n", "un_dossier_ferme_s_efface"),
    ("sans limite de temps", "leftovers.rs", '            ensure!(Instant::now() < self.until, "trop long à effacer");\n            Ok(())\n', "            let _ = self.until;\n            Ok(())\n", "un_essai_a_une_fin"),
    ("un lien suivi au milieu du chemin", "leftovers.rs", "            ensure!(fs::symlink_metadata(&path)?.is_dir(), \"pas un dossier\");\n", "", "un_lien_ne_se_suit_pas"),
    ("le conteneur s'efface sans rouvrir", "appcontainer.rs", "super::leftovers::erase_within(std::slice::from_ref(&folder), ENDING)",
     "fs::remove_dir_all(&folder).or_else(|e| if e.kind() == io::ErrorKind::NotFound { Ok(()) } else { Err(e) })", "ce_qu_iterion_ferme"),
    ("guillemet nu", "appcontainer.rs", "line.extend(std::iter::repeat_n(back, slashes + 1));", "line.extend(std::iter::repeat_n(back, slashes));", "la_ligne_de_commande"),
]
def essais(nom):
    return subprocess.run(["cargo", "test", "--locked", "--lib", "--manifest-path", "prototypes/mini/Cargo.toml", "--target-dir", "cible", "--", nom],
        capture_output=True, text=True, encoding="utf-8", errors="replace", timeout=400)
vus, tous = 0, WINDOWS if sys.platform == "win32" else MAC
for nom, fichier, avant, apres, essai in tous:
    f = D / fichier; tel = f.read_bytes(); s = tel.decode().replace("\r\n", "\n")
    assert s.count(avant) == 1, (nom, s.count(avant))
    try:
        f.write_bytes(s.replace(avant, apres).encode()); r = essais(essai)
    finally:
        f.write_bytes(tel)
    sorti = r.stdout + r.stderr
    dit = "ATTRAPÉ" if "test result: FAILED" in sorti else "ne compile pas" if "error" in sorti and "test result" not in sorti else "PAS ATTRAPÉ"
    vus += dit == "ATTRAPÉ"
    lignes = sorti.splitlines()
    raison = next((" ".join(lignes[i + 1 : i + 2]) for i, l in enumerate(lignes) if "panicked at" in l), "")
    raison = raison or next((l for l in lignes if l.startswith("error")), "")
    print(f"{dit:15} {nom} : {raison[:110]}", flush=True)
print(f"{vus} défauts attrapés sur {len(tous)}")
sys.exit(vus != len(tous))
