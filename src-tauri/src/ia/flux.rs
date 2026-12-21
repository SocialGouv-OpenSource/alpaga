//! L'appel au modèle : un seul contrat, « chat completions » compatible avec
//! l'API d'OpenAI, lu au fil de l'eau (`stream: true`, événements `data:`).
//! Aucun SDK de fournisseur. Le client HTTP est celui du moteur
//! (`matrix_sdk::reqwest`) : pas de dépendance nouvelle.
//!
//! Rien de ce qui passe ici n'est écrit : ni le texte envoyé, ni la réponse,
//! ni la clé ne vont au journal ; une erreur ne cite que le code du serveur.

use std::time::Duration;

use anyhow::{Context, Result, anyhow, bail};
use matrix_sdk::reqwest::{self, StatusCode, redirect};
use serde_json::{Value, json};
use url::Url;

/// Délai pour joindre le serveur.
const CONNEXION: Duration = Duration::from_secs(15);
/// Durée d'un résumé entier, au plus.
const TOTAL: Duration = Duration::from_secs(180);
/// Silence toléré entre deux morceaux de la réponse.
const SILENCE: Duration = Duration::from_secs(60);
/// Longueur de la réponse demandée au modèle, en jetons : de la marge pour
/// un modèle qui raisonne avant d'écrire.
const JETONS: u32 = 2000;

/// Où part la demande. Construite par `ia.rs` à partir de la liste fermée des
/// fournisseurs, jamais à partir d'une adresse venue de la page.
pub struct Destination {
    /// L'adresse `…/chat/completions`.
    pub url: Url,
    pub modele: String,
    /// La clé d'API, lue dans le trousseau ; `None` pour le faux serveur local.
    pub cle: Option<String>,
}

fn client(https: bool) -> Result<reqwest::Client> {
    let mut client = reqwest::Client::builder();
    // Le faux serveur de ce poste (seule adresse sans TLS) : jamais par un
    // proxy. Un vrai fournisseur garde le proxy du système, que le réseau du
    // ministère peut exiger.
    if !https {
        client = client.no_proxy();
    }
    client
        // Une redirection renverrait le texte, et peut-être la clé, ailleurs.
        .redirect(redirect::Policy::none())
        .referer(false)
        .https_only(https)
        .user_agent(concat!("Alpaga/", env!("CARGO_PKG_VERSION"), " (essai)"))
        .connect_timeout(CONNEXION)
        .timeout(TOTAL)
        .build()
        .context("client HTTP du résumé")
}

/// Envoie `consigne` et `contenu`, et rend la réponse morceau par morceau à
/// `sur`. Une réponse vide est une erreur.
pub async fn completer(
    destination: &Destination,
    consigne: &str,
    contenu: &str,
    mut sur: impl FnMut(&str),
) -> Result<()> {
    let hote = destination.url.host_str().unwrap_or("le service").to_owned();
    let corps = json!({
        "model": destination.modele,
        "stream": true,
        "temperature": 0.2,
        "max_tokens": JETONS,
        "messages": [
            { "role": "system", "content": consigne },
            { "role": "user", "content": contenu },
        ],
    });
    let mut demande = client(destination.url.scheme() == "https")?
        .post(destination.url.clone())
        .header("Content-Type", "application/json")
        .header("Accept", "text/event-stream")
        .body(serde_json::to_vec(&corps)?);
    if let Some(cle) = &destination.cle {
        demande = demande.bearer_auth(cle);
    }
    // L'erreur de reqwest peut citer l'adresse, jamais le corps ni les en-têtes.
    let mut reponse = demande.send().await.map_err(|e| {
        if e.is_timeout() {
            anyhow!("{hote} ne répond pas.")
        } else if e.is_connect() {
            anyhow!("Connexion à {hote} impossible.")
        } else {
            anyhow!("Demande à {hote} échouée.")
        }
    })?;
    refus(reponse.status(), &hote)?;

    let mut lecteur = Lecteur::default();
    let mut recu = false;
    loop {
        let bloc = tokio::time::timeout(SILENCE, reponse.chunk())
            .await
            .map_err(|_| anyhow!("{hote} s’est tu en cours de réponse."))?
            .map_err(|_| anyhow!("La réponse de {hote} s’est interrompue."))?;
        let Some(bloc) = bloc else { break };
        for morceau in lecteur.pousser(&bloc) {
            match morceau {
                Morceau::Texte(texte) => {
                    recu = true;
                    sur(&texte);
                }
                Morceau::Fin => return fini(recu, &hote),
            }
        }
    }
    fini(recu, &hote)
}

fn fini(recu: bool, hote: &str) -> Result<()> {
    if recu { Ok(()) } else { bail!("{hote} a répondu sans texte.") }
}

/// Ce que dit un refus du serveur, sans son corps : il pourrait reprendre le
/// texte envoyé.
fn refus(statut: StatusCode, hote: &str) -> Result<()> {
    if statut.is_success() {
        return Ok(());
    }
    match statut.as_u16() {
        401 | 403 => bail!("{hote} refuse la clé d’API (réponse {}).", statut.as_u16()),
        404 => bail!("{hote} ne connaît pas ce modèle ou cette adresse (réponse 404)."),
        429 => bail!("{hote} a reçu trop de demandes\u{a0}: réessayez dans une minute (réponse 429)."),
        300..=399 => bail!("{hote} renvoie ailleurs\u{a0}: la demande n’a pas été suivie."),
        code => bail!("{hote} a répondu par une erreur {code}."),
    }
}

#[derive(Debug, PartialEq)]
pub enum Morceau {
    Texte(String),
    /// `data: [DONE]`.
    Fin,
}

/// Lit le flux d'événements : des lignes `data: {json}`, coupées n'importe où
/// par le réseau, au milieu d'un caractère compris. Les octets attendent donc
/// la fin de leur ligne avant d'être lus.
#[derive(Default)]
pub struct Lecteur {
    reste: Vec<u8>,
}

impl Lecteur {
    pub fn pousser(&mut self, octets: &[u8]) -> Vec<Morceau> {
        self.reste.extend_from_slice(octets);
        let mut morceaux = Vec::new();
        while let Some(fin) = self.reste.iter().position(|&o| o == b'\n') {
            let ligne: Vec<u8> = self.reste.drain(..=fin).collect();
            let Ok(ligne) = std::str::from_utf8(&ligne) else { continue };
            // Les autres champs (`event:`, `id:`) et les commentaires (`:`) ne portent rien.
            let Some(donnee) = ligne.trim_end().strip_prefix("data:") else { continue };
            let donnee = donnee.trim_start();
            if donnee == "[DONE]" {
                morceaux.push(Morceau::Fin);
                break;
            }
            let Ok(json) = serde_json::from_str::<Value>(donnee) else { continue };
            if let Some(texte) = json.pointer("/choices/0/delta/content").and_then(Value::as_str)
                && !texte.is_empty()
            {
                morceaux.push(Morceau::Texte(texte.to_owned()));
            }
        }
        morceaux
    }
}
