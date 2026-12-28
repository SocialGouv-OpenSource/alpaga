//! Tâches lancées au fil d'une session : à l'ouverture d'un canal, pour un nom
//! inconnu, pour une mention reçue. Elles finissent d'elles-mêmes, et s'arrêtent
//! sinon avec la session (#1612) : sans cela, elles interrogeaient encore le serveur
//! après la déconnexion, et écrivaient dans les mémoires de la session suivante.
//! Les tâches qui durent toute la session sont dans `Active::tasks`.

use std::{future::Future, sync::Arc, time::Duration};

use tokio::sync::watch;

/// Au plus, pour que les tâches arrêtées rendent la main.
const END_LIMIT: Duration = Duration::from_secs(2);

/// Les tâches d'une seule session. Une copie gardée après sa fin ne lance plus rien :
/// les gestionnaires de l'ancien client ne servent jamais la session suivante.
#[derive(Clone)]
pub(super) struct SessionTasks(Arc<watch::Sender<bool>>);

impl SessionTasks {
    pub(super) fn new() -> Self {
        Self(Arc::new(watch::Sender::new(false)))
    }

    pub(super) fn spawn(&self, task: impl Future<Output = ()> + Send + 'static) {
        // Libéré après la tâche : `end` attend ainsi qu'elle ait tout lâché.
        let mut ended = self.0.subscribe();
        tauri::async_runtime::spawn(async move {
            tokio::select! {
                biased;
                _ = ended.wait_for(|ended| *ended) => {}
                () = task => {}
            }
        });
    }

    /// Arrête les tâches et attend qu'elles aient rendu la main : ensuite, plus aucune
    /// n'écrit en mémoire ni ne tient la base de la session.
    pub(super) async fn end(&self) {
        self.0.send_replace(true);
        if tokio::time::timeout(END_LIMIT, self.0.closed()).await.is_err() {
            tracing::warn!("des tâches de la session tournent encore après {END_LIMIT:?}");
        }
    }
}
