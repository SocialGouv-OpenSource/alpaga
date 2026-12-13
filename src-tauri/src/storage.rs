//! Session enregistrée dans le trousseau du système (Trousseau macOS,
//! Gestionnaire d'identification Windows). Rien de secret n'est écrit en clair
//! sur le disque : la base locale SQLite est chiffrée avec une phrase secrète
//! qui ne vit que dans le trousseau. Android n'a pas de trousseau : la session y
//! est chiffrée avec une clé du Keystore (module `android`).
//!
//! Sur macOS, le Trousseau ne laisse lire un élément sans rien demander qu'à
//! l'app qui l'a créé, reconnue à sa signature. Modifier le contenu ne change
//! pas cette autorisation. Quand l'app a dû passer par la fenêtre d'accès
//! (élément créé par une autre version), elle recrée donc l'élément à son nom.
//! Signée par un certificat d'Apple, elle garde la même identité d'une
//! compilation à l'autre : les ouvertures suivantes n'ont plus rien à demander.

// Android : la session est un fichier chiffré (module `android`), le reste ne sert pas.
#![cfg_attr(target_os = "android", allow(unreachable_code, unused_imports))]

use anyhow::Result;
use keyring::Entry;
use matrix_sdk::authentication::matrix::MatrixSession;
use serde::{Deserialize, Serialize};

const SERVICE: &str = "fr.gouv.social.alpaga";
const ACCOUNT: &str = "session";

#[derive(Clone, Serialize, Deserialize)]
pub struct StoredSession {
    /// URL du serveur Matrix, par ex. `https://matrix.agent.social.tchap.gouv.fr`.
    pub homeserver: String,
    pub session: MatrixSession,
    /// Phrase secrète de la base locale chiffrée.
    pub passphrase: String,
    /// Dossier de la base locale, sous `stores/`.
    pub store_id: String,
}

pub fn load() -> Result<Option<StoredSession>> {
    #[cfg(target_os = "android")]
    return android::load();
    let entry = Entry::new(SERVICE, ACCOUNT)?;
    #[cfg(target_os = "macos")]
    {
        // D'abord sans fenêtre : cela suffit quand l'élément est déjà à nous.
        let quiet = {
            let _quiet = mac::Quiet::start();
            entry.get_password()
        };
        match quiet {
            Ok(json) => return Ok(Some(serde_json::from_str(&json)?)),
            Err(keyring::Error::NoEntry) => return Ok(None),
            Err(_) => {}
        }
    }
    let json = match entry.get_password() {
        Ok(json) => json,
        Err(keyring::Error::NoEntry) => return Ok(None),
        Err(e) => return Err(e.into()),
    };
    let stored: StoredSession = serde_json::from_str(&json)?;
    // macOS : l'accès vient d'être accordé dans la fenêtre ; on recrée
    // l'élément pour ne plus avoir à le redemander.
    #[cfg(target_os = "macos")]
    if let Err(e) = save(&stored) {
        tracing::warn!("session non reprise dans le trousseau : {e:#}");
    }
    Ok(Some(stored))
}

pub fn save(session: &StoredSession) -> Result<()> {
    let json = serde_json::to_string(session)?;
    #[cfg(target_os = "android")]
    return android::save(&json);
    // macOS : un élément existant garderait l'autorisation de l'app qui l'a
    // créé ; on le remplace pour qu'il appartienne à celle-ci.
    #[cfg(target_os = "macos")]
    mac::delete(SERVICE, ACCOUNT)?;
    Entry::new(SERVICE, ACCOUNT)?.set_password(&json)?;
    Ok(())
}

pub fn clear() {
    #[cfg(target_os = "android")]
    android::clear();
    // macOS : suppression sans lecture, donc sans fenêtre, quelle que soit
    // la version qui a créé l'élément.
    #[cfg(target_os = "macos")]
    if let Err(e) = mac::delete(SERVICE, ACCOUNT) {
        tracing::warn!("session non effacée du trousseau : {e:#}");
    }
    #[cfg(not(target_os = "macos"))]
    if let Ok(entry) = Entry::new(SERVICE, ACCOUNT) {
        let _ = entry.delete_credential();
    }
}

/// Accès direct au Trousseau macOS, pour ce que `keyring` ne sait pas faire :
/// lire sans fenêtre et supprimer un élément sans lire son contenu.
#[cfg(target_os = "macos")]
mod mac {
    use std::ffi::c_void;
    use std::ptr;

    type OSStatus = i32;
    const ERR_SEC_SUCCESS: OSStatus = 0;
    const ERR_SEC_ITEM_NOT_FOUND: OSStatus = -25300;

    #[link(name = "Security", kind = "framework")]
    unsafe extern "C" {
        fn SecKeychainSetUserInteractionAllowed(state: u8) -> OSStatus;
        fn SecKeychainFindGenericPassword(
            keychain_or_array: *const c_void,
            service_name_length: u32,
            service_name: *const u8,
            account_name_length: u32,
            account_name: *const u8,
            password_length: *mut u32,
            password_data: *mut *mut c_void,
            item_ref: *mut *mut c_void,
        ) -> OSStatus;
        fn SecKeychainItemDelete(item_ref: *mut c_void) -> OSStatus;
    }

    #[link(name = "CoreFoundation", kind = "framework")]
    unsafe extern "C" {
        fn CFRelease(cf: *const c_void);
    }

    /// Tant qu'il vit, le Trousseau refuse au lieu d'afficher une fenêtre.
    /// Réglage global au processus : à garder le temps d'un appel.
    pub struct Quiet;

    impl Quiet {
        pub fn start() -> Self {
            // SAFETY: simple bascule d'un réglage du processus.
            unsafe { SecKeychainSetUserInteractionAllowed(0) };
            Quiet
        }
    }

    impl Drop for Quiet {
        fn drop(&mut self) {
            // SAFETY: idem.
            unsafe { SecKeychainSetUserInteractionAllowed(1) };
        }
    }

    /// Supprime l'élément sans demander son contenu : rien n'est déchiffré,
    /// donc aucune fenêtre. Absent, il n'y a rien à faire.
    pub fn delete(service: &str, account: &str) -> anyhow::Result<()> {
        let mut item: *mut c_void = ptr::null_mut();
        // SAFETY: les chaînes vivent pendant l'appel et leurs longueurs sont
        // exactes ; sans tampon pour le mot de passe, seul l'élément revient.
        let status = unsafe {
            SecKeychainFindGenericPassword(
                ptr::null(),
                service.len() as u32,
                service.as_ptr(),
                account.len() as u32,
                account.as_ptr(),
                ptr::null_mut(),
                ptr::null_mut(),
                &mut item,
            )
        };
        match status {
            ERR_SEC_SUCCESS => {}
            ERR_SEC_ITEM_NOT_FOUND => return Ok(()),
            other => anyhow::bail!("recherche dans le trousseau impossible (erreur {other})"),
        }
        // SAFETY: `item` vient de l'appel précédent ; il est libéré une seule fois.
        let status = unsafe {
            let status = SecKeychainItemDelete(item);
            CFRelease(item);
            status
        };
        anyhow::ensure!(
            status == ERR_SEC_SUCCESS,
            "suppression dans le trousseau impossible (erreur {status})"
        );
        Ok(())
    }
}

/// Chaîne aléatoire en hexadécimal (`bytes` octets d'entropie).
pub fn random_hex(bytes: usize) -> Result<String> {
    let mut buf = vec![0u8; bytes];
    getrandom::fill(&mut buf).map_err(|e| anyhow::anyhow!("aléa indisponible : {e}"))?;
    Ok(buf.iter().map(|b| format!("{b:02x}")).collect())
}

/// Android : `keyring` n'y a pas de trousseau. La session est chiffrée avec une
/// clé AES-256 du Keystore Android, qui ne sort pas du téléphone
/// (`SessionCipher.kt`, dans `gen/android`), puis rangée dans le dossier privé
/// de l'app (`/data/data/<identifiant>/`), exclu des sauvegardes et des
/// transferts vers un autre téléphone.
#[cfg(target_os = "android")]
mod android {
    use std::{
        fs,
        io::{ErrorKind, Write},
        os::unix::fs::OpenOptionsExt,
        path::PathBuf,
        sync::OnceLock,
    };

    use anyhow::{Context, Result};
    use jni::{
        jni_sig, jni_str,
        objects::{JByteArray, JClassLoader, JObject, JValue},
        strings::JNIStr,
        JavaVM,
    };

    use super::StoredSession;

    /// Session chiffrée.
    const FILE: &str = "session.enc";
    /// Session en clair des versions précédentes, chiffrée à la première lecture.
    const PLAIN_FILE: &str = "session.json";

    static DIR: OnceLock<PathBuf> = OnceLock::new();

    /// Dossier de données de l'app, donné au lancement.
    pub fn set_dir(dir: PathBuf) {
        let _ = DIR.set(dir);
    }

    fn dir() -> Result<&'static PathBuf> {
        DIR.get().context("dossier de données inconnu")
    }

    pub fn load() -> Result<Option<StoredSession>> {
        let dir = dir()?;
        match fs::read(dir.join(FILE)) {
            Ok(sealed) => {
                let json = cipher(jni_str!("decrypt"), &sealed).context("session indéchiffrable")?;
                // Copie en clair restée d'une migration interrompue.
                let _ = fs::remove_file(dir.join(PLAIN_FILE));
                return Ok(Some(serde_json::from_slice(&json)?));
            }
            Err(e) if e.kind() == ErrorKind::NotFound => {}
            Err(e) => return Err(e.into()),
        }
        // Session en clair d'une version précédente : on la chiffre.
        let json = match fs::read_to_string(dir.join(PLAIN_FILE)) {
            Ok(json) => json,
            Err(e) if e.kind() == ErrorKind::NotFound => return Ok(None),
            Err(e) => return Err(e.into()),
        };
        let stored = serde_json::from_str(&json)?;
        match save(&json) {
            Ok(()) => tracing::info!("session chiffrée avec une clé du Keystore"),
            Err(e) => tracing::warn!("session laissée en clair : {e:#}"),
        }
        Ok(Some(stored))
    }

    pub fn save(json: &str) -> Result<()> {
        let sealed = cipher(jni_str!("encrypt"), json.as_bytes()).context("chiffrement de la session")?;
        let dir = dir()?;
        fs::create_dir_all(dir)?;
        // Écrite à côté puis mise en place d'un coup : une coupure pendant
        // l'écriture ne laisse pas une session tronquée.
        let tmp = dir.join(format!("{FILE}.tmp"));
        let mut file = fs::OpenOptions::new().write(true).create(true).truncate(true).mode(0o600).open(&tmp)?;
        file.write_all(&sealed)?;
        file.sync_all()?;
        fs::rename(&tmp, dir.join(FILE))?;
        let _ = fs::remove_file(dir.join(PLAIN_FILE));
        Ok(())
    }

    pub fn clear() {
        if let Ok(dir) = dir() {
            let _ = fs::remove_file(dir.join(FILE));
            let _ = fs::remove_file(dir.join(PLAIN_FILE));
        }
    }

    /// Appelle `SessionCipher.encrypt` ou `decrypt`, en Kotlin.
    fn cipher(method: &'static JNIStr, input: &[u8]) -> Result<Vec<u8>> {
        let ctx = ndk_context::android_context();
        // SAFETY : comme pour `init_android_tls`, tao a rempli ndk-context au
        // lancement de l'activité ; la machine virtuelle et la référence
        // globale au contexte restent valables tant que le processus vit.
        let vm = unsafe { JavaVM::from_raw(ctx.vm().cast()) };
        let output = vm.attach_current_thread(|env| -> jni::errors::Result<Vec<u8>> {
            let context = unsafe { JObject::from_raw(env, ctx.context().cast()) };
            // Classe de l'app : depuis un fil lancé par Rust, seul le chargeur
            // de classes de l'app la trouve.
            let loader = env
                .call_method(&context, jni_str!("getClassLoader"), jni_sig!(() -> JClassLoader), &[])?
                .l()?;
            let loader = env.cast_local::<JClassLoader>(loader)?;
            let name = env.new_string("fr.gouv.social.alpaga.SessionCipher")?;
            let class = loader.load_class(env, name)?;
            let input = env.byte_array_from_slice(input)?;
            let output = env
                .call_static_method(&class, method, jni_sig!((byte[]) -> byte[]), &[JValue::from(&input)])?
                .l()?;
            env.convert_byte_array(env.cast_local::<JByteArray>(output)?)
        });
        output.map_err(java_error)
    }

    /// Exception Java en une ligne, comme `Throwable.toString()` : sa classe,
    /// puis son message s'il y en a un (`jni` n'écrit que le message, puis la
    /// pile d'appels).
    fn java_error(e: jni::errors::Error) -> anyhow::Error {
        match e {
            jni::errors::Error::CaughtJavaException { name, msg, .. } if msg == "<NULL>" => anyhow::anyhow!(name),
            jni::errors::Error::CaughtJavaException { name, msg, .. } => anyhow::anyhow!("{name}: {msg}"),
            e => e.into(),
        }
    }
}

#[cfg(target_os = "android")]
pub use android::set_dir;
