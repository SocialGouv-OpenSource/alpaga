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

#[cfg(not(feature = "essai-ia"))]
const SERVICE: &str = "fr.gouv.social.alpaga";
/// Version d'essai de l'IA (option `essai-ia`, prototype hors tronc) : son
/// propre service dans le trousseau. Elle ne lit ni ne remplace jamais la
/// session Tchap de l'app installée.
#[cfg(feature = "essai-ia")]
const SERVICE: &str = "fr.gouv.social.alpaga.essai-ia";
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

/// Linux sans trousseau (#540) : pas de service Secret Service sur le bus de
/// session (WSL, bureau léger sans gnome-keyring ni KeePassXC), ou pas de bus
/// du tout. `keyring` le dit par `PlatformFailure`. Un trousseau verrouillé,
/// ou un accès refusé, est un autre cas (`NoStorageAccess`) : la session y
/// reste, et reprendra.
pub fn missing_keyring(error: &anyhow::Error) -> bool {
    cfg!(target_os = "linux")
        && matches!(error.downcast_ref::<keyring::Error>(), Some(keyring::Error::PlatformFailure(_)))
}

/// Ce que l'écran de connexion dit d'un bureau sans trousseau (#540).
pub const NO_KEYRING: &str = "Ce bureau n’a pas de trousseau (Secret Service)\u{a0}: Alpaga ne peut pas garder votre session, et vous demandera de vous reconnecter à chaque lancement. Pour qu’il s’en souvienne, installez et démarrez gnome-keyring, ou KeePassXC avec son intégration Secret Service.";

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
    // iPhone : élément d'une version précédente, lisible seulement téléphone
    // déverrouillé.
    #[cfg(target_os = "ios")]
    ios::share_with_extension(SERVICE, ACCOUNT);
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
    #[cfg(target_os = "ios")]
    ios::share_with_extension(SERVICE, ACCOUNT);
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

/// Un autre secret que la session, sous le même service : la clé d'API d'un
/// fournisseur d'IA (prototype « Résumer les non-lus », `ia.rs`). Bureau seulement.
pub fn secret_save(account: &str, value: &str) -> Result<()> {
    // macOS : comme pour la session, l'élément doit appartenir à cette app.
    #[cfg(target_os = "macos")]
    mac::delete(SERVICE, account)?;
    Entry::new(SERVICE, account)?.set_password(value)?;
    Ok(())
}

pub fn secret_load(account: &str) -> Result<Option<String>> {
    match Entry::new(SERVICE, account)?.get_password() {
        Ok(value) => Ok(Some(value)),
        Err(keyring::Error::NoEntry) => Ok(None),
        Err(e) => Err(e.into()),
    }
}

/// Le secret existe-t-il ? macOS : sans le lire, donc sans fenêtre.
pub fn secret_exists(account: &str) -> bool {
    #[cfg(target_os = "macos")]
    return mac::exists(SERVICE, account);
    #[cfg(not(target_os = "macos"))]
    secret_load(account).is_ok_and(|value| value.is_some())
}

pub fn secret_clear(account: &str) -> Result<()> {
    #[cfg(target_os = "macos")]
    return mac::delete(SERVICE, account);
    #[cfg(not(target_os = "macos"))]
    match Entry::new(SERVICE, account)?.delete_credential() {
        Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
        Err(e) => Err(e.into()),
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

    /// L'élément existe-t-il ? Rien n'est déchiffré, donc aucune fenêtre.
    pub fn exists(service: &str, account: &str) -> bool {
        let mut item: *mut c_void = ptr::null_mut();
        // SAFETY: comme dans `delete` : chaînes vivantes, longueurs exactes,
        // pas de tampon pour le mot de passe ; l'élément est libéré une fois.
        unsafe {
            let status = SecKeychainFindGenericPassword(
                ptr::null(),
                service.len() as u32,
                service.as_ptr(),
                account.len() as u32,
                account.as_ptr(),
                ptr::null_mut(),
                ptr::null_mut(),
                &mut item,
            );
            if status == ERR_SEC_SUCCESS && !item.is_null() {
                CFRelease(item);
                return true;
            }
        }
        false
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
        anyhow::ensure!(status == ERR_SEC_SUCCESS, "suppression dans le trousseau impossible (erreur {status})");
        Ok(())
    }
}

/// iPhone : l'extension de notification lit la session pendant que le
/// téléphone est verrouillé. `keyring` crée l'élément lisible seulement
/// téléphone déverrouillé : il le devient dès le premier déverrouillage qui
/// suit le démarrage, et sur ce téléphone seulement. La base locale et
/// l'appareil Matrix ne passent pas d'un téléphone à l'autre par une
/// sauvegarde : sur un nouveau téléphone, on se reconnecte.
///
/// L'élément reste dans le groupe de trousseau de l'app, que l'extension
/// partage (`alpaga_iOS.entitlements`).
#[cfg(target_os = "ios")]
mod ios {
    use std::ffi::c_void;
    use std::ptr;

    type CFTypeRef = *const c_void;
    type OSStatus = i32;
    const ERR_SEC_SUCCESS: OSStatus = 0;
    const K_CF_STRING_ENCODING_UTF8: u32 = 0x0800_0100;

    /// Contenu sans importance : seule leur adresse sert.
    #[repr(C)]
    struct KeyCallBacks {
        _private: [usize; 6],
    }
    #[repr(C)]
    struct ValueCallBacks {
        _private: [usize; 5],
    }

    #[link(name = "Security", kind = "framework")]
    unsafe extern "C" {
        static kSecClass: CFTypeRef;
        static kSecClassGenericPassword: CFTypeRef;
        static kSecAttrService: CFTypeRef;
        static kSecAttrAccount: CFTypeRef;
        static kSecAttrAccessible: CFTypeRef;
        static kSecAttrAccessibleAfterFirstUnlockThisDeviceOnly: CFTypeRef;
        fn SecItemUpdate(query: CFTypeRef, attributes_to_update: CFTypeRef) -> OSStatus;
    }

    #[link(name = "CoreFoundation", kind = "framework")]
    unsafe extern "C" {
        static kCFTypeDictionaryKeyCallBacks: KeyCallBacks;
        static kCFTypeDictionaryValueCallBacks: ValueCallBacks;
        fn CFStringCreateWithBytes(
            allocator: CFTypeRef,
            bytes: *const u8,
            length: isize,
            encoding: u32,
            is_external: u8,
        ) -> CFTypeRef;
        fn CFDictionaryCreate(
            allocator: CFTypeRef,
            keys: *const CFTypeRef,
            values: *const CFTypeRef,
            count: isize,
            key_callbacks: *const KeyCallBacks,
            value_callbacks: *const ValueCallBacks,
        ) -> CFTypeRef;
        fn CFRelease(object: CFTypeRef);
    }

    pub fn share_with_extension(service: &str, account: &str) {
        if let Err(e) = readable_after_first_unlock(service, account) {
            tracing::warn!("session illisible pour l'extension de notification : {e:#}");
        }
    }

    /// Change la protection de l'élément sans lire son contenu.
    fn readable_after_first_unlock(service: &str, account: &str) -> anyhow::Result<()> {
        let service = Owned::string(service)?;
        let account = Owned::string(account)?;
        // SAFETY : clés et valeurs sont des objets Core Foundation valides :
        // constantes du système, ou chaînes créées juste au-dessus.
        let status = unsafe {
            let query = Owned::dictionary(&[
                (kSecClass, kSecClassGenericPassword),
                (kSecAttrService, service.0),
                (kSecAttrAccount, account.0),
            ])?;
            let update = Owned::dictionary(&[(kSecAttrAccessible, kSecAttrAccessibleAfterFirstUnlockThisDeviceOnly)])?;
            SecItemUpdate(query.0, update.0)
        };
        anyhow::ensure!(status == ERR_SEC_SUCCESS, "protection inchangée dans le trousseau (erreur {status})");
        Ok(())
    }

    /// Objet Core Foundation créé ici, libéré à la fin de sa portée.
    struct Owned(CFTypeRef);

    impl Owned {
        fn string(text: &str) -> anyhow::Result<Self> {
            // SAFETY : octets UTF-8 valides, de la longueur donnée.
            let object = unsafe {
                CFStringCreateWithBytes(ptr::null(), text.as_ptr(), text.len() as isize, K_CF_STRING_ENCODING_UTF8, 0)
            };
            Self::created(object)
        }

        /// SAFETY : clés et valeurs doivent être des objets Core Foundation valides.
        unsafe fn dictionary(pairs: &[(CFTypeRef, CFTypeRef)]) -> anyhow::Result<Self> {
            let (keys, values): (Vec<CFTypeRef>, Vec<CFTypeRef>) = pairs.iter().copied().unzip();
            // SAFETY : tableaux de même longueur ; le dictionnaire retient son contenu.
            let object = unsafe {
                CFDictionaryCreate(
                    ptr::null(),
                    keys.as_ptr(),
                    values.as_ptr(),
                    pairs.len() as isize,
                    &raw const kCFTypeDictionaryKeyCallBacks,
                    &raw const kCFTypeDictionaryValueCallBacks,
                )
            };
            Self::created(object)
        }

        fn created(object: CFTypeRef) -> anyhow::Result<Self> {
            anyhow::ensure!(!object.is_null(), "objet Core Foundation non créé");
            Ok(Self(object))
        }
    }

    impl Drop for Owned {
        fn drop(&mut self) {
            // SAFETY : objet rendu par une fonction « Create », libéré une seule fois.
            unsafe { CFRelease(self.0) };
        }
    }
}

/// Chaîne aléatoire en hexadécimal (`bytes` octets d'entropie).
pub fn random_hex(bytes: usize) -> Result<String> {
    let mut buf = vec![0u8; bytes];
    getrandom::fill(&mut buf).map_err(|e| anyhow::anyhow!("aléa indisponible\u{a0}: {e}"))?;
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
        JavaVM, jni_sig, jni_str,
        objects::{JByteArray, JClassLoader, JObject, JValue},
        strings::JNIStr,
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
            let loader =
                env.call_method(&context, jni_str!("getClassLoader"), jni_sig!(() -> JClassLoader), &[])?.l()?;
            let loader = env.cast_local::<JClassLoader>(loader)?;
            let name = env.new_string("fr.gouv.social.alpaga.SessionCipher")?;
            let class = loader.load_class(env, name)?;
            let input = env.byte_array_from_slice(input)?;
            let output =
                env.call_static_method(&class, method, jni_sig!((byte[]) -> byte[]), &[JValue::from(&input)])?.l()?;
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

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::{StoredSession, missing_keyring, random_hex};

    /// Sans trousseau sous Linux (#540) : à part du trousseau verrouillé.
    #[test]
    fn trousseau_absent_ou_verrouille() {
        let absent = anyhow::Error::from(keyring::Error::PlatformFailure("DBus error: service not provided".into()));
        let locked = anyhow::Error::from(keyring::Error::NoStorageAccess("collection verrouillée".into()));
        // Sous Linux seulement : ailleurs, le trousseau du système est toujours là.
        assert_eq!(missing_keyring(&absent), cfg!(target_os = "linux"));
        assert!(!missing_keyring(&locked));
        assert!(!missing_keyring(&anyhow::anyhow!("accès refusé")));
    }

    /// Le code de la connexion (16 octets) et la phrase de passe de la base
    /// (32 octets) : deux chiffres hexadécimaux minuscules par octet (#56).
    #[test]
    fn random_hex_longueur_et_caracteres() {
        for bytes in [0, 1, 16, 32] {
            let hex = random_hex(bytes).unwrap();
            assert_eq!(hex.len(), bytes * 2, "{hex}");
            assert!(hex.chars().all(|c| c.is_ascii_hexdigit() && !c.is_ascii_uppercase()), "{hex}");
        }
    }

    #[test]
    fn random_hex_change_a_chaque_appel() {
        assert_ne!(random_hex(16).unwrap(), random_hex(16).unwrap());
    }

    /// Ce que le trousseau garde se relit après une mise à jour, et s'écrit
    /// toujours de la même façon : un changement de format, chez nous ou dans
    /// matrix-sdk, déconnecterait tout le monde à la mise à jour suivante
    /// (#316). Avec et sans jeton de renouvellement ; valeurs fictives.
    #[test]
    fn format_de_la_session_rangee() {
        let with_refresh = json!({
            "homeserver": "https://matrix.exemple.test",
            "session": {
                "user_id": "@agent:exemple.test",
                "device_id": "APPAREILFICTIF",
                "access_token": "jeton-fictif",
                "refresh_token": "renouvellement-fictif"
            },
            "passphrase": "phrase-fictive",
            "store_id": "base-fictive"
        });
        let mut without_refresh = with_refresh.clone();
        without_refresh["session"].as_object_mut().unwrap().remove("refresh_token");

        for (json, refresh_token) in [(with_refresh, Some("renouvellement-fictif")), (without_refresh, None)] {
            let stored: StoredSession = serde_json::from_value(json.clone()).unwrap();
            assert_eq!(stored.homeserver, "https://matrix.exemple.test");
            assert_eq!(stored.session.meta.user_id.as_str(), "@agent:exemple.test");
            assert_eq!(stored.session.meta.device_id.as_str(), "APPAREILFICTIF");
            assert_eq!(stored.session.tokens.access_token, "jeton-fictif");
            assert_eq!(stored.session.tokens.refresh_token.as_deref(), refresh_token);
            assert_eq!(stored.passphrase, "phrase-fictive");
            assert_eq!(stored.store_id, "base-fictive");
            assert_eq!(serde_json::to_value(&stored).unwrap(), json, "écrite autrement");
        }
    }
}
