//! Quel chemin macOS demande-t-il par `fcntl` pour lancer un programme ? Des variantes d'une
//! règle, puis le rapport d'arrêt du système.

use super::*;

fn launched(rule: &str, engine: &Path, dir: &Path, readable: bool) -> String {
    let mut bounds = Bounds::workflow(engine, dir, "https://service.test", &[]).unwrap();
    if readable {
        bounds.profile.push_str("(allow process-exec process-fork file-map-executable file-read*)\n");
    }
    bounds.profile.push_str(rule);
    let mut command = bounds.program();
    command.env_clear().stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped());
    match spawn(command, &bounds).unwrap().wait_with_output() {
        Ok(done) => format!("{:?} {}", done.status, String::from_utf8_lossy(&done.stderr).lines().next().unwrap_or("")),
        Err(e) => e.to_string(),
    }
}

#[test]
fn fcntl_au_lancement() {
    let dir = Dir::new();
    let script = fake_engine(&dir.0, "exit 0\n");
    let copied = dir.0.join("vrai");
    fs::copy("/usr/bin/true", &copied).unwrap();
    for (name, rule) in [
        ("telle quelle", ""),
        ("tout permis", "(allow system-fcntl)\n"),
        ("50 partout", "(allow system-fcntl (fcntl-command 50))\n"),
        ("102 partout", "(allow system-fcntl (fcntl-command 102))\n"),
        ("71 partout", "(allow system-fcntl (fcntl-command 71))\n"),
        ("50 et 102 partout", "(allow system-fcntl (fcntl-command 50 102))\n"),
        ("50 sous la racine, par chemin", "(allow system-fcntl (require-all (fcntl-command 50) (subpath \"/\")))\n"),
        (
            "50 et 102 sous /System et /usr",
            "(allow system-fcntl (require-all (fcntl-command 50 102) (require-any (literal \"/\") (subpath \"/usr\") (subpath \"/System\") (subpath \"/private/preboot\") (subpath \"/private/var/db\"))))\n",
        ),
        (
            "50 et 102 sous /private et /bin",
            "(allow system-fcntl (require-all (fcntl-command 50 102) (require-any (subpath \"/bin\") (subpath \"/private\") (subpath \"/dev\"))))\n",
        ),
        ("50 et 102 sous /Users", "(allow system-fcntl (require-all (fcntl-command 50 102) (subpath \"/Users\")))\n"),
    ] {
        println!(
            "RELEVÉ fcntl, {name} : script={} binaire={}",
            launched(rule, &script, &dir.0, true),
            launched(rule, &copied, &dir.0, false)
        );
    }
    std::thread::sleep(std::time::Duration::from_secs(8));
    let reports = PathBuf::from(std::env::var_os("HOME").unwrap()).join("Library/Logs/DiagnosticReports");
    for entry in fs::read_dir(reports).into_iter().flatten().flatten().take(3) {
        let said = fs::read_to_string(entry.path()).unwrap_or_default();
        let kept = said.lines().filter(|line| {
            ["\"termination\"", "\"asi\"", "\"procName\"", "\"exception\"", "\"ktriageinfo\""]
                .iter()
                .any(|key| line.contains(key))
        });
        println!(
            "RELEVÉ rapport {:?} : {}",
            entry.file_name(),
            kept.collect::<Vec<_>>().join(" ").chars().take(900).collect::<String>()
        );
        let symbols: Vec<_> = said
            .match_indices("\"symbol\":\"")
            .take(14)
            .map(|(at, key)| said[at + key.len()..].split('"').next().unwrap_or(""))
            .collect();
        println!("RELEVÉ pile : {}", symbols.join(" < "));
    }
}
