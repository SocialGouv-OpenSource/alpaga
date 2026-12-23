//! Mesures du démarrage et de la mémoire, dans le journal (#703).
//!
//! Avant d'optimiser (#702), savoir où passe le temps et la mémoire sur les
//! postes des agents. À chaque démarrage, une ligne par étape :
//!
//! ```text
//! démarrage : session rouverte à 412 ms (mémoire du moteur 96 Mo)
//! démarrage : salons de la base locale à 655 ms (312 salons, liste calculée en 48 ms, …)
//! démarrage : première synchronisation à 1840 ms (…)
//! ```
//!
//! Les durées partent du lancement de l'app (`launched`). Ensuite, toutes les
//! 30 min, la mémoire et le nombre de salons, et le bilan des recalculs de la
//! liste des salons sur la période (nombre, moyenne, maximum).
//!
//! La taille des bases locales s'y ajoute, à l'ouverture de la base puis dans
//! chaque bilan : le cache d'événements du SDK n'est pas suivi ailleurs.
//!
//! La mémoire des étapes est celle du moteur. Dans les bilans, sur Mac, celle de
//! la page s'y ajoute : voir `memory.rs`.

use std::{
    collections::BTreeMap,
    path::Path,
    sync::OnceLock,
    time::{Duration, Instant},
};

/// Rythme des bilans, le temps de la session.
pub(super) const REPORT_EVERY: Duration = Duration::from_secs(30 * 60);

static LAUNCHED: OnceLock<Instant> = OnceLock::new();

/// Lancement de l'app : appelé au tout début de `run`. Sans cet appel (essais,
/// TUI), la première étape mesurée sert d'origine.
pub fn launched() -> Instant {
    *LAUNCHED.get_or_init(Instant::now)
}

/// Une étape du démarrage, dans le journal.
pub(super) fn step(name: &str, detail: &str) {
    let at = launched().elapsed().as_millis();
    let memory = memory_label();
    if detail.is_empty() {
        tracing::info!("démarrage : {name} à {at} ms ({memory})");
    } else {
        tracing::info!("démarrage : {name} à {at} ms ({detail}, {memory})");
    }
}

/// « mémoire du moteur 96 Mo », ou ce qui manque.
pub(super) fn memory_label() -> String {
    match super::memory::engine_kib() {
        Some(kib) => format!("mémoire du moteur {} Mo", kib / 1024),
        None => "mémoire du moteur non lue".into(),
    }
}

/// Bases locales du SDK, dans l'ordre du journal, et leur nom dans le journal.
const STORES: [(&str, &str); 4] =
    [("state", "état"), ("crypto", "chiffrement"), ("event-cache", "événements"), ("media", "médias")];

/// Taille des bases locales de la session (#703) : « bases état 12 Mo,
/// chiffrement 8 Mo, événements 33 Mo, médias 16 Mo ». Le cache d'événements
/// du SDK grossit avec la rétropagination et la remontée de l'index (#672),
/// sans être suivi ailleurs. Chaque base compte avec son journal (`-wal`).
pub(super) fn stores_label(dir: &Path) -> String {
    let mut sizes: BTreeMap<String, u64> = BTreeMap::new();
    for entry in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        let Some(store) = name.strip_prefix("matrix-sdk-") else { continue };
        let store = store.trim_end_matches("-wal").trim_end_matches("-shm");
        let Some(store) = store.strip_suffix(".sqlite3") else { continue };
        let len = entry.metadata().map_or(0, |meta| meta.len());
        *sizes.entry(store.to_owned()).or_default() += len;
    }
    if sizes.is_empty() {
        return "bases non lues".into();
    }
    let mut parts = Vec::new();
    for (store, label) in STORES {
        if let Some(len) = sizes.remove(store) {
            parts.push(format!("{label} {} Mo", len / 1024 / 1024));
        }
    }
    parts.extend(sizes.into_iter().map(|(store, len)| format!("{store} {} Mo", len / 1024 / 1024)));
    format!("bases {}", parts.join(", "))
}

/// Recalculs de la liste des salons sur une période : combien, et leur durée.
#[derive(Debug, Default)]
pub(super) struct Rebuilds {
    count: u32,
    total: Duration,
    longest: Duration,
    since: Option<Instant>,
}

impl Rebuilds {
    /// Un recalcul de plus. Rend le bilan de la période quand elle est finie,
    /// et en commence une autre.
    pub(super) fn add(&mut self, took: Duration, rooms: usize, now: Instant) -> Option<String> {
        let since = *self.since.get_or_insert(now);
        self.count += 1;
        self.total += took;
        self.longest = self.longest.max(took);
        if now.duration_since(since) < REPORT_EVERY {
            return None;
        }
        let report = format!(
            "{} recalculs de la liste des salons en {} min, {} ms en moyenne, {} ms au plus, {rooms} salons",
            self.count,
            now.duration_since(since).as_secs() / 60,
            (self.total / self.count).as_millis(),
            self.longest.as_millis(),
        );
        *self = Self { since: Some(now), ..Self::default() };
        Some(report)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn la_taille_des_bases_avec_leur_journal() {
        let dir = std::env::temp_dir().join(format!(
            "alpaga-bases-{}-{}",
            std::process::id(),
            std::time::UNIX_EPOCH.elapsed().unwrap().as_nanos()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        let mo = 1024 * 1024;
        for (name, len) in [
            ("matrix-sdk-event-cache.sqlite3", 30 * mo),
            ("matrix-sdk-event-cache.sqlite3-wal", 4 * mo),
            ("matrix-sdk-event-cache.sqlite3-shm", 32 * 1024),
            ("matrix-sdk-state.sqlite3", 12 * mo),
            ("matrix-sdk-autre.sqlite3", 2 * mo),
            ("notes.txt", 50 * mo),
        ] {
            std::fs::File::create(dir.join(name)).unwrap().set_len(len).unwrap();
        }
        let label = stores_label(&dir);
        let _ = std::fs::remove_dir_all(&dir);
        assert_eq!(label, "bases état 12 Mo, événements 34 Mo, autre 2 Mo");
        assert_eq!(stores_label(&dir), "bases non lues");
    }

    #[test]
    fn un_bilan_des_recalculs_par_periode() {
        let start = Instant::now();
        let mut rebuilds = Rebuilds::default();
        assert_eq!(rebuilds.add(Duration::from_millis(10), 500, start), None);
        assert_eq!(rebuilds.add(Duration::from_millis(30), 500, start + Duration::from_secs(60)), None);
        let report = rebuilds.add(Duration::from_millis(20), 500, start + REPORT_EVERY).unwrap();
        assert_eq!(report, "3 recalculs de la liste des salons en 30 min, 20 ms en moyenne, 30 ms au plus, 500 salons");
        // La période suivante repart de zéro.
        assert_eq!(rebuilds.add(Duration::from_millis(5), 500, start + REPORT_EVERY), None);
    }
}
