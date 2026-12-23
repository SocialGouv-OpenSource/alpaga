//! L'appel direct du prototype sur les vingt envois fictifs, l'un après
//! l'autre : `appel-direct <envois.json> <http://127.0.0.1:port>`. Écrit sur
//! la sortie les temps, en millisecondes, et rien du contenu.

#[path = "../../../../src-tauri/src/ia/flux.rs"]
mod flux;

use std::time::Instant;

use anyhow::{Context, Result, ensure};
use serde_json::{Value, json};
use url::Url;

#[tokio::main(flavor = "current_thread")]
async fn main() -> Result<()> {
    let mut arguments = std::env::args().skip(1);
    let fichier = arguments.next().context("le fichier des envois")?;
    let base = arguments.next().context("l'adresse du faux serveur")?;
    let contenu: Value = serde_json::from_slice(&std::fs::read(fichier)?)?;
    let consigne = contenu["consigne"].as_str().context("consigne")?;
    let mut temps = Vec::new();
    for envoi in contenu["envois"].as_array().context("envois")? {
        let destination = flux::Destination {
            url: Url::parse(&format!("{base}/v1/chat/completions"))?,
            modele: "essai-instantane".to_owned(),
            cle: Some("cle-fictive-de-l-essai".to_owned()),
        };
        let mut recu = String::new();
        let depart = Instant::now();
        flux::completer(&destination, consigne, envoi["texte"].as_str().context("texte")?, |t| recu.push_str(t)).await?;
        temps.push(json!({ "id": envoi["id"], "ms": depart.elapsed().as_secs_f64() * 1000.0 }));
        ensure!(recu.contains("REPONSE-TEMOIN"), "réponse inattendue");
    }
    println!("{}", json!(temps));
    Ok(())
}
