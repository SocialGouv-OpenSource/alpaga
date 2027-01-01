//! Copier le texte d'un message, ou son lien (#1765), comme « Copier le texte »
//! et « Copier le lien » au bureau.
//!
//! Sur un Mac, par `pbcopy` : son Terminal ignore la séquence OSC 52. Ailleurs,
//! et à travers SSH, par cette séquence : le terminal de l'agent copie lui-même,
//! sans programme à installer. Il peut la refuser sans le dire.

use std::{
    io::Write,
    process::{Command, Stdio},
};

use anyhow::{Context, Result, ensure};

use crate::{
    etat::{Appli, Session},
    messages::Message,
};

/// Ce qui part au presse-papiers.
#[derive(Clone, Debug, PartialEq)]
pub struct Copie {
    pub texte: String,
    /// À dire une fois copié.
    pub dit: &'static str,
}

/// Un texte collé ailleurs, parfois dans un terminal, n'y commande rien : ses
/// caractères de contrôle s'en vont, sauf les retours à la ligne et les tabulations.
fn propre(texte: &str) -> String {
    texte.chars().filter(|c| !c.is_control() || matches!(c, '\n' | '\t')).collect()
}

fn base64(octets: &[u8]) -> String {
    const SIGNES: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut sortie = String::with_capacity(octets.len().div_ceil(3) * 4);
    for bloc in octets.chunks(3) {
        let n = bloc.iter().fold(0usize, |n, o| n << 8 | usize::from(*o)) << (8 * (3 - bloc.len()));
        for i in 0..4 {
            sortie.push(if i <= bloc.len() { char::from(SIGNES[n >> (18 - 6 * i) & 63]) } else { '=' });
        }
    }
    sortie
}

/// La séquence qui demande au terminal de copier ce texte.
fn sequence(texte: &str) -> String {
    format!("\x1b]52;c;{}\x07", base64(texte.as_bytes()))
}

/// Copie, et rend ce qu'il faut en dire. À appeler de la boucle qui dessine : la
/// séquence s'écrit sur `terminal`, jamais au milieu d'un écran.
pub fn copier(copie: &Copie, terminal: &mut impl Write) -> Result<String> {
    let par_ssh = ["SSH_CONNECTION", "SSH_TTY"].iter().any(|nom| std::env::var_os(nom).is_some());
    if cfg!(target_os = "macos") && !par_ssh {
        // Sans cette variable, `pbcopy` peut lire les accents dans un autre codage.
        let mut pbcopy = Command::new("/usr/bin/pbcopy")
            .env("LC_ALL", "en_US.UTF-8")
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .context("pbcopy introuvable")?;
        // Refermée à la fin de l'instruction : `pbcopy` sait qu'il a tout.
        pbcopy.stdin.take().context("pbcopy sans entrée")?.write_all(copie.texte.as_bytes())?;
        ensure!(pbcopy.wait()?.success(), "pbcopy a échoué");
        return Ok(copie.dit.to_owned());
    }
    terminal.write_all(sequence(&copie.texte).as_bytes())?;
    terminal.flush()?;
    Ok(format!("{} Si rien ne se colle, votre terminal refuse la copie.", copie.dit))
}

/// Un nom de serveur dans un lien, comme `encodeURIComponent`.
fn encoder(serveur: &str) -> String {
    let permis = |o: u8| o.is_ascii_alphanumeric() || b"-_.!~*'()".contains(&o);
    serveur.bytes().map(|o| if permis(o) { char::from(o).to_string() } else { format!("%{o:02X}") }).collect()
}

/// Le lien d'un message, comme au bureau (`messagePermalink`) : dans Tchap pour
/// un salon Tchap, sinon par matrix.to. Un salon récent n'a pas de serveur dans
/// son identifiant : ce sont alors `serveurs`, trois au plus.
fn lien(room_id: &str, event_id: &str, serveurs: &[&str]) -> String {
    let par: Vec<&str> = match room_id.split_once(':') {
        Some((_, serveur)) => vec![serveur],
        None => serveurs.iter().copied().take(3).collect(),
    };
    let tchap = par.iter().any(|s| *s == "tchap.gouv.fr" || s.ends_with(".tchap.gouv.fr"));
    let base = if tchap { "https://tchap.gouv.fr/#/room/" } else { "https://matrix.to/#/" };
    let via: Vec<String> = par.iter().map(|s| format!("via={}", encoder(s))).collect();
    let via = if via.is_empty() { String::new() } else { format!("?{}", via.join("&")) };
    format!("{base}{room_id}/{event_id}{via}")
}

impl Message {
    /// Un message dont le texte se copie.
    pub fn copiable(&self) -> bool {
        self.gardable() && matches!(self.kind.as_str(), "text" | "notice" | "emote") && !self.body.is_empty()
    }
}

impl Appli {
    pub(crate) fn copier_le_texte(&mut self) {
        let Some(message) = self.en_main() else { return };
        self.copie = Some(Copie { texte: propre(&message.body), dit: "Texte copié." });
    }

    pub(crate) fn copier_le_lien(&mut self, room_id: &str) {
        let Some(event_id) = self.en_main().and_then(|m| m.event_id.clone()) else { return };
        let canal = self.salons.canal(room_id);
        let moi = match &self.session {
            Session::Ready { user_id, .. } => Some(user_id.as_str()),
            _ => None,
        };
        // Le serveur de l'adresse du canal, le mien, puis celui de l'autre personne.
        let connus =
            [canal.and_then(|c| c.aliases.first()).map(String::as_str), moi, canal.and_then(|c| c.peer.as_deref())];
        let mut serveurs: Vec<&str> = Vec::new();
        for (_, serveur) in connus.into_iter().flatten().filter_map(|id| id.split_once(':')) {
            if !serveurs.contains(&serveur) {
                serveurs.push(serveur);
            }
        }
        let texte = propre(&lien(room_id, &event_id, &serveurs));
        self.copie = Some(Copie { texte, dit: "Lien du message copié." });
    }
}

#[cfg(test)]
mod tests {
    use crossterm::event::KeyCode;
    use serde_json::json;

    use super::*;
    use crate::adresses::tests::{choisi, touche};

    /// Rien de ce qu'un message contient ne sort tel quel vers le terminal.
    #[test]
    fn la_copie_ne_commande_rien() {
        let mut appli = choisi("été\x1b[2J\x07\r\n\tfin\u{9b}", None);
        touche(&mut appli, KeyCode::Char('c'));
        let copie = appli.copie.take().unwrap();
        assert_eq!((copie.texte.as_str(), copie.dit), ("été[2J\n\tfin", "Texte copié."));
        assert!(appli.brouillon.is_empty());

        let sequence = sequence("\x1b]0;titre\x07");
        let dedans = sequence.strip_prefix("\x1b]52;c;").and_then(|s| s.strip_suffix('\x07')).unwrap();
        assert!(dedans.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '+' | '/' | '=')), "{dedans}");
    }

    #[test]
    fn base64_comme_les_autres() {
        // Les exemples de la RFC 4648, et des accents.
        for (clair, code) in
            [("", ""), ("f", "Zg=="), ("fo", "Zm8="), ("foo", "Zm9v"), ("foob", "Zm9vYg=="), ("é", "w6k=")]
        {
            assert_eq!(base64(clair.as_bytes()), code);
        }
    }

    /// Les mêmes liens qu'au bureau (`permalinks.ts`).
    #[test]
    fn le_lien_d_un_message() {
        // Salon fictif ; le nom du serveur compte, c'est lui qui fait un lien Tchap.
        let salon = "!s:agent.tchap.gouv.fr"; // gitleaks:allow
        assert_eq!(
            lien(salon, "$m", &["autre.fr"]),
            format!("https://tchap.gouv.fr/#/room/{salon}/$m?via=agent.tchap.gouv.fr")
        );
        assert_eq!(
            lien("!s:exemple.fr:8448", "$m", &[]),
            "https://matrix.to/#/!s:exemple.fr:8448/$m?via=exemple.fr%3A8448"
        );
        assert_eq!(
            lien("!empreinte", "$m", &["a.fr", "b.fr", "c.fr", "d.fr"]),
            "https://matrix.to/#/!empreinte/$m?via=a.fr&via=b.fr&via=c.fr"
        );
        assert_eq!(lien("!empreinte", "$m", &[]), "https://matrix.to/#/!empreinte/$m");

        // Un salon récent : les serveurs connus, chacun une fois.
        let mut appli = choisi("bonjour", None);
        let canal =
            json!({"id": "!v12", "teamIds": [], "name": "suivi", "kind": "team", "aliases": ["#suivi:exemple.fr"]});
        appli.recevoir("rooms", &json!({"teams": [], "channels": [canal]}).to_string());
        appli.copier_le_lien("!v12");
        assert_eq!(appli.copie.take().unwrap().texte, "https://matrix.to/#/!v12/$m?via=exemple.fr&via=serveur");
        touche(&mut appli, KeyCode::Char('l'));
        assert_eq!(appli.copie.unwrap().texte, "https://matrix.to/#/!s:exemple.fr/$m?via=exemple.fr");
    }
}
