//! Client HTTP du moteur (#253) : celui que matrix-sdk construit, plus des
//! pings HTTP/2.
//!
//! En HTTP/2, toutes les requêtes passent par une même connexion. Morte sans
//! avoir été fermée (veille, changement de réseau), elle n'est pas vue : une
//! requête y attend tout son délai (60 s pour la synchronisation), puis la
//! suivante repart sur la même, jusqu'à ce que le système la ferme, plusieurs
//! minutes plus tard. Un ping toutes les 15 s, laissé 10 s sans réponse, la
//! fait fermer, et les requêtes repartent sur une nouvelle connexion.
//!
//! Les serveurs des agents de Tchap (`matrix.agent.*.tchap.gouv.fr`) ne
//! parlent que HTTP/1.1, et n'ont rien à y perdre : reqwest y sonde déjà les
//! connexions TCP inactives (après 15 s, trois essais espacés de 15 s). Le
//! serveur des externes (`matrix.i.tchap.gouv.fr`) parle HTTP/2.
//!
//! Batterie (#372) : hyper n'envoie un ping qu'après 15 s sans rien recevoir.
//! Sur une connexion qui attend la synchronisation (30 s sans nouvelle), la
//! sonde TCP de reqwest part au même moment, après 15 s de silence : le ping
//! ne réveille pas la radio d'un téléphone plus souvent, il y ajoute quelques
//! octets.
//!
//! Téléphone (#393) : la sonde TCP et le ping passent à 45 s, au-delà des 30 s
//! qu'attend la synchronisation. Une connexion saine reçoit toujours une
//! réponse avant : plus de réveil de la radio entre deux synchronisations.
//! Une connexion morte est vue en 55 s au plus (au lieu de 25 s), avant le
//! délai de 60 s de la synchronisation. Le bureau garde 15 s.
//!
//! Images et fichiers (#735) : trois essais au plus, voir [`MediaDownloads`].

use std::{pin::Pin, time::Duration};

use anyhow::{Context, Result};
use matrix_sdk::{
    Client, Error,
    config::RequestConfig,
    media::{DefaultMediaFetcher, MediaFetcher, MediaRequestParameters},
    reqwest,
};

/// Intervalle des pings HTTP/2, et délai laissé à leur réponse.
#[cfg(not(mobile))]
const PING_INTERVAL: Duration = Duration::from_secs(15);
#[cfg(mobile)]
const PING_INTERVAL: Duration = Duration::from_secs(45);
const PING_TIMEOUT: Duration = Duration::from_secs(10);

/// Téléphone : silence avant la première sonde TCP (reqwest : 15 s), puis
/// ses relances, espacées comme celles de reqwest (#393).
#[cfg(mobile)]
const TCP_KEEPALIVE: Duration = Duration::from_secs(45);

/// Délai d'une requête sans délai propre : celui de matrix-sdk
/// (`DEFAULT_REQUEST_TIMEOUT`). La synchronisation a le sien (60 s).
const REQUEST_TIMEOUT: Duration = Duration::from_secs(30);

pub(super) fn client() -> Result<reqwest::Client> {
    let builder = builder(PING_INTERVAL, PING_TIMEOUT);
    #[cfg(mobile)]
    let builder = builder.tcp_keepalive(TCP_KEEPALIVE);
    builder.build().context("client HTTP")
}

/// Le même, pour un serveur hors Tchap (#1179) : aucune redirection vers une
/// adresse sans HTTPS, qui emporterait le mot de passe ou le jeton en clair.
#[cfg_attr(sans_tauri, allow(dead_code))]
pub(super) fn other_client() -> Result<reqwest::Client> {
    let redirects = reqwest::redirect::Policy::custom(|attempt| {
        if attempt.previous().len() >= 10 || !super::other_server::secure(attempt.url()) {
            attempt.error("redirection refusée")
        } else {
            attempt.follow()
        }
    });
    builder(PING_INTERVAL, PING_TIMEOUT).redirect(redirects).build().context("client HTTP")
}

/// Les réglages de matrix-sdk 0.20 (`HttpSettings::make_client`) : son nom,
/// TLS 1.2 au moins, le délai par défaut, et les certificats du système ;
/// sans proxy ni certificat ajouté. Plus les pings.
fn builder(ping_interval: Duration, ping_timeout: Duration) -> reqwest::ClientBuilder {
    reqwest::Client::builder()
        .user_agent("matrix-rust-sdk")
        .min_tls_version(reqwest::tls::Version::TLS_1_2)
        .timeout(REQUEST_TIMEOUT)
        .http2_keep_alive_interval(ping_interval)
        .http2_keep_alive_timeout(ping_timeout)
        .http2_keep_alive_while_idle(true)
}

/// Essais d'un téléchargement, le premier compris.
const MEDIA_ATTEMPTS: usize = 3;

/// Le téléchargement d'une image ou d'un fichier (#735).
///
/// Par défaut, le SDK relance pendant 15 min une requête qui reçoit une erreur
/// 5xx. Or le pare-feu de Tchap répond à certaines vignettes par une page
/// d'erreur 500 : chacune était demandée 21 fois à chaque lancement, pour rien,
/// et l'image restait en chargement tout ce temps. Trois essais, sur une seconde
/// et demie, suffisent à passer une erreur isolée ; ensuite, la page montre les
/// initiales ou la carte du fichier, et `media.rs` décide quand redemander.
#[derive(Debug)]
pub(super) struct MediaDownloads;

type Download<'a> = Pin<Box<dyn Future<Output = matrix_sdk::Result<Vec<u8>, Error>> + Send + 'a>>;

impl MediaFetcher for MediaDownloads {
    fn fetch_media_content<'a>(&'a self, client: &'a Client, request: &'a MediaRequestParameters) -> Download<'a> {
        // Sans délai, comme le SDK : un gros fichier peut être long à recevoir.
        let config = client.request_config().timeout(Some(Duration::MAX)).retry_limit(MEDIA_ATTEMPTS);
        self.fetch_media_content_with_config(client, request, config)
    }

    fn fetch_media_content_with_config<'a>(
        &'a self,
        client: &'a Client,
        request: &'a MediaRequestParameters,
        config: RequestConfig,
    ) -> Download<'a> {
        DefaultMediaFetcher.fetch_media_content_with_config(client, request, config)
    }
}

#[cfg(test)]
mod tests {
    use std::{net::SocketAddr, sync::Arc, time::Instant};

    use matrix_sdk::test_utils::wiremock::{
        Mock, MockServer, ResponseTemplate,
        matchers::{method, path},
    };
    use tokio::{
        net::{TcpListener, TcpStream},
        sync::watch,
    };

    use super::*;

    /// Relais TCP vers le faux serveur. Figé, il garde ses connexions ouvertes
    /// sans plus rien transmettre, dans un sens comme dans l'autre : une
    /// connexion morte après une veille ou un changement de réseau.
    struct Relay {
        addr: SocketAddr,
        frozen: Arc<watch::Sender<bool>>,
    }

    impl Relay {
        async fn start(upstream: SocketAddr) -> Self {
            let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
            let addr = listener.local_addr().unwrap();
            let frozen = Arc::new(watch::Sender::new(false));
            let watched = frozen.clone();
            tokio::spawn(async move {
                while let Ok((mut inbound, _)) = listener.accept().await {
                    let mut frozen = watched.subscribe();
                    tokio::spawn(async move {
                        let Ok(mut outbound) = TcpStream::connect(upstream).await else { return };
                        let frozen = async move {
                            let _ = frozen.wait_for(|frozen| *frozen).await;
                        };
                        tokio::select! {
                            _ = tokio::io::copy_bidirectional(&mut inbound, &mut outbound) => {}
                            () = frozen => {
                                // Plus rien ne passe, mais rien n'est fermé.
                                std::future::pending::<()>().await;
                            }
                        }
                    });
                }
            });
            Self { addr, frozen }
        }

        fn freeze(&self) {
            self.frozen.send_replace(true);
        }
    }

    /// Une requête en cours, avec le temps qu'elle a mis à finir.
    fn send(client: reqwest::Client, url: String) -> tokio::task::JoinHandle<(Result<u16, String>, Duration)> {
        tokio::spawn(async move {
            let started = Instant::now();
            let result = client.get(url).send().await.map(|r| r.status().as_u16()).map_err(|e| e.to_string());
            (result, started.elapsed())
        })
    }

    /// Une connexion HTTP/2 morte est vue en quelques secondes grâce aux pings,
    /// au lieu d'attendre le délai de la requête (#253).
    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn connexion_http2_morte_vue_par_les_pings() {
        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .and(path("/attente"))
            .respond_with(ResponseTemplate::new(200).set_delay(Duration::from_secs(30)))
            .mount(&server)
            .await;
        let relay = Relay::start(*server.address()).await;
        let url = format!("http://{}/attente", relay.addr);

        // HTTP/2 sans TLS, que le faux serveur parle ; 8 s de délai, pings
        // toutes les secondes, et un client sans ping pour comparer.
        let with_pings = builder(Duration::from_secs(1), Duration::from_secs(1))
            .http2_prior_knowledge()
            .timeout(Duration::from_secs(8))
            .build()
            .unwrap();
        let without_pings =
            reqwest::Client::builder().http2_prior_knowledge().timeout(Duration::from_secs(8)).build().unwrap();
        let pinged = send(with_pings, url.clone());
        let unpinged = send(without_pings, url);
        tokio::time::sleep(Duration::from_millis(500)).await;
        relay.freeze();

        let (result, elapsed) = pinged.await.unwrap();
        assert!(result.is_err(), "{result:?}");
        assert!(elapsed < Duration::from_secs(5), "connexion morte vue au bout de {elapsed:?}");
        // Contre-essai : sans ping, la requête attend tout son délai.
        let (result, elapsed) = unpinged.await.unwrap();
        assert!(result.is_err(), "{result:?}");
        assert!(elapsed >= Duration::from_secs(7), "{elapsed:?}");
    }

    /// Le client du moteur garde les réglages de celui que matrix-sdk
    /// construirait (#372) : une mise à jour du SDK qui en change un fait
    /// échouer cet essai. Comparés : ce que reqwest décrit (en-têtes par
    /// défaut, dont le User-Agent, compression, proxys, redirections, délais),
    /// puis ce qui part sur le fil. TLS 1.2 au moins ne se voit pas sans TLS :
    /// le rappel en tête de ce fichier reste à suivre.
    #[tokio::test]
    async fn le_client_garde_les_reglages_du_sdk() {
        let server = MockServer::start().await;
        Mock::given(method("GET")).and(path("/reglages")).respond_with(ResponseTemplate::new(200)).mount(&server).await;
        let sdk = matrix_sdk::Client::builder().homeserver_url(server.uri()).build().await.unwrap();
        let sdk = sdk.http_client().raw().clone();
        let ours = client().unwrap();

        assert_eq!(format!("{ours:?}"), format!("{sdk:?}"));

        for client in [&sdk, &ours] {
            let response = client.get(format!("{}/reglages", server.uri())).send().await.unwrap();
            assert_eq!(response.status(), 200);
        }
        // Le client du SDK peut interroger le serveur de lui-même (versions…) :
        // seules les deux requêtes de l'essai comptent.
        let requests: Vec<_> =
            server.received_requests().await.unwrap().into_iter().filter(|r| r.url.path() == "/reglages").collect();
        assert_eq!(requests.len(), 2);
        assert_eq!(requests[1].headers, requests[0].headers);
        assert_eq!(requests[1].headers["user-agent"], "matrix-rust-sdk");
    }
}
