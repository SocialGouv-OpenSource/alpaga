// Moteur de démonstration : mêmes écrans, données fictives, aucun réseau.

import type {
  Account,
  Attachment,
  Backend,
  BackendEvents,
  BrowseItem,
  Channel,
  DigestConfig,
  DigestConfigSent,
  DigestModel,
  DigestEntry,
  DigestExclusion,
  DigestItem,
  DigestSource,
  DigestState,
  DoNotDisturb,
  DirectDraft,
  Draft,
  Engine,
  ErrorReports,
  MediaVerdict,
  Member,
  MemberRole,
  Members,
  Message,
  MessageVersion,
  NewChannel,
  NotificationPrefs,
  ParticipatedThread,
  ThreadFollow,
  Person,
  PinsUpdate,
  Placement,
  ReactionSender,
  Reminder,
  Scheduled,
  RoomSettings,
  SavedMessage,
  Section,
  SendOutcome,
  SessionState,
  SharedLocation,
  Team,
  TeamInvite,
  ThreadInfo,
  UpdateProgress,
} from "./types";
import { fold, hasInvisible, hasVisibleText, quotePreview } from "./format";
import { isTauri } from "./links";
import { SAS_EMOJIS } from "./sas";
import { PREVIEWABLE } from "./uploads";

const ME = "@vous:demo";

const PEOPLE: Record<string, string> = {
  jm: "Julie Moreau",
  kb: "Karim Benali",
  sm: "Sophie Martin",
  tg: "Thomas Girard",
  ml: "Marie Lefèvre",
  lp: "Luc Petit",
  nh: "Nadia Haddad",
  me: "Vous",
};

/** Quelques personnes ont une photo ; les autres gardent leurs initiales. */
const WITH_PHOTO = new Set(["jm", "kb", "nh"]);
const avatarOf = (who: string) => (WITH_PHOTO.has(who) ? `mxc://demo/${who}` : null);
const avatarOfUser = (userId: string | null | undefined) => avatarOf(userId?.match(/^@([^:]+):demo$/)?.[1] ?? "");

/** Image fictive d’un avatar de démonstration : portrait stylisé ou motif. */
function demoAvatar(key: string): string {
  const colors: Record<string, [string, string]> = {
    jm: ["#f6d365", "#fda085"],
    kb: ["#84fab0", "#8fd3f4"],
    nh: ["#a18cd1", "#fbc2eb"],
    atlas: ["#4facfe", "#00c6fb"],
    cafe: ["#c79081", "#dfa579"],
  };
  const [from, to] = colors[key] ?? ["#cfd9df", "#e2ebf0"];
  const shape =
    key in PEOPLE
      ? '<circle cx="48" cy="38" r="17" fill="#fff" fill-opacity=".9"/><path d="M14 96c2-22 16-34 34-34s32 12 34 34z" fill="#fff" fill-opacity=".9"/>'
      : '<path d="M48 20l28 50H20z" fill="#fff" fill-opacity=".85"/>';
  const svg = `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 96 96"><defs><linearGradient id="g" x1="0" y1="0" x2="1" y2="1"><stop offset="0" stop-color="${from}"/><stop offset="1" stop-color="${to}"/></linearGradient></defs><rect width="96" height="96" fill="url(#g)"/>${shape}</svg>`;
  return `data:image/svg+xml;charset=utf-8,${encodeURIComponent(svg)}`;
}

/** Annuaire fictif pour la recherche de personnes. */
const DIRECTORY: Person[] = [
  ...Object.entries(PEOPLE)
    .filter(([id]) => id !== "me")
    .map(([id, name]) => ({ userId: `@${id}:demo`, name, avatar: avatarOf(id), email: null, external: false })),
  { userId: "@camille.roux:demo", name: "Camille Roux", avatar: null, email: null, external: false },
  { userId: "@antoine.bernard:demo", name: "Antoine Bernard", avatar: null, email: null, external: false },
  { userId: "@elodie.fontaine:demo", name: "Élodie Fontaine", avatar: null, email: null, external: false },
  { userId: "@paul.durand:externe.demo", name: "Paul Durand (prestataire)", avatar: null, email: null, external: true },
  // Externe que personne ne connaît : dans aucun canal.
  { userId: "@nora.lemoine:externe.demo", name: "Nora Lemoine (partenaire)", avatar: null, email: null, external: true },
];

/** Membre fictif ; les droits sur lui se calculent à la lecture. */
type Seat = Omit<Member, "canChangeRole" | "canRemove">;

/** Membres fictifs, créés à la première lecture de chaque canal ou équipe. */
const roster: Record<string, Seat[]> = {};

function seatsOf(
  id: string,
  count: number,
  myRole: MemberRole,
  withExternal: boolean,
  peer: string | null = null,
): Seat[] {
  if (!roster[id]) {
    // Message direct : le correspondant d’abord (la liste des membres et les mentions le montrent).
    const first = peer?.match(/^@([^:]+):demo$/)?.[1];
    const others = [first ?? "", ...Object.keys(PEOPLE)]
      .filter((p, i, all) => p && p !== "me" && p in PEOPLE && all.indexOf(p) === i)
      .slice(0, Math.max(1, Math.min(6, count - 1)));
    roster[id] = [
      { userId: ME, name: "Vous", avatar: null, role: myRole, invited: false, external: false },
      ...others.map((p, i) => ({
        userId: `@${p}:demo`,
        name: PEOPLE[p],
        avatar: avatarOf(p),
        role: (i === 0 ? "moderator" : "member") as MemberRole,
        invited: false,
        external: false,
      })),
      ...(withExternal
        ? [
            {
              userId: "@paul.durand:externe.demo",
              name: "Paul Durand (prestataire)",
              avatar: null,
              role: "member" as MemberRole,
              invited: false,
              external: true,
            },
          ]
        : []),
    ];
  }
  return roster[id];
}

const RANK: Record<MemberRole, number> = { admin: 2, moderator: 1, member: 0 };

const teamTopics: Record<string, string> = {
  "!dn:demo": "Espace de la direction du numérique",
  "!atlas:demo": "Refonte du portail des démarches",
};

const pause = (ms: number) => new Promise((resolve) => setTimeout(resolve, ms));

/**
 * `?arrivees` dans l'adresse (essais, maquettes) : un collègue écrit dans la conversation
 * ouverte toutes les 4 secondes, comme une discussion qui avance pendant qu'on lit (#358).
 */
const ARRIVALS = typeof location !== "undefined" && new URLSearchParams(location.search).has("arrivees");
const ARRIVAL_EVERY = 4000;

/**
 * `?lectures` dans l'adresse (essais, maquettes) : peu après chaque message qu'on envoie dans un
 * canal, tous ceux qui s'étaient arrêtés plus haut le lisent (#1683).
 */
const READING_ON = typeof location !== "undefined" && new URLSearchParams(location.search).has("lectures");
const READ_AFTER = 800;

/**
 * `?refus-notifications` dans l'adresse (essais, maquettes) : Tchap refuse le réglage des
 * notifications d'un canal, pour voir l'erreur de la fenêtre « Notifications de … » (#500).
 */
const NOTIFY_REFUSED =
  typeof location !== "undefined" && new URLSearchParams(location.search).has("refus-notifications");

/**
 * `?refus-signalement` dans l'adresse (essais, maquettes) : Tchap refuse le premier
 * signalement, pour voir l'erreur de la fenêtre « Signaler le message » ; le suivant passe (#891).
 */
const REPORT_REFUSED =
  typeof location !== "undefined" && new URLSearchParams(location.search).has("refus-signalement");

/**
 * `?refus-fils` dans l'adresse (essais, maquettes) : Tchap refuse les fils de deux canaux de
 * « Communauté dev », pour voir la phrase de « Fils de discussion » (#1644).
 */
const THREADS_REFUSED =
  typeof location !== "undefined" && new URLSearchParams(location.search).has("refus-fils") ? ["dev-gen", "dev-front"] : [];

/**
 * `?refus-ouverture-session` dans l'adresse (essais, maquettes) : le système refuse de déclarer
 * Alpaga à l'ouverture de session, pour voir l'erreur sous la case d'« Apparence » (#895).
 */
/**
 * `?refus-historique` dans l'adresse (essais, maquettes) : Tchap ne rend pas les versions d'un
 * message, pour voir l'erreur de la fenêtre « Historique des modifications » (#965).
 */
const VERSIONS_REFUSED =
  typeof location !== "undefined" && new URLSearchParams(location.search).has("refus-historique");

const AUTOSTART_REFUSED =
  typeof location !== "undefined" && new URLSearchParams(location.search).has("refus-ouverture-session");

/**
 * `?son-disparu` dans l'adresse (essais) : le fichier d'un son choisi disparaît de l'ordinateur
 * après sa première lecture. Comme le moteur, la démo l'oublie à la lecture suivante et à la
 * réouverture des réglages, et revient au son d'Alpaga (#1027).
 */
const SOUND_GONE = typeof location !== "undefined" && new URLSearchParams(location.search).has("son-disparu");

/**
 * `?marque-non-lu` dans l'adresse (essais, maquettes) : la conversation avec Karim Benali est
 * marquée non lue à la main, sans message à lire, pour voir son point (#491).
 */
const MARKED_UNREAD = typeof location !== "undefined" && new URLSearchParams(location.search).has("marque-non-lu");

/**
 * `?reponse-fil` dans l'adresse (essais, maquettes) : #café a une nouvelle réponse dans un fil où
 * l'on n'a pas participé, pour voir son point (#1740).
 */
const THREAD_REPLY = typeof location !== "undefined" && new URLSearchParams(location.search).has("reponse-fil");

/**
 * `?envoi-lent` dans l'adresse (essais, maquettes) : un message met deux secondes à entrer dans
 * la conversation, comme derrière un autre qui attend son aperçu (#1631). `?refus-envoi` : après
 * ces deux secondes, il est refusé. Avec `=signal`, pour un essai qui ne dépende pas de la
 * vitesse de la machine : le plus ancien message attend l'événement `demo-envoi` de la page.
 */
const SENDING = typeof location !== "undefined" ? new URLSearchParams(location.search) : new URLSearchParams();
const SLOW_SENDING = SENDING.get("envoi-lent") ?? SENDING.get("refus-envoi");
const REFUSED_SENDING = SENDING.has("refus-envoi");
const heldSends: (() => void)[] = [];
if (SLOW_SENDING === "signal") window.addEventListener("demo-envoi", () => heldSends.shift()?.());
const slowSending = () =>
  new Promise<void>((done) => {
    if (SLOW_SENDING === "signal") heldSends.push(done);
    else setTimeout(done, 2000);
  });

/**
 * `?epingles-retardes` dans l'adresse (essais) : comme quand le moteur tarde à lire les épinglés
 * d'un canal (#1382), la démo envoie d'abord une liste vide, à la lecture inachevée, puis, à
 * l'événement « epingles », la salle du canal sans le dernier épinglé, lecture encore inachevée,
 * et toute la liste, finie, à l'événement « epingles-complets ». Sans ces événements, rien
 * n'arrive : c'est la lecture refusée.
 */
const PINS_HELD = typeof location !== "undefined" && new URLSearchParams(location.search).has("epingles-retardes");

/**
 * `?epingler` dans l'adresse (essais) : vous pouvez épingler partout, conversations privées
 * comprises, comme dans Tchap pour qui a ouvert la conversation (#1959).
 */
const PINS_ALLOWED = typeof location !== "undefined" && new URLSearchParams(location.search).has("epingler");

/**
 * `?appel-qui-passe` dans l'adresse (essais, maquettes) : un appel de groupe commence dans
 * #général une minute après l'ouverture, avec une personne ; une deuxième entre à la deuxième
 * minute ; il finit à la troisième (#1160).
 */
const PASSING_CALL = typeof location !== "undefined" && new URLSearchParams(location.search).has("appel-qui-passe");

/**
 * `?session-a-verifier` dans l'adresse (essais, maquettes) : la démo s'ouvre sur « Vérifiez
 * cette session », comme après une connexion sur un nouvel appareil (#890). Une clé de
 * récupération qui commence par « Es » est acceptée, toute autre est refusée, avec le
 * message du moteur. Le canal « général » finit par un message chiffré illisible.
 */
const UNVERIFIED =
  typeof location !== "undefined" && new URLSearchParams(location.search).has("session-a-verifier");

/**
 * `?mise-a-jour` dans l'adresse (essais, maquettes) : la démo propose Alpaga 9.9.0, pour voir le
 * bandeau et « À propos » (#913). La première installation s'arrête à 50 % sur une erreur ;
 * « Réessayer » va jusqu'à 100 %, puis attend, comme l'app qui redémarre. Avec
 * `?mise-a-jour=macos`, elle demande un macOS plus récent que celui du Mac (#1431).
 */
const UPDATE_OFFERED = typeof location !== "undefined" && new URLSearchParams(location.search).has("mise-a-jour");
const UPDATE_BLOCKED =
  typeof location !== "undefined" && new URLSearchParams(location.search).get("mise-a-jour") === "macos";
/**
 * `?paquet-deb` dans l'adresse (essais, maquettes) : la démo se dit installée par le paquet
 * `.deb`, qui ne se met pas à jour seul, pour voir ce qu'en dit « À propos » (#918).
 */
const UPDATE_MANUAL = typeof location !== "undefined" && new URLSearchParams(location.search).has("paquet-deb");
const DEMO_UPDATE = "9.9.0";
/**
 * `?rapports` dans l'adresse (essais, maquettes) : la démo se dit construite avec une adresse de
 * serveur, pour voir l'information et la fenêtre des rapports d'erreur (#1695). Rien ne part sans
 * accord ; avec `?rapports=actifs`, ils partent sauf refus, et un rapport est déjà parti ; avec
 * `?rapports=disque-plein`, aucun choix ne s'enregistre.
 */
function demoReports(): ErrorReports {
  const asked = typeof location === "undefined" ? null : new URLSearchParams(location.search).get("rapports");
  const on = asked === "actifs";
  return { available: asked !== null, choice: null, on, last: on ? DEMO_REPORT : null };
}
/** De la forme que le moteur envoie (`rapports/envoi.rs`). Inventé. */
const DEMO_EVENT = JSON.stringify({
  event_id: "0123456789abcdef0123456789abcdef",
  timestamp: 1798794000,
  platform: "other",
  level: "fatal",
  release: "alpaga@9.9.0",
  contexts: { os: { name: "macos", version: "26.2.0" }, device: { arch: "arm64" } },
  exception: {
    values: [{ type: "panic", stacktrace: { frames: [{ filename: "src-tauri/src/matrix.rs", lineno: 120, colno: 9 }] } }],
  },
  fingerprint: ["panic", "src-tauri/src/matrix.rs", "120"],
});
const DEMO_REPORT = `{"event_id":"0123456789abcdef0123456789abcdef"}
{"length":${DEMO_EVENT.length},"type":"event"}
${DEMO_EVENT}
`;
/** Ses notes (#1340), de la forme que `assembler-latest-json.sh` écrit. Inventées. */
const DEMO_NOTES = `## 9.9.0 — 12 janvier 2027

- **Canaux.** Vous rangez vos canaux en les glissant d’une section à l’autre.
- **Recherche.** La recherche trouve aussi le nom des fichiers joints.

## 9.8.1 — 8 janvier 2027 (non publiée)

- Ses nouveautés sont dans la 9.9.0.

## 9.8.0 — 5 janvier 2027

Cette version améliore aussi la stabilité : installez-la dès que possible.

- **Messages.** Un message programmé peut être modifié avant son envoi.
- **Notifications.** Vous choisissez un son différent pour les mentions.
- **Clavier.** « Échap » ferme le fil ouvert. La liste des raccourcis est sur le [site d’Alpaga](https://socialgouv-opensource.github.io/alpaga-website/).

## 9.7.0 — 20 décembre 2026

- **Images.** Une image reçue s’agrandit à la molette.
- **Équipes.** L’ordre de vos équipes est gardé d’un lancement à l’autre.

## 0.1.0 — 13 décembre 2026

- Déjà installée : ces lignes ne se montrent pas.
`;
/**
 * `?secours` dans l'adresse (essais, maquettes) : la démo s'ouvre sur l'écran de secours, comme
 * après plusieurs fermetures de suite. « Ouvrir quand même » mène aux canaux.
 */
const RESCUE = typeof location !== "undefined" && new URLSearchParams(location.search).has("secours");

/**
 * `?synthese` dans l'adresse (essais, maquettes) : la Synthèse est activée (#1022), avec trois
 * synthèses dont la dernière n'est pas lue ; « Actualiser » en écrit une quatrième.
 * `?synthese-vide` : activée, sans synthèse, la dernière vérification n'ayant rien trouvé.
 * `?synthese-erreur` : la dernière exécution a échoué, et « Actualiser » échoue encore.
 * `?synthese-hostile` : ce qu'un modèle trompé ou un moteur fautif pourrait rendre (balises,
 * liens, sens d'écriture forcé, titres invisibles ou sans espace, importance inconnue, canal
 * quitté, extrait et erreur démesurés), pour vérifier que l'écran n'en fait que du texte.
 * Sans l'un d'eux, la Synthèse n'est pas activée : la démo ne la montre pas.
 */
const DIGEST: "full" | "empty" | "failing" | "hostile" | null = (() => {
  if (typeof location === "undefined") return null;
  const params = new URLSearchParams(location.search);
  if (params.has("synthese-hostile")) return "hostile";
  if (params.has("synthese-erreur")) return "failing";
  if (params.has("synthese-vide")) return "empty";
  return params.has("synthese") ? "full" : null;
})();
/**
 * `?synthese-assistant` dans l'adresse (essais, maquettes) : la Synthèse est proposée mais pas
 * activée (#1023), et son moteur n'est pas téléchargé. « Synthèse… », dans le menu du compte,
 * ouvre l'assistant ; la clé confirmée, le DeepSeek le plus récent du service est retenu (#1670) ;
 * « Essayer » écrit une synthèse d'essai sur de vrais messages de la démo, « Activer » fait
 * apparaître la ligne « Synthèse ».
 * `?synthese-sans-moteur` : la même, sur un système qui n'a pas de moteur de synthèse.
 * Les refus s'ajoutent à `?synthese-assistant` ou à `?synthese` :
 * `?refus-synthese-service` (le service refuse la clé, à « Vérifier » comme à « Essayer »),
 * `?refus-synthese-moteur` (le premier téléchargement s'arrête à 50 %, le suivant aboutit),
 * `?refus-synthese-reglages` (le moteur refuse d'enregistrer les réglages et de désactiver) et
 * `?refus-synthese-cle` (la première fenêtre de confirmation est refusée, les suivantes confirmées) et
 * `?refus-synthese-canal` (le premier « Ajouter » d'un canal rejoint depuis est refusé, comme un
 * canal dont la règle d'accès n'est pas encore connue).
 * `?synthese-sans-deepseek` : le service n'a pas de DeepSeek, et le modèle reste à choisir.
 * `?synthese-a-confirmer`, avec `?synthese` : « Tous » est rangé, et des canaux rejoints depuis
 * attendent d'être ajoutés ou écartés.
 * La fenêtre de confirmation de l'adresse, où le vrai moteur fait saisir la clé, est simulée :
 * l'adresse attend (`pendingAddress`), puis la décision arrive seule, `DEMO_KEY_WINDOW` ms plus tard.
 * `?synthese-moteur-absent`, avec `?synthese` : la Synthèse est activée, mais son moteur est à
 * télécharger de nouveau, comme après une montée de version.
 * `?synthese-illisible` : le moteur ne peut pas lire ce qu'il garde de la Synthèse, comme après
 * une valeur abîmée : « Désactiver et effacer » l'en sort, ou un second « Réessayer ».
 */
const DIGEST_FLAGS = (() => {
  const params = typeof location === "undefined" ? new URLSearchParams() : new URLSearchParams(location.search);
  return {
    noEngine: params.has("synthese-sans-moteur"),
    setup: params.has("synthese-assistant") || params.has("synthese-sans-moteur") || params.has("synthese-illisible"),
    serviceRefused: params.has("refus-synthese-service"),
    downloadRefused: params.has("refus-synthese-moteur"),
    configRefused: params.has("refus-synthese-reglages"),
    unreadable: params.has("synthese-illisible"),
    engineAbsent: params.has("synthese-moteur-absent"),
    keyRefused: params.has("refus-synthese-cle"),
    roomRefused: params.has("refus-synthese-canal"),
    toConfirm: params.has("synthese-a-confirmer"),
    noDeepseek: params.has("synthese-sans-deepseek"),
  };
})();
/** Le temps que la fenêtre de confirmation simulée met à décider, en ms. */
const DEMO_KEY_WINDOW = 600;
/** Les phrases du moteur (`run.rs`, `digest.rs`) que la page reconnaît. */
const DEMO_NO_CONFIRMED_KEY =
  "Aucune clé n'est confirmée pour cette adresse\u00a0: confirmez l'adresse et saisissez la clé dans la fenêtre de confirmation.";
const DEMO_STOPPED = "La synthèse a été arrêtée.";
const DEMO_NO_MODEL = "Aucun modèle n'est choisi\u00a0: choisissez-en un dans les réglages de la Synthèse.";
/** Les modèles du service de la démo ; il ne dit rien de la plupart, comme beaucoup de services. */
const DEMO_MODELS: DigestModel[] = [
  { id: "modele-de-demonstration", tools: null },
  { id: "modele-rapide", tools: null },
  { id: "modele-approfondi", tools: true },
  { id: "modele-ancien", tools: false },
];
/** Ses DeepSeek, du plus ancien au plus récent, qu'il liste après les autres. */
const DEMO_DEEPSEEK: DigestModel[] = [
  { id: "deepseek-v3.2", tools: true },
  { id: "deepseek-v4-pro", tools: true },
];
/** Le modèle que le moteur conseille à la place de `current` (vide : aucun choisi), comme `suggested`. */
function demoSuggested(current: string): string | null {
  const latest = DEMO_DEEPSEEK[DEMO_DEEPSEEK.length - 1].id;
  const older = DEMO_DEEPSEEK.some((model) => model.id === current) && current !== latest;
  return !DIGEST_FLAGS.noDeepseek && (current === "" || older) ? latest : null;
}
/** Taille annoncée du moteur de synthèse de la démo, en octets. */
const DEMO_ENGINE_SIZE = 96_000_000;
/** L'échec noté à l'ouverture, puis celui d'« Actualiser » : deux textes, pour voir le second remplacer le premier. */
const DIGEST_FAILURE = "le service de synthèse ne répond pas.";
const DIGEST_REFUSAL = "le service de synthèse a refusé la demande.";
/** Textes de `?synthese-hostile` : s'ils étaient lus comme du HTML ou du Markdown, le titre de la page changerait. */
const HOSTILE_TITLE = "\u202eTitre <b>piégé</b>";
/** Nom noté avec une source dont le canal a été quitté : il inverserait le reste de sa ligne. */
const HOSTILE_ROOM = "\u202eancien-projet <b>piégé</b>";
const HOSTILE_TEXT = `<img src=x onerror="document.title='piege'"> https://exemple.invalid/piege [clic](javascript:document.title='piege') **gras** <a href="https://exemple.invalid">lien</a>`;

const TEAMS: Team[] = [
  { id: "!dn:demo", name: "Direction du numérique", avatar: null, memberCount: 186, canAddChannels: true },
  { id: "!atlas:demo", name: "Projet Atlas", avatar: "mxc://demo/atlas", memberCount: 34, canAddChannels: true },
  { id: "!dev:demo", name: "Communauté dev", avatar: null, memberCount: 152, canAddChannels: false },
];

type Seed = Partial<Channel> & Pick<Channel, "id" | "name" | "kind">;

function channel(seed: Seed): Channel {
  return {
    teamIds: [],
    peer: null,
    external: false,
    encrypted: true,
    topic: "",
    memberCount: 2,
    unread: false,
    mentions: 0,
    unreadThreads: [],
    favourite: false,
    lowPriority: false,
    notify: null,
    invited: false,
    order: 0,
    section: null,
    aliases: [],
    ...seed,
    avatar: seed.avatar ?? avatarOfUser(seed.peer),
  };
}

const DN = ["!dn:demo"];

/** Section personnelle de la démo, au format d’Element. */
const MIGRATION = "element.io.section.demo-migration";

function demoSections(): Section[] {
  return [{ id: MIGRATION, name: "Migration Mattermost", spaceId: "!dn:demo" }];
}
const ATLAS = ["!atlas:demo"];
const DEV = ["!dev:demo"];

/** Branche jetable (#1489) : `?charge`, un compte chargé, pour mesurer la mémoire de la page. */
export const CHARGE = typeof location !== "undefined" && new URLSearchParams(location.search).has("charge");
/** Ce que la page reçoit d’une image du canal : `apercu`, `capture` ou `entiere`. */
const TAILLE = (typeof location !== "undefined" && new URLSearchParams(location.search).get("images")) || "apercu";
const CHARGE_CANAUX = 130;
const PHRASE =
  "Le compte rendu de la réunion est prêt : relisez-le avant jeudi, puis dites-moi si le calendrier de la bascule convient à votre équipe. ";

function chargeMessages(room: string, count: number, images = false): Message[] {
  const people = Object.keys(PEOPLE);
  return Array.from({ length: count }, (_, i) => {
    const id = `${room}-${i}`;
    const base = {
      ...message(id, people[(i * 7) % people.length], "08:00", `${i}. ${PHRASE.repeat(1 + (i % 4))}`, i % 9 ? [] : [["👍", 3], ["🎉", 2]]),
      ts: todayAt("08:00") - (count - i) * 240_000,
      sender: `@personne${(i * 7) % 60}:demo`,
      senderName: `Personne Fictive ${(i * 7) % 60}`,
      senderAvatar: `mxc://charge/${(i * 7) % 60}`,
    } as Message;
    if (!images) return base;
    return { ...base, kind: "image", attachment: { name: `photo-${i}.jpg`, size: 3_000_000, mimetype: "image/jpeg", width: 4032, height: 3024 } } as Message;
  });
}

function chargeChannels(): Channel[] {
  return Array.from({ length: CHARGE_CANAUX }, (_, i) =>
    channel({ id: `c${i}`, teamIds: DN, name: `canal-${String(i).padStart(3, "0")}`, kind: "team", topic: "Canal fictif", memberCount: 40 }),
  ).concat(
    channel({ id: "long", teamIds: DN, name: "historique-long", kind: "team", topic: "Mille messages", memberCount: 40 }),
    channel({ id: "photos", teamIds: DN, name: "photos", kind: "team", topic: "Quarante photos", memberCount: 40 }),
  );
}

function joinedChannels(): Channel[] {
  return [
    ...(CHARGE ? chargeChannels() : []),
    channel({ id: "produit", teamIds: DN, name: "équipe-produit", kind: "invite", favourite: true, unread: true, mentions: 2, unreadThreads: ["$p1"], topic: "Roadmap, démos et arbitrages produit", memberCount: 9 }),
    channel({ id: "migration", teamIds: DN, name: "migration-tchap", kind: "team", section: MIGRATION, topic: "Bascule Mattermost → Tchap : planning, questions, entraide", memberCount: 42, callParticipants: 3 }),
    channel({ id: "support", teamIds: DN, name: "support-utilisateurs", kind: "team", section: MIGRATION, unread: true, topic: "Questions des agents sur leurs outils", memberCount: 64 }),
    channel({ id: "general", teamIds: DN, name: "général", kind: "team", topic: "Informations de la direction", memberCount: 186, aliases: ["#general:demo"] }),
    channel({ id: "annonces", teamIds: DN, name: "annonces", kind: "team", unread: true, topic: "Annonces officielles", memberCount: 186 }),
    channel({ id: "incidents", teamIds: DN, name: "incidents-prod", kind: "invite", unread: true, mentions: 1, topic: "Incidents de production et astreinte", memberCount: 14 }),
    channel({ id: "presta", teamIds: DN, name: "prestataires", kind: "invite", external: true, topic: "Échanges avec les prestataires", memberCount: 11 }),
    channel({ id: "cafe", teamIds: DN, name: "café", avatar: "mxc://demo/cafe", kind: "team", topic: "Hors sujet bienvenu", memberCount: 97 }),
    channel({ id: "atlas-gen", teamIds: ATLAS, name: "atlas-général", kind: "team", topic: "Projet Atlas : informations générales", memberCount: 28 }),
    channel({ id: "atlas-dev", teamIds: ATLAS, name: "atlas-dev", kind: "team", unread: true, topic: "Développement et revues de code", memberCount: 12 }),
    channel({ id: "atlas-copil", teamIds: ATLAS, name: "atlas-copil", kind: "invite", external: true, topic: "Comité de pilotage avec les partenaires", memberCount: 8 }),
    channel({ id: "dev-gen", teamIds: DEV, name: "dev-général", kind: "team", topic: "Communauté des développeurs", memberCount: 140 }),
    channel({ id: "dev-front", teamIds: DEV, name: "front-end", kind: "team", unread: true, topic: "Interfaces, accessibilité, performances", memberCount: 61 }),
    channel({ id: "dev-ops", teamIds: DEV, name: "ops-ci", kind: "team", topic: "Intégration continue, déploiements, observabilité", memberCount: 44 }),
    channel({ id: "veille", name: "veille-numérique", kind: "invite", topic: "Lectures et veille partagées, hors de tout espace", memberCount: 6 }),
    channel({ id: "dm-ml", peer: "@ml:demo", name: "Marie Lefèvre", kind: "dm", favourite: true, unread: true, mentions: 1, order: 1 }),
    channel({ id: "dm-kb", peer: "@kb:demo", name: "Karim Benali", kind: "dm", order: 2 }),
    channel({ id: "dm-grp", name: "Sophie Martin, Luc Petit", kind: "group", memberCount: 3, order: 3, unreadThreads: ["$e1"] }),
    channel({ id: "dm-nh", peer: "@nh:demo", name: "Nadia Haddad", kind: "dm", order: 4 }),
  ];
}

function browseOnlyChannels(): Channel[] {
  return [
    channel({ id: "data", teamIds: DN, name: "data-ia", kind: "team", topic: "Projets data et IA de la direction", memberCount: 23 }),
    channel({ id: "a11y", teamIds: DN, name: "accessibilité", kind: "team", topic: "RGAA, audits et bonnes pratiques", memberCount: 31 }),
    channel({ id: "secu", teamIds: DN, name: "veille-sécurité", kind: "team", topic: "Alertes et bulletins de sécurité", memberCount: 57 }),
    channel({ id: "design", teamIds: DN, name: "communauté-design", kind: "team", topic: "Maquettes, design system, retours", memberCount: 19 }),
    channel({ id: "atlas-recette", teamIds: ATLAS, name: "atlas-recette", kind: "team", topic: "Campagnes de recette", memberCount: 15 }),
    channel({ id: "dev-rust", teamIds: DEV, name: "rust", kind: "team", topic: "Rust et SDK Matrix", memberCount: 17 }),
  ];
}

/**
 * `?invitations` dans l'adresse (essais, maquettes) : deux invitations attendent, un canal et
 * une conversation privée, pour voir la section « Invitations » de la liste et l'écran qui
 * propose « Rejoindre » ou « Refuser » (#988).
 */
const INVITATIONS = typeof location !== "undefined" && new URLSearchParams(location.search).has("invitations");

/**
 * `?invitation-equipe` dans l'adresse (essais, maquettes) : une invitation à une équipe attend
 * une réponse (#1080). Avec `?refus-invitation-equipe`, Tchap refuse la première réponse.
 */
const TEAM_INVITATION =
  typeof location !== "undefined" && /[?&](refus-)?invitation-equipe\b/.test(location.search);
const TEAM_INVITATION_REFUSED =
  typeof location !== "undefined" && new URLSearchParams(location.search).has("refus-invitation-equipe");
const INVITED_TEAM: TeamInvite = {
  id: "equipe-invitee",
  name: "Transformation numérique",
  avatar: null,
  topic: "Les projets communs des directions",
  inviter: "Thomas Girard",
};

function invitedChannels(): Channel[] {
  return [
    channel({ id: "inv-seminaire", teamIds: DN, name: "séminaire-direction", kind: "invite", invited: true, topic: "Préparation du séminaire de direction", memberCount: 7 }),
    channel({ id: "inv-tg", peer: "@tg:demo", name: "Thomas Girard", kind: "dm", invited: true }),
  ];
}

/**
 * `?canal-remplace` dans l'adresse (essais, maquettes) : « refonte-site » est remplacé par une
 * nouvelle version, pas encore rejointe (#1139).
 */
const REPLACED = typeof location !== "undefined" && new URLSearchParams(location.search).has("canal-remplace");

/** L'ancien canal, et sa nouvelle version. */
function replacedChannels(): [Channel, Channel] {
  const seed = { teamIds: DN, name: "refonte-site", kind: "team" as const, topic: "Refonte du site", memberCount: 12 };
  return [channel({ ...seed, id: "refonte-1", replacedBy: "refonte-2" }), channel({ ...seed, id: "refonte-2" })];
}

const escapeHtml = (text: string) =>
  text.replace(/[&<>"']/g, (c) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;", "'": "&#39;" })[c] ?? c);

/**
 * HTML d’un message envoyé avec des mentions, comme celui du moteur : les liens des
 * personnes citées, les retours à la ligne et la mise en forme simple (gras,
 * italique, barré, code). Il suffit à la démo.
 */
function mentionHtml(markdown: string): string {
  const inline = (text: string) =>
    escapeHtml(text)
      .replace(/`([^`\n]+)`/g, "<code>$1</code>")
      .replace(/\*\*([^*\n]+)\*\*/g, "<strong>$1</strong>")
      .replace(/~~([^~\n]+)~~/g, "<del>$1</del>")
      .replace(/(^|[^*])\*([^*\n]+)\*/g, "$1<em>$2</em>");
  let html = "";
  let last = 0;
  for (const link of markdown.matchAll(/\[((?:\\.|[^\]\\])*)\]\(<([^>]+)>\)/g)) {
    const at = link.index ?? 0;
    html += inline(markdown.slice(last, at));
    html += `<a href="${escapeHtml(link[2])}">${escapeHtml(link[1].replace(/\\(.)/g, "$1"))}</a>`;
    last = at + link[0].length;
  }
  return (html + inline(markdown.slice(last))).replace(/\n/g, "<br>");
}

function todayAt(hhmm: string): number {
  const [h, m] = hhmm.split(":").map(Number);
  const d = new Date();
  d.setHours(h, m, 0, 0);
  return d.getTime();
}

/** Personnes de la démo qui ont réagi à un message : les premières de la liste, sauf l’auteur et vous. */
function demoSenders(author: string, count: number): ReactionSender[] {
  return Object.keys(PEOPLE)
    .filter((who) => who !== "me" && who !== author)
    .slice(0, count)
    .map((who) => ({ userId: `@${who}:demo`, name: PEOPLE[who] }));
}

/** Une position partagée (#782) ; son texte est celui qu’affiche un client sans carte. */
function located(id: string, who: string, at: string, location: SharedLocation): Message {
  const body = `Position partagée : geo:${location.latitude},${location.longitude}`;
  return { ...message(id, who, at, body), kind: "location", location };
}

function message(id: string, who: string, at: string, body: string, reactions: [string, number][] = []): Message {
  return {
    id,
    eventId: `$${id}`,
    sender: who === "me" ? ME : `@${who}:demo`,
    senderName: PEOPLE[who],
    senderAvatar: avatarOf(who),
    ts: todayAt(at),
    body,
    html: null,
    kind: "text",
    attachment: null,
    own: who === "me",
    highlighted: body.includes("@vous") || body.includes("@room"),
    edited: false,
    reactions: reactions.map(([key, count]) => ({ key, count, mine: false, senders: demoSenders(who, count) })),
    thread: null,
    sendState: null,
    readers: [],
    readersCount: 0,
  };
}

/** Message avec une pièce jointe ; `caption` : sa légende, s’il en a une. */
function attached(
  id: string,
  who: string,
  at: string,
  kind: "image" | "file" | "audio" | "video",
  attachment: Partial<Attachment> & { name: string },
  caption?: string,
): Message {
  const full: Attachment = { size: null, mimetype: null, width: null, height: null, ...attachment };
  return { ...message(id, who, at, caption ?? full.name), kind, attachment: full };
}

/** Image fictive du « plan de bascule » envoyé dans #support-utilisateurs. */
/**
 * Le plan de bascule en JPEG, comme le moteur rendrait une photo reçue : la
 * copie passe ainsi par la conversion en PNG.
 */
async function demoPlanJpeg(): Promise<ArrayBuffer> {
  const image = new Image();
  image.src = demoPlan();
  await image.decode();
  const canvas = document.createElement("canvas");
  canvas.width = 1200;
  canvas.height = 540;
  canvas.getContext("2d")?.drawImage(image, 0, 0, 1200, 540);
  // `toDataURL`, pas `toBlob`, que Chromium encode pendant les temps morts de la page : sur
  // une machine chargée, l'essai attendait l'image plus longtemps que sa patience (#1034).
  const [, encoded] = canvas.toDataURL("image/jpeg", 0.9).split(",");
  if (!encoded) throw new Error("image illisible");
  return Uint8Array.from(atob(encoded), (c) => c.charCodeAt(0)).buffer;
}

function demoPlan(): string {
  const steps = [
    [200, "#7044c8", "Lundi", "Gel des créations"],
    [600, "#2b5cd6", "Mercredi", "Recréation dans Tchap"],
    [1000, "#1f7a5c", "Jeudi", "Fermeture de Mattermost"],
  ] as const;
  const font = 'font-family="system-ui,sans-serif"';
  const marks = steps
    .map(
      ([x, color, day, what]) =>
        `<circle cx="${x}" cy="290" r="34" fill="${color}"/><text x="${x}" y="380" ${font} font-size="34" font-weight="700" fill="#2b2541" text-anchor="middle">${day}</text><text x="${x}" y="428" ${font} font-size="26" fill="#5b5670" text-anchor="middle">${what}</text>`,
    )
    .join("");
  const svg = `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 1200 540"><rect width="1200" height="540" fill="#f5f3fb"/><text x="60" y="100" ${font} font-size="48" font-weight="800" fill="#2b2541">Plan de bascule</text><line x1="200" y1="290" x2="1000" y2="290" stroke="#c9bfe6" stroke-width="10" stroke-linecap="round"/>${marks}</svg>`;
  return `data:image/svg+xml;charset=utf-8,${encodeURIComponent(svg)}`;
}

/**
 * Antivirus fictif : verdict et durée de l’analyse de chaque pièce jointe de
 * la démo. L’export CSV reste quelques secondes en analyse ; le classeur à
 * macros est refusé.
 */
const DEMO_SCANS: Record<string, [MediaVerdict, number]> = {
  $s1: ["clean", 400],
  $s2: ["clean", 700],
  $s3: ["clean", 6000],
  $s4: ["blocked", 1200],
};
/** Noms des pièces jointes saines, et combien de fois chacune a été enregistrée. */
const DEMO_FILES: Record<string, string> = {
  $s1: "plan-de-bascule.png",
  $s2: "fiche-premiers-pas.pdf",
  $s3: "export-canaux.csv",
};
const demoSaves: Record<string, number> = {};
/** Pièces jointes envoyées dans la démo : l’adresse d’une image et les octets. */
const demoSent: Record<string, { url: string | null; bytes: ArrayBuffer }> = {};
/** Envoyés comme son ou vidéo (#779) : la démo les rend à la lecture. */
const demoPlayable: Record<string, boolean> = {};

/**
 * Accusés de lecture fictifs : la plupart des membres ont lu jusqu’au dernier
 * message, deux se sont arrêtés un peu plus haut.
 */
function withDemoReaders(rooms: Record<string, Message[]>): Record<string, Message[]> {
  const people = Object.keys(PEOPLE).filter((who) => who !== "me");
  const stoppedAt = (m: Message, whos: string[]) => {
    const readers = whos
      .map((who) => ({ userId: `@${who}:demo`, name: PEOPLE[who], avatar: avatarOf(who) }))
      .filter((reader) => reader.userId !== m.sender);
    return { ...m, readers, readersCount: readers.length };
  };
  return Object.fromEntries(
    Object.entries(rooms).map(([roomId, list]) => [
      roomId,
      list.map((m, i) =>
        i === list.length - 1
          ? stoppedAt(m, people.slice(0, 5))
          : i === list.length - 3
            ? stoppedAt(m, people.slice(5))
            : m,
      ),
    ]),
  );
}

/**
 * Non-lus de la démo (#358), à la manière du moteur (#366) : le premier message nouveau de
 * chaque salon non lu. Le nombre de non-lus (`unreadCount`) et le repère « Nouveaux
 * messages » (`readMarker`) en découlent. #atlas-dev et #front-end sont non lus sans nouveau
 * message dans la conversation : le premier n'a qu'une réponse de fil, le second est comme
 * un salon marqué non lu.
 */
const DEMO_FIRST_NEW: Record<string, string> = {
  produit: "$p2",
  support: "$s4",
  annonces: "$a1",
  incidents: "$i2",
  "dm-ml": "$d1",
};

function seedMessages(): Record<string, Message[]> {
  return {
    migration: [
      // Visio du canal, épinglée comme le fait Alpaga.
      {
        ...message("m0", "jm", "08:40", "Réunion Visio du canal : https://visio.numerique.gouv.fr/mig-tcha-pdx"),
        html: '<a href="https://visio.numerique.gouv.fr/mig-tcha-pdx">Réunion Visio du canal</a>',
      },
      message("m1", "jm", "09:12", "Bonjour à tous ! Les créations de canaux Mattermost sont gelées depuis ce matin. Les canaux actifs seront recréés dans l’espace de la direction d’ici vendredi.", [["👍", 12], ["✅", 5]]),
      message("m2", "kb", "09:20", "Pour les notifications GitLab et Sentry, on passe par un bot dédié. Elles arriveront toujours dans #incidents-prod."),
      message("m3", "sm", "09:31", "Canaux à migrer en priorité :\n- équipe-produit\n- incidents-prod\n- support-utilisateurs", [["✅", 3]]),
      message("m4", "tg", "10:05", "Les prestataires gardent-ils leur accès ?"),
      message("m5", "jm", "10:07", "Oui : ils rejoignent les canaux ouverts aux externes, sur invitation nominative."),
      // Message écrit dans Element : le texte brut et sa mise en forme HTML.
      {
        ...message(
          "m6",
          "sm",
          "10:20",
          "#### Plan de bascule\n1. **Lundi** : gel des créations de canaux\n2. **Mercredi** : recréation dans Tchap\n   - équipe-produit\n   - incidents-prod\n3. ~~Vendredi~~ **Jeudi** : fermeture de Mattermost\n\nFiche [« premiers pas »](https://tchap.gouv.fr) relue par Karim Benali.",
        ),
        html:
          "<h4>Plan de bascule</h4>\n<ol>\n<li><strong>Lundi</strong> : gel des créations de canaux</li>\n<li><strong>Mercredi</strong> : recréation dans Tchap\n<ul>\n<li>équipe-produit</li>\n<li>incidents-prod</li>\n</ul>\n</li>\n<li><del>Vendredi</del> <strong>Jeudi</strong> : fermeture de Mattermost</li>\n</ol>\n<p>Fiche <a href=\"https://tchap.gouv.fr\">« premiers pas »</a> relue par <a href=\"https://matrix.to/#/@kb:demo\">Karim Benali</a>. Solution du quiz : <span data-mx-spoiler=\"\">le 5 janvier</span></p>\n",
      },
      // Message sans HTML : son texte est lu comme du Markdown.
      message(
        "m7",
        "kb",
        "10:31",
        "##### Suivi des canaux\n| Canal | Responsable | État |\n|---|---|:-:|\n| équipe-produit | Sophie Martin | ✅ |\n| incidents-prod | Karim Benali | en cours |\n\n> Penser à `exporter` l’historique *avant* jeudi.",
        [["👀", 2]],
      ),
      message(
        "m8",
        "sm",
        "10:42",
        "Le plan détaillé est dans Docs, vos commentaires sont bienvenus : [Plan de migration](https://docs.numerique.gouv.fr/docs/4f1c2a9e-7b3d-4e8a-9c21-5d6e7f8a9b0c/)",
        [["👍", 3]],
      ),
    ],
    support: [
      attached(
        "s1",
        "jm",
        "09:40",
        "image",
        { name: "plan-de-bascule.png", size: 88_064, mimetype: "image/png", width: 1200, height: 540 },
        "Le plan de bascule validé ce matin, à afficher dans les services.",
      ),
      attached("s2", "kb", "09:52", "file", { name: "fiche-premiers-pas.pdf", size: 1_258_291, mimetype: "application/pdf" }),
      attached("s3", "sm", "10:03", "file", { name: "export-canaux.csv", size: 18_432, mimetype: "text/csv" }),
      attached("s4", "tg", "10:15", "file", {
        name: "suivi-canaux.xlsm",
        size: 250_880,
        mimetype: "application/vnd.ms-excel.sheet.macroEnabled.12",
      }),
      message("s5", "nh", "10:18", "Merci ! Je transmets la fiche aux agents de mon service."),
    ],
    produit: [
      message(
        "p0",
        "ml",
        "08:30",
        "Feuille de route du produit : [Feuille de route 2027](https://grist.numerique.gouv.fr/o/dnum/hK3sT9pQ/Feuille-de-route-2027)",
      ),
      message("p1", "sm", "08:55", "Démo vendredi 14 h : qui présente le nouveau parcours de création de canal ?"),
      message("p2", "ml", "09:02", "Backlog mis à jour : la recherche dans les salons chiffrés passe en **priorité 1**.", [["👍", 4]]),
      message("p3", "tg", "09:25", "Point sur la démo à 11 h, en visio : https://visio.numerique.gouv.fr/dmo-vend-red"),
    ],
    incidents: [
      message("i1", "kb", "08:47", "Pic d’erreurs 502 sur l’API de prise de rendez-vous depuis 8 h 40.\n```\nupstream timed out (110: Connection timed out) while reading response header\n```"),
      message("i2", "kb", "11:30", "Retour à la normale. Merci à tous pour la réactivité.", [["✅", 6]]),
    ],
    general: [
      message("g1", "nh", "08:30", "@room rappel : séminaire de direction le 18 décembre. Programme dans #annonces."),
      message("g2", "kb", "08:42", "@vous tu nous fais le point sur la bascule Tchap au séminaire ?"),
    ],
    annonces: [
      message("a1", "jm", "08:00", "À partir du 5 janvier, Tchap devient la messagerie de la direction. Mattermost passera en lecture seule le même jour."),
    ],
    // Une personne qui écrit son nom en arabe (#333) : ni la date qui le suit dans un
    // résultat de recherche ni le texte d’Alpaga autour de lui ne changent de place.
    cafe: [
      {
        ...message("c1", "jm", "11:05", "Il reste des croissants en salle 4, servez-vous."),
        sender: "@salma:demo",
        senderName: "سلمى بن علي",
        senderAvatar: null,
      },
      // Un sondage comme ceux de Tchap (#627) : votes visibles, un seul choix.
      {
        ...message("c2", "ml", "11:20", "Pot de fin d’année : quel jour ?"),
        kind: "poll",
        poll: {
          question: "Pot de fin d’année : quel jour ?",
          disclosed: true,
          maxSelections: 1,
          answers: [
            { id: "jeudi", text: "Jeudi 18", votes: 4, mine: false },
            { id: "vendredi", text: "Vendredi 19", votes: 7, mine: false },
            { id: "lundi", text: "Lundi 22", votes: 1, mine: false },
          ],
          voters: 12,
          ended: false,
        },
      },
    ],
    "dm-ml": [message("d1", "ml", "10:20", "Tu as cinq minutes pour un point sur la migration ?")],
    // Un fil dans une conversation privée : il se voit depuis toutes les équipes (#1643).
    "dm-grp": [message("e1", "sm", "09:30", "Je termine le compte rendu de l’atelier. Qui veut le parcourir ?")],
    // Deux positions partagées depuis Tchap (#782, #892) : celle d’un téléphone, avec sa
    // précision, puis un lieu choisi sur la carte, sans précision.
    "dm-nh": [
      // Modifié une fois (#965) : son historique est dans `demoVersions`.
      { ...message("n1", "nh", "09:02", "Je suis arrivée au séminaire, je vous attends à l’entrée."), edited: true },
      located("n2", "nh", "09:03", { latitude: 48.8584, longitude: 2.2945, uncertainty: 30 }),
      message("n3", "nh", "09:05", "Et le déjeuner est ici, à dix minutes à pied."),
      located("n4", "nh", "09:05", { latitude: 48.85341, longitude: 2.3488, uncertainty: null }),
    ],
    "atlas-dev": [message("x1", "lp", "09:48", "Revue de code ouverte sur le module d’import. Qui peut regarder avant midi ?")],
    "dev-front": [
      message("f1", "tg", "10:12", "Retour d’expérience jeudi sur les tests d’accessibilité automatisés, 30 minutes en visio."),
      message("f2", "me", "10:40", "Quelqu’un a déjà essayé un lecteur d’écran sur la nouvelle barre latérale ?"),
    ],
  };
}

function seedReplies(): Record<string, Message[]> {
  return {
    $m1: [
      message("m1r1", "ml", "09:15", "Est-ce qu’on récupère l’historique Mattermost ?"),
      message("m1r2", "jm", "09:18", "Non, on repart de zéro. Les exports restent consultables en lecture seule jusqu’à fin mars."),
      message("m1r3", "lp", "09:40", "OK pour nous. On prépare une fiche « premiers pas » pour les agents."),
      message("m1r4", "nh", "10:02", "Je relaie aux équipes régionales."),
    ],
    $p1: [
      message("p1r0", "me", "09:01", "Je ne serai pas là vendredi, mais je peux aider à préparer la démo."),
      message("p1r1", "tg", "09:05", "Je peux m’en charger si la maquette est prête jeudi."),
      message("p1r2", "sm", "09:10", "@vous tu peux relire la maquette avant jeudi ?"),
    ],
    // Fils où « Vous » avez répondu ou que vous avez lancés : la vue « Mes fils ».
    $x1: [
      message("x1r1", "me", "09:55", "Je regarde après le point de 10 h."),
      message("x1r2", "lp", "11:20", "Merci pour la relecture, les deux remarques sont corrigées."),
    ],
    $e1: [
      message("e1r1", "me", "09:36", "Moi, envoyez-le quand il est prêt."),
      message("e1r2", "lp", "10:50", "Lu, rien à redire de mon côté."),
    ],
    $f2: [
      message("f2r1", "tg", "10:52", "Oui, avec VoiceOver : les sections sont bien annoncées."),
      message("f2r2", "me", "10:55", "Parfait, merci !"),
    ],
    $i1: [
      message("i1r1", "lp", "08:52", "Le pod redémarre en boucle, je regarde."),
      message("i1r2", "lp", "09:30", "Corrigé : quota mémoire relevé, surveillance renforcée jusqu’à midi."),
      message("i1r3", "kb", "11:32", "@vous incident clos, post-mortem demain 10 h."),
    ],
  };
}

/** Brouillons de la démo, dans l’onglet du navigateur. */
const DEMO_DRAFTS_KEY = "alpaga.demo.drafts";
/** Ceux des conversations directes pas encore créées (#1655), à part comme dans le moteur. */
const DEMO_DIRECT_KEY = "alpaga.demo.directDrafts";

/**
 * Brouillons de la démo (#317). Dans un navigateur, ils durent le temps de l’onglet
 * (sessionStorage) : un rechargement de la page les retrouve, comme l’app après la
 * mort du processus de rendu. Dans l’app, la démo les garde en mémoire seulement.
 */
function demoDrafts() {
  const tab = !isTauri() && typeof sessionStorage !== "undefined" ? sessionStorage : null;
  let kept: Record<string, Draft> = {};
  try {
    kept = JSON.parse(tab?.getItem(DEMO_DRAFTS_KEY) ?? "{}") as Record<string, Draft>;
  } catch {
    // Illisibles : la démo repart sans brouillon.
  }
  const key = (roomId: string, threadRoot: string | null) => (threadRoot ? `${roomId}|${threadRoot}` : roomId);
  return {
    load: (roomId: string, threadRoot: string | null) => kept[key(roomId, threadRoot)] ?? null,
    save: (roomId: string, threadRoot: string | null, draft: Draft | null) => {
      const { [key(roomId, threadRoot)]: _, ...others } = kept;
      kept = draft?.text.trim() ? { ...others, [key(roomId, threadRoot)]: draft } : others;
      try {
        tab?.setItem(DEMO_DRAFTS_KEY, JSON.stringify(kept));
      } catch {
        // Stockage de l’onglet indisponible : ils restent en mémoire.
      }
    },
  };
}

/** Premiers messages commencés de la démo (#1655), gardés comme les autres brouillons. */
function demoDirectDrafts() {
  const tab = !isTauri() && typeof sessionStorage !== "undefined" ? sessionStorage : null;
  let kept: DirectDraft[] = [];
  try {
    kept = JSON.parse(tab?.getItem(DEMO_DIRECT_KEY) ?? "[]") as DirectDraft[];
  } catch {
    // Illisibles : la démo repart sans.
  }
  return {
    list: () => kept,
    save: (person: Person, text: string | null) => {
      kept = kept.filter((draft) => draft.person.userId !== person.userId);
      if (text?.trim()) kept = [...kept, { person, text }];
      try {
        tab?.setItem(DEMO_DIRECT_KEY, JSON.stringify(kept));
      } catch {
        // Stockage de l’onglet indisponible : ils restent en mémoire.
      }
    },
  };
}

/** Source d'un point de synthèse : un vrai message de la démo, pour que le clic l'ouvre. */
function demoSource(
  channels: Channel[],
  list: Message[],
  roomId: string,
  eventId: string,
  threadRoot: string | null = null,
): DigestSource {
  const m = list.find((x) => x.eventId === eventId);
  const room = channels.find((c) => c.id === roomId);
  if (!m || !room) throw new Error(`démo : message ${eventId} de ${roomId} introuvable`);
  return { roomId, roomName: room.name, eventId, threadRoot, sender: m.sender, senderName: m.senderName, ts: m.ts, excerpt: m.body };
}

/** La Synthèse de la démo, d'après le drapeau de l'adresse (voir `DIGEST`). */
function demoDigest(
  channels: Channel[],
  messages: Record<string, Message[]>,
  replies: Record<string, Message[]>,
): DigestState {
  if (!DIGEST) {
    return demoDigestRooms(channels, {
      userId: ME,
      available: DIGEST_FLAGS.setup,
      enabled: false,
      hasKey: false,
      pendingAddress: null,
      config: null,
      joinedRooms: [],
      pendingRooms: [],
      excludedRooms: [],
      entries: [],
      running: false,
      lastRun: null,
      seen: 0,
    });
  }
  const from = (roomId: string, eventId: string) => demoSource(channels, messages[roomId] ?? [], roomId, eventId);
  const inThread = (roomId: string, root: string, eventId: string) =>
    demoSource(channels, replies[root] ?? [], roomId, eventId, root);
  const item = (importance: DigestItem["importance"], title: string, summary: string, sources: DigestSource[]): DigestItem => ({
    title,
    summary,
    importance,
    sources,
  });
  // Chaque source date de la période de sa synthèse, comme le moteur les choisit.
  const entries: DigestEntry[] = [
    {
      id: "synthese-1",
      ts: todayAt("08:35"),
      title: "Bascule vers Tchap : le calendrier est fixé",
      items: [
        item(
          "important",
          "Mattermost passe en lecture seule le 5 janvier",
          "Tchap devient la messagerie de la direction ce jour-là.",
          [from("annonces", "$a1")],
        ),
        // Un point sans message d'origine : le modèle peut en écrire.
        item("info", "Rien à faire d’ici là", "Aucune action n’est attendue de votre part avant la bascule.", []),
      ],
      from: todayAt("07:30"),
      to: todayAt("08:35"),
      rooms: 4,
      messages: 27,
      truncated: false,
    },
    {
      id: "synthese-2",
      ts: todayAt("10:15"),
      title: "Incident sur la prise de rendez-vous, démo de vendredi",
      items: [
        item(
          "act",
          "Relire la maquette avant jeudi",
          "Sophie Martin vous demande de relire la maquette du nouveau parcours de création de canal avant la démo.",
          [inThread("produit", "$p1", "$p1r2")],
        ),
        item(
          "act",
          "Préparer un point sur la bascule pour le séminaire",
          "Karim Benali vous demande de présenter l’avancement de la bascule vers Tchap au séminaire du 18 décembre.",
          [from("general", "$g2")],
        ),
        item(
          "important",
          "Erreurs 502 sur l’API de prise de rendez-vous",
          "Un pod redémarrait en boucle depuis 8 h 40. Luc Petit a relevé son quota de mémoire.",
          [from("incidents", "$i1"), inThread("incidents", "$i1", "$i1r2")],
        ),
        item(
          "info",
          "La recherche dans les salons chiffrés passe en priorité 1",
          "Le backlog du produit a été mis à jour en ce sens.",
          [from("produit", "$p2")],
        ),
      ],
      from: todayAt("08:35"),
      to: todayAt("10:15"),
      rooms: 6,
      messages: 42,
      truncated: true,
    },
    {
      id: "synthese-3",
      ts: todayAt("11:45"),
      title: "Point sur la migration et fin de l’incident",
      items: [
        // Un canal d’équipe : le moteur ne lit jamais un message direct.
        item(
          "act",
          "Lire le retour sur VoiceOver",
          "Les sections de la barre latérale y sont bien annoncées.",
          [inThread("dev-front", "$f2", "$f2r1")],
        ),
        item(
          "info",
          "Incident clos sur la prise de rendez-vous",
          "Retour à la normale à 11 h 30. Le post-mortem a lieu demain à 10 h.",
          [from("incidents", "$i2"), inThread("incidents", "$i1", "$i1r3")],
        ),
      ],
      from: todayAt("10:15"),
      to: todayAt("11:45"),
      rooms: 5,
      messages: 18,
      truncated: false,
    },
  ];
  const hostile: DigestEntry[] = [
    {
      id: "synthese-hostile-1",
      ts: todayAt("10:15"),
      // Le titre de la synthèse finit par 300 lettres sans espace où le couper.
      title: `${HOSTILE_TITLE}${"w".repeat(300)}`,
      items: [
        item("act", HOSTILE_TITLE, HOSTILE_TEXT, [
          { ...from("migration", "$m5"), senderName: HOSTILE_TITLE, excerpt: HOSTILE_TEXT },
        ]),
        // Un titre sans caractère visible, puis une importance que l'écran ne connaît pas.
        item("important", "\u200b\u2060", "Point au titre invisible.", [from("annonces", "$a1")]),
        item("urgent" as DigestItem["importance"], "Importance inconnue", "Ce point reste affiché.", []),
      ],
      from: todayAt("07:30"),
      to: todayAt("10:15"),
      rooms: 2,
      messages: 3,
      truncated: false,
    },
    {
      id: "synthese-hostile-2",
      ts: todayAt("11:45"),
      title: "\u2800\u3164",
      items: [
        // Un titre sans espace, et une source d'un canal quitté depuis, au nom piégé et à l'extrait démesuré.
        item("info", `https://exemple.invalid/${"a".repeat(300)}`, "Le canal de cette source a été quitté.", [
          {
            roomId: "!quitte:demo",
            roomName: HOSTILE_ROOM,
            eventId: "$quitte1",
            threadRoot: null,
            sender: "@kb:demo",
            senderName: PEOPLE.kb,
            ts: todayAt("11:00"),
            excerpt: "[".repeat(60_000),
          },
        ]),
      ],
      from: todayAt("10:15"),
      to: todayAt("11:45"),
      rooms: 1,
      messages: 1,
      truncated: false,
    },
  ];
  const last = todayAt("11:45");
  return demoDigestRooms(channels, {
    userId: ME,
    available: true,
    enabled: true,
    hasKey: true,
    pendingAddress: null,
    joinedRooms: [],
    pendingRooms: [],
    excludedRooms: [],
    config: {
      service: { baseUrl: "https://modeles.exemple.fr/v1", model: "modele-de-demonstration", effort: null },
      // `?synthese-a-confirmer` : « Tous », rangé avant que d'autres canaux ne soient rejoints.
      scope: DIGEST_FLAGS.toConfirm
        ? { kind: "all", rooms: ["annonces", "atlas-dev", "dev-front", "general", "incidents", "migration", "produit"], dismissed: [] }
        : {
            kind: "selected",
            rooms: ["annonces", "migration", "produit", "incidents", "general", "dm-ml", "atlas-dev", "dev-front"],
          },
      brief: "Signale ce qui me demande une action, puis les décisions et les incidents. Laisse de côté les échanges du café.",
      answers: {
        role: "Cheffe de projet",
        matters: ["requests", "decisions", "incidents"],
        mattersMore: "",
        ignore: ["chatter"],
        ignoreMore: "",
        length: "short",
        grouping: "priority",
      },
      schedule: { kind: "every", hours: 2 },
      banner: true,
    },
    entries: DIGEST === "empty" ? [] : DIGEST === "hostile" ? hostile : entries,
    running: false,
    lastRun:
      DIGEST === "failing"
        ? { ts: last, error: DIGEST_FAILURE, found: false }
        : DIGEST === "hostile"
          ? // Une page d'erreur entière, sans espace où la couper.
            { ts: last, error: `<html><body><h1>502</h1>${"x".repeat(12_000)}</body></html>`, found: false }
          : { ts: last, error: null, found: DIGEST === "full" },
    // La dernière synthèse n'est pas encore lue.
    seen: DIGEST === "empty" ? 0 : todayAt("10:15"),
  });
}

/**
 * Pourquoi la synthèse ne lirait pas ce canal de la démo (`exclusion` du moteur) : pas rejoint,
 * message direct ou conversation à plusieurs, ou ouvert aux externes ; `null` : elle le lit.
 */
function demoExclusion(channels: Channel[], roomId: string): DigestExclusion | null {
  const c = channels.find((x) => x.id === roomId && !x.invited);
  if (!c) return "notJoined";
  if (c.kind === "dm" || c.kind === "group") return "direct";
  if (c.external) return "external";
  return null;
}

/** Les listes de canaux de l'état, comme le moteur les tire des salons rejoints et des réglages (`state_with`). */
function demoDigestRooms(channels: Channel[], digest: DigestState): DigestState {
  const joinedRooms = channels
    .filter((c) => !c.invited)
    .map((c) => ({ roomId: c.id, exclusion: demoExclusion(channels, c.id) }))
    .sort((a, b) => (a.roomId < b.roomId ? -1 : a.roomId > b.roomId ? 1 : 0));
  const scope = digest.config?.scope ?? null;
  const pendingRooms =
    scope?.kind === "all"
      ? joinedRooms
          .filter((room) => room.exclusion === null && !scope.rooms.includes(room.roomId) && !scope.dismissed.includes(room.roomId))
          .map((room) => room.roomId)
      : [];
  const excludedRooms = (scope?.rooms ?? []).flatMap((roomId) => {
    const reason = demoExclusion(channels, roomId);
    return reason === null ? [] : [{ roomId, reason }];
  });
  return { ...digest, joinedRooms, pendingRooms, excludedRooms };
}

/** Le refus d'un canal, dans la phrase du moteur (`refused`) ; `null` : il est admis. */
function demoRoomRefusal(channels: Channel[], roomId: string): string | null {
  const reason = demoExclusion(channels, roomId);
  if (reason === null) return null;
  const why = {
    notJoined: "ce compte ne l'a pas rejoint.",
    space: "c'est un espace, pas un canal.",
    direct: "c'est un message direct, que la synthèse ne lit jamais.",
    external: "il est ouvert aux externes, et la synthèse ne le lit pas.",
    unknownRule: "sa règle d'accès n'est pas encore connue. Réessayez dans un instant.",
  }[reason];
  return `Canal «\u00a0${roomId}\u00a0» refusé\u00a0: ${why}`;
}

/**
 * La synthèse qu'« Actualiser » ajoute dans la démo, jusqu'à `to`. Sa période part de la
 * dernière exécution (`last`), ou de sa source la plus ancienne : elle la couvre toujours.
 */
function demoFreshDigest(channels: Channel[], messages: Record<string, Message[]>, last: number, to: number): DigestEntry {
  const review = demoSource(channels, messages["atlas-dev"] ?? [], "atlas-dev", "$x1");
  const feedback = demoSource(channels, messages["dev-front"] ?? [], "dev-front", "$f1");
  const from = Math.min(last, review.ts, feedback.ts);
  return {
    id: `synthese-${to}`,
    ts: to,
    title: "Revue de code et retour d’expérience",
    items: [
      {
        title: "Une revue de code attend un relecteur",
        summary: "Luc Petit a ouvert une revue sur le module d’import d’Atlas et cherche quelqu’un avant midi.",
        importance: "important",
        sources: [review],
      },
      {
        title: "Retour d’expérience jeudi sur les tests d’accessibilité",
        summary: "Trente minutes en visio, proposées par Thomas Girard.",
        importance: "info",
        sources: [feedback],
      },
    ],
    from,
    to,
    rooms: 2,
    messages: 3,
    truncated: false,
  };
}

/** Plus de `max` caractères : des points de code, comme `longer` du moteur. */
const demoLonger = (text: string, max: number) => [...text].length > max;

/** L'adresse telle que le moteur la range (`checked_url`) : normalisée, sans barre finale ; ou le refus. */
function demoCheckedUrl(baseUrl: string): { url: string } | { refusal: string } {
  let url: URL;
  try {
    url = new URL(baseUrl);
  } catch {
    return { refusal: "l’adresse du service est illisible." };
  }
  if (url.protocol !== "https:") return { refusal: "l’adresse du service doit commencer par https://." };
  // `search` et `hash` sont vides pour un « ? » ou un « # » nus : le moteur les refuse aussi.
  if (url.username || url.password || url.href.includes("?") || url.href.includes("#")) {
    return { refusal: "l’adresse du service ne doit contenir ni identifiant, ni requête, ni fragment." };
  }
  const kept = url.href.replace(/\/+$/, "");
  if (demoLonger(kept, 256)) return { refusal: "l’adresse du service dépasse 256 caractères, une fois encodée." };
  return { url: kept };
}

/**
 * Ce que le moteur refuse d'enregistrer (`checked`, `check_admitted`), par une phrase ; sinon
 * les réglages tels qu'il les range, « Tous » résolu comme `all_scope` : déjà rangé, celui du
 * moteur ; au passage, les canaux admis à l'instant. Aucune clé n'y passe.
 */
function demoChecked(
  config: DigestConfigSent,
  channels: Channel[],
  kept: DigestConfig | null,
): { config: DigestConfig } | { refusal: string } {
  const checkedUrl = demoCheckedUrl(config.service.baseUrl);
  if ("refusal" in checkedUrl) return checkedUrl;
  const { model, effort } = config.service;
  const refusal = ((): string | null => {
    if (demoLonger(model, 200)) return "le modèle dépasse 200 caractères.";
    if (hasInvisible(model)) return "le modèle contient une espace ou un caractère invisible.";
    if (effort !== null && !["low", "medium", "high", "xhigh", "max"].includes(effort)) return "l’effort demandé est inconnu.";
    if (!hasVisibleText(config.brief)) return "la consigne est vide.";
    if (demoLonger(config.brief, 8000)) return "la consigne dépasse 8000 caractères.";
    const { scope, schedule, answers } = config;
    if (scope.kind === "selected") {
      if (scope.rooms.length === 0) return "aucun canal n’est choisi.";
      for (const [i, room] of scope.rooms.entries()) {
        if (scope.rooms.indexOf(room) !== i) return `le canal ${room} est choisi deux fois.`;
        const refused = demoRoomRefusal(channels, room);
        if (refused) return refused;
      }
    }
    if (schedule.kind === "every" && schedule.hours !== 2 && schedule.hours !== 4) return "le rythme doit être de 2 ou de 4 heures.";
    if (schedule.kind === "daily" && !/^([01]\d|2[0-3]):[0-5]\d$/.test(schedule.at)) return "l’heure de la synthèse est illisible.";
    if (!["short", "detailed"].includes(answers.length)) return "la longueur demandée est inconnue.";
    if (!["priority", "channel"].includes(answers.grouping)) return "le regroupement demandé est inconnu.";
    if ([answers.role, answers.mattersMore, answers.ignoreMore].some((text) => demoLonger(text, 2000))) return "une réponse dépasse 2000 caractères.";
    for (const list of [answers.matters, answers.ignore]) {
      if (list.length > 20) return "une réponse a plus de 20 éléments.";
      if (list.some((choice) => demoLonger(choice, 200))) return "un élément d’une réponse dépasse 200 caractères.";
    }
    return null;
  })();
  if (refusal) return { refusal };
  const scope = demoAllScope(config.scope, channels, kept);
  if ("refusal" in scope) return scope;
  return { config: { ...config, scope: scope.scope, service: { ...config.service, baseUrl: checkedUrl.url } } };
}

/** Les canaux de « Tous » à ranger, comme `all_scope` du moteur ; « choisis » tels quels. */
function demoAllScope(
  scope: DigestConfigSent["scope"],
  channels: Channel[],
  kept: DigestConfig | null,
): { scope: DigestConfig["scope"] } | { refusal: string } {
  if (scope.kind === "selected") return { scope };
  if (kept?.scope.kind === "all") return { scope: kept.scope };
  if ("dismissed" in scope && scope.dismissed.length > 0) {
    return { refusal: "Canaux refusés\u00a0: un canal ne s'écarte qu'une fois «\u00a0Tous les canaux\u00a0» choisi." };
  }
  const asked = "rooms" in scope ? scope.rooms : [];
  for (const room of asked) {
    const refused = demoRoomRefusal(channels, room);
    if (refused) return { refusal: refused };
  }
  const rooms = asked.length > 0 ? [...asked] : channels.filter((c) => !c.invited && demoExclusion(channels, c.id) === null).map((c) => c.id);
  if (rooms.length === 0) return { refusal: "Canaux refusés\u00a0: aucun canal ne peut être lu." };
  return { scope: { kind: "all", rooms: rooms.sort(), dismissed: [] } };
}

export function createDemoBackend(): Backend {
  let handlers: BackendEvents | null = null;
  let session: SessionState = RESCUE
    ? { kind: "rescue" }
    : UNVERIFIED
      ? { kind: "needsRecovery", userId: ME }
      : { kind: "ready", userId: ME, displayName: "Vous", avatar: null, verified: true };
  const channels = joinedChannels();
  if (INVITATIONS) channels.push(...invitedChannels());
  const upgrade = REPLACED ? replacedChannels() : null;
  if (upgrade) channels.push(upgrade[0]);
  if (MARKED_UNREAD) for (const c of channels) if (c.id === "dm-kb") c.unread = true;
  const cafe = channels.find((c) => c.id === "cafe");
  if (THREAD_REPLY && cafe) Object.assign(cafe, { unreadThreads: ["$fil-cafe"], unreadThreadTs: { "$fil-cafe": Date.now() } });
  const browseOnly = browseOnlyChannels();
  if (upgrade) browseOnly.push(upgrade[1]);
  /** Personnes ignorées par le compte de démo (#783). */
  const ignoredUsers = new Set<string>();
  const messages = withDemoReaders(seedMessages());
  /** Messages chargés d’un canal de `?charge` : 50 à l’ouverture, 50 de plus par page. */
  const shown: Record<string, number> = {};
  if (CHARGE) {
    for (let i = 0; i < CHARGE_CANAUX; i++) messages[`c${i}`] = chargeMessages(`c${i}`, 50);
    messages.long = chargeMessages("long", 1000);
    messages.photos = chargeMessages("photos", 40, true);
  }
  if (UNVERIFIED) {
    messages.general.push({
      ...message("g-utd", "kb", "08:50", "Message chiffré : la clé n’est pas encore disponible sur cet appareil."),
      kind: "utd",
    });
  }
  const replies = seedReplies();
  const groupKey = (userIds: string[]) => [...userIds].sort((a, b) => a.localeCompare(b)).join(" ");
  /** Les personnes de chaque conversation à plusieurs (#1777), dans l’ordre de leurs identifiants. */
  const groups: Record<string, string> = { "dm-grp": "@lp:demo @sm:demo" };
  if (CHARGE) replies["$c0-49"] = chargeMessages("fil", 100);
  // Dernière position lue de chaque canal, comme le moteur (#366) : ici, le premier message
  // qui la suit. Elle ne bouge pas pendant la visite, et passe après le dernier message
  // quand on quitte le canal.
  const firstNew: Record<string, string> = { ...DEMO_FIRST_NEW };
  // Messages des autres à partir du premier nouveau, comme le compteur du moteur.
  for (const c of channels) {
    const list = messages[c.id] ?? [];
    const at = list.findIndex((m) => m.eventId === firstNew[c.id]);
    c.unreadCount = at < 0 ? 0 : list.slice(at).filter((m) => !m.own).length;
  }
  let counter = 0;
  /** Minuterie de `?arrivees`. */
  let arrivals = 0;
  /** Messages enregistrés de la démo : en mémoire, à part de ceux du compte. */
  let saved: SavedMessage[] = [];
  let follows: ThreadFollow[] = [];
  /** Comme le moteur : écrire dans un fil que l’on ne suivait plus le fait suivre de nouveau (#1773). */
  const wroteInThread = (rootId: string) => {
    if (!follows.some((f) => f.rootId === rootId && !f.followed)) return;
    follows = follows.map((f) => (f.rootId === rootId ? { ...f, followed: true } : f));
    later(() => handlers?.threadFollows(follows));
  };
  const drafts = demoDrafts();
  const directDrafts = demoDirectDrafts();
  let notificationPrefs: NotificationPrefs = {
    enabled: true,
    sound: true,
    preview: true,
    badge: "all",
    volume: 80,
    customSound: null,
    // Les réglages du son se voient dans la démo, comme sous Linux.
    ownSound: true,
  };
  /** Son choisi pour les bannières (#993), en mémoire. */
  let customSound: ArrayBuffer | null = null;
  /** `?son-disparu` : le fichier du son choisi a disparu, après sa première lecture (#1027). */
  let soundGone = false;
  /** Mots-clés de notification du compte de démo (#785). */
  let keywords = ["astreinte", "séminaire"];
  const sortedKeywords = () => [...keywords].sort((a, b) => a.localeCompare(b, "fr", { sensitivity: "base" }));
  // « Ne pas déranger » (#645), en mémoire.
  let quiet: DoNotDisturb | null = null;
  let reports = demoReports();
  let reminders: Reminder[] = [];
  let scheduled: Scheduled[] = [];
  let digest = demoDigest(channels, messages, replies);
  /** Adresse pour laquelle une clé est confirmée (#1023) ; la clé elle-même n'existe nulle part dans la démo. */
  let digestKeyFor = digest.config?.service.baseUrl ?? null;
  /** Change à chaque nouvelle attente de la fenêtre de confirmation : une décision ne vaut que pour la sienne. */
  let digestToken = 0;
  /** `?refus-synthese-cle` : décisions de la fenêtre encore à refuser. */
  let digestKeyRefusals = DIGEST_FLAGS.keyRefused ? 1 : 0;
  /** `?refus-synthese-canal` : « Ajouter » encore à refuser. */
  let digestRoomRefusals = DIGEST_FLAGS.roomRefused ? 1 : 0;
  /** L'état rangé, avec ses listes de canaux recalculées, annoncé comme le fait le moteur (`changed`). */
  const digestChanged = (next: DigestState) => {
    const config = next.config;
    digest = demoDigestRooms(channels, {
      ...next,
      hasKey: !!config && digestKeyFor === config.service.baseUrl,
    });
    handlers?.digest(digest);
    return digest;
  };
  /**
   * La fenêtre de confirmation de `url`, simulée : l'adresse attend, puis la décision arrive
   * seule. Confirmée, la clé (fictive) sert cette adresse ; refusée, l'attente est oubliée et la
   * clé confirmée reste celle d'avant.
   */
  const digestKeyWindow = (url: string) => {
    const token = ++digestToken;
    window.setTimeout(() => {
      if (token !== digestToken || digest.pendingAddress !== url) return;
      if (digestKeyRefusals > 0) digestKeyRefusals--;
      else {
        digestKeyFor = url;
        // Une clé confirmée arrête ce qui tourne, comme de nouveaux réglages.
        digestHalted();
      }
      // La clé et le modèle arrivent ensemble (#1670) ; un modèle déjà choisi reste, et un service
      // qui refuse la clé n'en propose aucun.
      const { config } = digest;
      const choose = digestKeyFor === url && config?.service.baseUrl === url && !config.service.model && !DIGEST_FLAGS.serviceRefused;
      const model = choose ? demoSuggested("") : null;
      digestChanged({
        ...digest,
        pendingAddress: null,
        config: config && model !== null ? { ...config, service: { ...config.service, model } } : config,
      });
    }, DEMO_KEY_WINDOW);
  };
  /** `?synthese-illisible` : lectures que le moteur rate encore (le lancement, puis un « Réessayer »), sauf effacement. */
  let digestUnreadable = DIGEST_FLAGS.unreadable ? 2 : 0;
  /** Le moteur de synthèse : déjà là quand la Synthèse est activée d'office. */
  let engine: Engine = {
    supported: !DIGEST_FLAGS.noEngine,
    version: "0.0.0-demo",
    size: DEMO_ENGINE_SIZE,
    installed: DIGEST !== null && !DIGEST_FLAGS.engineAbsent,
  };
  let engineInstalls = 0;
  /** Arrête l'aperçu en cours, s'il y en a un. */
  let stopPreview: (() => void) | null = null;
  /** Arrête l'exécution d'« Actualiser » en cours, s'il y en a une. */
  let stopRun: (() => void) | null = null;
  /** De nouveaux réglages, une nouvelle clé confirmée, un canal ajouté ou écarté : ce qui tourne s'arrête (`digest_rescheduled`). */
  const digestHalted = () => {
    stopPreview?.();
    stopRun?.();
  };
  // Mon compte : photos envoyées (adresse `mxc://demo/photo-…` → image locale) et liste rouge.
  const photos = new Map<string, string>();
  let redList = false;

  // Messages épinglés par canal : visio du canal et signets.
  const pins: Record<string, string[]> = { migration: ["$m0", "$m8"], produit: ["$p0"] };
  // `?epingles-retardes` : ce qui est retenu, par canal, jusqu'aux événements « epingles » et
  // « epingles-complets ».
  const heldPins = new Map<string, PinsUpdate>();
  if (PINS_HELD) {
    // La liste sans son dernier épinglé, comme quand un épinglé tarde à arriver : dans la démo,
    // la salle du canal « migration-tchap » est épinglée en premier, elle reste.
    window.addEventListener("epingles", () => {
      for (const update of heldPins.values()) {
        handlers?.pins({ ...update, items: update.items.slice(0, -1), complete: false });
      }
    });
    window.addEventListener("epingles-complets", () => {
      for (const update of heldPins.values()) handlers?.pins(update);
      heldPins.clear();
    });
  }

  // Sections personnelles, au format d’Element (voir src-tauri/src/sections.rs).
  let sections = demoSections();
  let sectionOrder = [MIGRATION, "channels", "dms"];
  let teamOrder: string[] = [];
  /** Une équipe jamais déplacée vient après les autres, à sa place. */
  const placeOf = (id: string) => (teamOrder.includes(id) ? teamOrder.indexOf(id) : teamOrder.length);

  const later = (fn: () => void) => window.setTimeout(fn, 0);
  // Comme le moteur : une étiquette de section supprimée ne range plus rien.
  const snapshot = () => {
    const all = roomsNow();
    // Comme le moteur (#1139) : l’ancien canal sort de la liste quand la suite est rejointe.
    const old = (c: Channel) => !!c.replacedBy && all.channels.some((x) => x.id === c.replacedBy);
    return { ...all, channels: all.channels.filter((c) => !old(c)), replaced: all.channels.filter(old) };
  };
  const roomsNow = () => ({
    teams: [...TEAMS, ...joinedTeams]
      .sort((a, b) => placeOf(a.id) - placeOf(b.id))
      .map((t) => ({ ...t })),
    teamInvites: teamInvites.map((t) => ({ ...t })),
    channels: channels.map((c) => ({
      ...c,
      section: sections.some((x) => x.id === c.section) ? c.section : null,
      // Comme le moteur : un canal coupé n’a ni non-lu ni mention.
      ...(c.notify === "mute" && { unread: false, mentions: 0 }),
    })),
    sections: sections.map((x) => ({ ...x })),
    sectionOrder: [...sectionOrder],
  });
  // Un canal n’est qu’à une place : Favoris, Basse priorité ou une section.
  const placeIn = (roomId: string, target: Placement) => {
    const c = channels.find((x) => x.id === roomId);
    if (!c) throw new Error("canal introuvable");
    c.favourite = target === "fav";
    c.lowPriority = target === "low";
    c.section = target === "fav" || target === "low" || target === "none" ? null : target;
  };

  // Équipe ou canal de la démo. Vous êtes simple membre de « Communauté dev »
  // et du canal « annonces », administrateur ailleurs.
  const place = (roomId: string) => {
    const team = TEAMS.find((t) => t.id === roomId);
    if (team) return { team, channel: undefined, seats: seatsOf(roomId, team.memberCount, team.canAddChannels ? "admin" : "member", false) };
    const channel = channels.find((c) => c.id === roomId);
    if (!channel) throw new Error("salon introuvable");
    const seats = seatsOf(
      roomId,
      channel.memberCount,
      channel.id === "annonces" ? "member" : "admin",
      !!channel.external,
      channel.peer,
    );
    return { team: undefined, channel, seats };
  };
  const myRoleIn = (seats: Seat[]) => seats.find((m) => m.userId === ME)?.role ?? "member";
  const emitRooms = () => handlers?.rooms(snapshot());
  /** Tous ceux qui s'étaient arrêtés plus haut lisent jusqu'au dernier message. */
  const readUpTo = (roomId: string) => {
    const list = messages[roomId] ?? [];
    const readers = list.flatMap((m) => m.readers);
    messages[roomId] = list.map((m, i) => {
      const here = i === list.length - 1 ? readers : [];
      return { ...m, readers: here, readersCount: here.length };
    });
    emitTimeline(roomId, null);
  };

  if (PASSING_CALL) {
    [1, 2, 0].forEach((participants, i) =>
      window.setTimeout(() => {
        const general = channels.find((c) => c.id === "general");
        if (general) general.callParticipants = participants;
        emitRooms();
      }, (i + 1) * 60_000),
    );
  }

  const teamInvites = TEAM_INVITATION ? [INVITED_TEAM] : [];
  let teamAnswerRefused = false;
  /** Répond à l'invitation à une équipe, si `id` en est une. */
  const answerTeam = (id: string, accept: boolean) => {
    const index = teamInvites.findIndex((t) => t.id === id);
    if (index < 0) return false;
    if (TEAM_INVITATION_REFUSED && !teamAnswerRefused) {
      teamAnswerRefused = true;
      throw new Error("Tchap ne répond pas.");
    }
    const [invite] = teamInvites.splice(index, 1);
    if (accept) joinedTeams.push({ id: invite.id, name: invite.name, avatar: null, memberCount: 12, canAddChannels: false });
    later(emitRooms);
    return true;
  };
  const joinedTeams: Team[] = [];
  // `?refus-signalement` : seul le premier signalement est refusé.
  let reportRefused = false;
  // Historique des modifications (#965) : les versions de chaque message modifié, la plus
  // récente d'abord. Un vrai serveur les garde ; la démo retient celles faites ici.
  const demoVersions: Record<string, MessageVersion[]> = {
    $n1: [
      { eventId: "$n1-v1", ts: todayAt("09:04"), body: "Je suis arrivée au séminaire, je vous attends à l’entrée.", original: false },
      { eventId: "$n1", ts: todayAt("09:02"), body: "Je suis arrivée au séminaire.", original: true },
    ],
  };
  // « Ouvrir Alpaga à l’ouverture de session » : décochée au départ, comme dans l’app.
  let autostart = false;
  // `?mise-a-jour` : qui suit l'avancée, et combien d'installations ont commencé.
  let updateProgress: ((progress: UpdateProgress) => void) | null = null;
  let updateInstalls = 0;

  // Vérification simulée : l'autre appareil accepte, puis confirme.
  let verifyTimers: number[] = [];
  const stopVerify = () => {
    verifyTimers.forEach((t) => window.clearTimeout(t));
    verifyTimers = [];
  };
  const step = (ms: number, fn: () => void) => verifyTimers.push(window.setTimeout(fn, ms));
  const randomEmojis = () =>
    Array.from({ length: 7 }, () => {
      const index = Math.floor(Math.random() * SAS_EMOJIS.length);
      return { index, symbol: SAS_EMOJIS[index][0], description: "" };
    });

  function threadInfo(rootEventId: string | null): ThreadInfo | null {
    const list = rootEventId ? replies[rootEventId] : undefined;
    if (!list?.length) return null;
    const last = list[list.length - 1];
    return { count: list.length, latestTs: last.ts, latestSender: last.senderName };
  }

  function findRoot(roomId: string, eventId: string): Message | undefined {
    return messages[roomId]?.find((m) => m.eventId === eventId);
  }

  // « Mes fils » : comme le serveur, les fils lancés par vous ou où vous avez
  // répondu. Celui-ci a des réponses après votre dernier accusé de lecture.
  const unreadByReceipt = new Set(["$x1"]);
  function participated(): ParticipatedThread[] {
    return Object.entries(messages).flatMap(([roomId, list]) =>
      list
        .filter(
          (m) =>
            m.eventId &&
            replies[m.eventId]?.length &&
            (m.own || replies[m.eventId].some((r) => r.own) || follows.some((f) => f.rootId === m.eventId && f.followed)),
        )
        .map((m) => ({
          roomId,
          root: { ...m, thread: threadInfo(m.eventId) },
          unread: unreadByReceipt.has(m.eventId!),
        })),
    );
  }

  function emitTimeline(roomId: string, threadRoot: string | null) {
    const items = threadRoot
      ? [findRoot(roomId, threadRoot), ...(replies[threadRoot] ?? [])].filter((m): m is Message => !!m)
      : (messages[roomId] ?? []).slice(-(shown[roomId] ?? 50)).map((m) => ({ ...m, thread: threadInfo(m.eventId) }));
    const atStart = !CHARGE || !!threadRoot || (messages[roomId] ?? []).length <= (shown[roomId] ?? 50);
    // Canal seulement : le premier message après la dernière position lue (#366).
    const from = threadRoot ? undefined : firstNew[roomId];
    const readMarker = from ? (items.find((m) => m.eventId === from)?.id ?? null) : null;
    handlers?.timeline({ roomId, threadRoot, items: CHARGE ? structuredClone(items) : items.map((m) => ({ ...m })), atStart, readMarker });
  }

  // Branche jetable (#1489) : un message de plus dans #historique-long. Tout est prêt et copié,
  // comme ce qui arrive du moteur, avant que l’essai ne chronomètre l’appel.
  if (CHARGE) {
    let arrived = 0;
    (window as unknown as { __arrivee: () => () => string }).__arrivee = () => {
      const m = { ...message(`arrive-${arrived++}`, "kb", "09:00", PHRASE), ts: Date.now() };
      messages.long.push(m);
      shown.long += 1;
      const items = structuredClone(messages.long.slice(-shown.long).map((x) => ({ ...x, thread: threadInfo(x.eventId) })));
      return () => {
        handlers?.timeline({ roomId: "long", threadRoot: null, items, atStart: true, readMarker: null });
        return m.id;
      };
    };
  }

  function findMessage(roomId: string, eventId: string): Message | undefined {
    return findRoot(roomId, eventId) ?? Object.values(replies).flat().find((m) => m.eventId === eventId);
  }

  // Comme sur Tchap : seuls les administrateurs du canal épinglent.
  function emitPins(roomId: string) {
    let canPin = false;
    try {
      canPin = PINS_ALLOWED || myRoleIn(place(roomId).seats) === "admin";
    } catch {
      // Salon inconnu de la démo.
    }
    const items = (pins[roomId] ?? []).map((id) => findMessage(roomId, id)).filter((m): m is Message => !!m);
    const update: PinsUpdate = { roomId, items: items.map((m) => ({ ...m })), canPin, complete: true };
    if (PINS_HELD) {
      // La première liste du moteur, avant sa lecture finie : vide, et pas finie.
      handlers?.pins({ roomId, items: [], canPin, complete: false });
      heldPins.set(roomId, update);
    } else handlers?.pins(update);
  }

  return {
    mode: "demo",
    avatarSrc: (mxc) =>
      photos.get(mxc) ??
      (mxc.startsWith("mxc://charge/") ? `/photos/a-${mxc.slice("mxc://charge/".length)}.png` : null) ??
      (mxc.startsWith("mxc://demo/") ? demoAvatar(mxc.slice("mxc://demo/".length)) : null),
    previewSrc: () => null,
    // La démo ne contacte aucun site. `?apercus` dans l’adresse (essais, maquettes) : tout lien
    // écrit reçoit un aperçu inventé, comme si le moteur avait lu sa page (#939).
    linkPreview: async (url) =>
      typeof location !== "undefined" && new URLSearchParams(location.search).has("apercus")
        ? { url, title: "Plan de migration vers Tchap", description: "Calendrier, étapes et questions fréquentes.", image: null }
        : null,
    mediaSrc: (eventId, full) =>
      /^\$photos-/.test(eventId)
        ? `/photos/${Number(eventId.slice("$photos-".length)) % 20}-${full ? "entiere" : TAILLE}.jpg`
        : (eventId === "$s1" ? demoPlan() : (demoSent[eventId]?.url ?? null)),
    mediaScan: (eventId) =>
      new Promise((resolve, reject) => {
        const scan = eventId.startsWith("$photos-") ? (["clean", 50] as [MediaVerdict, number]) : DEMO_SCANS[eventId];
        if (!scan) reject(new Error("pièce jointe inconnue"));
        else setTimeout(() => resolve(scan[0]), scan[1]);
      }),
    // La démo est sur Tchap : l’antivirus y décide.
    mediaAccept: async () => {
      throw new Error("sur Tchap, l’antivirus décide");
    },
    mediaSave: (eventId) =>
      new Promise((resolve, reject) => {
        const name = DEMO_FILES[eventId];
        if (!name) return reject(new Error("fichier bloqué par l’antivirus de Tchap"));
        // Comme le moteur : « nom (1).ext » quand le nom est déjà pris.
        const n = (demoSaves[eventId] = (demoSaves[eventId] ?? -1) + 1);
        setTimeout(() => resolve(n ? name.replace(/(\.[^.]*)?$/, ` (${n})$1`) : name), 500);
      }),
    mediaReveal: async () => {},
    // Téléphone : un chemin du cache, comme le moteur ; la feuille du système n’existe pas ici.
    mediaExport: (eventId) =>
      new Promise((resolve, reject) => {
        const name = DEMO_FILES[eventId];
        if (!name) return reject(new Error("fichier bloqué par l’antivirus de Tchap"));
        setTimeout(() => resolve(`/demo/cache/partage/${name}`), 300);
      }),
    mediaShare: async (eventId) => {
      if (!DEMO_FILES[eventId]) throw new Error("fichier bloqué par l’antivirus de Tchap");
    },
    mediaPlay: async (eventId) => {
      const sent = demoSent[eventId];
      if (!sent || !demoPlayable[eventId]) throw new Error("ni un son ni une vidéo");
      return sent.bytes;
    },
    mediaImage: async (eventId) => {
      const sent = demoSent[eventId];
      if (sent?.url) return sent.bytes;
      if (eventId !== "$s1") throw new Error("cette pièce jointe n’est pas une image");
      return demoPlanJpeg();
    },
    sessionState: async () => session,
    roomsSnapshot: async () => snapshot(),
    login: async () => {},
    otherServer: async () => null,
    loginPassword: async () => {},
    loginBrowser: async () => {},
    cancelLogin: async () => {},
    // Comme le moteur : une clé refusée ramène à l’écran de vérification, avec son erreur.
    recover: async (key) => {
      if (!UNVERIFIED) return;
      const refusal =
        navigator.onLine === false
          ? "Le serveur ne répond pas : la vérification n’a pas pu se terminer. Votre clé n’a pas été refusée. Vérifiez votre connexion, puis réessayez."
          : key.trim().startsWith("Es")
            ? null
            : "Clé de récupération incorrecte. Vérifiez-la et réessayez.";
      if (refusal) {
        // Comme le moteur : l’app déjà ouverte le reste.
        if (session.kind !== "ready") {
          session = { kind: "needsRecovery", userId: ME, error: refusal };
          handlers?.session(session);
        }
        throw new Error(refusal);
      }
      session = { kind: "ready", userId: ME, displayName: "Vous", avatar: null, verified: true };
      handlers?.session(session);
    },
    // Écran de secours, « Ouvrir quand même ».
    openAnyway: async () => {
      session = { kind: "ready", userId: ME, displayName: "Vous", avatar: null, verified: true };
      handlers?.session(session);
    },
    // « Plus tard » : la session s’ouvre sans être vérifiée.
    skipRecovery: async () => {
      if (!UNVERIFIED || session.kind !== "needsRecovery") return;
      session = { kind: "ready", userId: ME, displayName: "Vous", avatar: null, verified: false };
      handlers?.session(session);
    },
    verificationStart: async () => {
      stopVerify();
      step(0, () => handlers?.verification({ stage: "requested" }));
      step(1800, () => handlers?.verification({ stage: "accepted" }));
      step(2600, () => handlers?.verification({ stage: "emojis", emojis: randomEmojis() }));
    },
    verificationAccept: async () => {
      stopVerify();
      step(800, () => handlers?.verification({ stage: "emojis", emojis: randomEmojis() }));
    },
    verificationConfirm: async () => {
      stopVerify();
      handlers?.verification({ stage: "confirmed" });
      step(1200, () => handlers?.verification({ stage: "done" }));
      step(2400, () => {
        const avatar = session.kind === "ready" ? session.avatar : null;
        session = { kind: "ready", userId: ME, displayName: "Vous", avatar, verified: true };
        handlers?.session(session);
      });
    },
    verificationMismatch: async () => {
      stopVerify();
      handlers?.verification({
        stage: "cancelled",
        reason: "Les emojis ne correspondaient pas : par sécurité, la vérification est annulée.",
      });
    },
    verificationCancel: async () => stopVerify(),
    // Un onglet de navigateur ne se ferme pas d'ici.
    quit: async () => {},
    logout: async () => {
      session = { kind: "loggedOut", error: null };
      later(() => handlers?.session(session));
    },
    timelineOpen: async (roomId, threadRoot) => {
      if (ARRIVALS) {
        // La dernière conversation ouverte (canal ou fil) reçoit les messages.
        window.clearInterval(arrivals);
        arrivals = window.setInterval(() => {
          const sent: Message = {
            ...message(`arrivee${++counter}`, "kb", "00:00", `Message arrivé pendant la lecture, n° ${counter}.`),
            ts: Date.now(),
          };
          if (threadRoot) (replies[threadRoot] ??= []).push(sent);
          else (messages[roomId] ??= []).push(sent);
          emitTimeline(roomId, threadRoot);
        }, ARRIVAL_EVERY);
      }
      later(() => {
        emitTimeline(roomId, threadRoot);
        if (!threadRoot) emitPins(roomId);
        // `?ecrit=N` dans l’adresse (essais, maquettes) : N collègues écrivent dans le canal
        // « général », pour voir la ligne « … écrit… » sous sa zone de saisie (#605, #939).
        const writers =
          typeof location !== "undefined" ? Number(new URLSearchParams(location.search).get("ecrit")) : 0;
        if (writers > 0 && roomId === "general" && !threadRoot)
          handlers?.typing({ roomId, names: ["kb", "sm", "tg", "ml"].slice(0, writers).map((who) => PEOPLE[who]) });
        // Les fils du canal sont « chargés » aussi : mentions et recherche les voient.
        if (!threadRoot)
          (messages[roomId] ?? []).forEach((m) => m.eventId && replies[m.eventId] && emitTimeline(roomId, m.eventId));
      });
    },
    // Quitter un canal : tout y est lu (#366).
    timelineClose: async (roomId, threadRoot) => {
      // Le moteur, lui, rouvre un canal sur ses derniers messages.
      if (!threadRoot) delete shown[roomId];
      if (!threadRoot) delete firstNew[roomId];
    },
    timelinePaginate: async (roomId, threadRoot) => {
      if (!CHARGE || threadRoot) return true;
      shown[roomId] = (shown[roomId] ?? 50) + 50;
      emitTimeline(roomId, null);
      return (messages[roomId] ?? []).length <= shown[roomId];
    },
    // Tout l’historique de la démo est chargé : le message visé y est déjà (#614).
    timelineFocus: async () => {},
    // Aller à une date (#968) : le premier message du canal à partir de cet instant.
    eventAt: async (roomId, ts) => {
      const first = (messages[roomId] ?? [])
        .filter((m) => m.eventId && m.ts >= ts)
        .sort((a, b) => a.ts - b.ts)[0];
      if (!first?.eventId) throw new Error("aucun message à partir de cette date.");
      return first.eventId;
    },
    timelinePaginateForward: async () => true,
    uploadLimit: async () => 20 * 1024 * 1024,
    // Dans un navigateur, c’est lui qui demande le micro (#964).
    allowMicrophone: async () => {},
    microphoneDone: async () => {},
    sendFile: (file, bytes) =>
      new Promise<SendOutcome>((resolve, reject) => {
        // Photo brute (DNG, TIFF, CR3) : comme le moteur, qui ne sait pas la nettoyer
        // de sa position, la démo la retient jusqu’à l’accord de l’agent (#450).
        if (!file.sendUncleaned && /\.(dng|tiff?|cr3)$/i.test(file.name)) return resolve("uncleaned");
        let percent = 0;
        const step = () => {
          percent = Math.min(100, percent + 20);
          handlers?.uploadProgress({ id: file.id, percent });
          if (percent < 100) return void window.setTimeout(step, 120);
          // Comme un serveur qui refuse le fichier : pour voir la carte rouge.
          if (/^eicar/i.test(file.name)) return reject(new Error("fichier refusé par le serveur"));
          // Comme le moteur (`sent_type`) : seules les images que la page sait montrer partent en image.
          const image = PREVIEWABLE.has(file.mimetype);
          // Le SDK envoie un son ou une vidéo en `m.audio` ou `m.video` (#779).
          const kind = image
            ? "image"
            : file.mimetype.startsWith("audio/")
              ? "audio"
              : file.mimetype.startsWith("video/")
                ? "video"
                : "file";
          const sent: Message = {
            ...attached(`me${++counter}`, "me", "00:00", kind, {
              name: file.name,
              size: bytes.byteLength,
              mimetype: file.mimetype || null,
              width: file.width,
              height: file.height,
            }),
            ts: Date.now(),
            highlighted: false,
          };
          const eventId = `$me${counter}`;
          DEMO_SCANS[eventId] = ["clean", 300];
          DEMO_FILES[eventId] = file.name;
          demoPlayable[eventId] = kind === "audio" || kind === "video";
          demoSent[eventId] = { url: image ? URL.createObjectURL(new Blob([bytes], { type: file.mimetype })) : null, bytes };
          if (file.threadRoot) (replies[file.threadRoot] ??= []).push(sent);
          else (messages[file.roomId] ??= []).push(sent);
          later(() => {
            emitTimeline(file.roomId, null);
            if (file.threadRoot) emitTimeline(file.roomId, file.threadRoot);
          });
          if (file.threadRoot) wroteInThread(file.threadRoot);
          resolve("sent");
        };
        window.setTimeout(step, 120);
      }),
    sendMessage: async (roomId, threadRoot, body, mentions, previews, replyTo) => {
      if (SLOW_SENDING !== null) await slowSending();
      if (REFUSED_SENDING) throw new Error("refus de la démo");
      // Réponse citée (#603) : le bloc de citation, comme le moteur le remplit (#602).
      const quoted = replyTo ? findMessage(roomId, replyTo) : undefined;
      const sent: Message = {
        ...message(`me${++counter}`, "me", "00:00", mentions ? mentions.plain : body),
        // Avec des mentions, comme le moteur : le texte brut garde « @Nom », le HTML a les liens.
        html: mentions ? mentionHtml(body) : null,
        ts: Date.now(),
        highlighted: false,
        // L’aperçu joint par la zone de saisie part avec le message, comme dans le moteur (#16).
        ...(previews?.length && {
          linkPreviews: previews.map(({ url, title, description }) => ({ url, title, description })),
        }),
        ...(replyTo && {
          replyTo: quoted
            ? {
                eventId: replyTo,
                sender: quoted.sender,
                senderName: quoted.senderName,
                excerpt: quotePreview(quoted.body).split(/\s+/).join(" ").slice(0, 200),
                state: "ready" as const,
              }
            : { eventId: replyTo, sender: null, senderName: null, excerpt: null, state: "missing" as const },
        }),
      };
      if (threadRoot) (replies[threadRoot] ??= []).push(sent);
      else (messages[roomId] ??= []).push(sent);
      later(() => {
        emitTimeline(roomId, null);
        if (threadRoot) emitTimeline(roomId, threadRoot);
      });
      if (threadRoot) wroteInThread(threadRoot);
      if (READING_ON && !threadRoot) window.setTimeout(() => readUpTo(roomId), READ_AFTER);
    },
    sendEmote: async (roomId, threadRoot, body) => {
      const sent: Message = { ...message(`me${++counter}`, "me", "00:00", body), kind: "emote", ts: Date.now() };
      if (threadRoot) (replies[threadRoot] ??= []).push(sent);
      else (messages[roomId] ??= []).push(sent);
      later(() => {
        emitTimeline(roomId, null);
        if (threadRoot) emitTimeline(roomId, threadRoot);
      });
      if (threadRoot) wroteInThread(threadRoot);
    },
    toggleReaction: async (roomId, threadRoot, eventId, key) => {
      const target = findMessage(roomId, eventId);
      if (!target) return;
      const existing = target.reactions.find((r) => r.key === key);
      const me = { userId: ME, name: PEOPLE.me };
      if (!existing) target.reactions = [...target.reactions, { key, count: 1, mine: true, senders: [me] }];
      else if (existing.mine)
        target.reactions = target.reactions
          .map((r) =>
            r.key === key
              ? { ...r, count: r.count - 1, mine: false, senders: r.senders.filter((s) => s.userId !== ME) }
              : r,
          )
          .filter((r) => r.count > 0);
      else
        target.reactions = target.reactions.map((r) =>
          r.key === key ? { ...r, count: r.count + 1, mine: true, senders: [...r.senders, me] } : r,
        );
      later(() => {
        emitTimeline(roomId, null);
        if (threadRoot) emitTimeline(roomId, threadRoot);
      });
    },
    editMessage: async (roomId, threadRoot, eventId, body, mentions) => {
      const target = findMessage(roomId, eventId);
      if (!target) throw new Error("message introuvable");
      const versions = (demoVersions[eventId] ??= [{ eventId, ts: target.ts, body: target.body, original: true }]);
      versions.unshift({
        eventId: `${eventId}-v${versions.length}`,
        ts: Date.now(),
        body: mentions ? mentions.plain : body,
        original: false,
      });
      Object.assign(target, {
        body: mentions ? mentions.plain : body,
        html: mentions ? mentionHtml(body) : null,
        edited: true,
      });
      later(() => {
        emitTimeline(roomId, null);
        if (threadRoot) emitTimeline(roomId, threadRoot);
      });
    },
    pollCreate: async (roomId, poll) => {
      const answers = poll.answers.map((a) => a.trim()).filter(Boolean);
      const sent: Message = {
        ...message(`me${++counter}`, "me", "00:00", poll.question.trim()),
        kind: "poll",
        ts: Date.now(),
        highlighted: false,
        poll: {
          question: poll.question.trim(),
          disclosed: poll.disclosed,
          maxSelections: Math.min(Math.max(1, poll.maxSelections), answers.length),
          answers: answers.map((text, i) => ({ id: `reponse-${i + 1}`, text, votes: 0, mine: false })),
          voters: 0,
          ended: false,
        },
      };
      (messages[roomId] ??= []).push(sent);
      later(() => emitTimeline(roomId, null));
    },
    pollEnd: async (roomId, threadRoot, pollId) => {
      const target = findMessage(roomId, pollId);
      if (!target?.poll) throw new Error("sondage introuvable");
      target.poll = { ...target.poll, ended: true };
      later(() => {
        emitTimeline(roomId, null);
        if (threadRoot) emitTimeline(roomId, threadRoot);
      });
    },
    // La démo n’a pas de serveur : le signalement ne va nulle part.
    reportMessage: async (roomId, eventId) => {
      if (!findMessage(roomId, eventId)) throw new Error("message introuvable");
      if (REPORT_REFUSED && !reportRefused) {
        reportRefused = true;
        throw new Error("Tchap ne répond pas.");
      }
    },
    messageVersions: async (roomId, eventId) => {
      const target = findMessage(roomId, eventId);
      if (!target) throw new Error("message introuvable");
      if (VERSIONS_REFUSED) throw new Error("Tchap ne répond pas.");
      return demoVersions[eventId] ?? [{ eventId, ts: target.ts, body: target.body, original: true }];
    },
    linkedMessage: async (roomId, eventId) => {
      const target = findMessage(roomId, eventId);
      if (!target || target.kind === "redacted") return null;
      const { sender, senderName, senderAvatar, ts } = target;
      const excerpt = quotePreview(target.body).split(/\s+/).join(" ").slice(0, 200);
      const threadRoot = Object.keys(replies).find((root) => replies[root].includes(target)) ?? null;
      return { sender, senderName, senderAvatar, excerpt, ts, threadRoot };
    },
    // Transfert (#616) : une copie du message, envoyée par l’utilisateur, sans réactions ni fil.
    forwardMessage: async (roomId, _threadRoot, eventId, toRoomId) => {
      const source = findMessage(roomId, eventId);
      if (!source) throw new Error("message introuvable");
      const copy = message(`me${++counter}`, "me", "00:00", source.body);
      const sent: Message = { ...copy, html: source.html, kind: source.kind, attachment: source.attachment, ts: Date.now(), highlighted: false };
      if (copy.eventId && DEMO_FILES[eventId]) DEMO_FILES[copy.eventId] = DEMO_FILES[eventId];
      if (copy.eventId && demoSent[eventId]) demoSent[copy.eventId] = demoSent[eventId];
      (messages[toRoomId] ??= []).push(sent);
      later(() => emitTimeline(toRoomId, null));
    },
    pollVote: async (roomId, threadRoot, pollId, answers) => {
      const target = findMessage(roomId, pollId);
      if (!target?.poll || target.poll.ended) throw new Error("sondage clos");
      const voted = target.poll.answers.some((a) => a.mine);
      const next = target.poll.answers.map((a) => {
        const mine = answers.includes(a.id);
        return { ...a, mine, votes: a.votes - (a.mine ? 1 : 0) + (mine ? 1 : 0) };
      });
      const voters = target.poll.voters + (voted ? 0 : 1) - (answers.length === 0 && voted ? 1 : 0);
      target.poll = { ...target.poll, answers: next, voters };
      later(() => {
        emitTimeline(roomId, null);
        if (threadRoot) emitTimeline(roomId, threadRoot);
      });
    },
    // Fichiers d’un canal (#671) : la démo a tout son historique en mémoire.
    roomFiles: async (roomId) => {
      const withFiles = (list: Message[]) => list.filter((m) => m.attachment);
      const root = withFiles(messages[roomId] ?? []).map((message) => ({ message, threadRoot: null }));
      const inThreads = (messages[roomId] ?? []).flatMap((r) =>
        r.eventId ? withFiles(replies[r.eventId] ?? []).map((message) => ({ message, threadRoot: r.eventId })) : [],
      );
      const files = [...root, ...inThreads].sort((x, y) => y.message.ts - x.message.ts);
      const oldest = Math.min(...(messages[roomId] ?? []).map((m) => m.ts));
      return { roomId, files, atStart: true, searchedSince: Number.isFinite(oldest) ? oldest : null };
    },
    redactMessage: async (roomId, threadRoot, eventId) => {
      const target = findMessage(roomId, eventId);
      if (!target) throw new Error("message introuvable");
      Object.assign(target, { kind: "redacted", body: "Message supprimé", html: null, reactions: [], edited: false });
      later(() => {
        emitTimeline(roomId, null);
        if (threadRoot) emitTimeline(roomId, threadRoot);
      });
    },
    // La démo accepte tout : aucun message n’y est refusé.
    resendMessage: async () => {},
    discardMessage: async () => {},
    // Comme sur Tchap : chacun supprime ses messages, les administrateurs ceux des autres.
    roomRights: async (roomId) => {
      let admin = false;
      try {
        admin = myRoleIn(place(roomId).seats) === "admin";
      } catch {
        // Salon inconnu de la démo.
      }
      return { canRedactOwn: true, canRedactOthers: admin };
    },
    savedList: async () => saved,
    // La démo garde tout son historique chargé : ses mentions s’y trouvent déjà.
    mentionsList: async () => [],
    // Pas d’index dans la démo : la recherche porte sur ses messages, tous chargés.
    searchMessages: async () => ({ hits: [], partial: false }),
    searchIndexState: async () => ({ kind: "none" }),
    // Rappels (#661), en mémoire : la démo n’en montre pas la bannière.
    remindersList: async () => [...reminders],
    reminderAdd: async (reminder) => {
      reminders = [...reminders.filter((r) => r.key !== reminder.key), reminder].sort((a, b) => a.at - b.at);
      return [...reminders];
    },
    reminderRemove: async (key) => {
      reminders = reminders.filter((r) => r.key !== key);
      return [...reminders];
    },
    // Messages programmés (#1776) : la démo les garde, sans les envoyer seule.
    scheduledList: async () => [...scheduled],
    scheduledAdd: async (message) => {
      const added: Scheduled = { ...message, key: `later-${++counter}`, fate: "waiting", reason: null, asksRoom: false };
      scheduled = [...scheduled, added].sort((a, b) => a.at - b.at);
      return [...scheduled];
    },
    scheduledRemove: async (key) => {
      scheduled = scheduled.filter((m) => m.key !== key);
      return [...scheduled];
    },
    async scheduledSendNow(key) {
      const message = scheduled.find((m) => m.key === key);
      if (!message) throw new Error("Ce message est déjà parti, ou en train de partir.");
      scheduled = scheduled.filter((m) => m !== message);
      await this.sendMessage(message.roomId, message.threadRoot, message.markdown, message.mentions);
      return [...scheduled];
    },
    // Synthèse (#1022), en mémoire : rien ne sort de la page, les synthèses sont écrites d'avance.
    digestState: async () => {
      if (digestUnreadable-- > 0) throw new Error("synthèses rangées illisibles : invalid type: string, expected a sequence.");
      return digest;
    },
    digestSeen: async (ts) => {
      digest = { ...digest, seen: Math.max(digest.seen, ts) };
      return digest;
    },
    digestRunNow: async () => {
      const tell = (next: DigestState) => {
        digest = next;
        handlers?.digest(digest);
      };
      tell({ ...digest, running: true });
      // Comme le moteur : la place est prise et annoncée avant que les réglages soient lus.
      if (!digest.enabled) {
        tell({ ...digest, running: false });
        throw new Error("La synthèse n'est pas activée.");
      }
      const stopped = new Promise<"stopped">((resolve) => {
        stopRun = () => resolve("stopped");
      });
      const ended = await Promise.race([pause(600), stopped]);
      stopRun = null;
      // Arrêtée par de nouveaux réglages, une clé ou un canal : rien n'est noté, la commande échoue.
      if (ended === "stopped") {
        tell({ ...digest, running: false });
        throw new Error(DEMO_STOPPED);
      }
      // Sans clé confirmée pour l'adresse des réglages : l'échec est noté, comme le moteur.
      if (!digest.hasKey) {
        tell({ ...digest, running: false, lastRun: { ts: Date.now(), error: DEMO_NO_CONFIRMED_KEY, found: false } });
        return digest;
      }
      if (!digest.config?.service.model) {
        tell({ ...digest, running: false, lastRun: { ts: Date.now(), error: DEMO_NO_MODEL, found: false } });
        return digest;
      }
      // Toujours après la dernière synthèse, même si la démo tourne avant l'heure de ses messages.
      const ts = Math.max(Date.now(), ...digest.entries.map((e) => e.ts + 60_000));
      // Un échec de l'exécution n'est pas une erreur de la commande : il est noté, et l'état est rendu.
      if (DIGEST === "failing") {
        tell({ ...digest, running: false, lastRun: { ts, error: DIGEST_REFUSAL, found: false } });
        return digest;
      }
      const last = digest.lastRun?.ts ?? ts;
      // Activée par l'assistant, la Synthèse de la démo écrit comme celle de `?synthese`.
      const writes = DIGEST === "full" || (DIGEST === null && DIGEST_FLAGS.setup);
      const fresh = writes ? [demoFreshDigest(channels, messages, last, ts)] : [];
      tell({
        ...digest,
        running: false,
        entries: [...digest.entries, ...fresh],
        lastRun: { ts, error: null, found: fresh.length > 0 },
      });
      return digest;
    },
    // Assistant et réglages (#1023), en mémoire : aucune adresse n'est appelée, aucune clé n'existe.
    digestConfigure: async (config) => {
      await pause(300);
      if (DIGEST_FLAGS.configRefused) throw new Error("le service de synthèse a refusé ces réglages.");
      const checked = demoChecked(config, channels, digest.config);
      if ("refusal" in checked) throw new Error(checked.refusal);
      const url = checked.config.service.baseUrl;
      // Un modèle rangé ne s'efface pas tant que la clé de son adresse est là, comme dans le moteur.
      const chosen = digest.config?.service.baseUrl === url && !!digest.config.service.model;
      if (digestKeyFor === url && chosen && !checked.config.service.model) throw new Error("Modèle refusé\u00a0: il est vide.");
      // De nouveaux réglages arrêtent ce qui tourne : un aperçu en cours est refusé.
      digestHalted();
      // Une adresse autre que la confirmée attend la fenêtre ; déjà en attente (une nouvelle clé
      // demandée pour l’adresse confirmée), elle garde son attente, comme le moteur.
      const waits = digestKeyFor !== url || digest.pendingAddress === url;
      const pendingAddress = waits ? url : null;
      const opens = waits && digest.pendingAddress !== url;
      const next = digestChanged({ ...digest, available: true, enabled: true, pendingAddress, config: checked.config });
      if (opens) digestKeyWindow(url);
      return next;
    },
    digestRequestKey: async () => {
      await pause(100);
      const config = digest.config;
      if (!config) throw new Error("La synthèse n'est pas activée\u00a0: aucune clé n'est à saisir.");
      const url = config.service.baseUrl;
      const next = digest.pendingAddress === url ? digest : digestChanged({ ...digest, pendingAddress: url });
      digestKeyWindow(url);
      return next;
    },
    digestRoomInclude: async (roomId) => {
      await pause(100);
      if (digestRoomRefusals > 0) {
        digestRoomRefusals--;
        throw new Error(`Canal «\u00a0${roomId}\u00a0» refusé\u00a0: sa règle d'accès n'est pas encore connue. Réessayez dans un instant.`);
      }
      const refused = demoRoomRefusal(channels, roomId);
      if (refused) throw new Error(refused);
      const scope = digest.config?.scope;
      if (!digest.config || scope?.kind !== "all") throw new Error(`Canal «\u00a0${roomId}\u00a0» refusé\u00a0: la synthèse ne lit pas «\u00a0Tous les canaux\u00a0».`);
      if (scope.rooms.includes(roomId)) return digest;
      const rooms = [...scope.rooms, roomId].sort();
      digestHalted();
      return digestChanged({ ...digest, config: { ...digest.config, scope: { ...scope, rooms, dismissed: scope.dismissed.filter((id) => id !== roomId) } } });
    },
    digestRoomDismiss: async (roomId) => {
      await pause(100);
      const scope = digest.config?.scope;
      if (!digest.config || scope?.kind !== "all") throw new Error(`Canal «\u00a0${roomId}\u00a0» refusé\u00a0: la synthèse ne lit pas «\u00a0Tous les canaux\u00a0».`);
      if (scope.dismissed.includes(roomId)) return digest;
      if (!scope.rooms.includes(roomId)) {
        const refused = demoRoomRefusal(channels, roomId);
        if (refused) throw new Error(refused);
      }
      const rooms = scope.rooms.filter((id) => id !== roomId);
      const dismissed = [...scope.dismissed, roomId].sort();
      digestHalted();
      return digestChanged({ ...digest, config: { ...digest.config, scope: { ...scope, rooms, dismissed } } });
    },
    digestDisable: async () => {
      await pause(300);
      if (DIGEST_FLAGS.configRefused) throw new Error("les données de la Synthèse n’ont pas pu être effacées.");
      digestHalted();
      digestKeyFor = null;
      digestToken++;
      digestUnreadable = 0;
      return digestChanged({
        ...digest,
        available: true,
        enabled: false,
        pendingAddress: null,
        config: null,
        entries: [],
        running: false,
        lastRun: null,
        seen: 0,
      });
    },
    digestModels: async (baseUrl, model) => {
      await pause(300);
      const checkedUrl = demoCheckedUrl(baseUrl);
      if ("refusal" in checkedUrl) throw new Error(checkedUrl.refusal);
      // Seule la clé confirmée pour cette adresse sert : la page n'en donne jamais.
      if (digestKeyFor !== checkedUrl.url) throw new Error(DEMO_NO_CONFIRMED_KEY);
      if (DIGEST_FLAGS.serviceRefused) throw new Error("le service a refusé la clé (401).");
      return { models: [...DEMO_MODELS, ...(DIGEST_FLAGS.noDeepseek ? [] : DEMO_DEEPSEEK)], suggested: demoSuggested(model) };
    },
    digestPreview: async (config) => {
      if (!engine.installed) throw new Error("le moteur de synthèse n’est pas téléchargé.");
      const checked = demoChecked(config, channels, digest.config);
      if ("refusal" in checked) throw new Error(checked.refusal);
      if (!checked.config.service.model) throw new Error(DEMO_NO_MODEL);
      if (digestKeyFor !== checked.config.service.baseUrl) throw new Error(DEMO_NO_CONFIRMED_KEY);
      const stopped = new Promise<never>((_, reject) => {
        stopPreview = () => reject(new Error(DEMO_STOPPED));
      });
      try {
        await Promise.race([pause(600), stopped]);
      } finally {
        stopPreview = null;
      }
      if (DIGEST_FLAGS.serviceRefused) throw new Error("le service a refusé la clé (401).");
      const now = Date.now();
      const entry = demoFreshDigest(channels, messages, now - 24 * 3_600_000, now);
      // Seuls les canaux lus le sont : sans eux, rien à signaler.
      const { rooms } = checked.config.scope;
      const items = entry.items.filter((item) => item.sources.every((source) => rooms.includes(source.roomId)));
      if (items.length === 0) return null;
      const sources = items.flatMap((item) => item.sources);
      return {
        ...entry,
        id: `essai-${now}`,
        items,
        rooms: new Set(sources.map((source) => source.roomId)).size,
        messages: sources.length,
      };
    },
    iterionState: async () => engine,
    iterionInstall: () =>
      new Promise<Engine>((resolve, reject) => {
        if (!engine.supported) return reject(new Error("pas de moteur de synthèse pour ce système."));
        if (engine.installed) return resolve(engine);
        const total = engine.size;
        const failing = DIGEST_FLAGS.downloadRefused && ++engineInstalls === 1;
        const steps = failing ? [0.25, 0.5] : [0.25, 0.5, 0.75, 1];
        steps.forEach((part, i) =>
          window.setTimeout(() => handlers?.iterionProgress({ downloaded: total * part, total }), 300 * (i + 1)),
        );
        window.setTimeout(
          () => {
            if (failing) return reject(new Error("le téléchargement du moteur de synthèse a été interrompu."));
            engine = { ...engine, installed: true };
            resolve(engine);
          },
          300 * (steps.length + 1),
        );
      }),
    savedAdd: async (entry) => {
      saved = [entry, ...saved.filter((x) => x.key !== entry.key)];
      return saved;
    },
    savedRemove: async (key) => {
      saved = saved.filter((x) => x.key !== key);
      return saved;
    },
    // Rien à reprendre : l’ancienne liste était celle d’un compte, pas de la démo.
    savedImport: async () => saved,
    pinLink: async (roomId, url, title, replace) => {
      const sent: Message = {
        ...message(`me${++counter}`, "me", "00:00", title ? `${title} : ${url}` : url),
        html: title ? `<a href="${escapeHtml(url)}">${escapeHtml(title)}</a>` : null,
        ts: Date.now(),
        highlighted: false,
      };
      (messages[roomId] ??= []).push(sent);
      pins[roomId] = [...(pins[roomId] ?? []).filter((id) => id !== replace), `$${sent.id}`];
      later(() => {
        emitTimeline(roomId, null);
        emitPins(roomId);
      });
      return `$${sent.id}`;
    },
    setPinned: async (roomId, eventId, pinned) => {
      const others = (pins[roomId] ?? []).filter((id) => id !== eventId);
      pins[roomId] = pinned ? [...others, eventId] : others;
      later(() => emitPins(roomId));
    },
    markRead: async (roomId, threadRoot) => {
      if (threadRoot) {
        unreadByReceipt.delete(threadRoot);
        const holder = channels.find((c) => c.id === roomId && c.unreadThreads.includes(threadRoot));
        if (holder) {
          holder.unreadThreads = holder.unreadThreads.filter((id) => id !== threadRoot);
          later(emitRooms);
        }
        return;
      }
      const target = channels.find((c) => c.id === roomId);
      if (target && (target.unread || target.mentions || target.unreadCount)) {
        target.unread = false;
        target.mentions = 0;
        target.unreadCount = 0;
        later(emitRooms);
      }
    },
    draftLoad: async (roomId, threadRoot) => drafts.load(roomId, threadRoot),
    draftSave: async (roomId, threadRoot, draft) => drafts.save(roomId, threadRoot, draft),
    directDrafts: async () => directDrafts.list(),
    directDraftSave: async (person, text) => directDrafts.save(person, text),
    browse: async (spaceId): Promise<BrowseItem[]> =>
      [...channels, ...browseOnly]
        .filter((c) => c.teamIds.includes(spaceId) && (c.kind === "team" || c.kind === "forum"))
        .map((c) => ({
          id: c.id,
          name: c.name,
          avatar: c.avatar,
          topic: c.topic,
          memberCount: c.memberCount,
          joined: channels.includes(c),
          kind: "team" as const,
          via: [],
        })),
    join: async (roomId) => {
      if (answerTeam(roomId, true)) return;
      // Une invitation acceptée : le canal est rejoint, à sa place dans la liste.
      const invitation = channels.find((c) => c.id === roomId && c.invited);
      if (invitation) {
        invitation.invited = false;
        invitation.memberCount += 1;
        later(emitRooms);
        return;
      }
      const index = browseOnly.findIndex((c) => c.id === roomId);
      if (index >= 0) {
        channels.push({ ...browseOnly[index], memberCount: browseOnly[index].memberCount + 1 });
        browseOnly.splice(index, 1);
        later(emitRooms);
        // Comme le moteur à chaque liste des salons : les canaux de la Synthèse sont recalculés et annoncés.
        later(() => digestChanged(digest));
      }
    },
    setMarkedUnread: async (roomId, unread) => {
      const target = channels.find((c) => c.id === roomId);
      if (target) {
        target.unread = unread;
        later(emitRooms);
      }
    },
    typing: async () => {},
    ignoredUsers: async () => [...ignoredUsers].sort((a, b) => a.localeCompare(b)),
    setUserIgnored: async (userId, ignored) => {
      if (ignored) ignoredUsers.add(userId);
      else ignoredUsers.delete(userId);
      return [...ignoredUsers].sort((a, b) => a.localeCompare(b));
    },
    leave: async (roomId) => {
      if (answerTeam(roomId, false)) return;
      const index = channels.findIndex((c) => c.id === roomId);
      if (index >= 0) {
        browseOnly.push(channels[index]);
        channels.splice(index, 1);
        later(emitRooms);
        // Quitté, un canal sort des réglages de la Synthèse (`follow_rooms`) : rejoint de nouveau, il attend un geste.
        later(() => {
          const config = digest.config;
          const rooms = config?.scope.rooms.filter((id) => id !== roomId);
          digestChanged(config && rooms ? { ...digest, config: { ...config, scope: { ...config.scope, rooms } } } : digest);
        });
      }
    },
    members: async (roomId): Promise<Members> => {
      const { channel, seats } = place(roomId);
      await pause(250);
      const mine = myRoleIn(seats);
      const direct = channel?.kind === "dm";
      return {
        members: seats.map((m) => {
          const other = m.userId !== ME;
          return {
            ...m,
            canChangeRole: other && !m.external && mine === "admin" && m.role !== "admin",
            canRemove: other && RANK[mine] > RANK[m.role],
          };
        }),
        canInvite: !direct && mine !== "member",
        externalAllowed: !!channel?.external,
        direct,
        canOpenToExternals: !!channel && !direct && !channel.external && channel.kind !== "forum" && mine === "admin",
        myRole: mine,
        // Comme sur Tchap : « @room » pour les modérateurs et les administrateurs.
        canMentionRoom: mine !== "member",
      };
    },
    knownPeople: async (roomIds): Promise<Person[]> => {
      const known = new Map<string, Person>();
      for (const { userId, name, avatar, external, invited } of roomIds.flatMap((id) => place(id).seats))
        if (userId !== ME && !invited && !ignoredUsers.has(userId)) known.set(userId, { userId, name, avatar, email: null, external });
      return [...known.values()];
    },
    sharedRooms: async (userId, roomIds) => ({
      // Les membres de la démo ne sont que quelques-uns : qui a écrit dans un canal y est aussi.
      roomIds: roomIds.filter(
        (id) =>
          place(id).seats.some((m) => m.userId === userId && !m.invited) || messages[id]?.some((m) => m.sender === userId),
      ),
      unsure: [],
    }),
    knownIgnored: async () => [...ignoredUsers],
    searchPeople: async (term): Promise<Person[]> => {
      const t = term.trim().toLowerCase();
      if (t.length < 2) return [];
      await pause(300);
      const at = t.indexOf("@");
      if (at > 0 && t.slice(at + 1).includes(".")) {
        // Adresses en .gouv.fr : agents ; les autres : externes, sans compte.
        const agent = /(^|\.)gouv\.fr$/.test(t.slice(at + 1));
        return [{ userId: agent ? `@${t.slice(0, at)}:demo` : null, name: t, avatar: null, email: t, external: !agent }];
      }
      const q = fold(t);
      return DIRECTORY.filter((p) => fold(p.name).includes(q));
    },
    personEmail: async (userId) => {
      await pause(200);
      // Comptes de la démo : une adresse fictive ; les externes n'en ont pas.
      const [local, server] = userId.replace(/^@/, "").split(":");
      return server === "demo" ? `${local}@example.org` : null;
    },
    invite: async (roomId, person) => {
      const { channel, seats } = place(roomId);
      await pause(400);
      if (person.external && !channel?.external) throw new Error("Tchap a refusé l’invitation : fermé aux externes.");
      if (person.userId && !seats.some((m) => m.userId === person.userId))
        seats.push({
          userId: person.userId,
          name: person.name,
          avatar: person.avatar,
          role: "member",
          invited: true,
          external: person.external,
        });
    },
    setRole: async (roomId, userId, role) => {
      const { seats } = place(roomId);
      await pause(250);
      const seat = seats.find((m) => m.userId === userId);
      if (seat) seat.role = role;
    },
    removeMember: async (roomId, userId) => {
      const { team, channel, seats } = place(roomId);
      await pause(250);
      const index = seats.findIndex((m) => m.userId === userId);
      if (index < 0) return;
      const [gone] = seats.splice(index, 1);
      if (!gone.invited) {
        if (team) team.memberCount -= 1;
        if (channel) channel.memberCount -= 1;
        later(emitRooms);
      }
    },
    roomSettings: async (roomId): Promise<RoomSettings> => {
      const { team, channel, seats } = place(roomId);
      await pause(150);
      const admin = myRoleIn(seats) === "admin";
      return {
        name: team?.name ?? channel?.name ?? "",
        topic: team ? (teamTopics[team.id] ?? "") : (channel?.topic ?? ""),
        canEditName: admin,
        canEditTopic: admin,
      };
    },
    updateRoomSettings: async (roomId, name, topic) => {
      const { team, channel } = place(roomId);
      await pause(300);
      if (!name.trim()) throw new Error("Donnez un nom.");
      if (team) {
        team.name = name.trim();
        teamTopics[team.id] = topic.trim();
      }
      if (channel) {
        channel.name = name.trim();
        channel.topic = topic.trim();
      }
      later(emitRooms);
    },
    openToExternals: async (roomId) => {
      const c = channels.find((x) => x.id === roomId);
      if (!c) throw new Error("salon introuvable");
      await pause(300);
      c.external = true;
      later(emitRooms);
    },
    createChannel: async (input: NewChannel) => {
      const id = `new-${++counter}`;
      channels.push(
        channel({
          id,
          teamIds: input.teamId ? [input.teamId] : [],
          name: input.name,
          kind: input.access,
          external: input.external,
          encrypted: input.access !== "forum",
          topic: input.topic,
          memberCount: 1,
          order: 0,
        }),
      );
      messages[id] = [];
      later(emitRooms);
      return { id, filed: true, already: false };
    },
    directRoom: async (userId) => channels.find((c) => c.kind === "dm" && c.peer === userId && !c.invited)?.id ?? null,
    groupRoom: async (userIds) => Object.keys(groups).find((id) => groups[id] === groupKey(userIds)) ?? null,
    markGroup: async (roomId, userIds) => {
      const c = channels.find((x) => x.id === roomId);
      if (!c) throw new Error("salon introuvable");
      c.kind = "group";
      groups[roomId] = groupKey(userIds);
      later(emitRooms);
    },
    // Comme Element : la conversation n’existe qu’au premier message.
    startDirect: async (userId, body) => {
      await pause(500);
      let c = channels.find((x) => x.kind === "dm" && x.peer === userId && !x.invited);
      if (!c) {
        const person = DIRECTORY.find((p) => p.userId === userId);
        c = channel({ id: `dm-new-${++counter}`, peer: userId, name: person?.name ?? userId, kind: "dm" });
        channels.push(c);
        messages[c.id] = [];
      }
      // La plus récente en tête des messages directs.
      for (const x of channels) if (x.kind === "dm" || x.kind === "group") x.order += 1;
      c.order = 0;
      const sent: Message = { ...message(`me${++counter}`, "me", "00:00", body.trim()), ts: Date.now(), highlighted: false };
      messages[c.id].push(sent);
      const id = c.id;
      later(() => {
        emitRooms();
        emitTimeline(id, null);
      });
      return id;
    },
    // Latence simulée : l’écran montre le changement avant la confirmation.
    createSection: async (name, teamId, roomIds) => {
      await pause(300);
      const id = `element.io.section.demo-${++counter}`;
      sections.push({ id, name: name.trim(), spaceId: teamId });
      const at = sectionOrder.indexOf("channels");
      sectionOrder.splice(at < 0 ? sectionOrder.length : at, 0, id);
      roomIds.forEach((roomId) => placeIn(roomId, id));
      later(emitRooms);
      return id;
    },
    renameSection: async (id, name) => {
      await pause(300);
      const section = sections.find((x) => x.id === id);
      if (!section) throw new Error("Cette section n’existe plus.");
      section.name = name.trim();
      later(emitRooms);
    },
    deleteSection: async (id) => {
      await pause(300);
      sections = sections.filter((x) => x.id !== id);
      sectionOrder = sectionOrder.filter((x) => x !== id);
      later(emitRooms);
    },
    setSectionOrder: async (order) => {
      await pause(300);
      const known = new Set(sectionOrder);
      sectionOrder = [...new Set([...order.filter((x) => known.has(x)), ...sectionOrder])];
      later(emitRooms);
    },
    setTeamOrder: async (teamIds) => {
      await pause(300);
      teamOrder = [...teamIds];
      later(emitRooms);
    },
    setChannelSection: async (roomId, target) => {
      await pause(300);
      placeIn(roomId, target);
      later(emitRooms);
    },
    setConversationHidden: async (roomId, hidden) => {
      await pause(300);
      const c = channels.find((x) => x.id === roomId);
      if (!c) throw new Error("canal introuvable");
      c.hidden = hidden;
      later(emitRooms);
    },
    setNotifyMode: async (roomId, mode) => {
      await pause(300);
      const c = channels.find((x) => x.id === roomId);
      if (!c) throw new Error("canal introuvable");
      if (NOTIFY_REFUSED) throw new Error("Tchap ne répond pas.");
      c.notify = mode;
      // Comme le moteur : le réglage de @room ne survit pas à une sourdine.
      if (mode === "mute") c.ignoreRoomMention = false;
      later(emitRooms);
      return true;
    },
    setRoomMentionIgnored: async (roomId, ignored) => {
      await pause(300);
      const c = channels.find((x) => x.id === roomId);
      if (!c) throw new Error("canal introuvable");
      if (NOTIFY_REFUSED) throw new Error("Tchap ne répond pas.");
      if (ignored && c.notify === "mute") throw new Error("ce canal est en sourdine");
      c.ignoreRoomMention = ignored;
      later(emitRooms);
    },
    notificationPrefs: async () => {
      // Comme `prefs_view` du moteur : un son choisi disparu est oublié.
      if (soundGone && customSound) {
        customSound = null;
        notificationPrefs = { ...notificationPrefs, customSound: null };
      }
      return { ...notificationPrefs };
    },
    // La démo n’a pas de serveur : aucun abonnement push.
    pushers: async () => [],
    errorReports: async () => ({ ...reports }),
    setErrorReports: async (send) => {
      if (new URLSearchParams(location.search).get("rapports") === "disque-plein") throw new Error("disque plein");
      // Couper efface aussi le dernier rapport parti, comme le moteur.
      reports = { ...reports, choice: send, on: send, last: send ? reports.last : null };
      return { ...reports };
    },
    doNotDisturb: async () => (quiet && (quiet.until === null || quiet.until > Date.now()) ? quiet : null),
    setDoNotDisturb: async (next) => {
      quiet = next;
      return quiet;
    },
    setNotificationPrefs: async (prefs) => {
      // Comme le moteur : le volume borné, et le son choisi ne change que par ses commandes.
      const volume = Math.min(100, Math.max(0, Math.round(prefs.volume)));
      notificationPrefs = { ...prefs, volume, customSound: notificationPrefs.customSound, ownSound: true };
    },
    notificationSound: async () => {
      // Les mêmes messages que le moteur (`custom_sound`, notifications.rs).
      if (!customSound) throw new Error("Aucun son choisi\u00a0: les notifications jouent le son d’Alpaga.");
      if (soundGone) {
        customSound = null;
        notificationPrefs = { ...notificationPrefs, customSound: null };
        throw new Error("Le son choisi n’est plus là\u00a0: les notifications joueront le son d’Alpaga.");
      }
      soundGone = SOUND_GONE;
      return customSound.slice(0);
    },
    // Pas de journal en démo.
    notificationSoundFailed: async () => {},
    setNotificationSound: async (bytes, sound) => {
      customSound = bytes.slice(0);
      soundGone = false;
      // Le nom arrive nettoyé par la page (`soundName`), comme le moteur le garde.
      notificationPrefs = { ...notificationPrefs, customSound: { ...sound } };
      return { ...notificationPrefs };
    },
    resetNotificationSound: async () => {
      customSound = null;
      notificationPrefs = { ...notificationPrefs, customSound: null };
      return { ...notificationPrefs };
    },
    autostartEnabled: async () => autostart,
    setAutostart: async (enabled) => {
      if (AUTOSTART_REFUSED) throw new Error("le système a refusé.");
      autostart = enabled;
    },
    updateCheck: async () => {
      if (!UPDATE_OFFERED) return null;
      const needs = UPDATE_BLOCKED ? { minimum: "14", system: "13.6" } : null;
      return { version: DEMO_UPDATE, notes: DEMO_NOTES, needs };
    },
    updateInstall: () =>
      new Promise<void>((_, reject) => {
        const total = 40_000_000;
        // La première s'arrête à mi-chemin, assez longtemps pour lire 50 %.
        const failing = ++updateInstalls === 1;
        const steps = failing ? [0.5] : [0.25, 0.5, 0.75, 1];
        steps.forEach((part, i) =>
          window.setTimeout(() => updateProgress?.({ downloaded: total * part, total }), 300 * (i + 1)),
        );
        if (failing) window.setTimeout(() => reject(new Error("le téléchargement a été interrompu.")), 2500);
      }),
    updateMode: async () => (UPDATE_MANUAL ? "manual" : "auto"),
    onUpdateProgress: async (handler) => {
      updateProgress = handler;
      return () => {
        if (updateProgress === handler) updateProgress = null;
      };
    },
    notifyKeywords: async () => sortedKeywords(),
    addNotifyKeyword: async (keyword) => {
      // Les mêmes refus que le moteur (`keywords.rs`).
      const word = keyword.trim().replace(/\s+/g, " ");
      if (!word) throw new Error("Écrivez le mot à suivre.");
      if ([...word].length > 60) throw new Error("Un mot-clé fait 60 caractères au plus.");
      if (word.startsWith(".")) throw new Error("Un mot-clé ne commence pas par un point.");
      if (/[/\\]/.test(word)) throw new Error("Un mot-clé ne contient pas de barre oblique.");
      if (!keywords.includes(word)) keywords.push(word);
      return sortedKeywords();
    },
    removeNotifyKeyword: async (keyword) => {
      keywords = keywords.filter((k) => k !== keyword);
      return sortedKeywords();
    },
    // La démo tourne dans un navigateur : pas de notification système.
    testNotification: async () => {},
    account: async (): Promise<Account> => {
      if (session.kind !== "ready") throw new Error("non connecté");
      await pause(200);
      return {
        canSetName: false,
        canSetAvatar: true,
        redList,
        // Comme sur Tchap : la page de compte s’ouvre dans le navigateur.
        accountUrl: "https://auth.agent.social.tchap.gouv.fr/account/",
        accountActions: ["org.matrix.profile", "org.matrix.devices_list"],
        permalink: `https://matrix.to/#/${ME}`,
      };
    },
    setAvatar: async (data, mime) => {
      if (session.kind !== "ready") throw new Error("non connecté");
      await pause(500);
      const mxc = `mxc://demo/photo-${++counter}`;
      photos.set(mxc, URL.createObjectURL(new Blob([data.slice()], { type: mime })));
      session = { ...session, avatar: mxc };
      later(() => handlers?.session(session));
      return mxc;
    },
    removeAvatar: async () => {
      if (session.kind !== "ready") throw new Error("non connecté");
      await pause(300);
      session = { ...session, avatar: null };
      later(() => handlers?.session(session));
    },
    setRedList: async (hidden) => {
      await pause(300);
      redList = hidden;
    },
    setActiveRoom: async () => {},
    // Comme le moteur : la liste arrive un peu après, le temps de parcourir les salons.
    threadsParticipated: async () => {
      window.setTimeout(() => handlers?.participatedThreads({ items: participated(), loading: false, missing: THREADS_REFUSED }), 700);
      return { items: [], loading: true };
    },
    // La démo a déjà tous ses messages : rien à demander.
    threadsAll: async () => ({ items: [], loading: false, missing: THREADS_REFUSED }),
    threadFollows: async () => follows,
    threadFollow: async (roomId, rootId, followed) => {
      follows = [{ roomId, rootId, followed }, ...follows.filter((f) => f.rootId !== rootId)];
      later(() => handlers?.participatedThreads({ items: participated(), loading: false, missing: THREADS_REFUSED }));
      return follows;
    },
    threadsRefresh: async () => {
      later(() => handlers?.participatedThreads({ items: participated(), loading: false, missing: THREADS_REFUSED }));
    },
    on: async (next) => {
      handlers = next;
      return () => {
        if (handlers === next) handlers = null;
      };
    },
  };
}
