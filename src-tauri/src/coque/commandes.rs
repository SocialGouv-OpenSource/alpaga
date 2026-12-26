//! La liste des commandes du moteur, pour les essais : on présente chacune au
//! canal d'un onglet, qui doit toutes les refuser. Elle est lue dans le source de
//! `lib.rs` : une commande ajoutée demain est essayée sans rien changer ici.

/// Les noms des commandes, tels que la page du chat les écrit : le dernier mot
/// de chaque ligne du bloc `generate_handler!` de `lib.rs`.
pub fn commands(source: &str) -> Vec<&str> {
    let Some((_, after)) = source.split_once("generate_handler![") else { return Vec::new() };
    let Some((block, _)) = after.split_once("])") else { return Vec::new() };
    block
        .lines()
        .map(|line| line.split("//").next().unwrap_or_default().trim())
        .filter(|line| !line.starts_with('#'))
        .flat_map(|line| line.split(','))
        .filter_map(|path| path.trim().rsplit("::").next())
        .filter(|name| !name.is_empty() && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_'))
        .collect()
}
