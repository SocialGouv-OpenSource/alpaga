//! L'ordre des envois d'un canal (#1631). La file d'envoi du SDK garde l'ordre, mais un
//! message a du travail avant d'y entrer : ouvrir la conversation, envoyer l'image d'un
//! aperçu, lire le message cité. Un message plus court l'y doublait. Ici, chaque envoi prend
//! son tour dès l'appel, fils compris, et ne commence qu'une fois le précédent dans la file
//! du SDK, ou refusé.
//!
//! N'y passent ni les fichiers joints, dont l'envoi peut durer, ni les modifications, qui
//! attendent la réponse du serveur : ils retiendraient les messages suivants.

use std::{
    collections::HashMap,
    pin::pin,
    sync::{Mutex, Weak},
    task::{Context, Poll, Waker},
    time::Duration,
};

use tokio::sync::Mutex as AsyncMutex;

use super::Arc;

/// Un envoi plus long rend son tour, et finit de son côté : il arrivera après les suivants,
/// qui n'attendent pas sans fin. L'image d'un aperçu (10 s) et un message cité (15 s) sont
/// bornés plus court ; reste une conversation qui ne s'ouvre pas.
const LIMIT: Duration = Duration::from_secs(30);

/// Le tour de chaque canal, tant que quelqu'un l'a ou l'attend.
#[derive(Default)]
pub(super) struct Turns(Mutex<HashMap<String, Weak<AsyncMutex<()>>>>);

impl Turns {
    /// Fait cet envoi à son tour. La place se prend ici, pas au premier `await` : deux appels
    /// de suite gardent leur ordre, même confiés à deux tâches.
    pub(super) fn take<F: Future<Output: Send> + Send>(
        &self,
        room_id: &str,
        send: F,
    ) -> impl Future<Output = F::Output> + Send + use<F> {
        self.take_within(LIMIT, room_id, send)
    }

    fn take_within<F: Future<Output: Send> + Send>(
        &self,
        limit: Duration,
        room_id: &str,
        send: F,
    ) -> impl Future<Output = F::Output> + Send + use<F> {
        let turn = {
            let mut rooms = self.0.lock().unwrap();
            rooms.retain(|_, turn| turn.strong_count() > 0);
            let turn = rooms.get(room_id).and_then(Weak::upgrade).unwrap_or_default();
            rooms.insert(room_id.to_owned(), Arc::downgrade(&turn));
            turn
        };
        // Le verrou de tokio sert dans l'ordre d'arrivée, et l'on arrive en l'interrogeant une
        // fois. Sans `unconstrained`, une tâche trop occupée serait renvoyée sans prendre place.
        let mut place = Box::pin(tokio::task::unconstrained(turn.lock_owned()));
        let first = place.as_mut().poll(&mut Context::from_waker(Waker::noop()));
        async move {
            let turn = match first {
                Poll::Ready(turn) => turn,
                Poll::Pending => place.await,
            };
            let mut send = pin!(send);
            match tokio::time::timeout(limit, &mut send).await {
                Ok(done) => done,
                Err(_) => {
                    tracing::warn!("envoi trop long : les messages suivants passent devant");
                    drop(turn);
                    send.await
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use tokio::sync::{mpsc, oneshot};

    use super::*;

    /// Le premier envoi traîne et le deuxième est abandonné : les autres attendent, même si
    /// leur tâche commence avant. Un autre canal n'attend pas.
    #[tokio::test]
    async fn chacun_son_tour() {
        let turns = Turns::default();
        let (done, mut order) = mpsc::unbounded_channel();
        let (release, released) = oneshot::channel::<()>();
        let say = |n: u32| {
            let done = done.clone();
            async move { done.send(n).unwrap() }
        };
        let last = say(1);
        let first = turns.take("!a", async move {
            released.await.unwrap();
            last.await;
        });
        let abandoned = turns.take("!a", say(2));
        let (third, fourth) = (turns.take("!a", say(3)), turns.take("!a", say(4)));
        tokio::spawn(fourth);
        tokio::spawn(third);
        tokio::spawn(first);
        drop(abandoned);
        tokio::spawn(turns.take("!b", say(10)));
        assert_eq!(order.recv().await, Some(10), "l'autre canal n'attend pas");
        tokio::time::sleep(Duration::from_millis(50)).await;
        assert!(order.try_recv().is_err(), "rien ne double le premier");
        release.send(()).unwrap();
        for n in [1, 3, 4] {
            assert_eq!(order.recv().await, Some(n));
        }
        turns.take("!c", async {}).await;
        assert_eq!(turns.0.lock().unwrap().len(), 1, "les tours finis s'oublient");
    }

    /// Un envoi trop long laisse passer les suivants, et finit quand même.
    #[tokio::test]
    async fn un_envoi_trop_long_rend_son_tour() {
        let turns = Turns::default();
        let (release, released) = oneshot::channel::<()>();
        let slow = tokio::spawn(turns.take_within(Duration::from_millis(50), "!a", async { released.await.unwrap() }));
        let next = turns.take("!a", async { 2 });
        assert_eq!(tokio::time::timeout(Duration::from_secs(5), next).await.expect("arrêté par le premier"), 2);
        release.send(()).unwrap();
        slow.await.unwrap();
    }
}
