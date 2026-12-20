//! Ce que le moteur prend à Tauri pour ses tâches : `tauri::async_runtime`,
//! sur tokio. `alpaga-moteur` renomme cette crate `tauri`.

pub mod async_runtime {
    //! Comme `tauri::async_runtime` : les tâches partent sur le runtime tokio en
    //! cours (celui de la TUI), ou, hors de tout runtime, sur un runtime global
    //! créé au premier appel, comme le fait Tauri.

    use std::{future::Future, sync::OnceLock};

    use tokio::runtime::{Handle, Runtime};
    pub use tokio::task::JoinHandle;

    fn handle() -> Handle {
        static RUNTIME: OnceLock<Runtime> = OnceLock::new();
        Handle::try_current().unwrap_or_else(|_| {
            RUNTIME
                .get_or_init(|| Runtime::new().expect("runtime tokio impossible à créer"))
                .handle()
                .clone()
        })
    }

    pub fn spawn<F>(task: F) -> JoinHandle<F::Output>
    where
        F: Future + Send + 'static,
        F::Output: Send + 'static,
    {
        handle().spawn(task)
    }

    pub fn spawn_blocking<F, R>(func: F) -> JoinHandle<R>
    where
        F: FnOnce() -> R + Send + 'static,
        R: Send + 'static,
    {
        handle().spawn_blocking(func)
    }
}
