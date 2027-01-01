//! Le journal vu par les essais : un abonné posé pour la durée d'une portée
//! (`with_subscriber`, `with_default`) capte ce que le code jugé écrit.
//!
//! `tracing` garde en cache l'intérêt de chaque ligne de journal. Tant qu'un
//! seul abonné de portée vit, un fil sans abonné qui passe le premier sur une
//! ligne la range « jamais lue », et l'abonné d'un autre fil ne la voit plus :
//! une assertion sur le journal rougit au hasard, ou passe à vide. L'abonné
//! global des essais ne lit rien, mais tient chaque ligne pour « parfois
//! lue » : la question est alors posée à l'abonné de chaque fil.

use tracing::{Dispatch, Event, Metadata, Subscriber, span, subscriber::Interest};

/// L'abonné global des essais.
struct Interested;

impl Subscriber for Interested {
    fn register_callsite(&self, _: &'static Metadata<'static>) -> Interest {
        Interest::sometimes()
    }

    fn enabled(&self, _: &Metadata<'_>) -> bool {
        false
    }

    fn new_span(&self, _: &span::Attributes<'_>) -> span::Id {
        span::Id::from_u64(1)
    }

    fn record(&self, _: &span::Id, _: &span::Record<'_>) {}

    fn record_follows_from(&self, _: &span::Id, _: &span::Id) {}

    fn event(&self, _: &Event<'_>) {}

    fn enter(&self, _: &span::Id) {}

    fn exit(&self, _: &span::Id) {}
}

/// Le répartiteur de `subscriber`, pour une portée. L'abonné global des
/// essais est posé d'abord : tout journal d'essai se bâtit ici.
pub(crate) fn scoped(subscriber: impl Subscriber + Send + Sync + 'static) -> Dispatch {
    static GLOBAL: std::sync::Once = std::sync::Once::new();
    GLOBAL.call_once(|| tracing::subscriber::set_global_default(Interested).expect("un seul abonné global"));
    Dispatch::new(subscriber)
}

/// Ce qu'un journal d'essai a capté.
#[derive(Clone, Default)]
pub(crate) struct Captured(std::sync::Arc<std::sync::Mutex<Vec<u8>>>);

impl Captured {
    /// Capte, sur ce fil et tant que la garde vit, ce que le journal de l'app garderait.
    #[cfg(desktop)]
    pub(crate) fn of_the_app() -> (Self, tracing::dispatcher::DefaultGuard) {
        Self::keeping(crate::JOURNAL_PAR_DEFAUT)
    }

    /// Ce que ce filtre garderait.
    #[cfg(desktop)]
    pub(crate) fn keeping(filter: &str) -> (Self, tracing::dispatcher::DefaultGuard) {
        let captured = Self::default();
        let writer = captured.clone();
        let subscriber = tracing_subscriber::fmt()
            .with_env_filter(tracing_subscriber::EnvFilter::new(filter))
            .with_ansi(false)
            .with_writer(move || writer.clone())
            .finish();
        let guard = tracing::dispatcher::set_default(&scoped(subscriber));
        (captured, guard)
    }

    #[cfg(desktop)]
    pub(crate) fn text(&self) -> String {
        String::from_utf8_lossy(&self.0.lock().unwrap()).into_owned()
    }
}

impl std::io::Write for Captured {
    fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
        self.0.lock().unwrap().extend_from_slice(bytes);
        Ok(bytes.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

/// Une ligne qu'un fil sans abonné écrit le premier, pendant qu'un journal
/// d'essai vit, reste captée par ce journal.
#[test]
fn une_ligne_deja_ecrite_par_un_fil_sans_abonne_reste_captee() {
    fn said() {
        tracing::info!("ligne-ecrite-par-deux-fils");
    }
    let captured = Captured::default();
    let writer = captured.clone();
    let journal = scoped(tracing_subscriber::fmt().with_ansi(false).with_writer(move || writer.clone()).finish());
    std::thread::spawn(said).join().expect("le fil sans abonné finit");
    tracing::dispatcher::with_default(&journal, said);
    let text = String::from_utf8_lossy(&captured.0.lock().unwrap()).into_owned();
    assert_eq!(text.matches("ligne-ecrite-par-deux-fils").count(), 1, "le journal a capté : {text:?}");
}
