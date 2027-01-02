//! L'envoi des rapports d'erreur (#1693) au serveur dont l'adresse est donnée à la
//! construction, au format « envelope » de Sentry.
//!
//! **Ce qui part** est écrit ici, champ par champ, depuis un [`Report`] : rien de ce que
//! les bibliothèques de Sentry ajoutent (nom du poste, personne, nom et numéro de
//! bibliothèque, heure d'envoi). Le format demande un identifiant : il est tiré au
//! hasard pour chaque rapport, et ne relie donc rien. La requête ne dit d'Alpaga que son
//! nom et sa version. Le serveur voit l'adresse IP, comme tout serveur : c'est à lui de
//! ne pas la garder.
//!
//! **Quand** : un peu après le lancement, puis à chaque nouvelle erreur, dans une tâche
//! à part que ni le lancement ni la fermeture n'attendent. Au premier échec, les
//! rapports restent sur le disque et attendent le lancement suivant.
//!
//! **Quand l'agent coupe** : rien de plus ne part, et tout s'efface du disque. Seul un
//! envoi déjà en route va au bout, [`TIMEOUT`] au plus : le serveur peut donc recevoir ce
//! dernier rapport juste après.
//!
//! **Combien** : [`LIMIT`] envois par jour, essais ratés compris. Un rapport de plus de
//! [`KEPT_DAYS`] jours s'efface sans partir.

use matrix_sdk::reqwest::{self, StatusCode, header, redirect};
use serde_json::json;
use url::{Host, Url};

use super::*;

/// Le dernier rapport parti, tel quel : ce que montre « Voir ce qui est envoyé ».
const LAST: &str = "dernier.txt";
/// Les envois du jour : « 20817 3 », le jour depuis 1970 et leur nombre.
const TODAY: &str = "jour.txt";
/// Un rapport plus vieux ne dit plus rien d'utile.
const KEPT_DAYS: u64 = 30;
const DAY: u64 = 24 * HOUR;
/// Le lancement passe d'abord.
const AFTER_LAUNCH: Duration = if cfg!(test) { Duration::ZERO } else { Duration::from_secs(10) };
/// Pour un envoi, connexion comprise.
const TIMEOUT: Duration = Duration::from_secs(30);

/// Où envoyer, lu dans l'adresse que donne Sentry : `https://<clé>@<serveur>/<projet>`.
/// La clé est publique : elle ne permet que d'envoyer.
pub(super) struct Endpoint {
    url: Url,
    auth: String,
    /// Un faux serveur, dans les essais : sans HTTPS ni proxy.
    local: bool,
}

impl Endpoint {
    /// Rien si l'adresse n'a pas cette forme, ou n'est pas en HTTPS.
    pub(super) fn parse(address: &str) -> Option<Self> {
        let mut url = Url::parse(address.trim()).ok()?;
        let local = match url.host()? {
            Host::Ipv4(ip) => ip.is_loopback(),
            _ => false,
        };
        if url.scheme() != "https" && !local {
            return None;
        }
        let word = |text: &str| !text.is_empty() && text.bytes().all(|b| b.is_ascii_alphanumeric());
        let key = url.username().to_owned();
        let (folder, project) = url.path().rsplit_once('/')?;
        if !word(&key) || !word(project) {
            return None;
        }
        let path = format!("{folder}/api/{project}/envelope/");
        url.set_path(&path);
        url.set_username("").ok()?;
        url.set_password(None).ok()?;
        url.set_query(None);
        url.set_fragment(None);
        Some(Self { url, auth: format!("Sentry sentry_version=7, sentry_key={key}"), local })
    }

    /// Les réglages du système : certificats et proxy.
    fn client(&self) -> reqwest::Result<reqwest::Client> {
        let builder = reqwest::Client::builder()
            .user_agent(concat!("Alpaga/", env!("CARGO_PKG_VERSION")))
            .min_tls_version(reqwest::tls::Version::TLS_1_2)
            .redirect(redirect::Policy::none())
            .referer(false)
            .timeout(TIMEOUT);
        if self.local { builder.no_proxy() } else { builder }.build()
    }

    async fn post(&self, client: &reqwest::Client, envelope: String) -> reqwest::Result<StatusCode> {
        let request = client
            .post(self.url.clone())
            .header("X-Sentry-Auth", &self.auth)
            .header(header::CONTENT_TYPE, "application/x-sentry-envelope")
            .body(envelope);
        Ok(request.send().await?.status())
    }
}

/// Le texte qui part : l'en-tête, celui de l'unique élément, puis l'événement.
fn envelope(report: &Report) -> String {
    let event = event(report).to_string();
    let head = json!({ "event_id": report.id });
    let item = json!({ "type": "event", "length": event.len() });
    format!("{head}\n{item}\n{event}\n")
}

/// L'événement de Sentry. Ses autres champs (message, personne, poste, fil d'actions)
/// restent absents : #1690 fixe la liste.
fn event(report: &Report) -> serde_json::Value {
    let dotted = |numbers: Numbers| numbers.map(|number| number.to_string()).join(".");
    let code = report.kind.code();
    let mut exception = json!({ "type": code });
    // Ce qui range deux rapports dans la même erreur. Sans elle, le serveur ne regarde pas
    // la ligne : deux plantages d'un même fichier n'en feraient qu'une. Rien de plus ne part.
    let mut fingerprint = vec![code];
    if let Some(Place { file, line, column }) = &report.place {
        fingerprint.extend([file.0.clone(), line.to_string()]);
        // Le code de la page est livré compacté, sur très peu de lignes : là, c'est la colonne
        // qui distingue deux erreurs (#1694).
        if matches!(report.kind, Kind::Page { .. }) {
            fingerprint.push(column.to_string());
        }
        exception["stacktrace"] = json!({ "frames": [{ "filename": file, "lineno": line, "colno": column }] });
    }
    let mut os = json!({ "name": report.system });
    if let Some(version) = report.system_version {
        os["version"] = json!(dotted(version));
    }
    json!({
        "event_id": report.id,
        "timestamp": report.at,
        "platform": "other",
        "level": if report.kind == Kind::Panic { "fatal" } else { "error" },
        "release": format!("alpaga@{}", dotted(report.version)),
        "contexts": { "os": os, "device": { "arch": report.arch } },
        "exception": { "values": [exception] },
        "fingerprint": fingerprint,
    })
}

impl Kind {
    /// Le code que lit l'équipe sur le serveur : « page.render.TypeError ».
    fn code(self) -> String {
        let word = |value: serde_json::Value| value.as_str().unwrap_or_default().to_owned();
        match self {
            Self::Page { origin, name } => format!("page.{}.{}", word(json!(origin)), word(json!(name))),
            kind => word(json!(kind)),
        }
    }
}

/// Lance la tâche d'envoi, pour toute la vie de l'app.
pub(super) fn spawn(reports: &'static Reports, endpoint: Endpoint) {
    tauri::async_runtime::spawn(async move {
        tokio::time::sleep(AFTER_LAUNCH).await;
        let Ok(client) = endpoint.client() else {
            tracing::warn!("rapports d'erreur : client HTTP indisponible");
            return;
        };
        while reports.send_waiting(&client, &endpoint).await {
            reports.wake.notified().await;
        }
    });
}

impl Reports {
    /// Envoie ce qui attend. Faux à la première difficulté : ne pas insister avant le
    /// lancement suivant.
    async fn send_waiting(&self, client: &reqwest::Client, endpoint: &Endpoint) -> bool {
        for path in self.to_send() {
            let Some(envelope) = self.take_turn(&path) else { continue };
            let status = match endpoint.post(client, envelope.clone()).await {
                Ok(status) => status,
                Err(e) => {
                    // Sans l'adresse, que l'erreur contient.
                    tracing::info!("rapport d'erreur non envoyé : {}", e.without_url());
                    return false;
                }
            };
            match status {
                status if status.is_success() => self.sent(&path, Some(&envelope)),
                // Le serveur n'en voudra jamais.
                StatusCode::BAD_REQUEST | StatusCode::PAYLOAD_TOO_LARGE => self.sent(&path, None),
                status => {
                    tracing::info!("rapport d'erreur non envoyé : réponse {}", status.as_u16());
                    return false;
                }
            }
        }
        true
    }

    /// Les rapports qui attendent, du plus ancien au plus récent. Ceux qui sont trop
    /// vieux ou illisibles s'effacent ici.
    fn to_send(&self) -> Vec<PathBuf> {
        let Some(_held) = self.lock() else { return Vec::new() };
        let oldest = now().as_secs().saturating_sub(KEPT_DAYS * DAY);
        let mut waiting = self.waiting();
        waiting.sort();
        waiting.retain(|path| {
            let kept = read_report(path).is_some_and(|report| report.at >= oldest);
            if !kept {
                let _ = fs::remove_file(path);
            }
            kept
        });
        waiting
    }

    /// Le texte à envoyer, compté dans les envois du jour avant de partir. Rien si le
    /// plafond est atteint, si l'agent vient de couper, ou si le compte ne s'écrit pas.
    fn take_turn(&self, path: &Path) -> Option<String> {
        let _held = self.lock()?;
        let sent = self.sent_today();
        if !self.on.load(Ordering::SeqCst) || sent >= LIMIT {
            return None;
        }
        let envelope = envelope(&read_report(path)?);
        fs::write(self.dir().join(TODAY), format!("{} {}\n", today(), sent + 1)).ok()?;
        Some(envelope)
    }

    /// Ce rapport n'attend plus. `envelope` : ce que le serveur a reçu, à garder pour le
    /// montrer à l'agent, sauf s'il a coupé entre-temps.
    fn sent(&self, path: &Path, envelope: Option<&str>) {
        let Some(_held) = self.lock() else { return };
        let _ = fs::remove_file(path);
        if let Some(envelope) = envelope.filter(|_| self.on.load(Ordering::SeqCst)) {
            let _ = fs::write(self.dir().join(LAST), envelope);
        }
    }

    /// Les envois du jour. Un compte illisible vaut zéro, comme un jour nouveau.
    pub(super) fn sent_today(&self) -> usize {
        let text = fs::read_to_string(self.dir().join(TODAY)).unwrap_or_default();
        let count = text.trim().split_once(' ').filter(|(day, _)| *day == today().to_string());
        count.and_then(|(_, count)| count.parse().ok()).unwrap_or(0)
    }

    /// Le dernier rapport parti, tel quel.
    pub(super) fn last(&self) -> Option<String> {
        fs::read_to_string(self.dir().join(LAST)).ok()
    }
}

/// Un rapport du disque. Le type refuse ce qu'il ne connaît pas.
fn read_report(path: &Path) -> Option<Report> {
    serde_json::from_slice(&fs::read(path).ok()?).ok()
}

fn today() -> u64 {
    now().as_secs() / DAY
}

#[cfg(test)]
#[path = "envoi_tests.rs"]
mod tests;
