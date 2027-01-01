//! Le contrat d'une intégration : ce qu'un onglet reçoit de la coque, et ce
//! qu'il lui doit.
//!
//! Une intégration est une page web posée dans un onglet de la fenêtre. Son code
//! est celui d'un autre éditeur, sauf si sa déclaration dit que c'est le nôtre
//! ([`Integration::own_code`]). Elle ne reçoit que ce que sa déclaration dit. Une
//! déclaration vide ([`Integration::new`]) n'a droit à rien : aucun fichier, aucune
//! permission, aucun réseau, aucun message vers le moteur, aucune donnée gardée.
//!
//! La coque dit trois choses à toute page, par un événement sur `window`, à son `load` puis à
//! chaque changement. La page écoute donc dès son premier script, sans rien attendre avant :
//!
//! - `alpaga-plein-ecran` : si elle a tout l'écran (`detail` : vrai ou faux) ;
//! - `alpaga-taille-du-texte` : la taille du texte du chat, que sa vue a déjà prise (`detail` :
//!   1 pour 100 %, 2 pour 200 %) ;
//! - `alpaga-devant` : si son onglet est devant (`detail` : vrai ou faux ; faux aussi quand elle
//!   se ferme). Rien de plus : ni quel autre onglet y est, ni rien du chat. Tant que rien n'est
//!   dit, elle se croit hors champ. Fenêtre réduite, l'onglet reste devant. Le navigateur peut le
//!   lui dire (`document.visibilityState`), mais WebView2 n'y est pas tenu.
//!
//! La page ne peut ni les demander, ni changer la taille. Le navigateur lui signale aussi la
//! taille à sa façon (`resize`), avant ou après l'événement : elle ne compte pas sur l'ordre.
//! Tant qu'elle n'a rien reçu, elle se tient à 100 %, hors du plein écran.
//!
//! Une page d'un autre éditeur sans droit au micro n'ouvre pas d'onglet : voir [`Permission`].

use std::{path::Path, time::Duration};

use super::source::{Configured, State};

/// Temps le plus long laissé à une intégration pour finir quand on la ferme.
pub const MAX_CLOSING: Duration = Duration::from_secs(2);

/// Le plus long message, en octets, que la coque lit d'une page. Le plus long de ceux qu'elle
/// attend aujourd'hui en fait 54 (`le_plafond_ordinaire_suffit_aux_messages_d_aujourd_hui`).
pub const ORDINARY_MESSAGE: usize = 1024;

/// Ce qu'une déclaration peut demander de plus ([`Integration::longest_message`]), sans jamais
/// dépasser 1 Mio.
pub const MAX_MESSAGE: usize = 1024 * 1024;

/// Schémas que d'autres parties de l'app ou du système tiennent déjà.
const RESERVED_SCHEMES: &[&str] = &[
    "http",
    "https",
    "ws",
    "wss",
    "file",
    "data",
    "blob",
    "about",
    "javascript",
    "tauri",
    "ipc",
    "asset",
    "alpaga-media",
];

/// Comment s'écrit l'adresse d'un onglet. WebView2 (Windows) ne sert pas un
/// schéma à nous : la page y a une adresse `https` à son nom, que la vue
/// intercepte sans rien demander au réseau.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Form {
    /// `alpaga-notes://localhost`
    Scheme,
    /// `https://alpaga-notes.localhost`
    Host,
}

impl Form {
    /// Celle de ce système. Jamais l'une ou l'autre : la seule qui passe.
    pub const HERE: Form = if cfg!(windows) { Form::Host } else { Form::Scheme };
}

/// Ce que la page peut demander au système. Rien d'autre n'existe encore. L'écran et la dictée,
/// en particulier, ne se déclarent pas : aucune page ne peut demander l'écran, ni, sur Mac, la
/// dictée. Sous Windows, une option de WebView2 la coupe ; voir la règle qui suit.
///
/// **Une page qui a le micro ne doit pas pouvoir le faire sortir par un service du système.** La
/// dictée du navigateur en est un : elle peut envoyer le son à un serveur, sans passer par la
/// politique de la page. Où en est cette règle :
///
/// - Mac : la dictée est coupée dans WebKit (`vue/webkit.rs`) ;
/// - Windows : elle est coupée par une option de WebView2 (`vue/webview2.rs`), dont l'effet a été
///   mesuré dans l'app. Une version à venir pourrait l'ignorer : avant d'y accorder le micro à une
///   page, il faut un second verrou, un script posé avant elle, qui retire les deux noms de la
///   dictée à la page et à ses cadres.
///
/// Ce qui n'est pas déclaré est toujours refusé par le filtre de la vue. Mais sur Mac, ce
/// filtre ne suffit pas. Pour le micro, le système pose sa question (« Alpaga souhaite accéder
/// au micro ») avant qu'il soit consulté, et répondre « Refuser » priverait aussi le chat de
/// ses messages vocaux. Pour l'écran, il n'est pas consulté du tout, et WebKit ouvrirait son
/// propre sélecteur.
///
/// Sur Mac, la page n'a donc pas de quoi demander ce qui lui est interdit :
///
/// - **l'écran et la dictée**, jamais ; **le micro et la caméra**, si elle n'a droit à aucun des
///   deux. Des réglages de WebKit les retirent, à la page et à tous ses cadres
///   (`vue/webkit.rs`). Ils sont privés : s'il en manque un, ou s'il ne prend pas, l'onglet ne
///   s'ouvre pas. Seul celui de la dictée peut manquer, sur un vieux macOS : WebKit la refuse
///   de toute façon, tant que l'app Mac n'a pas de texte d'explication pour elle ;
/// - **l'un des deux, si elle n'a droit qu'à l'autre** : `micro.js` le refuse dans la page.
///
/// **Il reste un détour dans ce dernier cas** : un cadre neuf, atteint par son rang
/// (`window[0]`) avant d'avoir rien chargé. Il dure si la politique de contenu bloque l'adresse
/// du cadre. Un essai le tient : `e2e/coque/micro.spec.ts`. Depuis que l'app Mac déclare la caméra
/// (`Info.plist`, pour les appels de groupe), ce détour peut faire poser par macOS la question de
/// la caméra ; le filtre de la vue la refuse ensuite à la page.
///
/// Vu dans une vraie app pour la fenêtre du chat, qui a elle aussi le micro sans la caméra
/// (`capture.rs`) : sur macOS 27, macOS pose sa question, puis la page reçoit un refus et la
/// caméra reste éteinte. Pas essayé pour un onglet qui n'aurait que le micro : aucun onglet
/// des appels n'est dans ce cas.
///
/// Que la page n'a plus de quoi demander l'écran ni la dictée est prouvé dans une vraie app, sur
/// macOS 26.7.3 (`docs/securite.md`). Sans ces réglages, la page qui demande l'écran y ferme tout
/// Alpaga : WebKit s'arrête en préparant la demande.
/// **Une page qui doit demander l'écran exige donc une réponse de l'app à cette demande**,
/// éprouvée dans une vraie app.
///
/// Une page d'un autre éditeur sans droit au micro n'ouvre toujours pas d'onglet
/// ([`Integration::own_code`]) : la fermeture ci-dessus tient à des réglages privés de WebKit.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Permission {
    Microphone,
    Camera,
}

/// Les serveurs que la page peut joindre. Sans serveur, elle n'a pas non plus WebRTC, que sa
/// politique de contenu ne ferme pas ; avec un, elle le garde, et il peut joindre d'autres adresses.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Network {
    /// Aucun : la page ne joint que ses propres fichiers.
    None,
    /// Des serveurs que le moteur lit lui-même avant d'ouvrir l'onglet, `max`
    /// au plus, en `https` et `wss` seulement. La page ne les choisit pas.
    #[cfg_attr(not(test), allow(dead_code))]
    ReadBeforeOpening { max: usize },
}

/// Ce que la page fait d'elle-même, et que sa politique de contenu doit laisser
/// passer. Tout est fermé par défaut.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Page {
    /// Du WebAssembly (`'wasm-unsafe-eval'`).
    pub wasm: bool,
    /// Des styles écrits dans la page (`'unsafe-inline'` pour les styles seulement).
    pub inline_styles: bool,
    /// Des contenus fabriqués dans la page : adresses `data:` et `blob:` pour
    /// ses images, ses sons, ses polices et ses fils de travail.
    pub local_data: bool,
}

/// Icône de l'onglet, nommée dans le jeu de l'app (`src/components/icons.tsx`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Icon {
    Message,
    #[cfg_attr(not(test), allow(dead_code))]
    Video,
    Grid,
}

impl Icon {
    /// Le nom donné à la barre.
    pub const fn name(self) -> &'static str {
        match self {
            Icon::Message => "message",
            Icon::Video => "video",
            Icon::Grid => "grille",
        }
    }
}

/// Une action de l'état vide de l'onglet.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Action {
    pub id: &'static str,
    pub label: &'static str,
}

/// Ce que fermer l'onglet entraîne quand l'intégration est occupée, dit avant
/// (« et arrêter », pour le nom du bouton) et après (« enregistrement arrêté »,
/// pour l'annonce).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Closing {
    pub gesture: &'static str,
    pub done: &'static str,
}

/// Le genre de messages de la coque elle-même, posé dans chaque page : la page
/// rend le focus à la barre. Aucune intégration ne peut le déclarer.
pub const SHELL_GENRE: &str = "coque";

/// L'action de l'état vide qui ouvre une intégration sans contexte
/// ([`Integration::opens_alone`]) : la même que son entrée de menu.
pub const OPEN_ACTION: &str = "ouvrir";

/// Le genre de messages par lequel une page demande à relire sa source ([`Source`]).
/// Il ne porte rien : la page ne choisit ni quoi, ni où. Aucune intégration ne le
/// déclare elle-même.
pub const REFRESH_GENRE: &str = "actualiser";

/// Les données d'un service, que le moteur lit pour la page (`source.rs`). La page
/// n'en connaît ni l'adresse ni le secret, et l'intégration ne voit pas le secret.
///
/// Retirer une intégration du registre laisse son secret et ses données sur les postes : la
/// version qui la retire doit d'abord les effacer. Réservée et plus nommée dans le fichier du
/// poste, elle n'a plus de case ni de bouton pour supprimer sa clé : se déconnecter l'efface.
#[derive(Clone, Copy, Debug)]
pub struct Source {
    /// Le nom du secret, pour son champ dans les réglages : « Clé d'accès au service ».
    pub secret: &'static str,
    /// La demande que décrit la configuration du poste, lue dans ce dossier. Sans
    /// configuration, rien n'est demandé et rien ne se montre. L'erreur dit où elle
    /// est mauvaise, jamais ce qu'elle porte.
    pub query: fn(&Path) -> Configured,
    /// Ce que la page reçoit, à l'ouverture puis à chaque lecture.
    pub shown: fn(&Path, &State) -> serde_json::Value,
    /// Le fichier écrit par le moteur où elle le lit en se chargeant. Chaque lecture le
    /// refait : une page rechargée retrouve ce qu'elle a reçu en dernier.
    pub file: &'static str,
}

/// Un fichier de la page, embarqué dans le binaire de l'app.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Embedded {
    pub path: &'static str,
    pub body: &'static [u8],
}

/// La case de l'intégration dans les réglages.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Setting {
    pub title: &'static str,
    pub description: &'static str,
}

/// Ce que l'onglet montre quand il n'a rien à montrer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Empty {
    pub phrase: &'static str,
    pub actions: &'static [Action],
}

#[derive(Clone, Copy, Debug)]
pub struct Integration {
    /// Clé de l'intégration : « notes ».
    pub key: &'static str,
    /// Nous écrivons le code de sa page. Faux par défaut : c'est celui d'un autre éditeur, et
    /// sans droit au micro elle n'ouvre alors pas d'onglet, quel que soit le système. Une page
    /// qui charge du code d'un tiers n'est pas à nous. La raison : [`Permission`].
    pub own_code: bool,

    // ---------------------------------------------------- ce qu'elle reçoit
    /// Son schéma propre, d'où vient son origine ([`Form`]), servie à sa seule vue.
    pub scheme: &'static str,
    /// Le dossier servi, dans les ressources de l'app. Sans dossier, rien n'est
    /// lu sur le disque.
    pub folder: Option<&'static str>,
    /// Les fichiers embarqués dans le binaire : pour une page de l'app, qui n'a
    /// alors ni dossier ni ressource à déclarer au paquet.
    pub embedded: &'static [Embedded],
    /// Les fichiers que le moteur écrit lui-même, par leur chemin.
    pub generated: &'static [&'static str],
    pub page: Page,
    pub permissions: &'static [Permission],
    pub network: Network,
    /// Les données que le moteur lit pour elle, auprès d'un service.
    pub source: Option<Source>,
    /// Les genres de messages que la page peut envoyer à la coque.
    pub messages: &'static [&'static str],
    /// Le plus long message accepté d'elle, en octets, tous genres confondus : le genre ne se
    /// lit qu'après. Entre [`ORDINARY_MESSAGE`], la valeur par défaut, et [`MAX_MESSAGE`].
    pub longest_message: usize,
    /// Elle peut demander tout l'écran : la barre d'onglets se retire, le temps
    /// que son onglet reste devant. La coque décide, et en sort d'elle-même. Mais elle ne
    /// vérifie aucun geste : le message de la page suffit. Accepté pour une page écrite par
    /// nous et livrée dans l'app ; à vérifier par le code avant toute page d'un autre éditeur.
    pub fullscreen: bool,
    /// Elle ne se sert du micro que pour écouter des ordres : la coque ne l'ouvre que sur
    /// demande, quand son onglet est devant, et le coupe dès qu'il n'y est plus.
    pub listens: bool,
    /// Son profil de données, à part de celui du chat. Sans profil, rien n'est
    /// gardé d'une ouverture à l'autre.
    pub profile: Option<[u8; 16]>,

    // ------------------------------------------------------- ce qu'elle doit
    /// Titre de l'onglet : un texte du moteur, jamais de la page.
    pub title: &'static str,
    pub icon: Icon,
    /// Sa case dans les réglages. Toute intégration en a une : c'est là qu'elle
    /// s'allume.
    pub setting: Setting,
    /// Sa case n'apparaît que si le fichier de configuration du poste nomme sa
    /// clé : elle ne s'adresse pas à tout le monde.
    pub reserved: bool,
    /// Elle s'ouvre seule, sans rien d'autre que la coque : une entrée au menu,
    /// et son onglet, vide, dès que sa case est cochée. Son état vide porte
    /// alors l'action [`OPEN_ACTION`].
    pub opens_alone: bool,
    /// L'onglet peut rester dans la barre sans page ouverte.
    pub pinnable: bool,
    /// Un seul onglet de cette intégration à la fois.
    pub single: bool,
    pub empty: Empty,
    /// Ce que fermer entraîne quand elle est occupée ; rien, si fermer ne fait
    /// que fermer.
    pub busy_closing: Option<Closing>,
    /// Temps qu'elle demande pour finir quand on la ferme, [`MAX_CLOSING`] au
    /// plus. Passé ce délai, sa vue est détruite.
    pub closing: Duration,
}

impl Integration {
    /// Une déclaration vide : elle n'a droit à rien, et doit encore tout.
    pub const fn new(key: &'static str, scheme: &'static str) -> Self {
        Self {
            key,
            own_code: false,
            scheme,
            folder: None,
            embedded: &[],
            generated: &[],
            page: Page { wasm: false, inline_styles: false, local_data: false },
            permissions: &[],
            network: Network::None,
            source: None,
            messages: &[],
            longest_message: ORDINARY_MESSAGE,
            fullscreen: false,
            listens: false,
            profile: None,
            title: "",
            icon: Icon::Message,
            setting: Setting { title: "", description: "" },
            reserved: false,
            opens_alone: false,
            pinnable: false,
            single: true,
            empty: Empty { phrase: "", actions: &[] },
            busy_closing: None,
            closing: MAX_CLOSING,
        }
    }

    /// L'origine de sa page.
    pub fn origin(&self) -> String {
        self.origin_in(Form::HERE)
    }

    pub fn origin_in(&self, form: Form) -> String {
        match form {
            Form::Scheme => format!("{}://localhost", self.scheme),
            Form::Host => format!("https://{}.localhost", self.scheme),
        }
    }

    pub fn allows(&self, permission: Permission) -> bool {
        self.permissions.contains(&permission)
    }

    /// Ce qui manque à la déclaration, ou ce qui y est mal formé. Une
    /// déclaration qui a des manques n'ouvre pas d'onglet.
    pub fn faults(&self) -> Vec<String> {
        let mut faults = Vec::new();
        let mut check = |ok: bool, fault: &str| {
            if !ok {
                faults.push(fault.to_owned());
            }
        };
        let word = |text: &str| {
            !text.is_empty()
                && text.len() <= 32
                && text.starts_with(|c: char| c.is_ascii_lowercase())
                && text.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
        };
        let path = |text: &str| {
            !text.is_empty()
                && text.split('/').all(|part| {
                    !part.is_empty()
                        && part != "."
                        && part != ".."
                        && part.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'))
                })
        };
        check(word(self.key), "clé absente ou mal formée");
        check(word(self.scheme), "schéma absent ou mal formé");
        check(self.scheme.starts_with("alpaga-"), "le schéma ne commence pas par «\u{a0}alpaga-\u{a0}»");
        check(!RESERVED_SCHEMES.contains(&self.scheme), "schéma déjà tenu par l'app ou le système");
        check(self.folder.is_none_or(path), "dossier servi mal formé");
        check(self.embedded.iter().all(|file| path(file.path)), "fichier embarqué mal nommé");
        check(self.generated.iter().all(|file| path(file)), "fichier écrit par le moteur mal nommé");
        check(self.messages.iter().all(|genre| word(genre)), "genre de message mal formé");
        check(!self.messages.contains(&SHELL_GENRE), "genre de message réservé à la coque");
        check(!self.messages.contains(&REFRESH_GENRE), "genre de message réservé à la source");
        check(
            (ORDINARY_MESSAGE..=MAX_MESSAGE).contains(&self.longest_message),
            "plafond des messages hors des bornes de la coque",
        );
        check(self.source.is_none_or(|source| !source.secret.trim().is_empty()), "source sans nom pour son secret");
        check(
            self.source.is_none_or(|source| self.generated.contains(&source.file)),
            "source sans le fichier où la page la lit",
        );
        // Ce que le moteur lit pour elle ne doit pas pouvoir repartir d'elle.
        check(self.source.is_none() || self.network == Network::None, "source lue pour une page qui a son réseau");
        check(self.own_code || self.allows(Permission::Microphone), "code d'un autre éditeur, sans droit au micro");
        check(!self.listens || self.allows(Permission::Microphone), "écoute sans la permission du micro");
        check(self.single, "plusieurs exemplaires\u{a0}: pas encore");
        check(
            self.busy_closing
                .is_none_or(|closing| !closing.gesture.trim().is_empty() && !closing.done.trim().is_empty()),
            "fermeture dite à moitié",
        );
        check(!matches!(self.network, Network::ReadBeforeOpening { max: 0 }), "réseau demandé sans serveur");
        check(!self.title.trim().is_empty(), "titre absent");
        check(!self.empty.phrase.trim().is_empty(), "état vide sans phrase");
        check(!self.setting.title.trim().is_empty(), "case des réglages sans titre");
        check(
            !self.opens_alone || self.empty.actions.iter().any(|action| action.id == OPEN_ACTION),
            "s'ouvre seule, sans action pour l'ouvrir",
        );
        check(
            self.empty.actions.iter().all(|action| word(action.id) && !action.label.trim().is_empty()),
            "action de l'état vide sans identifiant ou sans libellé",
        );
        check(!self.closing.is_zero() && self.closing <= MAX_CLOSING, "fermeture non bornée à 2 s");
        faults
    }
}
