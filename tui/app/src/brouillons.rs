//! L'écriture des brouillons dans la base locale de la TUI, chiffrée (#940,
//! #1821). Chacune part dans une tâche à part : elles gardent ici leur ordre,
//! et la fermeture les attend.

use std::{
    collections::BTreeMap,
    sync::{
        Arc,
        atomic::{AtomicU64, AtomicUsize, Ordering},
    },
};

use alpaga_moteur::MatrixService;
use tokio::sync::{Mutex, Notify};

use crate::{
    citations,
    etat::{Brouillon, Lieu},
};

static ECRITURES: Ecritures = Ecritures::new();

/// Range un brouillon ; un texte vide l'efface.
///
/// Il prend son tour dès l'appel : un texte gardé juste avant l'envoi n'est
/// jamais écrit après son effacement, et un message parti ne revient pas dans la
/// saisie au lancement suivant.
pub fn garder_brouillon(
    service: Arc<MatrixService>,
    brouillon: Brouillon,
) -> impl Future<Output = ()> + Send + 'static {
    let Brouillon { room_id, thread_root, texte, citees } = brouillon;
    let lieu = (room_id.clone(), thread_root.clone());
    ECRITURES.ecrire(lieu, async move {
        let garde = async {
            // `Draft` du moteur.
            let brouillon = serde_json::from_value(
                serde_json::json!({ "text": texte, "html": citations::en_html(&texte, &citees) }),
            )?;
            service.draft_save(room_id, thread_root, Some(brouillon)).await
        };
        if let Err(e) = garde.await {
            tracing::warn!("brouillon non gardé : {e:#}");
        }
    })
}

/// À la fermeture : toutes les écritures déjà demandées sont faites. Sans cela,
/// l'arrêt couperait celles qui viennent de partir.
pub async fn brouillons_ecrits() {
    ECRITURES.finies().await;
}

/// Les écritures, une à la fois, dans l'ordre où elles sont demandées.
struct Ecritures {
    numero: AtomicU64,
    en_cours: AtomicUsize,
    /// Une écriture vient de finir.
    fini: Notify,
    /// Le numéro de la dernière faite, par canal et par fil.
    faites: Mutex<BTreeMap<Lieu, u64>>,
}

/// Une écriture demandée, jusqu'à ce qu'elle soit faite ou abandonnée.
struct Tour(&'static Ecritures);

impl Drop for Tour {
    fn drop(&mut self) {
        self.0.en_cours.fetch_sub(1, Ordering::SeqCst);
        self.0.fini.notify_waiters();
    }
}

impl Ecritures {
    const fn new() -> Self {
        Self {
            numero: AtomicU64::new(0),
            en_cours: AtomicUsize::new(0),
            fini: Notify::const_new(),
            faites: Mutex::const_new(BTreeMap::new()),
        }
    }

    /// Compte l'écriture tout de suite, même si sa tâche ne démarre que plus tard.
    /// Une plus récente du même endroit déjà faite la rend inutile.
    fn ecrire(
        &'static self,
        lieu: Lieu,
        ecriture: impl Future<Output = ()> + Send + 'static,
    ) -> impl Future<Output = ()> + Send + 'static {
        let numero = self.numero.fetch_add(1, Ordering::SeqCst);
        self.en_cours.fetch_add(1, Ordering::SeqCst);
        let tour = Tour(self);
        async move {
            let _tour = tour;
            let mut faites = self.faites.lock().await;
            if faites.get(&lieu).is_some_and(|faite| *faite > numero) {
                return;
            }
            faites.insert(lieu, numero);
            ecriture.await;
        }
    }

    async fn finies(&self) {
        loop {
            let mut fini = std::pin::pin!(self.fini.notified());
            // À l'écoute avant de compter : une fin entre les deux ne se perd pas.
            fini.as_mut().enable();
            if self.en_cours.load(Ordering::SeqCst) == 0 {
                return;
            }
            fini.await;
        }
    }
}

#[cfg(test)]
mod tests {
    use std::{sync::Mutex as Verrou, time::Duration};

    use super::*;

    type Base = Arc<Verrou<Vec<&'static str>>>;

    /// Une écriture qui prend son temps, comme celle de la base.
    fn ecrire(ou: &'static Ecritures, base: &Base, id: &str, texte: &'static str) -> impl Future<Output = ()> + use<> {
        let base = base.clone();
        ou.ecrire((id.to_owned(), None), async move {
            tokio::time::sleep(Duration::from_millis(50)).await;
            base.lock().unwrap().push(texte);
        })
    }

    /// Le texte, puis son effacement à l'envoi : même si la seconde tâche passe
    /// la première, le texte ne revient pas. Un autre canal n'en dépend pas.
    #[tokio::test]
    async fn la_plus_recente_reste() {
        static ICI: Ecritures = Ecritures::new();
        let base = Base::default();
        let ailleurs = ecrire(&ICI, &base, "!b", "ailleurs");
        let texte = ecrire(&ICI, &base, "!a", "texte");
        let efface = ecrire(&ICI, &base, "!a", "effacé");
        efface.await;
        texte.await;
        ailleurs.await;
        assert_eq!(*base.lock().unwrap(), ["effacé", "ailleurs"]);
    }

    /// Fermer juste après une écriture, ou juste après un envoi : tout est écrit
    /// avant de partir. Une tâche coupée ne retient pas la fermeture.
    #[tokio::test]
    async fn la_fermeture_attend() {
        static ICI: Ecritures = Ecritures::new();
        ICI.finies().await;
        let base = Base::default();
        tokio::spawn(ecrire(&ICI, &base, "!a", "texte"));
        tokio::spawn(ecrire(&ICI, &base, "!a", "effacé"));
        assert!(base.lock().unwrap().is_empty());
        ICI.finies().await;
        assert_eq!(base.lock().unwrap().last(), Some(&"effacé"));

        drop(ecrire(&ICI, &base, "!a", "abandonné"));
        let coupee = tokio::spawn(ecrire(&ICI, &base, "!a", "coupée"));
        coupee.abort();
        tokio::time::timeout(Duration::from_secs(5), ICI.finies()).await.expect("rien à attendre");
        assert_eq!(base.lock().unwrap().last(), Some(&"effacé"));
    }
}
