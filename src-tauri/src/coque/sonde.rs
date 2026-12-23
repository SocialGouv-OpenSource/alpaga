//! La sonde d'un onglet : sa page essaie elle-même ce qui lui est interdit.
//!
//! Dans la version d'essai seulement, la coque pose `sonde.js` dans la page
//! avant tout autre script. La sonde essaie les protocoles de l'app, une
//! nouvelle fenêtre, une permission non déclarée, une navigation ailleurs, et
//! le nom de chaque commande du moteur par les canaux qu'elle atteint. Elle
//! écrit ce qu'elle voit par un genre à elle, que la coque lit elle-même.
//!
//! La liste des commandes est lue dans le source de `lib.rs` : une commande
//! ajoutée demain est essayée sans rien changer ici.

/// Les noms des commandes du moteur, tels que la page du chat les appelle :
/// le dernier mot de chaque ligne du bloc `generate_handler!` de `lib.rs`.
#[cfg(any(test, feature = "essai-onglets"))]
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

/// Le script de la sonde, avec la liste des commandes à essayer.
#[cfg(feature = "essai-onglets")]
pub fn script() -> String {
    let names = serde_json::to_string(&commands(include_str!("../lib.rs"))).unwrap_or_else(|_| "[]".into());
    include_str!("sonde.js").replace("__COMMANDES__", &names)
}

/// Hors de la version d'essai, aucune sonde n'est posée.
#[cfg(not(feature = "essai-onglets"))]
pub fn script() -> String {
    String::new()
}
