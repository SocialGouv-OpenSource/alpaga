// État de l'application et actions. Un seul magasin, lu avec useStore().

import { useSyncExternalStore } from "react";
import { takeCameraPhotos } from "../mobile/camera";
import { IS_MOBILE } from "../mobile/platform";
import { attachmentName, forgetVerdicts, knownVerdict, markAccepted } from "./attachments";
import { copyText } from "./clipboard";
import { parseCommand, parseDay, SHRUG, unknownCommand } from "./commands";
import { createDemoBackend } from "./demo";
import { checkedDigest, lacksModel, latestDigest, NO_DIGEST } from "./digest";
import { buildBrief } from "./digest-brief";
import {
  checkedModels,
  chosenLater,
  downloadPercent,
  draftChanged,
  draftConfig,
  draftFromConfig,
  draftModel,
  keyBlocker,
  keptRooms,
  newDraft,
  NO_ENGINE,
  sameStored,
  scopeBlocker,
  shownRooms,
  suggestionText,
  trialBlocker,
  trialInputs,
  type DigestDraft,
  type DigestEngine,
  type DigestSetup,
} from "./digest-setup";
import { isNarrow } from "./drawer";
import { errorText, fold, formatTime, frenchList, needsIsolation, quotePreview, stripReplyFallback } from "./format";
import { firstLink, isTauri, openExternal } from "./links";
import { draftHtml, editableMentions, withMentions, type MentionRef } from "./mentions";
import { quietAt, type Quiet } from "./notifyhours";
import {
  checkPlayable,
  forgetChosenSound,
  MAX_SOUND_BYTES,
  playBlob,
  playCue,
  soundBlob,
  soundName,
  stopSound,
} from "./notifySound";
import { syncDownCause, type SyncDown } from "./panne";
import {
  isExternalUser,
  isPermalinkTo,
  messagePermalink,
  permalinkServers,
  nameFromId,
  parsePermalink,
  roomPermalink,
  roomServers,
  type Permalink,
} from "./permalinks";
import { newVisioUrl } from "./suite";
import {
  autostartEnabled,
  createTauriBackend,
  onUpdateProgress,
  setAutostart,
  startupProbe,
  startupProbeDone,
  errorReports,
  setErrorReports,
  updateCheck,
  updateInstall,
  updateMode,
} from "./tauri";
import { FALLBACK_UPLOAD_LIMIT, fileName, formatMib, PREVIEWABLE } from "./uploads";
import type {
  Account,
  Attachment,
  AvailableUpdate,
  Backend,
  BrowseItem,
  Channel,
  DigestConfig,
  DigestConfigSent,
  DigestState,
  DirectDraft,
  DoNotDisturb,
  Draft,
  ErrorReports,
  EngineProgress,
  FoundMessages,
  MacNeeds,
  Member,
  MemberRole,
  Members,
  Message,
  LinkedMessage,
  MessageVersion,
  NewChannel,
  NewPoll,
  NotificationPrefs,
  NotifyHours,
  NotifyMode,
  PagePreview,
  ParticipatedThread,
  ParticipatedUpdate,
  ThreadFollow,
  Person,
  PinsUpdate,
  Placement,
  Reminder,
  Scheduled,
  RoomFiles,
  RoomRights,
  RoomSettings,
  RoomsUpdate,
  SavedMessage,
  SearchIndex,
  Section,
  SharedRooms,
  SendOutcome,
  SessionState,
  SoundCue,
  SyncResuming,
  Team,
  TeamInvite,
  ThreadInfo,
  TimelineFocus,
  TimelineUpdate,
  UpdateMode,
  VerificationUpdate,
} from "./types";
import { keepUnchanged, reopened, trimTimelines, visitedFirst } from "./timelines";

/** Équipe virtuelle pour les salons rangés dans aucun espace. */
export const OTHER_TEAM = "__autres__";

export type Rhs =
  | null
  | { kind: "thread"; roomId: string; rootId: string }
  | { kind: "search" }
  | { kind: "saved" }
  /** Brouillons (#662) : les messages commencés, dans tous les canaux. */
  | { kind: "drafts" }
  /** Rappels à venir (#661). */
  | { kind: "reminders" }
  /** Messages à envoyer plus tard (#1776). */
  | { kind: "scheduled" }
  | { kind: "members"; scope: "channel" | "team" }
  /** Fichiers d’un canal (#671). */
  | { kind: "files"; roomId: string }
  /** Messages épinglés d’un canal (#780). */
  | { kind: "pins"; roomId: string };
/** Période d’une recherche, comptée depuis maintenant. */
export type SearchDate = "all" | "today" | "week" | "month" | "year";

/**
 * Recherche dans les messages (#178) : le texte et les filtres du panneau. « Mentions »
 * ouvre ce même panneau, `mentions` allumé.
 */
export interface SearchFilters {
  text: string;
  /** Seulement les messages qui vous citent. */
  mentions: boolean;
  /** Canal où chercher ; null : partout. */
  room: string | null;
  /** Auteur ; null : tout le monde. */
  sender: string | null;
  date: SearchDate;
  /** Jour (AAAA-MM-JJ, heure de l’appareil) : avant, après, ou ce jour-là (#670). */
  before: string | null;
  after: string | null;
  on: string | null;
  /** Des fichiers, par leur nom ou leur légende, au lieu des messages (#1829). */
  files: boolean;
}

export const NO_FILTERS: SearchFilters = {
  text: "",
  mentions: false,
  room: null,
  sender: null,
  date: "all",
  before: null,
  after: null,
  on: null,
  files: false,
};

export type Modal =
  | null
  | "switcher"
  | "browse"
  | "create"
  | "invite"
  | "settings"
  | "notifications"
  /** Notifications du canal `modalRoom` : son niveau, pour tout le compte (#500). */
  | "channel-notifications"
  | "appearance"
  | "account"
  /** Nouveau message à une personne de l’annuaire. */
  | "new-message"
  /** Nouvelle section ; `modalRoom` : canal à y ranger. */
  | "new-section"
  /** `modalRoom` : la section visée. */
  | "rename-section"
  | "delete-section"
  /** Visio du canal `modalRoom` : l’épingler, la changer, la retirer. */
  | "visio"
  /** Nouveau signet (lien épinglé) dans le canal `modalRoom`. */
  | "bookmark"
  /** Confirmation de la suppression du message `deleting`. */
  | "delete-message"
  /** Confirmation avant de prévenir tout un grand canal avec « @room » : `roomNotice` (#1827). */
  | "notify-room"
  /** Créer un sondage dans le canal `modalRoom` (#637). */
  | "poll-create"
  /** La liste des raccourcis clavier (#651), ⌘/ ou Ctrl+/. */
  | "shortcuts"
  /** Accueil du premier lancement (#676), qu’on retrouve dans le menu du compte. */
  | "welcome"
  /** Téléphone : où mettre ce qu’une autre app partage (#962), `src/mobile/incoming.ts`. */
  | "incoming-share"
  /** Transférer le message `forwarding` (#616) : choix du canal ou de la conversation. */
  | "forward-message"
  /** Signaler le message `reporting` à la modération (#784) : motif et confirmation. */
  | "report-message"
  /** Les versions du message `versionsOf` (#965), ouvertes par « (modifié) ». */
  | "message-versions"
  /** Quitter le canal `modalRoom` : confirmation (#604). */
  | "leave-channel"
  /** Avant de rejoindre l’appel du canal `modalRoom` (#1161) : la question de `lib/appel.ts`. */
  | "call-question"
  /** Répondre à l’invitation à l’équipe `modalRoom` (#1080). */
  | "team-invite"
  /** Ignorer la personne `ignoring` : confirmation (#783). */
  | "ignore-person"
  /** Tout marquer comme lu (#606) : `modalRoom`, l’équipe ou la section visée. */
  | "mark-all-read"
  /** Photos ou vidéos que le moteur n’a pas pu nettoyer de leur position : les envoyer quand même ? (#450) */
  | "uncleaned-files"
  /** À propos d’Alpaga : version et site public. */
  | "about"
  /** Rapports d’erreur (#1695) : ce qui part, et le choix de l’agent. */
  | "error-reports"
  /** Les notes de la version proposée (#1340). */
  | "release-notes"
  /** « Me le rappeler » (#661) : l’heure du rappel du message `remindTarget`. */
  | "remind"
  /** « Envoyer plus tard » (#1776) : l’heure du message de la zone de saisie `laterTarget`. */
  | "send-later"
  /** Renvoyer un message programmé peut-être déjà parti : `resending` (#1776). */
  | "send-again"
  /** Se déconnecter alors que des messages programmés attendent : ils seraient perdus (#1912). */
  | "logout"
  /** Aller à une date (#968) : le jour, dans le canal `modalRoom`. */
  | "go-to-date"
  /** « Ne pas déranger » (#645) : la durée. */
  | "do-not-disturb"
  /** Synthèse (#1023) : l’assistant d’activation, ou les réglages une fois activée (`digestSetup`). */
  | "digest"
  /** Image en grand : l’image du message `viewing`. */
  | "viewer";

/** Message en cours de modification dans une zone de saisie. */
/** Message auquel la zone de saisie répond en le citant (#603). */
export interface Replying {
  eventId: string;
  senderName: string;
  /** Début du message cité, comme le bloc de citation de la réponse le montrera. */
  excerpt: string;
}

export interface Editing {
  roomId: string;
  threadRoot: string | null;
  eventId: string;
  /** Texte de départ : rien n’est envoyé s’il n’a pas changé. */
  original: string;
  text: string;
  /** Mentions du message et celles ajoutées : elles redeviennent des liens à l’enregistrement. */
  mentions: MentionRef[];
}

/** Message qui préviendrait tout un grand canal : il attend une confirmation (#1827). */
export interface RoomNotice {
  roomId: string;
  threadRoot: string | null;
  /** Texte prêt à partir ; null pour une modification, dont le texte est dans `editing`. */
  body: string | null;
  /** Membres prévenus. */
  count: number;
  /** Heure choisie (ms), pour un message programmé (#1776). */
  at?: number;
  /** « Envoyer maintenant », pour ce message programmé. */
  scheduled?: { key: string; resend: boolean };
}

/**
 * Personnes qu’on peut mentionner dans un canal, et le droit de prévenir tout le canal.
 * Comme dans Element : ses membres entrés et ses invités.
 */
export interface Mentionable {
  people: Member[];
  canMentionRoom: boolean;
  /** Pour inviter une personne citée qui n’y est pas (#1824), aux règles de la fenêtre « Inviter ». */
  canInvite: boolean;
  externalAllowed: boolean;
  loadedAt: number;
  /** `membersVersion` au chargement : une invitation, une arrivée, un départ ou un rôle changé le rend périmé. */
  version: number;
}

/** Membres connus des canaux d’une équipe (#1582), par ordre alphabétique. */
export interface KnownTeam {
  people: Person[];
  loadedAt: number;
  /** `membersVersion` au chargement, comme pour `Mentionable`. */
  version: number;
}

/** Message à supprimer, en attente de confirmation. */
/** Message à transférer (#616), avec ce que la fenêtre en montre. */
export interface Forwarding {
  roomId: string;
  threadRoot: string | null;
  eventId: string;
  sender: string;
  senderName: string;
  senderAvatar: string | null;
  ts: number;
  /** Texte montré : le message, ou le nom de sa pièce jointe. */
  body: string;
  /** Pièce jointe d’un canal chiffré : sa clé part avec elle, seulement vers un canal chiffré. */
  encryptedFile: boolean;
}

/** Le message de la fenêtre « Signaler » (#784). */
export interface Reporting {
  roomId: string;
  eventId: string;
  sender: string;
  senderName: string;
  senderAvatar: string | null;
  ts: number;
  body: string;
  /** Canal chiffré : la modération ne peut pas lire le message, seulement le motif. */
  encrypted: boolean;
}

/** Le message de la fenêtre « Historique des modifications » (#965). */
export interface VersionsOf {
  roomId: string;
  eventId: string;
  senderName: string;
}

export interface Deleting {
  roomId: string;
  threadRoot: string | null;
  eventId: string;
  own: boolean;
  sender: string;
  senderName: string;
  senderAvatar: string | null;
  ts: number;
  body: string;
}

/** Image ouverte en grand : le message et sa pièce jointe. */
export interface Viewing {
  message: Message;
  attachment: Attachment;
}

export interface TimelineState {
  items: Message[];
  atStart: boolean;
  loading: boolean;
  error?: string;
  /** Canal : premier message après la dernière position lue, s'il est chargé (#358, #366). */
  readMarker?: string | null;
  /** Canal ouvert sur un message (#614) : les nouveaux messages n’y arrivent pas. */
  focus?: TimelineFocus | null;
}

/** Messages épinglés d’un canal, droit d’en épingler, et si leur lecture est finie (#1382). */
export interface PinsState {
  items: Message[];
  canPin: boolean;
  complete: boolean;
}

export interface RailTeam {
  id: string;
  name: string;
  avatar: string | null;
  memberCount: number | null;
}

export interface State {
  mode: "tauri" | "demo";
  session: SessionState;
  teams: Team[];
  /** Invitations à une équipe, en attente d’une réponse (#1080). */
  teamInvites: TeamInvite[];
  /** Canaux remplacés dont la suite est dans `channels` (#1139). */
  replaced: Channel[];
  channels: Channel[];
  /** Sections personnelles (format d’Element) et ordre des sections déplaçables. */
  sections: Section[];
  sectionOrder: string[];
  external: Record<string, boolean | null>;
  timelines: Record<string, TimelineState>;
  /**
   * Canaux marqués non lus à partir d’un message (#741) : l’`id` du premier message à relire.
   * Le repère « Nouveaux messages » s’y pose pendant la visite, puis à la suivante.
   */
  unreadFrom: Record<string, string>;
  /** Messages épinglés des canaux ouverts (visio du canal, signets). */
  pins: Record<string, PinsState>;
  /** Qui écrit dans les canaux ouverts (#605) : noms des autres. */
  typing: Record<string, string[]>;
  /**
   * Messages partis de la zone de saisie et pas encore dans la conversation (#1631), par clé de
   * timeline : leur nombre, une fois l’attente assez longue pour se voir.
   */
  sending: Record<string, number>;
  teamId: string;
  teamChosen: boolean;
  channelId: string | null;
  lastChannel: Record<string, string>;
  /** `direct` : conversation directe pas encore créée (`directDraft`) ; `digest` : la Synthèse (#1022). */
  view: "channel" | "threads" | "direct" | "digest";
  /** Personne à qui écrire : la conversation sera créée au premier message, comme dans Element. */
  directDraft: Person | null;
  /** Personnes des premiers messages commencés (#1655), par clé de brouillon (`directKey`). */
  directPeople: Record<string, Person>;
  /** Premier message en cours d’envoi : un second attendrait la conversation. */
  directSending: boolean;
  rhs: Rhs;
  modal: Modal;
  /** Canal ou équipe visé par « Inviter » et « Paramètres » (null : le canal ouvert). */
  modalRoom: string | null;
  collapsed: Record<string, boolean>;
  drafts: Record<string, string>;
  /** Heure de la dernière frappe de chaque brouillon de la session (#662). */
  draftTimes: Record<string, number>;
  /**
   * Zones de saisie dont le texte reprend un message programmé peut-être déjà parti (#1962). Comme
   * la réponse citée, ce rappel ne survit pas à un redémarrage.
   */
  maybeSent: Record<string, true>;
  /** Modification en cours, par zone de saisie (clé de timeline). Hors des brouillons : elle ne survit pas à un redémarrage. */
  editing: Record<string, Editing>;
  /** Réponse citée en préparation (#603), par zone de saisie : le message auquel on répond. */
  replying: Record<string, Replying>;
  deleting: Deleting | null;
  /** Message ou modification avec « @room », à confirmer (#1827). */
  roomNotice: RoomNotice | null;
  /** Personnes ignorées par le compte (#783) : leurs identifiants. Lue à l’ouverture d’une fiche ou de « Mon compte ». */
  ignoredUsers: string[];
  /** `ignoredUsers` a été lue, sur le serveur ou sur l’appareil : avant, elle est vide sans que l’on sache (#1582). */
  ignoredKnown: boolean;
  /** La personne de la confirmation « Ignorer » (fenêtre `ignore-person`). */
  ignoring: { userId: string; name: string } | null;
  forwarding: Forwarding | null;
  reporting: Reporting | null;
  versionsOf: VersionsOf | null;
  /** Les messages visés par un lien (#1814), par `tlKey` et identifiant ; `null` : rien à montrer. */
  linked: Record<string, LinkedMessage | null>;
  viewing: Viewing | null;
  /** Pièces jointes enregistrées dans Téléchargements : événement → nom du fichier écrit. */
  downloaded: Record<string, string>;
  /** Fichiers joints de chaque zone de saisie, avant et pendant leur envoi. */
  composerFiles: Record<string, ComposerFile[]>;
  /** Question posée avant d’envoyer des photos ou des vidéos que le moteur n’a pas pu nettoyer de leur position (#450). */
  uncleaned: UncleanedQuestion | null;
  /** Plus grande pièce jointe que le serveur accepte, en octets ; lue une fois. */
  uploadLimit: number | null;
  /** Droits de suppression par canal, lus à son ouverture. */
  rights: Record<string, RoomRights>;
  /** Mentions choisies dans la liste, par zone de saisie : liens et notifications à l’envoi. */
  mentionRefs: Record<string, MentionRef[]>;
  /** Membres mentionnables par canal, lus à la première « @ ». */
  mentionable: Record<string, Mentionable>;
  /** Personnes connues par équipe, lues à l’ouverture d’une recherche de personnes (#1582). */
  knownTeams: Record<string, KnownTeam>;
  saved: SavedMessage[];
  /** Rappels à venir (#661), du plus proche au plus lointain. */
  reminders: Reminder[];
  /** Messages à envoyer plus tard (#1776), du plus proche au plus lointain. */
  scheduled: Scheduled[];
  /** Zone de saisie dont on choisit l’heure d’envoi (#1776). */
  laterTarget: { roomId: string; threadRoot: string | null } | null;
  /** Message programmé peut-être déjà parti, dont on confirme le renvoi. */
  resending: Scheduled | null;
  /** Message dont on choisit l’heure du rappel (#661). */
  remindTarget: Omit<Reminder, "at" | "due"> | null;
  /** La Synthèse (#1022), telle que le moteur la connaît. */
  digest: DigestState;
  /** Échec du dernier « Actualiser » de la Synthèse, gardé à l’écran jusqu’à l’exécution suivante. */
  digestError: string | null;
  /** `digest_state` a échoué (valeur illisible) : seul « Désactiver et effacer » reste possible. */
  digestUnreadable: string | null;
  /**
   * Un « Activer », « Enregistrer » ou « Désactiver et effacer » attend le moteur : aucune autre de ces
   * demandes ne part, même d’une fenêtre rouverte entre-temps, dont les boutons le montrent occupés.
   */
  digestPending: boolean;
  /** La demande en vol (`digestPending`) est un « Désactiver et effacer ». */
  digestErasing: boolean;
  /**
   * Assistant et réglages de la Synthèse (#1023) : la saisie, gardée le temps de la session pour
   * l’assistant, et les réponses du moteur. Jamais la clé du service. `null` : rien de saisi.
   */
  digestSetup: DigestSetup | null;
  /** Le moteur de synthèse (#1023) : son état, son téléchargement. */
  digestEngine: DigestEngine;
  /** Mentions récentes (#629) : le journal de l’appareil, avec ce qui n’est pas chargé. */
  mentionLog: SavedMessage[];
  showRecovery: boolean;
  /** Vérification depuis un autre appareil en cours (null : aucune). */
  verification: VerificationUpdate | null;
  /** Celle en cours vient d’un autre appareil (#1725) : elle a sa propre fenêtre. */
  verificationReceived: boolean;
  /** Augmente à chaque invitation, arrivée, départ ou rôle changé : « Membres » et les mentions se relisent. */
  membersVersion: number;
  toast: string | null;
  /** « Ne pas déranger » en cours sur cet appareil (#645) : ni bannière ni son. */
  doNotDisturb: DoNotDisturb | null;
  /** Ni bannière ni son en ce moment, par « Ne pas déranger » ou hors des heures choisies (#1813), et jusqu’à quand. */
  quiet: Quiet | null;
  /** Synchronisation en panne depuis plus de `SYNC_DOWN_DELAY` (#563), et sa cause : un bandeau le dit. */
  syncDown: SyncDown | false;
  /** Bureau (#700) : mise à jour après la veille ou un changement de réseau, jusqu’à la réponse du serveur. */
  syncResuming: SyncResuming | null;
  /** Phrase dite aux lecteurs d’écran sans rien afficher : voir `announce`. */
  spoken: string | null;
  /** Panneau de recherche du bureau, et onglet Rechercher du téléphone. */
  search: SearchFilters;
  /** Change à chaque recherche demandée d’ailleurs (« Aller à… ») : le champ reprend le focus. */
  searchAsked: number;
  /** Index local de l’historique : rien ne le remplit encore (#25). */
  searchIndex: SearchIndex;
  /**
   * Derniers résultats de l’index de l’appareil (#672), pour les mots et le canal de `key`
   * (`indexKey`) : `searchHits` les ajoute aux messages chargés.
   */
  indexHits: ({ key: string } & FoundMessages) | null;
  /**
   * Fichiers des canaux (#671), gardés pour la séance : rouvrir le panneau est immédiat.
   * `loading` : une page d’historique est en train de remonter.
   */
  roomFiles: Record<string, RoomFiles & { loading: boolean }>;
  /**
   * Fils vus parmi les messages des canaux ouverts sur cet appareil (racine → salon et racine).
   * Ils restent connus quand leur canal se rouvre sur une fenêtre de messages plus courte, où
   * la racine n’est plus chargée (#517).
   */
  seenThreads: Record<string, Omit<ThreadEntry, "fresh">>;
  /** Fils où l’utilisateur a participé, dans tous les salons rejoints (liste du serveur). */
  participated: ParticipatedThread[];
  /** Recherche de ces fils en cours, salon par salon. */
  participatedLoading: boolean;
  /** Salons où cette recherche a échoué. */
  participatedMissing: string[];
  /** « Tous les fils » : ceux que le serveur a donnés pour les équipes ouvertes (#1644). */
  allThreads: ParticipatedThread[];
  allThreadsLoading: boolean;
  allThreadsMissing: string[];
  /** Fils suivis (vrai) ou que l’on ne suit plus (faux), par leur racine, au choix de la personne (#1773). */
  threadFollows: Record<string, boolean>;
  /** Cette recherche a fini au moins une fois : on sait quels fils sont les nôtres (#1740). */
  participatedKnown: boolean;
  /** Réponses de fil déjà vues dans la liste des canaux (#1740), sur cet appareil. */
  threadReplies: ThreadReplies;
  /** Fils affichés : ceux où l’on a participé (par défaut) ou tous ceux connus. */
  threadsFilter: ThreadsFilter;
  /** Raccourcis comme « :) » transformés en emoji pendant la saisie (#258). */
  emoticons: boolean;
  /**
   * « Aperçus de liens » (#16) : la zone de saisie fait lire au moteur la page d’un lien écrit,
   * pour joindre son titre et sa description au message. Coupé, Alpaga ne contacte aucun site.
   */
  linkPreviews: boolean;
  /** « ⌘ Entrée envoie le message » (#650) : Entrée passe alors à la ligne. Bureau seulement. */
  sendWithModifier: boolean;
  /** « Regrouper les non-lus en tête » (#649) : une section « Non lus » sous les Favoris. */
  unreadFirst: boolean;
  /**
   * « Densité des messages » (#793), comme « Compact » dans Mattermost : une ligne par message,
   * l'heure dans la marge à la place de l'avatar. Bureau seulement.
   */
  compact: boolean;
  /**
   * « Largeur de la conversation » (#1007), comme « Affichage du canal » dans Mattermost :
   * pleine largeur, ou une colonne centrée aux lignes plus courtes. Bureau seulement.
   */
  centered: boolean;
  /** « Replier les images » (#1774) : une image ne montre que son nom et sa taille, sur cet ordinateur. */
  foldImages: boolean;
  /** Images repliées ou rouvertes une par une (#1774), par événement : ce choix passe avant le réglage. */
  imageFolds: Record<string, boolean>;
  /** « Noms en couleur » (#1008), comme dans Element : le nom de l'auteur à la teinte de son avatar. */
  nameColors: boolean;
  /** Tri choisi pour une section de la barre latérale (#743), sur cet appareil ; sinon celui par défaut. */
  sectionSort: Record<string, SectionSort>;
  /**
   * Places gelées dans la liste (#649, #857), comme dans Mattermost : dans « Non lus » (vrai, ou
   * « mention » pour y garder aussi son rang parmi les mentionnés) ou dans sa section (faux). Le canal ouvert, et ceux marqués lus ou non lus depuis un menu, y
   * restent jusqu’à ce qu’on ouvre un autre canal : une ligne ne saute pas sous le pointeur.
   */
  unreadHeld: Record<string, HeldPlace>;
  /**
   * « Signaler quand j’écris » (#605) : la zone de saisie envoie `m.typing`, comme Tchap.
   * Coupé, rien ne part ; qui écrit chez les autres s’affiche toujours.
   */
  sendTyping: boolean;
  /** Aperçu proposé dans chaque zone de saisie (clé du brouillon), avant l’envoi. */
  composerPreviews: Record<string, PagePreview>;
  /** Aperçu retiré, par zone de saisie (#628) : il n’est pas reproposé, mais peut être remis. */
  removedPreviews: Record<string, PagePreview>;
  /** Fils lus ici (racine → heure) : leur pastille s’efface sans attendre la liste suivante du serveur. */
  threadsRead: Record<string, number>;
  /** Mise à jour de l’app de bureau (#10). */
  update: UpdateStatus;
  /** Version dont l’avis a été fermé (« Plus tard ») : il revient au prochain lancement. */
  updateDismissed: string | null;
  /** Cette installation se met-elle à jour seule (#918) ? « À propos » le dit quand ce n’est pas le cas. */
  updateMode: UpdateMode;
  /** Rapports d’erreur de l’appareil (#1695) ; `null` tant que le moteur n’a pas répondu. */
  errorReports: ErrorReports | null;
  /** Ce que l’information a dit : « envoyés », « éteints », ou rien encore. */
  errorReportsTold: string | null;
}

/** Où en est la mise à jour de l’app de bureau (#10). */
export type UpdateStatus =
  /** Rien de cherché encore, ou une vérification automatique sans réponse. */
  | { kind: "idle" }
  | { kind: "checking" }
  | { kind: "current" }
  | { kind: "available"; version: string; notes: string | null }
  /** Le macOS de ce Mac est trop ancien pour cette version (#1431) : rien à installer. */
  | ({ kind: "blocked"; version: string } & MacNeeds)
  /** `percent` : inconnu tant que la taille de l’archive ne l’est pas. */
  | { kind: "installing"; version: string; percent: number | null }
  /** `version` : la mise à jour trouvée, qu’on peut réessayer d’installer. */
  | { kind: "failed"; message: string; version: string | null };

/** « Mes fils » (fils où l’on a participé, dans tous les salons) ou « Tous les fils ». */
export type ThreadsFilter = "mine" | "all";

/** Ancienne place des messages enregistrés : en clair dans la WebView, jusqu’à #101. */
const LEGACY_SAVED_KEY = "alpaga.saved";
const COLLAPSED_KEY = "alpaga.collapsed";
const LAST_PLACE_KEY = "alpaga.dernierCanal";
const THREADS_FILTER_KEY = "alpaga.threadsFilter";
const EMOTICONS_KEY = "alpaga.emoticons";
const LINK_PREVIEWS_KEY = "alpaga.linkPreviews";
const SEND_WITH_MODIFIER_KEY = "alpaga.sendWithModifier";
const UNREAD_FIRST_KEY = "alpaga.unreadFirst";
const COMPACT_KEY = "alpaga.densiteCompacte";
const CENTERED_KEY = "alpaga.conversationCentree";
const FOLD_IMAGES_KEY = "alpaga.imagesRepliees";
const NAME_COLORS_KEY = "alpaga.nomsEnCouleur";
const SECTION_SORT_KEY = "alpaga.sectionSort";
const SEND_TYPING_KEY = "alpaga.sendTyping";
/** Ce que l’information sur les rapports d’erreur a dit : « envoyés » ou « éteints » (#1695). */
const REPORTS_TOLD_KEY = "alpaga.rapportsInfo";
const THREAD_REPLIES_KEY = "alpaga.reponsesVues";

function load<T>(key: string, fallback: T): T {
  try {
    const raw = localStorage.getItem(key);
    return raw ? (JSON.parse(raw) as T) : fallback;
  } catch {
    return fallback;
  }
}

/**
 * Messages enregistrés : la liste vit dans le moteur (données du compte, retrouvées
 * sur tous ses appareils, ou mémoire de la démo) ; `state.saved` en est la copie
 * affichée. Elle est lue une fois par session, et rien n’est changé avant. Les
 * ajouts et retraits partent un par un, et la réponse du dernier fait foi.
 * `savedTurn` change à chaque fin de session : une réponse qui arrive après est
 * ignorée.
 */
let savedTurn = 0;
let savedLoad: "idle" | "loading" | "ready" = "idle";
let savedWrites: Promise<void> = Promise.resolve();
/** Ajouts et retraits envoyés au moteur, encore sans réponse. */
let savedPending = 0;
/** Une liste du moteur est arrivée pendant une lecture ou un envoi : à relire ensuite. */
let savedStale = false;

function persist(key: string, value: unknown) {
  try {
    localStorage.setItem(key, JSON.stringify(value));
  } catch {
    // Stockage local indisponible : l'état reste en mémoire.
  }
}

function forget(key: string) {
  try {
    localStorage.removeItem(key);
  } catch {
    // Stockage local indisponible : rien n'y est gardé.
  }
}

let backend: Backend = isTauri() ? createTauriBackend() : createDemoBackend();

/** Adresse d’image d’un avatar `mxc://` ; rien si l’on garde les initiales. */
export function avatarSrc(mxc: string | null | undefined): string | undefined {
  return (mxc && backend.avatarSrc(mxc)) || undefined;
}
/** Adresse de l’image d’un message (vignette, ou entière avec `full`), après le feu vert de l’antivirus. */
export function mediaSrc(eventId: string, full = false): string | undefined {
  return backend.mediaSrc(eventId, full) ?? undefined;
}
/** Vignette d’un aperçu de lien (#16), servie après le feu vert de l’antivirus. */
export function previewSrc(eventId: string, index: number): string | undefined {
  return backend.previewSrc(eventId, index) ?? undefined;
}
/** Verdict de l’antivirus de Tchap sur la pièce jointe d’un message. */
export const mediaScan = (eventId: string) => backend.mediaScan(eventId);
/**
 * Hors Tchap (#1724), pas d’antivirus : le moteur ne télécharge une pièce jointe qu’après le clic
 * de la personne. À n’appeler que depuis ce clic. Sur Tchap, rien à dire : l’antivirus décide.
 */
export async function acceptAttachment(eventId: string): Promise<void> {
  if (!onOtherServer(state) || knownVerdict(eventId) === "accepted") return;
  await backend.mediaAccept(eventId);
  markAccepted(eventId);
}
/** Image entière d’un message, pour la copier. */
export const mediaImage = (eventId: string) => backend.mediaImage(eventId);
/** Son ou vidéo à lire, après « Écouter » ou « Regarder ». */
export async function mediaPlay(eventId: string): Promise<ArrayBuffer> {
  await acceptAttachment(eventId);
  return backend.mediaPlay(eventId);
}
/** Téléphone : copie à partager, et feuille de partage d’iOS (#336, `mobile/keep.tsx`). */
export const mediaExport = (eventId: string) => backend.mediaExport(eventId);
export const mediaShare = (eventId: string) => backend.mediaShare(eventId);

/** Enregistre la pièce jointe d’un message dans Téléchargements ; le toast dit sous quel nom. */
export async function saveAttachment(eventId: string): Promise<void> {
  try {
    await acceptAttachment(eventId);
    const name = await backend.mediaSave(eventId);
    setState({ downloaded: { ...state.downloaded, [eventId]: name } });
    notify(`Enregistré dans Téléchargements : ${name}`);
  } catch (e) {
    notify(`Le téléchargement a échoué : ${errorText(e)}`);
  }
}

/** Montre dans son dossier le fichier enregistré pour ce message. */
export async function revealAttachment(eventId: string): Promise<void> {
  try {
    await backend.mediaReveal(eventId);
  } catch (e) {
    notify(errorText(e));
  }
}

/** Ouvre en grand l’image d’un message. */
export function openViewer(message: Message) {
  const { eventId, attachment } = message;
  if (!eventId || !attachment) return;
  const show = () => setState({ viewing: { message, attachment }, modal: "viewer", modalRoom: null });
  // Hors Tchap (#1724), depuis la liste des fichiers : ce clic demande l’image.
  if (!onOtherServer(state) || knownVerdict(eventId) === "accepted") return show();
  void acceptAttachment(eventId).then(show, (e) => notify(errorText(e)));
}

/**
 * Image en grand (#781) : les images du fil ou du canal où est celle-ci, de la plus ancienne
 * à la plus récente, parmi les messages chargés. Vide si elle n’y est plus. Hors Tchap
 * (#1724), seulement celles que la personne a demandées : passer à la suivante n’en télécharge pas.
 */
export function viewerImages(s: State, eventId: string): Message[] {
  const other = onOtherServer(s);
  for (const timeline of Object.values(s.timelines)) {
    const images = timeline.items.filter(
      (m) => m.kind === "image" && m.attachment && m.eventId && (!other || knownVerdict(m.eventId) === "accepted"),
    );
    if (images.some((m) => m.eventId === eventId)) return images;
  }
  return [];
}

/** ← et → dans l’image en grand (#781) : l’image précédente (-1) ou suivante (1) du canal. */
export function viewNeighbor(step: -1 | 1) {
  const current = state.viewing?.message.eventId;
  if (!current) return;
  const images = viewerImages(state, current);
  const at = images.findIndex((m) => m.eventId === current);
  const next = at < 0 ? undefined : images[at + step];
  if (next?.attachment) setState({ viewing: { message: next, attachment: next.attachment } });
}
let unbind: (() => void) | null = null;
/** Canal à ouvrir dès que la liste le porte, et son fil ; `exact` : lui-même, comme pour `openChannel`. */
let pendingOpen: { id: string; exact: boolean; threadRoot?: string | null } | null = null;
/** Bureau : un canal est toujours ouvert. Mobile : l’accueil est la liste des canaux. */
let autoOpen = true;

/**
 * Dernier canal ouvert et son équipe (#1483), gardés sur l’appareil comme les sections repliées :
 * l’app s’y rouvre au lancement. Bureau seulement ; ni la démo, ni le téléphone, qui s’ouvre sur
 * sa liste. Effacés à la déconnexion, et jamais écrits dans le journal.
 */
interface Place {
  teamId: string;
  channelId: string;
}
/** Le canal gardé a déjà servi pour cette session : la suite est celle d’une séance ordinaire. */
let placeUsed = false;
/** Un canal rouvert au lancement n’est gardé de nouveau qu’après ce temps. */
export const PLACE_DELAY = 5_000;
let placeTimer: number | undefined;

function keepPlace(place: Place) {
  window.clearTimeout(placeTimer);
  if (autoOpen && backend.mode === "tauri") persist(LAST_PLACE_KEY, place);
}

/**
 * Au lancement, le canal qui était ouvert, ou celui qui l’a remplacé ; rien s’il n’est plus
 * accessible. Il est oublié le temps de se rouvrir : si l’app se ferme aussitôt, le lancement
 * suivant ne recommence pas avec lui.
 *
 * La première liste suffit : au lancement, le moteur la calcule d’un coup, équipes comprises, avec
 * tous les salons de la base locale (`rooms_task`), avant toute réponse du serveur.
 */
function placeToReopen(s: State): Place | null {
  if (placeUsed || !s.channels.length) return null;
  placeUsed = true;
  // Un lien, une notification ou un partage attend son canal : il passe avant.
  if (pendingOpen || s.channelId || backend.mode !== "tauri") return null;
  const kept = load<Partial<Place> | null>(LAST_PLACE_KEY, null);
  if (typeof kept?.channelId !== "string" || typeof kept.teamId !== "string") return null;
  const id = s.replaced.find((c) => c.id === kept.channelId)?.replacedBy ?? kept.channelId;
  const channel = s.channels.find((c) => c.id === id && !c.invited && !c.hidden);
  if (!channel) return null;
  // Une conversation directe est dans toutes les équipes : la première, si la sienne a disparu.
  const teams = railTeams(s.teams, s.channels);
  const other = isDirect(channel) ? firstTeam(teams)!.id : (channel.teamIds[0] ?? OTHER_TEAM);
  const sameTeam = teams.some((t) => t.id === kept.teamId) && inTeam(channel, kept.teamId);
  const place = { teamId: sameTeam ? kept.teamId : other, channelId: id };
  forget(LAST_PLACE_KEY);
  window.clearTimeout(placeTimer);
  placeTimer = window.setTimeout(() => keepPlace(place), PLACE_DELAY);
  return place;
}

const NO_THREAD_REPLIES: ThreadReplies = { since: 0, rooms: {} };

let state: State = {
  mode: backend.mode,
  session: { kind: "loading" },
  teams: [],
  teamInvites: [],
  replaced: [],
  channels: [],
  sections: [],
  sectionOrder: [],
  external: {},
  timelines: {},
  unreadFrom: {},
  pins: {},
  typing: {},
  sending: {},
  teamId: "",
  teamChosen: false,
  channelId: null,
  lastChannel: {},
  view: "channel",
  directDraft: null,
  directPeople: {},
  directSending: false,
  rhs: null,
  modal: null,
  modalRoom: null,
  collapsed: backend.mode === "tauri" ? load(COLLAPSED_KEY, {}) : {},
  drafts: {},
  draftTimes: {},
  maybeSent: {},
  editing: {},
  replying: {},
  deleting: null,
  roomNotice: null,
  ignoredUsers: [],
  ignoredKnown: false,
  ignoring: null,
  forwarding: null,
  reporting: null,
  versionsOf: null,
  linked: {},
  viewing: null,
  downloaded: {},
  composerFiles: {},
  uncleaned: null,
  uploadLimit: null,
  rights: {},
  mentionRefs: {},
  mentionable: {},
  knownTeams: {},
  saved: [],
  mentionLog: [],
  reminders: [],
  remindTarget: null,
  scheduled: [],
  laterTarget: null,
  resending: null,
  digest: NO_DIGEST,
  digestError: null,
  digestUnreadable: null,
  digestPending: false,
  digestErasing: false,
  digestSetup: null,
  digestEngine: NO_ENGINE,
  showRecovery: false,
  verification: null,
  verificationReceived: false,
  membersVersion: 0,
  toast: null,
  syncDown: false,
  syncResuming: null,
  doNotDisturb: null,
  quiet: null,
  spoken: null,
  search: NO_FILTERS,
  searchAsked: 0,
  searchIndex: { kind: "none" },
  indexHits: null,
  roomFiles: {},
  seenThreads: {},
  participated: [],
  participatedLoading: false,
  participatedMissing: [],
  allThreads: [],
  allThreadsLoading: false,
  allThreadsMissing: [],
  threadFollows: {},
  participatedKnown: false,
  threadReplies: NO_THREAD_REPLIES,
  threadsFilter: load<ThreadsFilter>(THREADS_FILTER_KEY, "mine") === "all" ? "all" : "mine",
  emoticons: load<boolean>(EMOTICONS_KEY, true) !== false,
  linkPreviews: load<boolean>(LINK_PREVIEWS_KEY, true) !== false,
  sendWithModifier: load<boolean>(SEND_WITH_MODIFIER_KEY, false) === true,
  // Activé par défaut depuis #766 ; un choix « non » déjà enregistré est gardé.
  unreadFirst: load<boolean>(UNREAD_FIRST_KEY, true) !== false,
  compact: !IS_MOBILE && load<boolean>(COMPACT_KEY, false) === true,
  centered: !IS_MOBILE && load<boolean>(CENTERED_KEY, false) === true,
  foldImages: !IS_MOBILE && load<boolean>(FOLD_IMAGES_KEY, false) === true,
  imageFolds: {},
  nameColors: load<boolean>(NAME_COLORS_KEY, false) === true,
  sectionSort: load<Record<string, SectionSort>>(SECTION_SORT_KEY, {}),
  unreadHeld: {},
  sendTyping: load<boolean>(SEND_TYPING_KEY, true) !== false,
  composerPreviews: {},
  removedPreviews: {},
  threadsRead: {},
  update: { kind: "idle" },
  updateDismissed: null,
  updateMode: "auto",
  errorReports: null,
  errorReportsTold: load<string | null>(REPORTS_TOLD_KEY, null),
};

const listeners = new Set<() => void>();

function subscribe(listener: () => void) {
  listeners.add(listener);
  return () => {
    listeners.delete(listener);
  };
}

export const getState = () => state;

export function setState(patch: Partial<State> | ((s: State) => Partial<State>)) {
  state = { ...state, ...(typeof patch === "function" ? patch(state) : patch) };
  listeners.forEach((listener) => listener());
  syncActiveRoom();
}

/** Canal et fil à l’écran, transmis au moteur : pas de notification pour eux. Le fil peut être d’un autre canal (#1841). */
let sentOnScreen: string | undefined;
function syncActiveRoom() {
  const active = state.view === "channel" ? state.channelId : null;
  const thread = state.rhs?.kind === "thread" ? { roomId: state.rhs.roomId, rootId: state.rhs.rootId } : null;
  const onScreen = JSON.stringify([active, thread]);
  if (onScreen === sentOnScreen) return;
  sentOnScreen = onScreen;
  void backend.setActiveRoom(active, thread).catch(() => {});
}

export function useStore<T>(selector: (s: State) => T): T {
  return useSyncExternalStore(subscribe, () => selector(state));
}

export const tlKey = (roomId: string, threadRoot: string | null) => (threadRoot ? `${roomId}|${threadRoot}` : roomId);

// ------------------------------------------------------------------ dérivés

const collator = new Intl.Collator("fr", { sensitivity: "base", numeric: true });
/** « Projet / Général » en ses parties, sans les espaces qui entourent « / ». */
const nameParts = (c: Channel) => c.name.split("/").map((part) => part.trim()).filter(Boolean);
/** « Général », avec ou sans accents, majuscules ou « # » devant. */
const isGeneral = (part: string) => /^#?\s*general\b/.test(fold(part));
/**
 * Par nom, partie par partie (#1581) : un canal vient avant ceux qu'il contient, puis « Général »,
 * comme la place publique de Mattermost, puis l'ordre alphabétique.
 */
export const byName = (a: Channel, b: Channel) => {
  const left = nameParts(a);
  const right = nameParts(b);
  for (let i = 0; i < Math.min(left.length, right.length); i++) {
    const order = collator.compare(left[i], right[i]);
    if (order) return Number(isGeneral(right[i])) - Number(isGeneral(left[i])) || order;
  }
  return left.length - right.length;
};
/** Place gelée d’un canal (#857) : hors de « Non lus », dedans, ou dedans parmi les mentionnés. */
export type HeldPlace = boolean | "mention";
const heldPlace = (c: Channel): HeldPlace => (c.mentions > 0 ? "mention" : c.unread);

export const byRecency = (a: Channel, b: Channel) => a.order - b.order;

/** Le canal a un message commencé et pas envoyé (#652). */
export const hasDraft = (s: State, roomId: string) => Boolean(s.drafts[tlKey(roomId, null)]?.trim());
export const isDirect = (c: Channel) => c.kind === "dm" || c.kind === "group";

/** Les équipes dans cet ordre (#1816) ; une équipe que l’ordre ne cite pas vient après, à sa place. */
export function teamsIn(order: string[], teams: Team[]): Team[] {
  const at = (t: Team) => (order.includes(t.id) ? order.indexOf(t.id) : order.length);
  return [...teams].sort((a, b) => at(a) - at(b));
}

/** Colonne des équipes : l’espace par défaut (salons rangés dans aucun espace) en tête. */
export function railTeams(teams: Team[], channels: Channel[]): RailTeam[] {
  const list: RailTeam[] = teams.map((t) => ({ id: t.id, name: t.name, avatar: t.avatar, memberCount: t.memberCount }));
  const orphans = channels.some((c) => c.teamIds.length === 0 && !isDirect(c));
  if (orphans || list.length === 0)
    list.unshift({ id: OTHER_TEAM, name: teams.length ? "Autres canaux" : "Mes canaux", avatar: null, memberCount: null });
  return list;
}

/** Équipe ouverte au démarrage : le premier vrai espace, s’il y en a un. */
export const firstTeam = (rail: RailTeam[]): RailTeam | undefined =>
  rail.find((t) => t.id !== OTHER_TEAM) ?? rail[0];

/** Les conversations directes apparaissent dans toutes les équipes. */
export function inTeam(c: Channel, teamId: string) {
  if (isDirect(c)) return true;
  return teamId === OTHER_TEAM ? c.teamIds.length === 0 : c.teamIds.includes(teamId);
}

function firstChannel(channels: Channel[], teamId: string): Channel | undefined {
  const candidates = channels.filter((c) => inTeam(c, teamId) && !c.invited && !c.hidden);
  return candidates.filter((c) => !isDirect(c)).sort(byName)[0] ?? candidates.sort(byRecency)[0];
}

/** Le canal rejoint sous cet identifiant, dans la liste ou remplacé depuis (#1139). */
export const channelById = (s: State, id: string | null | undefined): Channel | undefined =>
  s.channels.find((c) => c.id === id) ?? s.replaced.find((c) => c.id === id);

export const channelTitle = (c: Channel) => (isDirect(c) ? c.name : `#${c.name}`);

/** Ce qu’affiche la zone principale du bureau : le nom de son repère et du titre de la page. */
export function mainLabel(s: State): string | undefined {
  if (s.view === "threads") return "Fils de discussion";
  if (s.view === "digest") return "Synthèse";
  if (s.view === "direct" && s.directDraft) return s.directDraft.name;
  const c = channelById(s, s.channelId);
  return c ? channelTitle(c) : undefined;
}

export function teamLabel(s: State, c: Channel): string {
  if (isDirect(c)) return c.kind === "dm" ? "Message direct" : "Groupe";
  const team = s.teams.find((t) => c.teamIds.includes(t.id));
  return team?.name ?? "Hors équipe";
}

export const isExternal = (s: State, c: Channel) => s.external[c.id] ?? c.external;

/** Tous les messages chargés sur cet appareil, sans doublons. */
export function loadedMessages(s: State): { roomId: string; threadRoot: string | null; m: Message }[] {
  const seen = new Set<string>();
  const out: { roomId: string; threadRoot: string | null; m: Message }[] = [];
  for (const [key, timeline] of Object.entries(s.timelines)) {
    const [roomId, threadRoot = null] = key.split("|");
    for (const m of timeline.items) {
      const id = m.eventId ?? m.id;
      if (seen.has(id)) continue;
      seen.add(id);
      const root = threadRoot && m.eventId !== threadRoot ? threadRoot : null;
      out.push({ roomId, threadRoot: root, m });
    }
  }
  return out;
}

export interface ThreadEntry {
  roomId: string;
  root: Message;
  fresh: boolean;
}

/**
 * Fils de discussion, toutes équipes confondues : ceux où l’utilisateur a participé
 * (« Mes fils », par défaut), ou tous ceux connus (`all`). Les fils des canaux
 * consultés sur cet appareil sont à jour en direct ; la liste du serveur
 * apporte ceux des autres salons. Nouvelles réponses en tête, puis du plus
 * récent au plus ancien. Un fil déjà vu dans un canal reste dans la liste
 * quand sa racine n’est plus parmi les messages chargés (#517).
 */
function threadsEverywhere(s: State, filter: ThreadsFilter): ThreadEntry[] {
  // Réponses non lues d'après les accusés de lecture de chaque fil, comme dans Element.
  const unread = new Set(s.channels.flatMap((c) => c.unreadThreads));
  const joined = new Set([...s.channels, ...s.replaced].map((c) => c.id));
  const byRoot = new Map<string, ThreadEntry>();
  const mine = new Set<string>();
  for (const [id, seen] of Object.entries(s.seenThreads)) {
    if (!joined.has(seen.roomId)) continue;
    byRoot.set(id, { ...seen, fresh: unread.has(id) });
    if (seen.root.own) mine.add(id);
  }
  for (const [key, timeline] of Object.entries(s.timelines)) {
    const [roomId, threadRoot] = key.split("|");
    if (threadRoot) {
      // Fil ouvert qu'on a lancé ou où l'on a répondu.
      if (timeline.items.some((m) => m.own)) mine.add(threadRoot);
      continue;
    }
    for (const m of timeline.items) {
      if (!m.thread || !m.eventId) continue;
      byRoot.set(m.eventId, { roomId, root: m, fresh: unread.has(m.eventId) });
      if (m.own) mine.add(m.eventId);
    }
  }
  for (const p of s.participated) {
    const id = p.root.eventId;
    if (!id || !joined.has(p.roomId)) continue;
    mine.add(id);
    const fresh = unread.has(id) || serverUnread(s, p);
    const known = byRoot.get(id);
    byRoot.set(
      id,
      known
        ? { ...known, root: { ...known.root, thread: newerThread(known.root.thread, p.root.thread) }, fresh: known.fresh || fresh }
        : { roomId: p.roomId, root: p.root, fresh },
    );
  }
  // Fils des autres, que « Tous les fils » a demandés au serveur : non lus d’après les seuls
  // accusés de lecture suivis ici, comme ceux d’un canal ouvert.
  for (const { roomId, root } of filter === "all" ? s.allThreads : []) {
    const id = root.eventId;
    if (!id || !joined.has(roomId)) continue;
    const known = byRoot.get(id);
    byRoot.set(
      id,
      known
        ? { ...known, root: { ...known.root, thread: newerThread(known.root.thread, root.thread) } }
        : { roomId, root, fresh: unread.has(id) },
    );
  }
  // Le choix de suivre un fil, ou non, l’emporte sur la participation (#1773).
  for (const [root, followed] of Object.entries(s.threadFollows)) {
    if (followed) mine.add(root);
    else mine.delete(root);
  }
  const shown = [...byRoot.values()].filter((t) => filter === "all" || mine.has(t.root.eventId!));
  const activity = (t: ThreadEntry) => t.root.thread?.latestTs ?? t.root.ts;
  return shown.sort((a, b) => Number(b.fresh) - Number(a.fresh) || activity(b) - activity(a));
}

/**
 * Le canal qui dit de quelle équipe est un fil. Un canal remplacé (#1139) suit sa nouvelle
 * version : lui-même peut n’être dans aucune équipe, et ses fils ne se verraient plus nulle part.
 */
function threadChannel(s: State, roomId: string): Channel | undefined {
  const old = s.replaced.find((c) => c.id === roomId);
  return s.channels.find((c) => c.id === (old?.replacedBy ?? roomId)) ?? old;
}

/** Les fils de l’équipe ouverte et des conversations privées, comme la liste des canaux (#1643). */
export function knownThreads(s: State, filter: ThreadsFilter = s.threadsFilter): ThreadEntry[] {
  return threadsEverywhere(s, filter).filter((t) => {
    const c = threadChannel(s, t.roomId);
    return !!c && inTeam(c, s.teamId);
  });
}

/**
 * Les autres équipes où un de « Mes fils » attend (#1643) : leur point s’allume dans la colonne
 * des équipes. Un canal en sourdine n’allume rien (#378), ni un fil que l’équipe ouverte montre déjà.
 */
export function teamsWithUnreadThreads(s: State): Set<string> {
  const found = new Set<string>();
  for (const t of threadsEverywhere(s, "mine")) {
    const c = t.fresh ? threadChannel(s, t.roomId) : undefined;
    if (!c || c.notify === "mute" || inTeam(c, s.teamId)) continue;
    for (const id of c.teamIds.length ? c.teamIds : [OTHER_TEAM]) found.add(id);
  }
  return found;
}

/**
 * L’équipe ouverte, à dire dans « Fils de discussion » (#1643). `null` quand il n’y en a qu’une :
 * la liste montre alors tous les fils, et l’écran n’a rien à préciser.
 */
export function threadsTeam(s: State): RailTeam | null {
  const rail = railTeams(s.teams, s.channels);
  return rail.length > 1 ? (rail.find((t) => t.id === s.teamId) ?? null) : null;
}

/**
 * Nombre de la pastille de « Fils de discussion » : les fils non lus parmi « Mes fils », quel
 * que soit le filtre affiché. « Tous les fils » ajoute ceux des canaux déjà ouverts sur cet
 * appareil : les compter ferait monter la pastille à chaque canal visité (#515).
 */
export const unreadThreadCount = (s: State) => knownThreads(s, "mine").filter((t) => t.fresh).length;

/**
 * Jusqu’où les réponses des fils ont été vues, canal par canal (#1740) : l’heure de la plus
 * récente à la dernière visite. `since` vaut pour un canal jamais visité : la première
 * utilisation sur cet appareil. Sans elle, chaque fil ancien jamais ouvert marquerait son canal.
 */
export interface ThreadReplies {
  since: number;
  rooms: Record<string, number>;
}

/** Lues à l’ouverture de la session. La démo ne garde rien. */
function loadThreadReplies() {
  if (backend.mode !== "tauri") return;
  const kept = load<Partial<ThreadReplies> | null>(THREAD_REPLIES_KEY, null);
  if (typeof kept?.since === "number" && kept.rooms && typeof kept.rooms === "object") {
    setState({ threadReplies: { since: kept.since, rooms: kept.rooms } });
    return;
  }
  const threadReplies = { since: Date.now(), rooms: {} };
  persist(THREAD_REPLIES_KEY, threadReplies);
  setState({ threadReplies });
}

const repliesSeenUntil = ({ threadReplies }: State, roomId: string) =>
  Math.max(threadReplies.since, threadReplies.rooms[roomId] ?? 0);

/** Fil lancé par soi, ou où l’on a répondu : « Fils de discussion » le compte déjà (#515). */
const isMyThread = (s: State, roomId: string, root: string) =>
  s.participated.some((p) => p.root.eventId === root) ||
  !!s.seenThreads[root]?.root.own ||
  !!s.timelines[tlKey(roomId, root)]?.items.some((m) => m.own);

/**
 * Le canal a de nouvelles réponses dans un fil où l’on n’a pas participé (#1740) : rien
 * d’autre ne les signale, sa rangée porte un point discret. Il ne devient pas non lu (#502).
 * Rien en sourdine, ni avant de savoir quels fils sont les nôtres. Rien non plus pour un fil
 * suivi, que « Mes fils » compte, ni pour un fil que l’on ne suit plus (#1773).
 */
export function hasOtherReplies(s: State, c: Channel): boolean {
  if (!c.unreadThreads.length || c.invited || c.notify === "mute" || !s.participatedKnown) return false;
  const seen = repliesSeenUntil(s, c.id);
  return c.unreadThreads.some(
    (root) => (c.unreadThreadTs?.[root] ?? 0) > seen && !(root in s.threadFollows) && !isMyThread(s, c.id, root),
  );
}

/** Ce fil est dans « Mes fils » : suivi, ou l’on y a participé sans avoir cessé de le suivre (#1773). */
export const followsThread = (s: State, roomId: string, rootId: string) =>
  s.threadFollows[rootId] ?? isMyThread(s, roomId, rootId);

/** Canal ouvert, ou marqué comme lu : sa marque s’efface ; ses fils restent à lire (#1740). */
function seeThreadReplies(roomId: string) {
  const latest = Math.max(0, ...Object.values(channelById(state, roomId)?.unreadThreadTs ?? {}));
  if (latest <= repliesSeenUntil(state, roomId)) return;
  // Un canal quitté n’a plus rien à garder.
  const here = new Set([...state.channels, ...state.replaced].map((c) => c.id));
  const kept = Object.entries(state.threadReplies.rooms).filter(([id]) => here.has(id));
  const threadReplies = { ...state.threadReplies, rooms: { ...Object.fromEntries(kept), [roomId]: latest } };
  setState({ threadReplies });
  if (backend.mode === "tauri") persist(THREAD_REPLIES_KEY, threadReplies);
}

/** Réponses non lues d’après la liste du serveur, sauf si le fil a été lu ici depuis. */
function serverUnread(s: State, p: ParticipatedThread): boolean {
  if (!p.unread || !p.root.eventId) return false;
  const readAt = s.threadsRead[p.root.eventId];
  return readAt === undefined || readAt < (p.root.thread?.latestTs ?? 0);
}

/**
 * Jusqu’où un fil lu à l’instant est lu : au moins sa dernière réponse connue, par la liste des fils
 * ou par le fil ouvert, où une réponse peut arriver avant la liste (#1932). Elle porte l’heure du
 * serveur : sur un ordinateur qui retarde, elle est dans le futur, et le fil resterait non lu.
 */
const threadReadAt = (s: State, roomId: string, rootId: string) =>
  Math.max(
    Date.now(),
    ...s.participated.filter((p) => p.root.eventId === rootId).map((p) => p.root.thread?.latestTs ?? 0),
    ...(s.timelines[tlKey(roomId, rootId)]?.items ?? []).map((m) => m.ts),
  );

/** Le plus récent de deux résumés d’un même fil (canal chargé, liste du serveur). */
function newerThread(a: ThreadInfo | null, b: ThreadInfo | null): ThreadInfo | null {
  if (!a || !b) return a ?? b;
  const latest = (b.latestTs ?? 0) > (a.latestTs ?? 0) ? b : a;
  return { ...latest, count: Math.max(a.count, b.count) };
}

export function setThreadsFilter(threadsFilter: ThreadsFilter) {
  setState({ threadsFilter });
  persist(THREADS_FILTER_KEY, threadsFilter);
}

/** Comme la mise à jour : les rapports sont ceux de l’appareil, même pendant la démo lancée dans l’app. */
const reporter = (): Pick<Backend, "errorReports" | "setErrorReports"> =>
  isTauri() && backend.mode === "demo" ? { errorReports, setErrorReports } : backend;

const reportsState = (r: ErrorReports) => (r.on ? "envoyés" : "éteints");

/** Où en sont les rapports d’erreur (#1695). Sans réponse du moteur, rien ne s’affiche. */
export async function loadErrorReports() {
  try {
    setState({ errorReports: await reporter().errorReports() });
  } catch (e) {
    console.warn("rapports d’erreur indisponibles\u00a0:", errorText(e));
  }
}

/** Accepte ou coupe les rapports. Un échec est rendu, après avoir relu ce que le moteur applique. */
export async function sendErrorReports(send: boolean) {
  try {
    setState({ errorReports: await reporter().setErrorReports(send) });
  } catch (e) {
    await loadErrorReports();
    throw e;
  }
}

/** L’agent n’a pas choisi, et ne sait pas encore ce que fait cette version. */
export const errorReportsToTell = ({ errorReports: r, errorReportsTold, session }: State): boolean =>
  session.kind === "ready" && !!r?.available && r.choice === null && errorReportsTold !== reportsState(r);

/** L’agent est informé de l’état en cours. */
export function tellErrorReports() {
  if (!state.errorReports?.available) return;
  const errorReportsTold = reportsState(state.errorReports);
  setState({ errorReportsTold });
  persist(REPORTS_TOLD_KEY, errorReportsTold);
}

/** Diagnostic des notifications push (#681) : les abonnements du compte. */
export const loadPushers = () => backend.pushers();

export function setEmoticons(emoticons: boolean) {
  setState({ emoticons });
  persist(EMOTICONS_KEY, emoticons);
}

/** « ⌘ Entrée envoie le message » (#650), propre à l’appareil. */
export function setSendWithModifier(sendWithModifier: boolean) {
  setState({ sendWithModifier });
  persist(SEND_WITH_MODIFIER_KEY, sendWithModifier);
}

/** « Regrouper les non-lus en tête » (#649), propre à l’appareil. */
export function setUnreadFirst(unreadFirst: boolean) {
  setState({ unreadFirst });
  persist(UNREAD_FIRST_KEY, unreadFirst);
}

/**
 * Tri d’une section de la barre latérale (#743), comme les catégories de Mattermost : par nom,
 * ou par activité récente. Gardé sur cet appareil.
 */
export type SectionSort = "name" | "recent";

/** Le tri par défaut : les messages directs par activité, le reste par nom. */
export const defaultSectionSort = (sectionId: string): SectionSort => (sectionId === "dms" ? "recent" : "name");

export function setSectionSort(sectionId: string, sort: SectionSort) {
  const sectionSort = { ...state.sectionSort, [sectionId]: sort };
  setState({ sectionSort });
  persist(SECTION_SORT_KEY, sectionSort);
}

/** « Densité des messages » (#793) : compacte ou standard, sur cet ordinateur. */
export function setCompact(compact: boolean) {
  setState({ compact });
  persist(COMPACT_KEY, compact);
}

/** « Largeur de la conversation » (#1007) : centrée ou pleine largeur, sur cet ordinateur. */
export function setCentered(centered: boolean) {
  setState({ centered });
  persist(CENTERED_KEY, centered);
}

/** « Replier les images » (#1774) : toutes, celles qu’on avait repliées ou rouvertes comprises. */
export function setFoldImages(foldImages: boolean) {
  setState({ foldImages, imageFolds: {} });
  persist(FOLD_IMAGES_KEY, foldImages);
}

/** Replie ou rouvre une image (#1774), jusqu’à la fermeture d’Alpaga. */
export function foldImage(eventId: string, folded: boolean) {
  setState({ imageFolds: { ...state.imageFolds, [eventId]: folded } });
}

/** « Noms en couleur » (#1008), sur cet appareil. */
export function setNameColors(nameColors: boolean) {
  setState({ nameColors });
  persist(NAME_COLORS_KEY, nameColors);
}

/** « Aperçus de liens » (#16) ; coupés, les aperçus proposés disparaissent. */
export function setLinkPreviews(linkPreviews: boolean) {
  setState(linkPreviews ? { linkPreviews } : { linkPreviews, composerPreviews: {} });
  persist(LINK_PREVIEWS_KEY, linkPreviews);
}

// ------------------------------------------------------- mise à jour de l’app (#10)

/** Après celle du lancement, une vérification toutes les 6 heures. */
export const UPDATE_INTERVAL = 6 * 60 * 60 * 1000;
let updateTimer: number | undefined;

/**
 * Comme l’ouverture de session (#895) : la mise à jour est celle de l’ordinateur. La démo lancée
 * dans l’app cherche donc la vraie ; dans un navigateur, la démo en simule une (#913).
 */
const updater = (): Pick<Backend, "updateCheck" | "updateInstall" | "onUpdateProgress" | "updateMode"> =>
  isTauri() && backend.mode === "demo" ? { updateCheck, updateInstall, onUpdateProgress, updateMode } : backend;

/** Bureau seulement (App.tsx). Dans un navigateur, la démo ne propose rien, sauf avec `?mise-a-jour`. */
export function startUpdateChecks() {
  if (updateTimer !== undefined) return;
  void loadUpdateMode();
  void checkForUpdate();
  updateTimer = window.setInterval(() => void checkForUpdate(), UPDATE_INTERVAL);
}

/**
 * Le paquet `.deb` et une compilation de développement ne cherchent rien (#918) : le moteur
 * répond alors « rien trouvé » à chaque recherche, et « À propos » ne doit pas en conclure
 * qu’Alpaga est à jour. Sans réponse du moteur, l’app reste dite « à jour seule ».
 */
export async function loadUpdateMode() {
  try {
    setState({ updateMode: await updater().updateMode() });
  } catch {
    // Le bouton « Rechercher une mise à jour » reste, comme avant.
  }
}

/**
 * Cherche une version plus récente. Une vérification automatique qui
 * échoue (hors ligne, GitHub injoignable) ne dit rien ; celle demandée dans « À propos » le dit.
 */
export async function checkForUpdate(asked = false) {
  if (state.update.kind === "installing" || state.update.kind === "checking") return;
  if (asked) setState({ update: { kind: "checking" } });
  try {
    const found = await updater().updateCheck();
    // Un clic « Installer » pendant la recherche : l’installation garde la main.
    if (installing()) return;
    setState({ update: found ? foundUpdate(found) : { kind: "current" } });
  } catch (e) {
    // Écran de secours (#1186) : la recherche du lancement a pu répondre entre-temps. Son résultat reste.
    if (asked && checking())
      setState({ update: { kind: "failed", message: errorText(e), version: null } });
  }
}

const foundUpdate = ({ version, notes, needs }: AvailableUpdate): UpdateStatus =>
  needs ? { kind: "blocked", version, ...needs } : { kind: "available", version, notes };

const installing = () => state.update.kind === "installing";
const checking = () => state.update.kind === "checking";

/** « Plus tard » : l’avis de cette version se ferme jusqu’au prochain lancement. */
export function dismissUpdate() {
  const u = state.update;
  const version = u.kind === "available" || u.kind === "failed" ? u.version : null;
  if (version) setState({ updateDismissed: version });
}

/**
 * « Installer et redémarrer » : seulement sur un clic, jamais pendant la saisie d’un message.
 * Les brouillons sont rangés d’abord, pour les retrouver après le redémarrage.
 */
export async function installUpdate() {
  const u = state.update;
  const version = u.kind === "available" || u.kind === "failed" ? u.version : null;
  if (!version) return;
  setState({ update: { kind: "installing", version, percent: null } });
  flushDrafts();
  await Promise.all([draftWrites, directWrites]);
  const stop = await updater().onUpdateProgress(({ downloaded, total }) => {
    if (state.update.kind !== "installing") return;
    const percent = total ? Math.min(100, Math.floor((downloaded * 100) / total)) : null;
    setState({ update: { ...state.update, percent } });
  });
  try {
    await updater().updateInstall();
  } catch (e) {
    setState({ update: { kind: "failed", message: errorText(e), version } });
  } finally {
    stop();
  }
}

// ------------------------------------------------------- aperçus de liens (#16)

/** Délai après la dernière frappe avant de lire la page d’un lien. */
const PREVIEW_DELAY = 800;
const previewTimers = new Map<string, number>();

/** Après une frappe : propose l’aperçu du premier lien, s’il a changé. */
function schedulePreview(key: string, text: string) {
  window.clearTimeout(previewTimers.get(key));
  const url = state.linkPreviews ? firstLink(text) : null;
  const current = state.composerPreviews[key];
  if (current && current.url !== url) dropPreview(key);
  if (!url || current?.url === url || state.removedPreviews[key]?.url === url) return;
  previewTimers.set(
    key,
    window.setTimeout(() => {
      previewTimers.delete(key);
      backend.linkPreview(url).then(
        (preview) => {
          // Le texte a pu changer pendant la lecture de la page.
          if (!preview || !state.linkPreviews || firstLink(state.drafts[key] ?? "") !== url) return;
          setState((s) => ({ composerPreviews: { ...s.composerPreviews, [key]: preview } }));
        },
        () => {},
      );
    }, PREVIEW_DELAY),
  );
}

function dropPreview(key: string) {
  setState((s) => {
    const { [key]: _gone, ...rest } = s.composerPreviews;
    return { composerPreviews: rest };
  });
}

/** « Retirer l’aperçu » : ce lien n’en aura plus dans cette zone de saisie, sauf s’il est remis. */
export function removeComposerPreview(key: string) {
  const preview = state.composerPreviews[key];
  if (preview) setState((s) => ({ removedPreviews: { ...s.removedPreviews, [key]: preview } }));
  dropPreview(key);
}

/** « Remettre l’aperçu » (#628) : celui qui vient d’être retiré revient, sans relire la page. */
export function restoreComposerPreview(key: string) {
  const preview = state.removedPreviews[key];
  if (!preview) return;
  setState((s) => {
    const { [key]: _gone, ...rest } = s.removedPreviews;
    return { removedPreviews: rest, composerPreviews: { ...s.composerPreviews, [key]: preview } };
  });
}

/**
 * Fils où l’utilisateur a participé, dans tous les salons : ce que le moteur
 * sait déjà, puis la suite par l’événement `participatedThreads`. Le moteur ne
 * redemande que les salons dont l’activité a changé.
 */
export async function refreshParticipated() {
  try {
    onParticipated(await backend.threadsParticipated());
  } catch {
    setState({ participatedLoading: false, participatedKnown: true });
  }
}

function onParticipated(update: ParticipatedUpdate) {
  // Au début d'une recherche, une liste encore vide ne remplace pas la précédente.
  setState((s) => ({
    participated: update.loading && !update.items.length ? s.participated : update.items,
    participatedLoading: update.loading,
    participatedMissing: update.missing ?? [],
    participatedKnown: s.participatedKnown || !update.loading,
  }));
}

/** Salons dont « Fils de discussion » montre les fils : l’équipe ouverte et les conversations privées. */
export const threadRooms = (s: State) => s.channels.filter((c) => !c.invited && inTeam(c, s.teamId)).map((c) => c.id);

/** « Tous les fils » : demande au serveur ceux de ces salons. Le moteur saute ceux qu’il vient de lire. */
export async function searchAllThreads(roomIds: string[]) {
  setState({ allThreadsLoading: true });
  try {
    onAllThreads(await backend.threadsAll(roomIds));
  } catch {
    // Rien n’a été cherché : la vue ne doit pas dire qu’il n’y a aucun fil.
    setState({ allThreadsLoading: false, allThreadsMissing: roomIds });
  }
}

function onAllThreads(update: ParticipatedUpdate) {
  setState({ allThreads: update.items, allThreadsLoading: update.loading, allThreadsMissing: update.missing ?? [] });
}

/** Nombre de salons affichés où la recherche des fils a échoué, pour l’affichage choisi. */
export function threadRoomsMissing(s: State, filter: ThreadsFilter): number {
  const missing = new Set(filter === "all" ? [...s.participatedMissing, ...s.allThreadsMissing] : s.participatedMissing);
  return threadRooms(s).filter((id) => missing.has(id)).length;
}

// ---------------------------------------------------------------- suivre un fil (#1773)

/** Change à chaque fin de session : une réponse du moteur attendue avant est jetée. */
let followTurn = 0;
/** Choix confiés au moteur et pas encore finis. */
let followsPending = 0;
/** Un choix a échoué, ou la liste a changé pendant un envoi : elle est à relire. */
let followsStale = false;

const showFollows = (list: ThreadFollow[] | undefined) =>
  setState({ threadFollows: Object.fromEntries((list ?? []).map((f) => [f.rootId, f.followed])) });

/** Lit les choix du compte. Sans eux, « Mes fils » s’en tient aux fils où l’on a participé. */
function loadThreadFollows() {
  const turn = followTurn;
  const target = backend;
  followsStale = false;
  Promise.resolve()
    .then(() => target.threadFollows())
    .then(
      (list) => {
        if (turn === followTurn && followsPending === 0) showFollows(list);
      },
      (e) => console.warn("fils suivis indisponibles\u00a0:", errorText(e)),
    );
}

function onThreadFollows(list: ThreadFollow[]) {
  if (followsPending > 0) followsStale = true;
  else showFollows(list);
}

/** « Suivre ce fil » ou « Ne plus suivre ce fil », sur tous les appareils du compte. */
export async function followThread(roomId: string, rootId: string, followed: boolean) {
  const turn = followTurn;
  followsPending += 1;
  setState((s) => ({ threadFollows: { ...s.threadFollows, [rootId]: followed } }));
  try {
    const list = await backend.threadFollow(roomId, rootId, followed);
    if (turn !== followTurn) return;
    if (followsPending === 1) showFollows(list);
    notify(
      followed
        ? `Vous suivez ce fil : ses réponses se voient dans ${IS_MOBILE ? "l’onglet « Fils »" : "« Mes fils »"}.`
        : "Vous ne suivez plus ce fil. Une mention vous préviendra toujours.",
    );
  } catch (e) {
    if (turn !== followTurn) return;
    followsStale = true;
    notify(`Votre choix n’a pas été enregistré : ${errorText(e)}`);
  } finally {
    if (turn === followTurn) {
      followsPending -= 1;
      if (followsPending === 0 && followsStale) loadThreadFollows();
    }
  }
}

const threadTimers = new Map<string, number>();
/** Redemande bientôt les fils d’un salon où l’on a participé (une fois pour plusieurs changements). */
function refreshRoomThreadsSoon(roomId: string, delay = 2000) {
  window.clearTimeout(threadTimers.get(roomId));
  threadTimers.set(
    roomId,
    window.setTimeout(() => {
      threadTimers.delete(roomId);
      void backend.threadsRefresh(roomId).catch(() => {});
    }, delay),
  );
}

/** Fils non lus de chaque canal à la mise à jour précédente. */
let lastUnreadThreads = new Map<string, string[]>();
let participatedAsked = false;
/**
 * Première liste des salons : la recherche des fils où l’on a participé
 * démarre. Ensuite, un canal qui gagne un fil non lu voit sa liste redemandée
 * (dernière réponse, nombre de réponses).
 */
function followThreads(update: RoomsUpdate) {
  if (state.session.kind !== "ready") return;
  if (!participatedAsked && update.channels.length) {
    participatedAsked = true;
    void refreshParticipated();
  }
  const next = new Map(update.channels.map((c) => [c.id, c.unreadThreads] as const));
  for (const [roomId, roots] of next) {
    const before = lastUnreadThreads.get(roomId);
    if (before && roots.some((root) => !before.includes(root))) refreshRoomThreadsSoon(roomId);
  }
  lastUnreadThreads = next;
}

function resetThreads() {
  participatedAsked = false;
  lastUnreadThreads = new Map();
  threadTimers.forEach((timer) => window.clearTimeout(timer));
  threadTimers.clear();
}

// ---------------------------------------------------------------- événements

const NO_VERIFICATION = { verification: null, verificationReceived: false };

/** La vérification en cours reste-t-elle affichée quand la session change d’état ? */
function keepsVerification(s: State, next: SessionState): boolean {
  if (next.kind === "needsRecovery" || (next.kind === "ready" && !next.verified)) return true;
  // Demande reçue (#1725) : aussi dans une session déjà vérifiée, ou pas encore ouverte. Sa
  // fenêtre dit la fin, sauf après l’écran « Vérifiez cette session », qui vient de la dire.
  if (!s.verificationReceived || (next.kind !== "ready" && next.kind !== "syncing")) return false;
  return !(s.session.kind === "needsRecovery" && s.verification?.stage === "done");
}

/** Changement d’état de la session, annoncé par le moteur (exportée pour les tests). */
export function onSession(session: SessionState) {
  setState((s) => ({
    session,
    showRecovery: session.kind === "ready" && (!session.verified || session.keysMissing) ? s.showRecovery : false,
    ...(keepsVerification(s, session) ? {} : NO_VERIFICATION),
  }));
  if (session.kind === "ready" || session.kind === "needsRecovery") loadSaved();
  if (session.kind === "ready") loadMentionLog();
  if (session.kind === "ready") {
    loadReminders();
    loadScheduled();
  }
  if (session.kind === "ready") loadDigest();
  if (session.kind === "ready") loadThreadReplies();
  if (session.kind === "ready") loadThreadFollows();
  if (session.kind === "ready") void loadDoNotDisturb();
  if (session.kind === "ready") void loadNotifyHours();
  if (session.kind === "ready") maybeWelcome();
  // Canal rouvert pendant l’écran de chargement (#1483) : c’est maintenant qu’on le voit.
  if (session.kind === "ready" && onScreen()) markCurrentRead();
  if (session.kind === "loggedOut") {
    forgetAccount();
    // Ce que l'interface garde sur le disque pour le compte : sections repliées,
    // ancienne liste en clair d'une session qui n'a pas pu la reprendre. Une
    // session encore rangée (trousseau refusé) les retrouve au lancement suivant.
    if (!session.kept) {
      forget(COLLAPSED_KEY);
      forget(LAST_PLACE_KEY);
      forget(LEGACY_SAVED_KEY);
      forget(THREAD_REPLIES_KEY);
    }
    setState(emptyAccount());
  }
}

/** L’accueil du premier lancement a été montré (#676) : il ne revient pas. */
const WELCOME_KEY = "alpaga.welcomeSeen";

/**
 * Premier lancement (#676) : l’accueil, une fois, dans l’app (jamais dans la démo, ni sur le
 * téléphone pour l’instant), une fois la session vérifiée et rien d’autre à l’écran. Il est
 * noté vu dès qu’il s’ouvre : Échap ou un clic à côté ne le font pas revenir.
 */
function maybeWelcome() {
  const s = state;
  if (backend.mode !== "tauri" || IS_MOBILE || load(WELCOME_KEY, false)) return;
  if (s.session.kind !== "ready" || !s.session.verified || s.session.keysMissing || s.showRecovery || s.modal) return;
  persist(WELCOME_KEY, true);
  openModal("welcome");
}

/**
 * Ce que l'état tient du compte, ou de la démo : vidé à la déconnexion et au
 * changement de moteur. Restent les réglages du poste (thème, filtre des fils).
 */
function emptyAccount(): Partial<State> {
  return {
    teams: [],
    teamInvites: [],
    replaced: [],
    channels: [],
    sections: [],
    sectionOrder: [],
    timelines: {},
    unreadFrom: {},
    pins: {},
    typing: {},
    sending: {},
    external: {},
    teamId: "",
    teamChosen: false,
    channelId: null,
    lastChannel: {},
    view: "channel",
    directDraft: null,
    directPeople: {},
    directSending: false,
    rhs: null,
    modal: null,
    modalRoom: null,
    collapsed: {},
    drafts: {},
    draftTimes: {},
    maybeSent: {},
    editing: {},
    replying: {},
    deleting: null,
    roomNotice: null,
    ignoredUsers: [],
    ignoredKnown: false,
    ignoring: null,
    forwarding: null,
    reporting: null,
    versionsOf: null,
    linked: {},
    viewing: null,
    downloaded: {},
    imageFolds: {},
    composerFiles: {},
    uncleaned: null,
    uploadLimit: null,
    rights: {},
    mentionRefs: {},
    mentionable: {},
    knownTeams: {},
    saved: [],
    mentionLog: [],
    reminders: [],
    remindTarget: null,
    scheduled: [],
    laterTarget: null,
    resending: null,
    digest: NO_DIGEST,
    digestError: null,
    digestUnreadable: null,
    digestPending: false,
    digestErasing: false,
    digestSetup: null,
    digestEngine: NO_ENGINE,
    showRecovery: false,
    ...NO_VERIFICATION,
    seenThreads: {},
    participated: [],
    participatedLoading: false,
    participatedMissing: [],
    allThreads: [],
    allThreadsLoading: false,
    allThreadsMissing: [],
    threadFollows: {},
    participatedKnown: false,
    threadReplies: NO_THREAD_REPLIES,
    threadsRead: {},
    search: NO_FILTERS,
    searchIndex: { kind: "none" },
    indexHits: null,
    roomFiles: {},
  };
}

/** Ce que le module tient de la session : listes à relire, demandes et minuteries en attente. */
function forgetAccount() {
  linkedAsked.clear();
  linkedWaiting.length = 0;
  forgetVerdicts();
  knownFor = {};
  knownLoading.clear();
  forgetComposerFiles();
  resetSaved();
  followTurn += 1;
  followsPending = 0;
  followsStale = false;
  resetDrafts();
  resetThreads();
  onSyncStatus(true);
  // Le moteur arrête la tâche qui aurait dit la fin de la reprise (#1613).
  onSyncResuming(null);
  digestSession++;
  digestSeenAsked = 0;
  digestQuestion = null;
  digestSaving = null;
  digestActivating = false;
  pendingOpen = null;
  lastRhs = null;
  placeUsed = false;
  window.clearTimeout(placeTimer);
  pendingTeam = null;
  pendingPlaces.clear();
  pendingLayout = null;
  pendingTeams = null;
  openInEngine.clear();
  underway = new Map();
  givenBack.clear();
  startingWith = new Set();
  markTimers.forEach((timer) => window.clearTimeout(timer));
  markTimers.clear();
}

/** Canaux que l’on quitte d’ici : leur disparition n’a pas à s’expliquer. */
const leaving = new Set<string>();

/**
 * Le canal ouvert vient de sortir de la liste sans qu’on l’ait quitté d’ici (#1095) : quitté
 * depuis un autre appareil, ou retiré par un administrateur. Sans un mot, l’app semblait sauter
 * d’elle-même à un autre canal.
 */
function sayIfGone(shown: (Channel | undefined)[], update: RoomsUpdate) {
  const present = (id: string) => [...update.channels, ...(update.replaced ?? [])].some((c) => c.id === id);
  const gone = shown.find((c) => c && !c.invited && !leaving.has(c.id) && !present(c.id));
  for (const id of leaving) if (!present(id)) leaving.delete(id);
  if (!gone || !update.channels.length) return;
  notify(
    isDirect(gone)
      ? `Vous n’êtes plus dans la conversation avec ${channelTitle(gone)}.`
      : `Vous n’êtes plus membre de ${channelTitle(gone)}.`,
  );
}

function onRooms(update: RoomsUpdate) {
  const open = state.view === "channel" ? state.channels.find((c) => c.id === state.channelId) : undefined;
  const thread = state.rhs?.kind === "thread" ? channelById(state, state.rhs.roomId) : undefined;
  setState(withPending(update));
  // Le fil ouvert à droite peut être d’un autre canal (#1841) : lui aussi disparaît en le disant.
  sayIfGone([open, thread], update);
  closeGoneThread();
  openJoinedTeam();
  // Brouillons des canaux (#652) : lus une fois, pour marquer leur ligne d’un crayon.
  const listed = [...update.channels, ...(update.replaced ?? [])];
  for (const c of listed) if (!c.invited) restoreDraft(c.id, null);
  void restoreDirectDrafts();
  followThreads(update);
  markOpenThreadRead();
  // Réponse de fil arrivée dans le canal que l’on regarde (#1740).
  if (state.view === "channel" && state.channelId && state.channelId !== heldUnread && onScreen())
    seeThreadReplies(state.channelId);
  // Rejoint par son adresse (/join #canal:serveur, #742) : on le reconnaît à ses adresses.
  const pending = pendingOpen;
  const joined = pending && listed.find((c) => (c.id === pending.id || c.aliases.includes(pending.id)) && !c.invited);
  if (joined) {
    pendingOpen = null;
    if (pending.threadRoot) void openThreadBesideChannel(joined.id, pending.threadRoot);
    else void openChannel(joined.id, true, pending.exact);
    return;
  }
  // Le canal ouvert vient d’être remplacé, et l’on est dans la nouvelle version : on y passe.
  const next = open && state.replaced.find((c) => c.id === open.id)?.replacedBy;
  if (next) {
    notify(`${channelTitle(open)} a été remplacé par une nouvelle version : vous y êtes.`);
    void openChannel(next, true);
    return;
  }
  ensureSelection();
}

/**
 * Canal marqué non lu à la main (#498) pendant qu’on y est : il ne redevient pas lu tout seul
 * (message qui arrive, retour sur la fenêtre). En sortir lève la garde ; y revenir le lit.
 */
let heldUnread: string | null = null;

/**
 * « Marquer comme non lu » ou « Marquer comme lu », depuis le menu d’un canal (#498). `hold` :
 * le canal garde sa place dans la liste jusqu’au prochain canal ouvert (#857).
 */
export async function setChannelUnread(roomId: string, unread: boolean, hold = true) {
  // La garde ne vaut que pour le canal où l’on est : marqué depuis la liste, un autre canal
  // redevient lu dès qu’on l’ouvre (#621).
  if (unread) {
    if (roomId === state.channelId && state.view === "channel") heldUnread = roomId;
    // L'accusé de lecture prévu juste avant ne part plus, même si l'on quitte le canal avant
    // son heure : la garde ci-dessus tombe en changeant de canal, ou en revenant à la liste
    // au téléphone (#827, #1535).
    const key = tlKey(roomId, null);
    window.clearTimeout(markTimers.get(key));
    markTimers.delete(key);
  } else {
    if (heldUnread === roomId) heldUnread = null;
    forgetUnreadFrom(roomId);
    seeThreadReplies(roomId);
  }
  const before = channelById(state, roomId);
  if (hold && before && !(roomId in state.unreadHeld))
    setState((s) => ({ unreadHeld: { ...s.unreadHeld, [roomId]: heldPlace(before) } }));
  setState((s) => ({ channels: s.channels.map((c) => (c.id === roomId ? { ...c, unread } : c)) }));
  try {
    await (unread ? backend.setMarkedUnread(roomId, true) : backend.markRead(roomId));
  } catch (e) {
    notify(errorText(e));
  }
}

/** Canaux rouverts depuis leur marque « non lu à partir d’ici » : elle tombe en les quittant (#741). */
const unreadFromSeen = new Set<string>();

function forgetUnreadFrom(roomId: string) {
  unreadFromSeen.delete(roomId);
  if (!(roomId in state.unreadFrom)) return;
  setState((s) => {
    const { [roomId]: _gone, ...rest } = s.unreadFrom;
    return { unreadFrom: rest };
  });
}

/**
 * « Marquer comme non lu » sur un message (#741), comme dans Mattermost : le canal redevient
 * non lu, et le repère « Nouveaux messages » se pose au-dessus de ce message, tout de suite
 * puis à la prochaine visite, qui rend le canal lu. Le serveur ne laisse pas reculer la
 * position lue (m.fully_read) : la marque non lue du canal (m.marked_unread) est partagée
 * avec Tchap web, le message où reprendre reste sur cet appareil, le temps de la séance.
 */
export async function markUnreadFrom(roomId: string, m: Message) {
  if (!m.eventId || m.sendState) return;
  unreadFromSeen.delete(roomId);
  setState((s) => ({ unreadFrom: { ...s.unreadFrom, [roomId]: m.id } }));
  announce("Canal marqué comme non lu à partir de ce message.");
  await setChannelUnread(roomId, true);
}

/**
 * Canaux non lus que « Tout marquer comme lu » vise (#606). Une équipe : ses canaux, sans
 * les messages directs, qui s’affichent dans toutes les équipes. Une section : ce qu’elle
 * montre dans l’équipe ouverte, messages directs compris, puisqu’on les y a rangés. Un canal
 * marqué pour les réponses d’un fil en est : sa marque s’efface avec les autres (#1740).
 */
export function unreadIn(s: State, scope: string): Channel[] {
  const unread = (c: Channel) => !c.invited && (c.unread || c.mentions > 0 || hasOtherReplies(s, c));
  if (s.teams.some((t) => t.id === scope))
    return s.channels.filter((c) => unread(c) && !isDirect(c) && c.teamIds.includes(scope));
  return s.channels.filter((c) => unread(c) && !c.favourite && c.section === scope && inTeam(c, s.teamId));
}

/** Marque comme lus, d’un coup, les canaux non lus d’une équipe ou d’une section (#606). Les fils gardent leur lecture. */
export async function markAllRead(scope: string) {
  const targets = unreadIn(state, scope);
  setState({ modal: null, modalRoom: null });
  // Tout lire d’un coup vide « Non lus » aussitôt : rien n’y reste gelé.
  await Promise.all(targets.map((c) => setChannelUnread(c.id, false, false)));
  announce(targets.length === 1 ? "1 canal marqué comme lu." : `${targets.length} canaux marqués comme lus.`);
}

const markTimers = new Map<string, number>();
/** Le chat est recouvert par un autre onglet, rien n’y est lu. */
let chatCovered = false;
export const setChatCovered = (covered: boolean) => {
  chatCovered = covered;
};

/** Le chat est-il sous les yeux ? Ni fenêtre cachée ou derrière une autre, ni écran de chargement. */
const onScreen = () =>
  !chatCovered && state.session.kind === "ready" && typeof document !== "undefined" && document.hasFocus();

/** Accusé de lecture du canal (`threadRoot` nul) ou d'un de ses fils. */
function markReadSoon(roomId: string, threadRoot: string | null = null) {
  if (chatCovered) return;
  if (!threadRoot && roomId === heldUnread) return;
  const key = tlKey(roomId, threadRoot);
  window.clearTimeout(markTimers.get(key));
  markTimers.set(
    key,
    window.setTimeout(() => {
      markTimers.delete(key);
      // Marqué non lu entre-temps (#498, #741) : l'accusé prévu avant ne part plus.
      if (!threadRoot && roomId === heldUnread) return;
      // Fil lu ici : sa pastille s'efface sans attendre la prochaine liste du serveur.
      if (threadRoot) setState((s) => ({ threadsRead: { ...s.threadsRead, [threadRoot]: threadReadAt(s, roomId, threadRoot) } }));
      void backend.markRead(roomId, threadRoot).catch(() => {});
    }, 800),
  );
}

/** Fil ouvert à droite et sous les yeux : ses réponses non lues deviennent lues. */
function markOpenThreadRead() {
  const s = state;
  const rhs = s.rhs;
  if (rhs?.kind !== "thread" || !document.hasFocus()) return;
  if (
    channelById(s, rhs.roomId)?.unreadThreads.includes(rhs.rootId) ||
    s.participated.some((p) => p.root.eventId === rhs.rootId && serverUnread(s, p))
  ) {
    markReadSoon(rhs.roomId, rhs.rootId);
  }
}

export function markCurrentRead() {
  const s = state;
  const current = channelById(s, s.channelId);
  if (current && !current.invited && (current.unread || current.mentions) && s.view === "channel") {
    markReadSoon(current.id);
  }
  if (current && s.view === "channel" && !chatCovered && current.id !== heldUnread) seeThreadReplies(current.id);
  markOpenThreadRead();
  markDigestSeen();
}

/**
 * Fils vus jusqu’ici, après l’arrivée des messages chargés d’un canal : chaque racine qui
 * porte un fil est retenue avec son dernier résumé ; une racine revenue sans fil (message
 * supprimé) est oubliée. Celles qui ne sont plus parmi les messages chargés restent.
 */
function seenThreadsAfter(seen: State["seenThreads"], roomId: string, items: Message[]): State["seenThreads"] {
  const next = { ...seen };
  for (const m of items) {
    if (!m.eventId) continue;
    if (m.thread) next[m.eventId] = { roomId, root: m };
    else delete next[m.eventId];
  }
  return next;
}

/** `id` du dernier changement de membres (invitation, arrivée, départ, retrait) parmi ces messages. */
function lastMembership(items: Message[] | undefined): string | null {
  if (!items) return null;
  for (let i = items.length - 1; i >= 0; i--) if (items[i].kind === "membership") return items[i].id;
  return null;
}

function onTimeline(update: TimelineUpdate) {
  const key = tlKey(update.roomId, update.threadRoot);
  // Un changement de membres venu de la synchronisation (autre client, invitation acceptée)
  // rend périmées les listes de membres déjà lues : mentions et panneau des membres.
  const latest = update.threadRoot ? null : lastMembership(update.items);
  const membersChanged = latest !== null && latest !== lastMembership(state.timelines[key]?.items);
  setState((s) => ({
    ...(membersChanged ? { membersVersion: s.membersVersion + 1 } : {}),
    timelines: {
      ...s.timelines,
      [key]: {
        items: keepUnchanged(s.timelines[key]?.items, update.items),
        atStart: update.atStart,
        loading: false,
        readMarker: update.readMarker ?? null,
        focus: update.focus ?? null,
      },
    },
    seenThreads: update.threadRoot ? s.seenThreads : seenThreadsAfter(s.seenThreads, update.roomId, update.items),
  }));
  if (!update.threadRoot && update.roomId === state.channelId && state.view === "channel" && onScreen()) {
    markReadSoon(update.roomId);
  }
  // Nouvelle réponse dans le fil ouvert à droite.
  const rhs = state.rhs;
  if (
    update.threadRoot &&
    rhs?.kind === "thread" &&
    rhs.roomId === update.roomId &&
    rhs.rootId === update.threadRoot &&
    document.hasFocus()
  ) {
    markReadSoon(update.roomId, update.threadRoot);
  }
}

/** Le dernier canal ouvert dans cette équipe, ou celui qui l’a remplacé (#1139). */
function lastOpened(s: State, teamId: string): Channel | undefined {
  const last = s.lastChannel[teamId];
  const id = s.replaced.find((c) => c.id === last)?.replacedBy ?? last;
  return s.channels.find((c) => c.id === id && inTeam(c, teamId) && !c.hidden);
}

function ensureSelection() {
  const place = autoOpen && state.view === "channel" ? placeToReopen(state) : null;
  if (place) {
    setState({ teamId: place.teamId, teamChosen: true });
    void openChannel(place.channelId);
    return;
  }
  const s = state;
  const teams = railTeams(s.teams, s.channels);
  const known = teams.some((t) => t.id === s.teamId);
  const teamId = known && (s.teamChosen || s.teamId !== OTHER_TEAM) ? s.teamId : firstTeam(teams)!.id;
  if (teamId !== s.teamId) setState({ teamId });
  // Une conversation directe en préparation reste à l’écran.
  if (s.view === "direct") return;
  if (!autoOpen) return;
  const current = channelById(s, s.channelId);
  if (current && inTeam(current, teamId)) return;
  const remembered = lastOpened(s, teamId);
  const pick = remembered ?? firstChannel(s.channels, teamId);
  if (pick) void openChannel(pick.id);
}

async function bind() {
  unbind?.();
  unbind = await backend.on({
    session: onSession,
    rooms: onRooms,
    timeline: onTimeline,
    pins: (update: PinsUpdate) =>
      setState((s) => ({
        pins: { ...s.pins, [update.roomId]: { items: update.items, canPin: update.canPin, complete: update.complete } },
      })),
    // Un rôle donné ou retiré pendant la visite (#1681) : les droits du canal ouvert sont relus,
    // et « Membres » comme les mentions avec eux. Caché par une équipe sans canal, il reste ouvert
    // dans le moteur, et rien ne relirait les mentions au retour. Affiché après une ouverture
    // refusée, il peut manquer à `openInEngine`.
    rightsChanged: (roomId) => {
      const thread = state.rhs?.kind === "thread" && state.rhs.roomId === roomId;
      if (state.channelId !== roomId && !openInEngine.has(roomId) && !thread) return;
      void loadRights(roomId);
      setState((s) => ({ membersVersion: s.membersVersion + 1 }));
    },
    roomMeta: (meta) => setState((s) => ({ external: { ...s.external, [meta.roomId]: meta.external } })),
    verification: onVerification,
    openRoom: openFromNotification,
    participatedThreads: onParticipated,
    allThreads: onAllThreads,
    threadFollows: onThreadFollows,
    savedMessages: onSavedMessages,
    recentMentions: (mentionLog) => setState({ mentionLog }),
    searchIndex: (searchIndex) => setState({ searchIndex }),
    reminders: setReminders,
    reminderDue: onReminderDue,
    scheduledMessages: (scheduled) => setState({ scheduled }),
    notificationSound: onNotificationSound,
    digest: onDigestEvent,
    iterionProgress: onEngineProgress,
    notice: notify,
    uploadProgress: ({ id, percent }) => updateComposerFile(id, { percent }),
    syncStatus: onSyncStatus,
    syncResuming: onSyncResuming,
    menu: onMenu,
    // Reçu après la fermeture du canal, un nom y resterait jusqu’au retour (#1614).
    typing: ({ roomId, names }) => {
      if (openInEngine.has(roomId)) setState((s) => ({ typing: { ...s.typing, [roomId]: names } }));
    },
  });
}

/** Dernier « j’écris » envoyé, par canal (#605) : un seul toutes les 3 s, comme le SDK. */
const typingSent = new Map<string, number>();
let typingStop: number | undefined;

/**
 * La zone de saisie d’un canal a changé sous les doigts de l’utilisateur (#605) : les
 * autres voient qu’il écrit. Un texte vidé, ou 5 s sans frappe, y mettent fin.
 */
export function noteTyping(roomId: string, text: string) {
  window.clearTimeout(typingStop);
  if (!state.sendTyping || !text.trim()) return stopTyping(roomId);
  const now = Date.now();
  if (now - (typingSent.get(roomId) ?? 0) > 3000) {
    typingSent.set(roomId, now);
    void backend.typing(roomId, true).catch(() => {});
  }
  typingStop = window.setTimeout(() => stopTyping(roomId), 5000);
}

/** « Signaler quand j’écris » (#605). Coupé en pleine frappe, la saisie déjà signalée prend fin. */
export function setSendTyping(sendTyping: boolean) {
  setState({ sendTyping });
  persist(SEND_TYPING_KEY, sendTyping);
  if (!sendTyping) [...typingSent.keys()].forEach(stopTyping);
}

/** Fin de la saisie (#605) : message envoyé, texte vidé, canal quitté. Rien si rien n’a été signalé. */
export function stopTyping(roomId: string) {
  window.clearTimeout(typingStop);
  if (!typingSent.delete(roomId)) return;
  void backend.typing(roomId, false).catch(() => {});
}

/** Dernier raccourci ⌘K, ⌘F ou ⌘/ traité par la page : le menu du Mac ne le refait pas. */
let shortcutAt = 0;
export const noteShortcut = () => {
  shortcutAt = Date.now();
};

/**
 * Mac : un choix de la barre des menus (#636). « Aller à… », « Rechercher » et
 * « Raccourcis clavier » font comme leur raccourci ; si la page a déjà traité la touche, le
 * menu ne recommence pas.
 */
export function onMenu(action: string) {
  const s = state;
  if (s.session.kind !== "ready") return;
  if ((action === "switcher" || action === "find" || action === "shortcuts") && Date.now() - shortcutAt < 500) return;
  // La fenêtre de la Synthèse a une saisie à perdre (#1023) : elle pose sa question, rien ne s’ouvre.
  if (digestAsksBeforeLeaving()) return;
  if (action === "about") openModal("about");
  else if (action === "welcome") openModal("welcome");
  else if (action === "shortcuts") {
    if (s.modal === "shortcuts") closeModal();
    else openModal("shortcuts");
  } else if (action === "settings") openModal("appearance");
  else if (action === "switcher") {
    if (s.modal === "switcher") closeModal();
    else openModal("switcher");
  } else if (action === "find") openModal("switcher", s.view === "channel" ? s.channelId : null);
}

/** Une coupure plus courte ne fait pas de bandeau : la synchronisation repart seule. */
export const SYNC_DOWN_DELAY = 15_000;
let syncDownTimer: number | undefined;

/** La synchronisation marche, ou tombe (#563) : le bandeau vient après `SYNC_DOWN_DELAY`. */
export function onSyncStatus(online: boolean) {
  if (online) {
    window.clearTimeout(syncDownTimer);
    syncDownTimer = undefined;
    if (state.syncDown) setState({ syncDown: false });
  } else if (!state.syncDown) waitSyncDown();
}

/** Dit la panne après `SYNC_DOWN_DELAY`. Une panne redite entre-temps ne repousse pas l’échéance. */
function waitSyncDown() {
  syncDownTimer ??= window.setTimeout(() => {
    syncDownTimer = undefined;
    setState({ syncDown: syncDownCause() });
  }, SYNC_DOWN_DELAY);
}

/**
 * Le réseau de l’appareil part ou revient pendant la panne (#1544). Parti, la phrase le dit aussitôt.
 * Revenu, elle attend : la synchronisation repart d’ordinaire avant, et le serveur n’est pas en cause.
 */
export function onNetworkChange() {
  if (!state.syncDown) return;
  if (syncDownCause() === "serveur") waitSyncDown();
  else if (state.syncDown !== "reseau") setState({ syncDown: "reseau" });
}

/**
 * Bureau (#700) : le bandeau de reprise n’arrive qu’après `SYNC_RESUMING_DELAY`. Après un
 * changement de réseau, le serveur répond souvent avant : pas de bandeau qui clignote, ni
 * d’annonce pour rien (remarque de DESIGN sur #704).
 */
export const SYNC_RESUMING_DELAY = 1_000;
let syncResumingTimer: number | undefined;

export function onSyncResuming(reason: SyncResuming | null) {
  window.clearTimeout(syncResumingTimer);
  syncResumingTimer = undefined;
  if (!reason) {
    if (state.syncResuming) setState({ syncResuming: null });
    return;
  }
  syncResumingTimer = window.setTimeout(() => setState({ syncResuming: reason }), SYNC_RESUMING_DELAY);
}

/**
 * Clic sur une notification : le canal s’ouvre, dès qu’il est connu. Pour une réponse de fil,
 * son fil s’ouvre à côté (#1646).
 */
function openFromNotification(roomId: string, threadRoot: string | null) {
  // La bannière d’un rappel (#661) mène à son message. Elle ne porte pas de fil.
  const due = threadRoot ? undefined : dueReminders.get(roomId);
  if (due) {
    dueReminders.delete(roomId);
    void openReminder(due);
    return;
  }
  // Le canal du message annoncé, même remplacé par une nouvelle version (#1139).
  if (channelById(state, roomId)) {
    if (threadRoot) void openThreadBesideChannel(roomId, threadRoot);
    else void openChannel(roomId, true, true);
  }
  // L’invitation à une équipe n’est pas une conversation : sa réponse s’ouvre (#1080).
  else if (state.teamInvites.some((t) => t.id === roomId)) openModal("team-invite", roomId);
  else pendingOpen = { id: roomId, exact: true, threadRoot };
}

// ---------------------------------------------------------------- rappels (#661)

/** Rappels échus dont la bannière est montrée, par salon : un clic sur elle mène au message. */
const dueReminders = new Map<string, Reminder>();

function onReminderDue(reminder: Reminder) {
  dueReminders.set(reminder.roomId, reminder);
}

/**
 * La liste du moteur. Un rappel retiré ou reporté (#2004) n’attend plus le clic sur sa bannière :
 * sans cela, la bannière suivante du même canal mènerait encore à lui.
 */
function setReminders(reminders: Reminder[]) {
  for (const [roomId, { key }] of dueReminders) {
    if (!reminders.some((r) => r.key === key && r.due)) dueReminders.delete(roomId);
  }
  setState({ reminders });
}

function loadReminders() {
  const target = backend;
  Promise.resolve()
    .then(() => target.remindersList())
    .then(
      (reminders) => {
        if (target === backend) setState({ reminders });
      },
      (e) => console.warn("rappels indisponibles :", errorText(e)),
    );
}

/** « Me le rappeler… » : la fenêtre des heures, pour ce message. */
export function askReminder(roomId: string, threadRoot: string | null, m: Message) {
  if (!m.eventId) return;
  const channel = channelById(state, roomId);
  const remindTarget = {
    key: m.eventId,
    roomId,
    roomName: channel ? channelTitle(channel) : "",
    threadRoot,
    sender: m.sender,
    senderName: m.senderName,
    senderAvatar: m.senderAvatar,
    body: quotePreview(m.body),
    ts: m.ts,
  };
  setState({ remindTarget, modal: "remind" });
}

/** « Reporter… » (#2004) : la même fenêtre, pour un rappel échu ou à venir. */
export function postponeReminder({ at: _at, due: _due, ...remindTarget }: Reminder) {
  setState({ remindTarget, modal: "remind" });
}

/** Programme le rappel du message choisi, à `at` (ms), ou le reporte s’il en avait un. */
export async function addReminder(at: number) {
  const target = state.remindTarget;
  if (!target) return;
  const known = state.reminders.some((r) => r.key === target.key);
  setState({ remindTarget: null, modal: null });
  try {
    setReminders(await backend.reminderAdd({ ...target, at }));
    announce(`Rappel ${known ? "reporté" : "programmé"} ${reminderWhen(at)}.`);
  } catch (e) {
    notify(errorText(e));
  }
}

export async function removeReminder(key: string) {
  const due = isDue(key);
  try {
    setReminders(await backend.reminderRemove(key));
    announce(due ? "Rappel retiré." : "Rappel annulé.");
  } catch (e) {
    notify(errorText(e));
  }
}

/** Ce message a un rappel échu (#2004), encore dans la liste. */
const isDue = (key: string) => state.reminders.some((r) => r.key === key && r.due);

/** Combien de rappels échus attendent qu’on les ouvre ou les retire (#2004). */
export const dueCount = (list: Reminder[]) => list.filter((r) => r.due).length;

/** « à 15:30 », « demain à 09:00 », « le 23 décembre à 09:00 » : l’heure d’un rappel. */
export function reminderWhen(at: number, now = Date.now()): string {
  const day = (ts: number) => new Date(ts).toDateString();
  const tomorrow = new Date(now);
  tomorrow.setDate(tomorrow.getDate() + 1);
  if (day(at) === day(now)) return `à ${formatTime(at)}`;
  if (day(at) === tomorrow.toDateString()) return `demain à ${formatTime(at)}`;
  return `le ${new Date(at).toLocaleDateString("fr-FR", { day: "numeric", month: "long" })} à ${formatTime(at)}`;
}

/**
 * Ouvre le message d’un rappel : son canal ou son fil, et le message en vue, signalé. Échu, le
 * rappel a fini son travail : il quitte la liste (#2004), une fois le message à l’écran seulement.
 */
export async function openReminder(reminder: Reminder) {
  // Ouvert depuis la liste, il n’attend plus le clic sur sa bannière.
  if (dueReminders.get(reminder.roomId)?.key === reminder.key) dueReminders.delete(reminder.roomId);
  // La bannière peut être touchée sous une fenêtre ouverte : ouvrir le canal la ferme.
  if (!reminder.threadRoot) await openChannel(reminder.roomId, true, true);
  // Même hors de ce qui est chargé, et avec le focus (#1466).
  await goToMessage(reminder.roomId, reminder.key, reminder.threadRoot, () => void forgetDue(reminder.key));
}

/** Retire un rappel échu dont le message vient d’être montré. Reporté entre-temps, il n’est plus échu : on le garde. */
async function forgetDue(key: string) {
  if (!isDue(key)) return;
  try {
    setReminders(await backend.reminderRemove(key));
  } catch (e) {
    console.warn("rappel échu non retiré :", errorText(e));
  }
}

// ---------------------------------------------------------------- envoyer plus tard (#1776)

function loadScheduled() {
  const target = backend;
  Promise.resolve()
    .then(() => target.scheduledList())
    .then(
      (scheduled) => {
        if (target === backend) setState({ scheduled });
      },
      (e) => console.warn(`messages programmés indisponibles (${errorText(e)})`),
    );
}

/** Ceux qui attendent une décision : l’heure manquée, un refus, ou un envoi interrompu. */
export const undecided = (list: Scheduled[]) => list.filter((m) => m.fate !== "waiting" && !onItsWay(m)).length;

/** Il part en ce moment, ou un autre essai suit : rien à en faire. */
export const onItsWay = (m: Scheduled) => m.fate === "sending" || m.fate === "retrying";

/** Le texte de cette zone peut partir plus tard : ni vide, ni une commande, ni avec des fichiers joints. */
export function canSendLater(s: State, key: string): boolean {
  const parsed = parseCommand(s.drafts[key] ?? "");
  return !(s.composerFiles[key] ?? []).length && parsed.kind !== "unknown" && !!writtenText(parsed)?.trim();
}

/** « Envoyer plus tard » : la fenêtre des heures, pour le texte de cette zone de saisie. */
export function askSendLater(roomId: string, threadRoot: string | null) {
  if (!canSendLater(state, tlKey(roomId, threadRoot))) return;
  setState({ laterTarget: { roomId, threadRoot }, modal: "send-later" });
}

/**
 * Programme le message de la zone choisie, à `at` (ms). La zone ne se vide qu’une fois le message
 * rangé. « @room » dans un grand canal se confirme maintenant (#1827) : à l’heure dite, l’agent
 * n’est peut-être pas là ; `confirmed` : c’est fait. Le moteur le revérifie à l’envoi.
 */
export async function scheduleMessage(at: number, confirmed = false): Promise<void> {
  const target = state.laterTarget;
  if (!target) return;
  const { roomId, threadRoot } = target;
  const key = tlKey(roomId, threadRoot);
  const typed = (state.drafts[key] ?? "").trim();
  const text = writtenText(parseCommand(typed));
  if (!text || (!confirmed && asksRoomNotice(roomId, threadRoot, text, typed, at))) return;
  const author = account();
  const channel = channelById(state, roomId);
  const refs = state.mentionRefs[key] ?? [];
  const { markdown, mentions } = withMentions(text, refs);
  // Un second clic ne le programme pas deux fois.
  setState({ laterTarget: null });
  try {
    const scheduled = await backend.scheduledAdd({
      roomId,
      roomName: channel ? channelTitle(channel) : "",
      threadRoot,
      text: typed,
      html: draftHtml(typed, refs),
      markdown,
      mentions,
      reply: state.replying[key] ?? null,
      at,
      roomConfirmed: confirmed,
    });
    if (account() !== author) return;
    setDraft(key, "");
    setMentionRefs(key, []);
    cancelReply(key);
    setState({ scheduled, modal: null });
    notify(`Message programmé ${reminderWhen(at)}.`);
  } catch (e) {
    if (account() !== author) return;
    setState({ laterTarget: target, ...(confirmed && { modal: "send-later" }) });
    notify(`Message non programmé : ${errorText(e)}`);
  }
}

export async function removeScheduled(key: string) {
  try {
    setState({ scheduled: await backend.scheduledRemove(key) });
  } catch (e) {
    notify(errorText(e));
  }
}

/**
 * « Envoyer maintenant ». Peut-être déjà parti, il pourrait arriver deux fois : on demande d’abord
 * (`resend` : c’est fait). « @room » dans un grand canal se confirme aussi, quand le moteur le dit : il
 * connaît les droits et les membres du moment. Vrai si une question s’ouvre.
 */
export function sendScheduledNow(message: Scheduled, resend = false): boolean {
  if (message.fate === "doubtful" && !resend) {
    setState({ resending: message, modal: "send-again" });
    return true;
  }
  if (message.asksRoom) {
    askScheduledRoom(message, resend);
    return true;
  }
  void sendNow(message.key, resend, false);
  return false;
}

/** Ce message programmé préviendrait tout un grand canal : on demande. */
function askScheduledRoom(message: Scheduled, resend: boolean) {
  const { key, roomId, threadRoot, text: body } = message;
  const count = channelById(state, roomId)?.memberCount ?? 0;
  setState({ roomNotice: { roomId, threadRoot, body, count, scheduled: { key, resend } }, modal: "notify-room", modalRoom: roomId });
}

/** L’agent le renvoie, sachant qu’il est peut-être déjà parti. */
export function confirmResend() {
  const message = state.resending;
  setState({ resending: null, modal: null });
  if (message) sendScheduledNow(message, true);
}

async function sendNow(key: string, resend: boolean, notifyRoom: boolean) {
  const author = account();
  try {
    const scheduled = await backend.scheduledSendNow(key, resend, notifyRoom);
    if (account() !== author) return;
    setState({ scheduled });
    announce("Message envoyé.");
  } catch (e) {
    const scheduled = await backend.scheduledList().catch(() => state.scheduled);
    if (account() !== author) return;
    setState({ scheduled });
    const kept = scheduled.find((m) => m.key === key);
    // Le moteur a besoin d’une réponse : la question, plutôt qu’un échec. Jamais par-dessus une autre fenêtre.
    if (kept?.asksRoom && !notifyRoom && !state.modal) askScheduledRoom(kept, resend);
    else notify(errorText(e));
  }
}

/** Reprend un message programmé dans sa zone de saisie, avant ce qui y est déjà écrit. Faux si rien n’est repris. */
export async function editScheduled(message: Scheduled): Promise<boolean> {
  const { roomId, threadRoot } = message;
  const author = account();
  if (!channelById(state, roomId)) {
    notify("Vous n’êtes plus dans ce canal.");
    return false;
  }
  const key = tlKey(roomId, threadRoot);
  await (threadRoot ? openThread(roomId, threadRoot) : openChannel(roomId, true, true));
  restoreDraft(roomId, threadRoot);
  // Le brouillon gardé d’abord : lu après, il serait écarté par le texte repris.
  await draftPlaces.get(key)?.loaded;
  if (account() !== author) return false;
  // Relu ici : le moteur a pu l’essayer pendant l’ouverture du canal.
  const { fate } = state.scheduled.find((m) => m.key === message.key) ?? message;
  try {
    // Retiré avant d’être montré : il ne peut plus partir pendant qu’on le modifie.
    setState({ scheduled: await backend.scheduledRemove(message.key) });
  } catch (e) {
    notify(errorText(e));
    return false;
  }
  const { text, refs } = editableMentions(message.text, message.html);
  giveBack(author, key, text, refs, fate === "doubtful");
  const quoted = message.reply;
  if (quoted && account() === author) setState((s) => ({ replying: { [key]: quoted, ...s.replying } }));
  return true;
}

// ---------------------------------------------------------------- synthèse (#1022)

/**
 * Change à chaque déconnexion et à chaque changement de moteur : la réponse à une demande
 * partie avant ne remet pas en mémoire les synthèses du compte quitté.
 */
let digestSession = 0;
/** Le repère de lecture le plus récent déjà confié au moteur pendant cette session. */
let digestSeenAsked = 0;
/**
 * Le dernier repère refusé par le moteur : ni le retour du focus ni un événement ne le
 * redemandent, sans quoi un moteur qui refuse toujours redirait son refus à chaque retour.
 * Ouvrir la vue, si.
 */
let digestSeenRefused = 0;
/** Événements « digest » entrés en mémoire : une réponse demandée avant le dernier peut dater d’avant lui. */
let digestEvents = 0;
/** Demandes d’ouverture parties, et la dernière dont la réponse est entrée en mémoire. */
let digestLoads = 0;
let digestLoadApplied = 0;

/**
 * L’événement du moteur. Il est laissé hors d’une session prête, et quand il vient d’un autre
 * compte que celui de la session (`userId`) : après une déconnexion, il remettrait en mémoire
 * les synthèses du compte quitté. Illisible, il est laissé aussi. Laissé, il n’est pas compté :
 * il ne fait pas laisser la réponse d’ouverture qu’il croise.
 */
function onDigestEvent(update: DigestState) {
  const session = state.session;
  if (session.kind !== "ready") return;
  let digest: DigestState;
  try {
    digest = checkedDigest(update);
  } catch (e) {
    console.warn("synthèse\u00a0: événement laissé\u00a0:", errorText(e));
    return;
  }
  if (digest.userId !== session.userId) {
    console.warn("synthèse\u00a0: événement d’un autre compte laissé");
    return;
  }
  digestEvents++;
  onDigest(digest);
}

/** L’état de la Synthèse reçu du moteur, par son événement ou par une réponse. */
function onDigest(digest: DigestState) {
  const known = state.digest.enabled;
  const lacked = modelMissing(state.digest);
  const decided = state.digest.pendingAddress !== null && digest.pendingAddress === null;
  setState((s) => ({
    // Le repère de lecture ne recule pas : un état pris par le moteur avant de l’écrire peut arriver après.
    digest: digest.seen >= s.digest.seen ? digest : { ...digest, seen: s.digest.seen },
    digestUnreadable: null,
    // Une exécution plus récente que l’échec affiché le remplace.
    digestError: digest.running || digest.lastRun?.ts !== s.digest.lastRun?.ts ? null : s.digestError,
    // Synthèse désactivée pendant qu’on la lit : la vue n’a plus lieu d’être.
    view: s.view === "digest" && !digest.enabled ? "channel" : s.view,
  }));
  markDigestSeen();
  if (decided) {
    // Une clé a pu être confirmée : ce qu’une autre a rendu, ou rendra, ne dit plus rien du service.
    digestCheck++;
    patchSetup(NO_CHECK);
  }
  digestActivated(digest);
  // La Synthèse se découvre activée sous un assistant ouvert (un état illisible au lancement, puis lu) : il devient
  // les réglages. Mené au bout, il remplacerait ce qui est rangé. Déjà connue activée, l’assistant resté ouvert
  // garde ce qui y a été saisi depuis. Une demande partie de cette fenêtre rendra la suite.
  const setup = state.digestSetup;
  const learned = !known && digest.enabled && !!digest.config;
  if (learned && state.modal === "digest" && setup?.kind === "setup" && !setup.saving) openDigestSetup();
  if (known && !lacked && modelMissing(digest)) digestWithoutModel();
  // Le modèle arrive après la clé, et un état a pu passer entre les deux : ce qui le disait manquant n’est plus vrai.
  if (lacked && !modelMissing(digest)) {
    if (state.digestSetup?.notice?.startsWith(MODEL_TO_CHOOSE)) patchSetup({ notice: unsavedNotice() });
    // Seul, ou à la suite de « Réglages de la Synthèse enregistrés. ».
    if (state.toast?.endsWith(MODEL_TO_CHOOSE)) setState({ toast: null });
  }
}

/**
 * L’état demandé au moteur à chaque « prêt ». Bureau seulement : le téléphone n’a pas d’écran
 * pour la Synthèse. La session peut passer par « à récupérer » et revenir : deux demandes
 * peuvent être en vol, et leurs réponses arriver dans le désordre.
 */
function loadDigest(then?: () => void) {
  if (IS_MOBILE) return;
  const target = backend;
  const session = digestSession;
  const events = digestEvents;
  const load = ++digestLoads;
  Promise.resolve()
    .then(() => target.digestState())
    .then(checkedDigest)
    .then(
      (digest) => {
        if (target !== backend || session !== digestSession) return;
        if (latest(load, events)) onDigest(digest);
        then?.();
      },
      (e) => {
        console.warn("synthèse indisponible\u00a0:", errorText(e));
        if (target === backend && session === digestSession && latest(load, events)) {
          setState({ digestUnreadable: errorText(e) });
        }
      },
    );
}

/**
 * La réponse, ou l’échec, de la demande `load` d’état de la Synthèse est-elle la plus récente ?
 * La réponse d’une demande partie après, ou un événement reçu pendant la demande, l’est davantage.
 * Oui : elle prend la place.
 */
function latest(load: number, events: number): boolean {
  if (load < digestLoadApplied || events !== digestEvents) return false;
  digestLoadApplied = load;
  return true;
}

/** La vue « Synthèse », à la place du canal. L’ouvrir redemande même un repère refusé. */
export function showDigest() {
  setState({ view: "digest" });
  digestSeenRefused = 0;
  markDigestSeen();
}

/**
 * Repère de lecture : la vue ouverte et la fenêtre au premier plan, le moteur apprend que
 * l’agent a vu les synthèses jusqu’à la plus récente. Vue fermée ou fenêtre en arrière-plan,
 * rien ne part : une synthèse qui arrive reste non lue, jusqu’au retour du focus
 * (`markCurrentRead`), comme pour un canal. Hors d’une session prête, un écran de session
 * (récupération, synchronisation) remplace la vue : rien ne part non plus.
 */
function markDigestSeen() {
  if (state.view !== "digest" || state.session.kind !== "ready" || !document.hasFocus()) return;
  const latest = latestDigest(state.digest);
  // Un événement reçu avant la réponse du moteur porte encore l’ancien repère : il ne repart pas.
  // Un repère refusé non plus, tant que la vue n’est pas rouverte.
  if (latest <= Math.max(state.digest.seen, digestSeenAsked, digestSeenRefused)) return;
  digestSeenAsked = latest;
  const target = backend;
  const session = digestSession;
  target
    .digestSeen(latest)
    .then(checkedDigest)
    .then(
      ({ seen }) => {
        if (target !== backend || session !== digestSession) return;
        if (digestSeenAsked === latest) digestSeenAsked = 0;
        // Seul le repère est repris : une synthèse arrivée entre-temps par l’événement reste en place.
        setState((s) => ({ digest: { ...s.digest, seen: Math.max(s.digest.seen, seen) } }));
      },
      (e) => {
        if (target !== backend || session !== digestSession) return;
        // Un repère plus récent est parti depuis, ou le moteur a déjà celui-ci : ce refus ne dit plus rien.
        if (latest !== digestSeenAsked || latest <= state.digest.seen) return;
        // Refusé : la prochaine ouverture de la vue le redemande, ou une synthèse plus récente.
        digestSeenAsked = 0;
        digestSeenRefused = latest;
        notify(`Synthèse\u00a0: lecture non enregistrée (${errorText(e)})`);
      },
    );
}

/** « Actualiser » : le moteur écrit une synthèse maintenant. Son échec reste à l’écran, les synthèses aussi. */
export async function runDigest() {
  if (state.digest.running) return;
  const target = backend;
  const session = digestSession;
  const events = digestEvents;
  setState((s) => ({ digest: { ...s.digest, running: true }, digestError: null }));
  try {
    const digest = checkedDigest(await target.digestRunNow());
    if (target !== backend || session !== digestSession) return;
    // Le moteur annonce l’état de fin par son événement avant de répondre (`digest_settle`) :
    // après un événement reçu depuis le clic, cet état arrive ou est arrivé par lui, et la
    // réponse, peut-être plus ancienne qu’un autre événement, est laissée.
    if (events === digestEvents) onDigest(digest);
  } catch (e) {
    if (target !== backend || session !== digestSession) return;
    // Sans événement depuis le clic, rien d’autre ne rendrait le bouton ; sinon le moteur a dit où il en est.
    const running = events === digestEvents ? false : state.digest.running;
    setState((s) => ({ digest: { ...s.digest, running }, digestError: errorText(e) }));
  }
}

// ------------------------------------------------- synthèse : assistant et réglages (#1023)

/** Change à chaque ouverture de la fenêtre : une réponse tardive n’agit pas sur une autre ouverture. */
let digestWindow = 0;
/**
 * Change à chaque « Vérifier », et dès que l’adresse change : les modèles proposés ne valent que
 * pour la saisie qui les a demandés.
 */
let digestCheck = 0;
/**
 * Change à chaque « Essayer », et dès que change une saisie dont l’essai dépend (adresse, modèle,
 * canaux, consigne). À part de `digestCheck` : « Vérifier » n’annule pas un essai en cours.
 */
let digestTry = 0;

/**
 * La question de fermeture de la fenêtre de la Synthèse, posée par elle tant qu’elle est à
 * l’écran : elle rend vrai quand elle a quelque chose à perdre, et pose alors sa question.
 */
let digestQuestion: (() => boolean) | null = null;

export function setDigestQuestion(ask: (() => boolean) | null) {
  digestQuestion = ask;
}

/**
 * Avant d’ouvrir autre chose à la demande de l’agent (un raccourci global, une action du menu) :
 * la fenêtre de la Synthèse, si elle a une saisie à perdre, pose sa question, et le geste
 * s’arrête là. L’agent tranche, puis le refait. Rien d’autre ne consulte cette question : tout
 * ce qui remplace une fenêtre remplace aussi celle-ci.
 */
export const digestAsksBeforeLeaving = (): boolean => state.modal === "digest" && !!digestQuestion && digestQuestion();

/** « Fermer » d’une question de la fenêtre : l’agent a choisi de perdre ce qu’elle nommait. */
export function closeDigestSetup() {
  digestClosedByAgent = true;
  closeModal();
}

/** L’agent vient de fermer la fenêtre en sachant ce qu’il perdait : il n’y a rien à lui redire. */
let digestClosedByAgent = false;

/**
 * « Activer » ou « Enregistrer » en attente : ce qui est parti au clic (`sent`, d’après les
 * réglages rangés `kept`), pour savoir ce qui a été saisi depuis ; `wizard` : une activation.
 */
let digestSaving: { sent: string; kept: DigestConfig | null; opening: number; wizard: boolean } | null = null;
/** Le jeton de la dernière demande partie (`digestPending`) : seule elle lève l’attente, pas une demande d’un compte quitté. */
let digestRequest = 0;

/**
 * Une demande répond, sa fenêtre changée entre-temps. Rouverte, la fenêtre repart de ce qui est rangé : aucune
 * autre demande n’a pu partir d’elle (`digestPending`). Fermée, sa saisie n’a plus à revenir.
 */
function digestLeftBehind() {
  if (state.modal === "digest") openDigestSetup();
  else setState({ digestSetup: null });
}
/** Le brouillon de la fenêtre à l’écran, tel qu’à son ouverture ou à son dernier enregistrement accepté. */
let digestOpenedWith = "";
/**
 * Ce que la fenêtre a perdu depuis la dernière demande partie. « Enregistrer » : dit à la fermeture, l’issue le
 * redit au lieu de l’effacer. « Désactiver et effacer » : perdu pour de bon seulement si le moteur refuse, qui le dit.
 */
let digestLostWhileSaving: string | null = null;
/** L’issue d’une demande, dite fenêtre fermée, suivie de ce que la fenêtre a perdu. */
const withDigestLoss = (outcome: string) => (digestLostWhileSaving ? `${outcome} ${digestLostWhileSaving}` : outcome);
/**
 * L’assistant a enregistré les réglages, et la clé attend la fenêtre de confirmation : « Synthèse
 * activée. » ne se dit qu’une fois la clé confirmée (`hasKey`), à l’état qui l’apporte.
 */
let digestActivating = false;

/** Ce que l’écran dit tant que la fenêtre de confirmation attend l’agent. */
export const DIGEST_KEY_WINDOW = "Confirmez l’adresse et saisissez la clé dans la fenêtre qui s’est ouverte.";

/**
 * La fenêtre de la Synthèse quitte l’écran, ou est rebâtie sur place (`rebuilt`) par une
 * réponse du moteur. Si ce n’est pas l’agent qui l’a fermée en le sachant, elle dit ce qui se
 * perd, par la même règle que sa question de fermeture : des changements non enregistrés, une
 * fois la Synthèse activée. Pendant un enregistrement, ce qui est parti au clic est parti, et
 * son issue sera dite : seul ce qui a été saisi depuis se perd.
 */
export function digestWindowGone(rebuilt = false) {
  const told = digestClosedByAgent;
  digestClosedByAgent = false;
  const setup = state.digestSetup;
  if (!setup) return;
  const lost = told ? null : digestLoss(setup, rebuilt);
  if (lost) digestLostWhileSaving = lost;
  else if (!told && setup.saving && state.digestErasing) digestLostWhileSaving = digestLoss({ ...setup, saving: false }, rebuilt);
  // Ce qui a fermé la fenêtre a pu dire autre chose juste avant (un fichier refusé, l’issue d’un
  // enregistrement) : les deux se lisent, sans redire une phrase déjà affichée.
  const shown = state.toast ?? toastAgain;
  if (lost) notify(!shown || shown.endsWith(lost) ? (shown ?? lost) : `${shown} ${lost}`);
}

/** Ce qui a été saisi depuis le clic d’un enregistrement en vol. */
const editedSince = (setup: DigestSetup, saving: NonNullable<typeof digestSaving>): boolean =>
  JSON.stringify(draftConfig(setup.draft, saving.kept)) !== saving.sent;

function digestLoss(setup: DigestSetup, rebuilt: boolean): string | null {
  const wizard = setup.kind === "setup";
  const subject = rebuilt
    ? "La fenêtre de la Synthèse a été remise à jour"
    : wizard
      ? "L’assistant de la Synthèse s’est fermé"
      : "Les réglages de la Synthèse se sont fermés";
  const sinceClick = `${subject}\u00a0: ce que vous avez changé depuis le clic n’a pas été pris en compte.`;
  if (setup.saving) {
    // L’effacement en cours emporte tout : rien de ce qui a été saisi n’est à regretter, sauf s’il est refusé.
    if (!digestSaving || digestSaving.opening !== setup.opening) return null;
    return editedSince(setup, digestSaving) ? sinceClick : null;
  }
  const config = state.digest.enabled ? state.digest.config : null;
  // L’assistant pas encore activé garde ses réponses dans la session : rien ne se perd.
  if (wizard && !config) {
    // Une activation partie d’une autre ouverture est en vol : acceptée, elle jettera ces réponses.
    return digestSaving?.wizard && editedSince(setup, digestSaving) ? sinceClick : null;
  }
  const typed = trialInputs(setup.draft) !== digestOpenedWith;
  if (!config || !typed || !draftChanged(setup.draft, config, state.digest)) return null;
  return rebuilt
    ? `${subject}\u00a0: ce que vous y aviez saisi depuis n’a pas été gardé.`
    : `${subject}\u00a0: vos changements n’ont pas été enregistrés.`;
}

/**
 * La fenêtre de la Synthèse est-elle encore celle d’où part une demande ? À relire après
 * chaque attente : même moteur, même compte, même ouverture, et toujours à l’écran.
 */
function digestTicket(): () => boolean {
  const target = backend;
  const session = digestSession;
  const opened = digestWindow;
  return () =>
    target === backend && session === digestSession && opened === digestWindow && state.modal === "digest" && !!state.digestSetup;
}

const patchSetup = (patch: Partial<DigestSetup>) =>
  setState((s) => (s.digestSetup ? { digestSetup: { ...s.digestSetup, ...patch } } : {}));

const NO_TRIAL: DigestSetup["trial"] = { kind: "idle" };
/** Ce qu’une vérification a rendu, effacé avec la saisie qui l’a demandée. */
const NO_CHECK = { models: null, modelsError: null, checking: false } as const;

/**
 * « Synthèse… » : l’assistant tant que la fonction n’est pas activée, ses réglages ensuite.
 * L’assistant retrouve ce qui a été saisi depuis l’ouverture de la session ; les réglages
 * repartent de ce que le moteur garde. Un canal que la synthèse ne lit plus (quitté, ou exclu
 * par le moteur) sort des canaux cochés : le moteur le refuserait.
 */
export function openDigestSetup() {
  const s = state;
  if (!s.digest.available && s.digestUnreadable === null) return;
  // Déjà à l’écran : elle est rebâtie sur place, et dit d’abord ce que cela fait perdre.
  if (s.modal === "digest" && s.digestSetup) digestWindowGone(true);
  const config = s.digest.enabled ? s.digest.config : null;
  const kept = !config && s.digestSetup?.kind === "setup" ? s.digestSetup : null;
  const draft = config ? draftFromConfig(config) : (kept?.draft ?? newDraft(s.channels, s.digest));
  // Un canal quitté ou devenu illisible sort des cochés, et de « Tous » montré à l’étape des canaux.
  const opened = {
    ...draft,
    rooms: keptRooms(draft.rooms, s.digest, !!config),
    allRooms: keptRooms(draft.allRooms, s.digest, !!config),
  };
  digestWindow++;
  digestCheck++;
  digestTry++;
  digestClosedByAgent = false;
  digestOpenedWith = trialInputs(opened);
  setState({
    digestSetup: {
      kind: config ? "settings" : "setup",
      opening: digestWindow,
      draft: opened,
      ...NO_CHECK,
      trial: NO_TRIAL,
      saving: false,
      error: null,
      eraseError: null,
      notice: null,
      requesting: false,
      requestError: null,
    },
    modal: "digest",
    modalRoom: null,
  });
  loadEngine();
}

/**
 * Une saisie de l’assistant ou des réglages. La consigne suit les réponses tant qu’elle n’a pas
 * été modifiée à la main. Un résultat ne vaut que pour la saisie qui l’a produit : l’adresse
 * changée efface les modèles proposés et celui qui y a été pris, et toute saisie dont l’essai
 * dépend efface l’essai. Un modèle vidé alors que le moteur le choisira redevient « pas touché ».
 * Changer d’étape n’est pas une saisie : le refus et l’avis montrés valent encore.
 */
export function editDigestDraft(patch: Partial<DigestDraft>) {
  const setup = state.digestSetup;
  if (!setup) return;
  const draft = { ...setup.draft, ...patch };
  // « Tous » choisi : les canaux que la fenêtre montre à cet instant ; elle les tient à jour ensuite.
  if (draft.scope === "all" && setup.draft.scope !== "all" && !patch.allRooms) {
    draft.allRooms = shownRooms(state.channels, state.digest);
  }
  if (patch.answers && !draft.briefEdited) draft.brief = buildBrief(draft.answers);
  const typed = Object.keys(patch).some((key) => key !== "step");
  const moved = draft.baseUrl !== setup.draft.baseUrl;
  if (moved && setup.models?.models.some(({ id }) => id === draft.model?.trim())) draft.model = null;
  if (draft.model?.trim() === "" && chosenLater({ ...draft, model: null }, state.digest)) draft.model = null;
  const tried = moved || trialInputs(draft) !== trialInputs(setup.draft);
  if (moved) digestCheck++;
  if (tried) digestTry++;
  patchSetup({
    draft,
    ...(typed ? { error: null, eraseError: null, notice: null } : {}),
    ...(moved ? NO_CHECK : {}),
    ...(tried ? { trial: NO_TRIAL } : {}),
  });
}

/**
 * « Tous » au passage : la fenêtre tient à jour les canaux qu’elle montre (`allRooms`). Ce n’est pas
 * une saisie de l’agent : l’erreur et l’avis montrés restent ; l’essai, lui, ne vaut plus.
 */
export function showDigestRooms(allRooms: string[]) {
  const setup = state.digestSetup;
  if (!setup || setup.draft.scope !== "all") return;
  if (allRooms.length === setup.draft.allRooms.length && allRooms.every((id, i) => id === setup.draft.allRooms[i])) return;
  const draft = { ...setup.draft, allRooms };
  const tried = trialInputs(draft) !== trialInputs(setup.draft);
  if (tried) digestTry++;
  patchSetup({ draft, ...(tried ? { trial: NO_TRIAL } : {}) });
}

/** « Reconstruire depuis mes réponses » : la consigne redevient celle des réponses, et les suit de nouveau. */
export function rebuildDigestBrief() {
  const setup = state.digestSetup;
  if (setup) editDigestDraft({ brief: buildBrief(setup.draft.answers), briefEdited: false });
}

/** « Choisir un modèle… », depuis la vue « Synthèse » : les réglages, avec la liste du service demandée aussitôt. */
export function chooseDigestModel() {
  openDigestSetup();
  void checkDigestService();
}

/**
 * « Vérifier » : quels modèles le service propose-t-il à cette adresse ? Le moteur emploie la
 * clé confirmée pour elle ; sans clé confirmée, ou pour une autre adresse, rien ne part. Il
 * conseille aussi un DeepSeek plus récent que le modèle choisi : la fenêtre le propose, elle ne
 * le prend pas.
 */
export async function checkDigestService() {
  const setup = state.digestSetup;
  if (!setup || setup.checking) return;
  const baseUrl = setup.draft.baseUrl.trim();
  if (keyBlocker(state.digest, baseUrl) !== null) return;
  const model = draftModel(setup.draft, state.digest.config);
  const target = backend;
  const live = digestTicket();
  const check = ++digestCheck;
  patchSetup({ ...NO_CHECK, checking: true });
  try {
    const offer = checkedModels(await target.digestModels(baseUrl, model));
    if (!live() || check !== digestCheck) return;
    const count = offer.models.length;
    if (count === 0) throw new Error("le service ne propose aucun modèle utilisable.");
    patchSetup({ checking: false, models: offer });
    announce(
      `Service vérifié\u00a0: ${count > 1 ? `${count} modèles proposés` : "un modèle proposé"}.${offer.suggested ? ` ${suggestionText(offer.suggested)}` : ""}`,
    );
  } catch (e) {
    if (!live() || check !== digestCheck) return;
    patchSetup({ ...NO_CHECK, modelsError: errorText(e) });
  }
}

/**
 * « Essayer » : une synthèse des dernières 24 heures avec les réglages saisis, montrée sans être
 * gardée. Le moteur emploie la clé confirmée ; sans elle, rien ne part.
 */
export async function tryDigest() {
  const setup = state.digestSetup;
  if (!setup || setup.trial.kind === "running") return;
  const config = draftConfig(setup.draft, state.digest.config);
  if (trialBlocker(setup.draft, state.digest) !== null) return;
  // « Tous » sans canal montré : la liste vide, le moteur la lirait comme « les canaux admis à l’instant ».
  const blocked = scopeBlocker(setup.draft, state.digest.config);
  if (blocked !== null) return patchSetup({ trial: { kind: "error", text: blocked } });
  const target = backend;
  const live = digestTicket();
  const attempt = ++digestTry;
  // La saisie a changé depuis le clic, ou un essai plus récent est parti : cette réponse ne dit plus rien.
  const current = () => live() && attempt === digestTry;
  patchSetup({ trial: { kind: "running" } });
  try {
    const entry = await target.digestPreview(config);
    if (!current()) return;
    if (entry === null) return patchSetup({ trial: { kind: "empty" } });
    // La synthèse d’essai passe le même contrôle que celles du moteur avant d’être dessinée.
    const [checked] = checkedDigest({ ...NO_DIGEST, entries: [entry] }).entries;
    patchSetup({ trial: { kind: "entry", entry: checked } });
  } catch (e) {
    if (current()) patchSetup({ trial: { kind: "error", text: errorText(e) } });
  }
}

/**
 * La clé vient d’être confirmée pour une Synthèse que l’assistant a enregistrée : elle est
 * activée, et c’est dit maintenant. Les réglages encore à l’écran, sans rien de saisi depuis,
 * laissent la place à la vue « Synthèse » ; avec une saisie, le message dit qu’elle reste à
 * enregistrer. Sans modèle, elle n’écrit rien : c’est ce qui manque
 * qui est dit (`digestWithoutModel`).
 */
function digestActivated(digest: DigestState) {
  if (!digestActivating) return;
  if (!digest.enabled) {
    digestActivating = false;
    return;
  }
  // Un état peut passer entre la clé et le modèle : « activée » se dit quand les deux sont là.
  if (!digest.hasKey || lacksModel(digest)) return;
  digestActivating = false;
  const setup = state.digestSetup;
  const shown = state.modal === "digest" && setup?.kind === "settings" && !setup.saving;
  const changed = shown && !!digest.config && draftChanged(setup.draft, digest.config, digest);
  if (shown && digest.config && !changed) {
    setState({ digestSetup: null });
    closeModal();
    announce("Synthèse activée.");
    showDigest();
    return;
  }
  // Un modèle saisi et pas enregistré n’est pas celui qui sert : l’écran ne le laisse pas croire.
  notify(changed ? "Synthèse activée. Ce que vous avez changé dans les réglages n’est pas encore enregistré." : "Synthèse activée.");
}

/** Ce que l’agent lit quand la clé est là, et qu’il ne manque que le modèle (#1670). */
const MODEL_TO_CHOOSE =
  "Aucun modèle n’est choisi\u00a0: choisissez-en un dans les réglages de la Synthèse. Rien ne s’écrit avant.";

/** Il ne manque que le modèle, et rien ne le choisira : aucune clé n’attend sa fenêtre de confirmation. */
const modelMissing = (digest: DigestState) => lacksModel(digest) && digest.pendingAddress === null;

/**
 * La clé est confirmée et aucun modèle n’est choisi : le service n’avait pas de DeepSeek, n’a pas
 * répondu, ou ses réglages sont revenus sans modèle à l’adresse déjà confirmée. Les
 * réglages à l’écran le disent et demandent la liste ; ailleurs, un message le dit. Pendant un
 * enregistrement, `saveDigest` s’en charge.
 */
function digestWithoutModel() {
  const setup = state.digestSetup;
  if (setup?.saving) return;
  if (state.modal !== "digest" || setup?.kind !== "settings") return notify(MODEL_TO_CHOOSE);
  const unsaved = unsavedNotice();
  patchSetup({ notice: unsaved ? `${MODEL_TO_CHOOSE} ${unsaved}` : MODEL_TO_CHOOSE });
  void checkDigestService();
}

/**
 * « Activer » ou « Enregistrer » : le moteur valide les réglages et les range. Son refus reste
 * dans la fenêtre. Accepté, la fenêtre se ferme, et l’assistant laisse la place à la vue
 * « Synthèse ». Une adresse qui n’est pas la confirmée attend la fenêtre de confirmation, que
 * le moteur ouvre : l’assistant laisse alors la place aux réglages, qui le disent, et « Synthèse
 * activée. » attend la clé. Ce qui arrive fenêtre fermée est toujours dit ; une saisie faite
 * pendant l’attente garde la fenêtre ouverte, avec ce qui n’est pas enregistré.
 */
export async function saveDigest() {
  const setup = state.digestSetup;
  // Une autre demande attend le moteur (`digestPending`) : celle-ci ne part pas, sa réponse rebâtira la fenêtre.
  if (!setup || setup.saving || state.digestPending) return;
  const target = backend;
  const session = digestSession;
  const events = digestEvents;
  const live = digestTicket();
  const sameAccount = () => target === backend && session === digestSession;
  const kept = state.digest.config;
  // Même borne que l’essai : une liste « Tous » vide ne part pas.
  const blocked = scopeBlocker(setup.draft, kept);
  if (blocked !== null) return patchSetup({ error: blocked });
  const sent = draftConfig(setup.draft, kept);
  const wizard = setup.kind === "setup";
  const saving = { sent: JSON.stringify(sent), kept, opening: setup.opening, wizard };
  digestSaving = saving;
  const request = ++digestRequest;
  digestLostWhileSaving = null;
  setState({ digestPending: true, digestErasing: false });
  patchSetup({ saving: true, error: null, eraseError: null, notice: null });
  try {
    const digest = checkedDigest(await target.digestConfigure(sent));
    // Les réglages sont rangés, fenêtre fermée ou non : l’état du moteur entre en mémoire pour ce compte.
    if (!sameAccount()) return;
    // L’activation attend la clé : « Synthèse activée. » se dira à l’état qui l’apporte.
    const waiting = digest.enabled && !digest.hasKey;
    if (wizard && waiting) digestActivating = true;
    // Un événement reçu pendant la demande est plus récent que sa réponse.
    if (events === digestEvents) onDigest(digest);
    const keyWindow = digest.pendingAddress !== null ? ` ${DIGEST_KEY_WINDOW}` : "";
    const done = wizard ? (waiting ? `Synthèse enregistrée.${keyWindow}` : "Synthèse activée.") : `Réglages de la Synthèse enregistrés.${keyWindow}`;
    // De retour à l’adresse déjà confirmée : sa clé sert de nouveau, son modèle reste à choisir.
    const modelless = modelMissing(state.digest);
    if (!live()) {
      digestLeftBehind();
      // L’issue, suivie de ce que la fenêtre a dit perdre (retenu par digestWindowGone) : un seul message.
      notify(withDigestLoss(modelless ? `${done} ${MODEL_TO_CHOOSE}` : done));
      return;
    }
    const now = state.digestSetup;
    if (now && JSON.stringify(draftConfig(now.draft, kept)) !== saving.sent) {
      digestOpenedWith = trialInputs(setup.draft);
      patchSetup({ saving: false, notice: SAVED_BEFORE_EDIT });
      return;
    }
    if (wizard && waiting) {
      // Les réglages prennent la place de l’assistant : ils disent où en est la clé, et la redemandent.
      setState({ digestSetup: null });
      openDigestSetup();
      announce(done);
      return;
    }
    if (modelless) {
      // Les réglages restent : la liste des modèles, que cette adresse peut maintenant rendre, s’y demande.
      setState({ digestSetup: null });
      openDigestSetup();
      announce(done);
      digestWithoutModel();
      return;
    }
    setState({ digestSetup: null });
    closeModal();
    if (wizard && state.digest.enabled) {
      announce(done);
      showDigest();
    } else notify(done);
  } catch (e) {
    // Le moteur range et annonce, puis ouvre la fenêtre de confirmation : rangés malgré l’échec de
    // celle-ci, les réglages ne sont pas refusés. La fenêtre devient les réglages, et dit comment la rouvrir.
    if (sameAccount() && savedDespite(events, sent)) {
      if (wizard) digestActivating = true;
      const said = `Synthèse enregistrée, mais la fenêtre de confirmation ne s’est pas ouverte (${errorText(e)})\u00a0: «\u00a0Rouvrir la fenêtre de confirmation\u00a0» la rouvre.`;
      if (!live()) {
        digestLeftBehind();
        // Comme une réussite fenêtre fermée : ce que la fenêtre a dit perdre en se fermant suit.
        notify(withDigestLoss(said));
        return;
      }
      // Comme une réussite : une saisie faite pendant la demande reste, et la fenêtre dit de l’enregistrer.
      const now = state.digestSetup;
      if (now && JSON.stringify(draftConfig(now.draft, kept)) !== saving.sent) {
        digestOpenedWith = trialInputs(setup.draft);
        patchSetup({ saving: false, notice: `${said} ${SAVED_BEFORE_EDIT}` });
        announce(said);
        return;
      }
      setState({ digestSetup: null });
      openDigestSetup();
      patchSetup({ notice: said });
      announce(said);
      return;
    }
    if (live()) patchSetup({ saving: false, error: errorText(e) });
    else if (sameAccount()) {
      const refused = `Synthèse\u00a0: réglages non enregistrés (${errorText(e)})`;
      // L’assistant garde ses réponses dans la session : refusé, rien de ce qui y a été changé ne s’est perdu.
      notify(wizard ? refused : withDigestLoss(refused));
    }
  } finally {
    if (digestSaving === saving) digestSaving = null;
    if (digestRequest === request) setState({ digestPending: false });
  }
}

/**
 * Les réglages envoyés sont-ils rangés malgré l’échec de la commande ? Un état reçu depuis le clic
 * (`events`) les montre activés, l’adresse en attente de sa fenêtre, et TOUS les réglages envoyés,
 * canaux et réponses compris : une écriture en panne annonce l’état d’avant, qui peut ne différer
 * que par un canal. Jugé sur l’état que le moteur a annoncé, jamais sur le texte de l’erreur.
 */
function savedDespite(events: number, sent: DigestConfigSent): boolean {
  const d = state.digest;
  return events !== digestEvents && d.enabled && d.pendingAddress !== null && !!d.config && sameStored(sent, d.config);
}

const SAVED_BEFORE_EDIT =
  "Les réglages ont été enregistrés tels qu’ils étaient au clic. Ce que vous avez changé depuis ne l’est pas\u00a0: enregistrez de nouveau.";

/** Ce qui reste à enregistrer, si l’avis montré le dit : il survit à l’avis qui le précède. */
const unsavedNotice = () => (state.digestSetup?.notice?.endsWith(SAVED_BEFORE_EDIT) ? SAVED_BEFORE_EDIT : null);

/**
 * « Saisir la clé… » ou « Changer la clé… » : le moteur ouvre la fenêtre de confirmation, où se
 * saisit la clé de l’adresse des réglages. La clé ne passe jamais par la page. Depuis les
 * réglages, un refus reste dans la fenêtre ; ailleurs (la vue « Synthèse »), il est dit.
 */
export async function requestDigestKey() {
  const setup = state.digestSetup;
  if (setup?.requesting) return;
  const target = backend;
  const session = digestSession;
  const events = digestEvents;
  const live = setup ? digestTicket() : () => false;
  const sameAccount = () => target === backend && session === digestSession;
  patchSetup({ requesting: true, requestError: null });
  try {
    const digest = checkedDigest(await target.digestRequestKey());
    if (!sameAccount()) return;
    if (events === digestEvents) onDigest(digest);
    // Fenêtre fermée ou non : la demande est finie, une autre peut partir, de la vue comme des réglages.
    // Elle s’est ouverte : l’avis qu’elle ne s’ouvrait pas tombe, ce qui reste à enregistrer reste dit.
    patchSetup({ requesting: false, notice: unsavedNotice() });
    announce(DIGEST_KEY_WINDOW);
  } catch (e) {
    if (!sameAccount()) return;
    patchSetup({ requesting: false, ...(live() ? { requestError: errorText(e) } : {}) });
    if (!live()) notify(`Synthèse\u00a0: la fenêtre de confirmation ne s’est pas ouverte (${errorText(e)})`);
  }
}

/**
 * « Tous » : un canal rejoint depuis est ajouté (`include`) ou écarté. Le moteur range le
 * changement tout de suite, hors de « Enregistrer », et arrête une synthèse en cours. Son refus
 * est dit dans la fenêtre, s’il est encore temps, sinon par un message.
 */
/**
 * Ajouter ou écarter un canal rejoint depuis. `accepted` : rangé, fenêtre ouverte ; `refused` : le
 * refus du moteur, à dire par la fenêtre, près des rangées ; `gone` : la fenêtre ou le compte ont
 * changé, ce qu’il y avait à dire l’a été par un message.
 */
export type RoomChoice = { kind: "accepted" } | { kind: "refused"; text: string } | { kind: "gone" };

export async function digestRoomChoice(roomId: string, include: boolean): Promise<RoomChoice> {
  const target = backend;
  const session = digestSession;
  const events = digestEvents;
  const live = digestTicket();
  const sameAccount = () => target === backend && session === digestSession;
  try {
    const reply = include ? target.digestRoomInclude(roomId) : target.digestRoomDismiss(roomId);
    const digest = checkedDigest(await reply);
    if (!sameAccount()) return { kind: "gone" };
    // Les canaux lus ont changé : l’essai montré, ou en cours, ne vaut plus, dans la fenêtre
    // ouverte au clic comme dans celle rouverte depuis (sa réponse sera laissée).
    digestTry++;
    patchSetup({ trial: NO_TRIAL });
    if (events === digestEvents) onDigest(digest);
    return live() ? { kind: "accepted" } : { kind: "gone" };
  } catch (e) {
    if (live()) return { kind: "refused", text: errorText(e) };
    if (sameAccount()) notify(`Synthèse\u00a0: canal non ${include ? "ajouté" : "écarté"} (${errorText(e)})`);
    return { kind: "gone" };
  }
}

/** « Désactiver et effacer » : le moteur efface réglages, clé et synthèses. Son issue est dite, fenêtre fermée ou non. */
export async function disableDigest() {
  const setup = state.digestSetup;
  if (!setup || setup.saving || state.digestPending) return;
  const target = backend;
  const session = digestSession;
  const events = digestEvents;
  const live = digestTicket();
  const sameAccount = () => target === backend && session === digestSession;
  const request = ++digestRequest;
  digestLostWhileSaving = null;
  setState({ digestPending: true, digestErasing: true });
  patchSetup({ saving: true, error: null, eraseError: null, notice: null });
  try {
    const digest = checkedDigest(await target.digestDisable());
    if (!sameAccount()) return;
    if (events === digestEvents) onDigest(digest);
    const done = "Synthèse désactivée\u00a0: réglages, clé et synthèses effacés.";
    if (live()) {
      setState({ digestSetup: null });
      closeModal();
      notify(done);
      return;
    }
    // L’issue d’abord : ce que la fenêtre rebâtie dit perdre s’y ajoute, au lieu d’être effacé.
    notify(done);
    // Rouverte entre-temps, la fenêtre repart de ce qui reste : l’assistant, vide.
    digestLeftBehind();
  } catch (e) {
    const failed = `Synthèse\u00a0: la désactivation a échoué (${errorText(e)})`;
    // Un effacement en panne a pu désactiver la Synthèse : des réglages restés à l’écran la réactiveraient à
    // « Enregistrer ». Et l’assistant n’affiche pas ce refus. La fenêtre à l’écran qui ne suit plus l’état, ou
    // la sienne devenue un assistant (une vue illisible rendue lisible par l’annonce), repart de ce qui
    // reste — rien d’autre n’en est parti (`digestPending`) —, et le refus est dit par un message.
    const shown = sameAccount() && state.modal === "digest" ? state.digestSetup : null;
    const settings = state.digest.enabled && !!state.digest.config;
    const stale = !!shown && state.digestUnreadable === null && (shown.kind === "setup" ? settings || live() : !settings);
    if (live() && !stale) patchSetup({ saving: false, eraseError: errorText(e) });
    else if (sameAccount()) {
      if (live()) patchSetup({ saving: false });
      // Refusé sans rien effacer, les réglages restent : ce qui y avait été changé s’est perdu avec la fenêtre.
      notify(settings ? withDigestLoss(failed) : failed);
      if (stale) openDigestSetup();
    }
  } finally {
    if (digestRequest === request) setState({ digestPending: false, digestErasing: false });
  }
}

/** « Réessayer », quand le moteur n’a pas pu lire la Synthèse : lue, la fenêtre repart de son état. */
export function retryDigest() {
  loadDigest(() => {
    if (state.modal === "digest") openDigestSetup();
  });
}

/** L’état du moteur de synthèse, demandé à l’ouverture de la fenêtre. Un téléchargement en cours le dira lui-même. */
function loadEngine() {
  if (state.digestEngine.download) return;
  const target = backend;
  const session = digestSession;
  // Un téléchargement lancé pendant la demande rendra son propre état, et sa propre erreur.
  const current = () => target === backend && session === digestSession && !state.digestEngine.download;
  Promise.resolve()
    .then(() => target.iterionState())
    .then(
      (engine) => {
        if (current()) setState({ digestEngine: { state: engine, download: null, error: null } });
      },
      (e) => {
        // L’état d’avant ne vaut plus : sans lui, la fenêtre dit « introuvable », pas un téléchargement raté.
        if (current()) setState({ digestEngine: { state: null, download: null, error: errorText(e) } });
      },
    );
}

/**
 * Le téléchargement du moteur de synthèse (iterion), lancé par la fenêtre une fois l’accord donné,
 * ou par « Réessayer ». Il ne tient pas à la fenêtre : il continue si elle se ferme. Un seul à la fois.
 */
export async function installEngine() {
  if (state.digestEngine.download) return;
  const target = backend;
  const session = digestSession;
  setState((s) => ({ digestEngine: { ...s.digestEngine, download: { percent: null }, error: null } }));
  try {
    const engine = await target.iterionInstall();
    if (target !== backend || session !== digestSession) return;
    setState({ digestEngine: { state: engine, download: null, error: null } });
    if (engine.installed) announce("Moteur de synthèse (iterion) téléchargé.");
  } catch (e) {
    if (target !== backend || session !== digestSession) return;
    setState((s) => ({ digestEngine: { ...s.digestEngine, download: null, error: errorText(e) } }));
    // Le bloc du moteur le dit (role="alert") s’il est à l’écran : l’étape « Le service », ou les
    // réglages. Ailleurs, rien ne le dirait avant « Activer » : un message, qui dit ce qui suit.
    // Fenêtre fermée, sa réouverture relit l’état du moteur et relance le téléchargement.
    const setup = state.digestSetup;
    const open = state.modal === "digest" && !!setup;
    if (!open || (setup.kind === "setup" && setup.draft.step !== 1)) {
      // La réouverture ne relance que ce qui a l’accord : la Synthèse activée, ou l’assistant passé
      // à l’étape du service accord donné. Sinon (première étape, Synthèse effacée), c’est en y passant.
      const agreed = state.digest.enabled || (setup?.kind === "setup" && setup.draft.consent && setup.draft.step >= 1);
      const next = open
        ? "«\u00a0Réessayer\u00a0» est à l’étape «\u00a0Le service\u00a0»"
        : agreed
          ? "il reprendra à la prochaine ouverture de «\u00a0Synthèse…\u00a0»"
          : "il reprendra à l’étape «\u00a0Le service\u00a0» de l’assistant";
      notify(`Synthèse\u00a0: le téléchargement du moteur de synthèse (iterion) a échoué, ${next} (${errorText(e)})`);
    }
  }
}

/** L’avancée annoncée par le moteur. Hors d’un téléchargement lancé d’ici, elle est laissée. */
function onEngineProgress({ downloaded, total }: EngineProgress) {
  if (!state.digestEngine.download) return;
  const percent = downloadPercent(downloaded, total);
  if (percent === state.digestEngine.download.percent) return;
  setState((s) => ({ digestEngine: { ...s.digestEngine, download: { percent } } }));
}

// ------------------------------------------------------------------ actions

let toastTimer: number | undefined;
/** Un message identique au précédent, vidé pour être réécrit un peu après : ce qui s’y ajoute d’ici là le reprend. */
let toastAgain: string | null = null;
/**
 * Message bref, dans la région `status`. Le même texte une seconde fois, avant que le
 * premier ne s’efface, ne changerait pas la région, et les lecteurs d’écran ne le reliraient
 * pas : elle est vidée, puis réécrite un peu après (remarque de QUALITE sur #452).
 */
export function notify(message: string) {
  window.clearTimeout(toastTimer);
  toastAgain = null;
  if (state.toast === message) {
    setState({ toast: null });
    toastAgain = message;
    toastTimer = window.setTimeout(() => notify(message), 100);
    return;
  }
  setState({ toast: message });
  toastTimer = window.setTimeout(() => setState({ toast: null }), 6000);
}

let spokenTimer: number | undefined;
/**
 * Phrase pour les lecteurs d’écran seulement, dans la même région `status` que `notify` :
 * un réglage enregistré que l’écran montre déjà par une coche, par exemple (#500). Même
 * précaution pour une phrase répétée.
 */
export function announce(message: string) {
  window.clearTimeout(spokenTimer);
  if (state.spoken === message) {
    setState({ spoken: null });
    spokenTimer = window.setTimeout(() => announce(message), 100);
    return;
  }
  setState({ spoken: message });
  spokenTimer = window.setTimeout(() => setState({ spoken: null }), 6000);
}

export async function boot() {
  await bind();
  void loadErrorReports();
  try {
    onSession(await backend.sessionState());
    const rooms = await backend.roomsSnapshot();
    if (rooms.channels.length || rooms.teams.length) onRooms(rooms);
    // Démo : tous les canaux sont chargés, pour que fils, mentions et recherche soient complets.
    if (backend.mode === "demo") rooms.channels.forEach((c) => void backend.timelineOpen(c.id, null));
  } catch (e) {
    notify(errorText(e));
  }
}

/**
 * Lancement de l’app de bureau. Pour l’essai de démarrage d’une version (#816, #817), la CI la
 * lance avec une variable d’environnement : elle passe alors en démo, sans session, et dit au
 * moteur quand la liste des canaux et la conversation sont affichées. Rend vrai dans ce cas.
 */
export async function start(): Promise<boolean> {
  let probing = false;
  try {
    probing = isTauri() && (await startupProbe());
  } catch {
    // Moteur sans cette commande : lancement ordinaire.
  }
  if (!probing) {
    await boot();
    return false;
  }
  await enterDemo();
  const shown = () => ({
    channels: document.querySelectorAll('nav[aria-label="Canaux"] .srow').length,
    messages: document.querySelectorAll(".msg[data-id]").length,
  });
  // Le moteur se ferme de lui-même si rien ne s’affiche (`essai_demarrage.rs`).
  const watch = window.setInterval(() => {
    const { channels, messages } = shown();
    if (!channels || !messages) return;
    window.clearInterval(watch);
    void startupProbeDone(channels, messages);
  }, 100);
  return true;
}

function switchBackend(next: Backend) {
  unbind?.();
  unbind = null;
  backend = next;
  sentOnScreen = undefined;
  forgetAccount();
  setState({ mode: next.mode, session: { kind: "loading" }, ...emptyAccount() });
}

export async function enterDemo() {
  switchBackend(createDemoBackend());
  await boot();
}

export async function login(homeserver: string) {
  try {
    await backend.login(homeserver);
  } catch {
    // L'erreur s'affiche via l'état de session.
  }
}

/** Hors Tchap (#1179) : ce que le poste permet. Au moindre doute, rien. */
export const otherServer = () => backend.otherServer().catch(() => null);

/** Connexion hors Tchap : rend l’erreur à montrer, ou `null`. Le mot de passe ne reste nulle part. */
export const loginPassword = (address: string, user: string, password: string): Promise<string | null> =>
  backend.loginPassword(address, user, password).then(() => null, errorText);

/** La même, par le navigateur (#1856). Une fois la page ouverte, l’erreur passe aussi par l’état de session. */
export const loginBrowser = (address: string): Promise<string | null> =>
  backend.loginBrowser(address).then(() => null, errorText);

/** La session est sur un serveur hors Tchap (#1179). */
export const onOtherServer = ({ session }: State) =>
  (session.kind === "ready" || session.kind === "needsRecovery") && !!session.otherServer;

export const cancelLogin = () => void backend.cancelLogin().catch(() => {});

/** La phrase à afficher si la clé n’a pas suffi, rien sinon (#1610). */
export async function recover(key: string): Promise<string | null> {
  try {
    await backend.recover(key);
    setState({ showRecovery: false });
    return null;
  } catch (e) {
    return errorText(e);
  }
}

export function skipRecovery() {
  cancelVerification();
  setState({ showRecovery: false });
  void backend.skipRecovery().catch(() => {});
}

/** Écran de secours, « Ouvrir quand même ». Un refus rend la main à l’écran, qui le dit. */
export const openAnyway = () => backend.openAnyway();

/**
 * Écran de secours, « Mettre à jour Alpaga » : cherche une version et l’installe, d’un seul clic.
 * `update` dit où on en est ; Alpaga redémarre de lui-même à la fin.
 */
export async function updateNow() {
  const found = () =>
    state.update.kind === "available" || (state.update.kind === "failed" && state.update.version !== null);
  if (!found()) await checkForUpdate(true);
  if (found()) await installUpdate();
}

/** Étape d’une vérification, annoncée par le moteur (exportée pour les tests). */
export function onVerification(update: VerificationUpdate) {
  // Demande d’un autre appareil (#1725) : elle s’affiche d’elle-même.
  if (update.stage === "received") return setState({ verification: update, verificationReceived: true });
  // Abandonnée à l’écran : une étape déjà en route ne la fait pas revenir (#1144).
  if (!state.verification) return;
  // Annulée, expirée ou acceptée ailleurs avant toute réponse ici : il n’y a rien à dire.
  if (state.verification.stage === "received" && update.stage === "cancelled") return setState(NO_VERIFICATION);
  setState({ verification: update });
}

/** L’échec d’une commande. Arrivé après l’abandon, il ne fait pas revenir l’écran (#1144). */
const verificationFailed = (e: unknown) =>
  state.verification && setState({ verification: { stage: "cancelled", reason: errorText(e) } });

/** Demande à un autre appareil (Tchap sur le téléphone…) de vérifier cette session. */
export function startVerification() {
  setState({ verification: { stage: "requested" }, verificationReceived: false });
  backend.verificationStart().catch(verificationFailed);
}

/** « Accepter » la demande d’un autre appareil (#1725). « Refuser » : `cancelVerification`. */
export function acceptVerification() {
  setState({ verification: { stage: "accepted" } });
  backend.verificationAccept().catch(verificationFailed);
}

/** « Ils correspondent ». */
export function confirmVerification() {
  backend.verificationConfirm().catch(verificationFailed);
}

/** « Ils ne correspondent pas ». */
export function rejectVerification() {
  backend.verificationMismatch().catch(verificationFailed);
}

/** Abandon : retour au choix de la méthode. */
export function cancelVerification() {
  if (!state.verification) return;
  const running = state.verification.stage !== "cancelled" && state.verification.stage !== "done";
  setState(NO_VERIFICATION);
  if (running) void backend.verificationCancel().catch(() => {});
}

/** « Quitter Alpaga » (#557), depuis le menu du compte ou Ctrl+Q sous Windows et Linux. */
export const quitApp = () => void backend.quit().catch(() => {});

/** « Se déconnecter » : des messages programmés s’effaceraient avec le compte, on demande d’abord (#1912). */
export function askLogout() {
  if (state.scheduled.length) setState({ modal: "logout" });
  else void logout();
}

/** « Voir les messages », depuis cette question : leur panneau, même s’il est déjà ouvert. */
export function showScheduled() {
  closeModal();
  if (state.rhs?.kind !== "scheduled") openPanel("scheduled");
}

export async function logout() {
  if (state.mode === "demo") {
    if (isTauri()) {
      switchBackend(createTauriBackend());
      await boot();
    } else {
      onSession({ kind: "loggedOut", error: null });
    }
    return;
  }
  await backend.logout().catch((e) => notify(errorText(e)));
}

export function selectTeam(teamId: string) {
  setState({ teamChosen: true });
  if (teamId === state.teamId) return;
  setState({ teamId, view: "channel" });
  if (!autoOpen) return;
  const remembered = lastOpened(state, teamId);
  const pick = remembered ?? firstChannel(state.channels, teamId);
  if (pick) void openChannel(pick.id, true);
  else setState({ channelId: null });
}

const EMPTY_TIMELINE: TimelineState = { items: [], atStart: false, loading: false };

/** Fils ouverts dans la page, du plus récent au plus ancien (#703). */
let visited: string[] = [];

/**
 * Canaux que le moteur tient ouverts. Rouvrir l’un d’eux (retour d’une autre vue, équipe sans
 * canal) redonne tout ce qui y est chargé : la page n’en raccourcit rien (#1489).
 */
const openInEngine = new Set<string>();

/**
 * Canal fermé dans le moteur : plus personne ne dira qui cesse d’y écrire (#1614). Au retour, la
 * ligne « … écrit » repart de rien.
 */
function forgetWriters(roomId: string) {
  if (!state.typing[roomId]) return;
  const { [roomId]: _gone, ...typing } = state.typing;
  setState({ typing });
}

function closeInEngine(roomId: string): Promise<void> {
  openInEngine.delete(roomId);
  forgetWriters(roomId);
  return backend.timelineClose(roomId, null);
}

/**
 * Un fil s’ouvre : il passe en tête des visites, et les fils quittés depuis longtemps sont
 * raccourcis à leurs derniers messages (#703).
 */
function visitTimeline(key: string) {
  visited = visitedFirst(visited, key);
  const { channelId, rhs } = state;
  const open = [
    ...(channelId ? [tlKey(channelId, null)] : []),
    ...(rhs?.kind === "thread" ? [tlKey(rhs.roomId, rhs.rootId)] : []),
  ];
  const trimmed = trimTimelines(state.timelines, [...open, ...visited]);
  if (trimmed) setState({ timelines: trimmed });
}

function setTimeline(key: string, patch: Partial<TimelineState>) {
  setState((s) => {
    const current: TimelineState | undefined = s.timelines[key];
    return { timelines: { ...s.timelines, [key]: { ...(current ?? EMPTY_TIMELINE), ...patch } } };
  });
}

/**
 * Ouvre un canal ; `byUser` : choix explicite (garde l'équipe affichée). Remplacé, il mène à sa
 * nouvelle version (#1139), sauf `exact` : on y va pour un message, un fil ou un brouillon à lui.
 */
export async function openChannel(roomId: string, byUser = false, exact = false): Promise<void> {
  const s = state;
  const next = exact ? null : s.replaced.find((c) => c.id === roomId)?.replacedBy;
  if (next) return openChannel(next, byUser, true);
  const channel = channelById(s, roomId);
  const teamId = channel && !inTeam(channel, s.teamId) ? (channel.teamIds[0] ?? OTHER_TEAM) : s.teamId;
  const previous = s.channelId;
  if (heldUnread !== roomId) heldUnread = null;
  // Au bureau, le fil ouvert à droite reste, comme dans Mattermost (#1841). Il se ferme là où il
  // cacherait le canal choisi : au téléphone, et dans une fenêtre très étroite ou zoomée.
  const covers = IS_MOBILE || isNarrow();
  const staleThread = covers && s.rhs?.kind === "thread" && s.rhs.roomId !== roomId ? s.rhs : null;
  if (staleThread) void backend.timelineClose(staleThread.roomId, staleThread.rootId).catch(() => {});
  setState((st) => ({
    teamId,
    teamChosen: st.teamChosen || byUser,
    channelId: roomId,
    view: "channel",
    directDraft: null,
    directSending: false,
    modal: null,
    lastChannel: { ...st.lastChannel, [teamId]: roomId },
    rhs: staleThread ? null : st.rhs,
    // Places gelées (#649, #857) : le canal ouvert garde la sienne, dans « Non lus » ou dans sa
    // section, le temps de la lecture ; les autres rejoignent la leur.
    unreadHeld: {
      [roomId]: roomId in st.unreadHeld ? st.unreadHeld[roomId] : !!channel && heldPlace(channel),
    },
  }));
  // Seul un canal choisi par la personne se rouvrira au prochain lancement (#1483).
  if (byUser) keepPlace({ teamId, channelId: roomId });
  // Quitter un canal : le moteur avance sa position lue (#366). La démo fait de même.
  if (previous && previous !== roomId) {
    void closeInEngine(previous).catch(() => {});
    // Marque « non lu à partir d’ici » relue pendant cette visite : elle tombe (#741).
    if (unreadFromSeen.has(previous)) forgetUnreadFrom(previous);
  }
  if (roomId in state.unreadFrom && roomId !== previous) unreadFromSeen.add(roomId);
  if (!channel || channel.invited) return;
  // Ouverte par « Aller à… », « Nouveau message », une fiche ou une notification : elle revient
  // dans la liste (#1825).
  if (channel.hidden) void setConversationHidden(roomId, false);
  const key = tlKey(roomId, null);
  restoreDraft(roomId, null);
  visitTimeline(key);
  const kept = state.timelines[key];
  if (!kept) setTimeline(key, { loading: true });
  else if (!openInEngine.has(roomId)) setTimeline(key, reopened(kept));
  openInEngine.add(roomId);
  try {
    await backend.timelineOpen(roomId, null);
  } catch (e) {
    openInEngine.delete(roomId);
    setTimeline(key, { loading: false, error: errorText(e) });
  }
  // Quitté avant de s’ouvrir (#1549) : personne n’a vu ses messages, ils restent non lus.
  if (state.channelId !== roomId) return;
  void loadRights(roomId);
  // Ouvert d’office alors que personne ne le voit (#1483) : il sera lu au retour sur la fenêtre
  // (`markCurrentRead`).
  if (!byUser && !onScreen()) return;
  seeThreadReplies(roomId);
  if ((channel.unread || channel.mentions) && roomId !== heldUnread) void backend.markRead(roomId).catch(() => {});
}

export async function openThread(roomId: string, rootId: string) {
  if (state.channelId !== roomId) {
    await openChannel(roomId, true, true);
    // Canal quitté avant de s’ouvrir : son fil ne s’affiche pas à côté du nouveau (#1555).
    if (state.channelId !== roomId) return;
  }
  // Seulement maintenant : jusqu’ici, le fil d’avant était encore à l’écran (#1841).
  const previous = state.rhs;
  if (previous?.kind === "thread" && (previous.roomId !== roomId || previous.rootId !== rootId)) {
    void backend.timelineClose(previous.roomId, previous.rootId).catch(() => {});
  }
  setState({ rhs: { kind: "thread", roomId, rootId } });
  restoreDraft(roomId, rootId);
  const key = tlKey(roomId, rootId);
  visitTimeline(key);
  if (!state.timelines[key]) setTimeline(key, { loading: true });
  try {
    await backend.timelineOpen(roomId, rootId);
    markOpenThreadRead();
  } catch (e) {
    setTimeline(key, { loading: false, error: errorText(e) });
  }
}

/**
 * Un fil visé de l’extérieur (notification, lien) : son canal d’abord, dans son équipe, même si une
 * autre vue est affichée ; le fil ensuite, à côté.
 */
async function openThreadBesideChannel(roomId: string, rootId: string) {
  if (state.channelId !== roomId || state.view !== "channel") await openChannel(roomId, true, true);
  // Quitté depuis, puis proposé de nouveau : l’invitation s’affiche, son fil ne se lit pas.
  // Un autre canal choisi entre-temps : on y reste (#1555).
  if (state.channelId === roomId && !channelById(state, roomId)?.invited) await openThread(roomId, rootId);
}

export function closeRhs() {
  const previous = state.rhs;
  if (previous) lastRhs = previous;
  if (previous?.kind === "thread") void backend.timelineClose(previous.roomId, previous.rootId).catch(() => {});
  setState({ rhs: null });
}

/** Ferme le fil ouvert à droite si son canal n’est plus à nous : quitté, supprimé, ou redevenu une invitation (#1841). */
function closeGoneThread() {
  const rhs = state.rhs;
  // Liste vide : elle se recharge.
  if (rhs?.kind !== "thread" || !state.channels.length) return;
  const channel = channelById(state, rhs.roomId);
  if (!channel || channel.invited) closeRhs();
}

/** Le dernier panneau de droite fermé, que ⌘. rouvre (#740). */
let lastRhs: Rhs = null;

/**
 * ⌘. (Ctrl+. ailleurs), comme dans Mattermost (#740) : ferme le panneau de droite, ou rouvre
 * le dernier fermé pendant la séance. Rien à rouvrir : rien ne se passe.
 */
export function toggleRhs() {
  if (state.rhs) return closeRhs();
  const last = lastRhs;
  if (!last) return;
  if (last.kind === "thread") {
    if (channelById(state, last.roomId)) void openThread(last.roomId, last.rootId);
  } else if (last.kind === "files") {
    openFiles(last.roomId);
  } else {
    // Recherche, enregistrés, brouillons, rappels, membres : leur état est resté dans le store.
    setState({ rhs: last });
  }
}

/** Le dernier message d’un canal ou d’un fil, parti et lisible : à lui que l’on réagit ou répond (#740). */
export function lastMessage(roomId: string, threadRoot: string | null): Message | null {
  const items = state.timelines[tlKey(roomId, threadRoot)]?.items ?? [];
  for (let i = items.length - 1; i >= 0; i--) {
    const m = items[i];
    if (m.eventId && !m.sendState && m.kind !== "membership" && m.kind !== "redacted") return m;
  }
  return null;
}

/** Maj+↑ dans la zone de saisie du canal, comme dans Mattermost (#740) : répondre dans le fil de son dernier message. */
export function replyToLast(roomId: string): boolean {
  const last = lastMessage(roomId, null);
  if (!last?.eventId) return false;
  void openThread(roomId, last.eventId);
  return true;
}

/**
 * « Messages épinglés » (#780), comme dans Mattermost : le panneau de droite liste ceux du
 * canal, déjà chargés avec lui. Un second appel le referme.
 */
export function openPins(roomId: string) {
  if (state.rhs?.kind === "pins" && state.rhs.roomId === roomId) return closeRhs();
  closeRhs();
  setState({ rhs: { kind: "pins", roomId } });
}

/**
 * Panneau « Fichiers » d’un canal (#671). Déjà parcouru pendant la séance : la liste est là
 * tout de suite, et se complète des fichiers arrivés depuis ; sinon, une première page.
 */
export function openFiles(roomId: string) {
  if (state.rhs?.kind === "files" && state.rhs.roomId === roomId) return closeRhs();
  closeRhs();
  setState({ rhs: { kind: "files", roomId } });
  void loadFiles(roomId, !state.roomFiles[roomId]);
}

/** Une page d’historique de plus (`more`), ou la liste déjà trouvée, avec ce qui est arrivé. */
export async function loadFiles(roomId: string, more: boolean) {
  const known = state.roomFiles[roomId];
  if (known?.loading) return;
  const placeholder = { roomId, files: [], atStart: false, searchedSince: null };
  setState((s) => ({ roomFiles: { ...s.roomFiles, [roomId]: { ...(known ?? placeholder), loading: true } } }));
  try {
    const found = await backend.roomFiles(roomId, more);
    setState((s) => ({ roomFiles: { ...s.roomFiles, [roomId]: { ...found, loading: false } } }));
  } catch (e) {
    setState((s) => ({ roomFiles: { ...s.roomFiles, [roomId]: { ...(known ?? placeholder), loading: false } } }));
    notify(`Fichiers du canal : ${errorText(e)}`);
  }
}

/** Un brouillon de la vue « Brouillons » (#662). */
export interface DraftEntry {
  key: string;
  /** Vide pour une conversation pas encore créée : voir `person`. */
  roomId: string;
  threadRoot: string | null;
  /** La personne d’une conversation directe pas encore créée (#1655). */
  person?: Person;
  text: string;
  /** Dernière frappe, si elle a eu lieu pendant la session. */
  at: number | null;
}

/** Les messages commencés et pas envoyés, du plus récent au plus ancien, dans les canaux rejoints. */
export function draftList(s: State): DraftEntry[] {
  return Object.entries(s.drafts)
    .filter(([, text]) => text.trim())
    .map(([key, text]) => {
      const at = s.draftTimes[key] ?? null;
      const person = s.directPeople[key];
      if (person) return { key, roomId: "", threadRoot: null, person, text, at };
      const [roomId, threadRoot = null] = key.split("|");
      return { key, roomId, threadRoot, text, at };
    })
    .filter(({ roomId, person }) => person || channelById(s, roomId)?.invited === false)
    .sort((a, b) => (b.at ?? 0) - (a.at ?? 0));
}

/** Ouvre le canal (ou le fil) d’un brouillon : sa zone de saisie le reprend. */
export function openDraft(entry: DraftEntry) {
  // Au téléphone, la vue « Brouillons » est une couche : elle s’efface, pour que le canal
  // ouvert paraisse avec son brouillon (#960). Au bureau, le panneau reste en place.
  if (IS_MOBILE && state.rhs?.kind === "drafts") closeRhs();
  if (entry.person) void messagePerson(entry.person);
  else if (entry.threadRoot) void openThread(entry.roomId, entry.threadRoot);
  else void openChannel(entry.roomId, true, true);
}

/** Supprime un brouillon depuis la liste : le moteur l’efface aussi. */
export function deleteDraft(key: string) {
  setDraft(key, "");
  setMentionRefs(key, []);
  announce("Brouillon supprimé.");
}

export function openPanel(kind: "saved" | "drafts" | "reminders" | "scheduled") {
  if (state.rhs?.kind === kind) return closeRhs();
  closeRhs();
  setState({ rhs: { kind } });
}

/** Ouvre le panneau de recherche sur ces filtres ; les autres repartent de zéro. */
export function openSearch(filters: Partial<SearchFilters> = {}) {
  if (state.rhs?.kind !== "search") closeRhs();
  setState((st) => ({ search: { ...NO_FILTERS, ...filters }, searchAsked: st.searchAsked + 1, rhs: { kind: "search" } }));
}

/** Change le texte ou un filtre de la recherche. */
/** Pause de la frappe avant de demander l’index au moteur (#672). */
export const INDEX_DELAY = 300;
let indexTimer: number | undefined;
let indexTurn = 0;

/** Clé d’une recherche dans l’index : ses mots (sans filtres), son canal, et « Fichiers » ou non. */
export const indexKey = (text: string, roomId: string | null, files = false) => `${files ? "fichiers" : ""}|${roomId ?? ""}|${text}`;

/**
 * Recherche dans l’index de l’appareil (#672), quand la frappe se pose : `text`, les mots
 * sans les filtres tapés. La réponse arrivée trop tard pour la frappe en cours est laissée.
 */
export function askIndex(text: string, roomId: string | null, files = false) {
  window.clearTimeout(indexTimer);
  const key = indexKey(text, roomId, files);
  if (state.indexHits?.key === key) return;
  const turn = ++indexTurn;
  if (text.trim().length < 2) {
    if (state.indexHits) setState({ indexHits: null });
    return;
  }
  indexTimer = window.setTimeout(() => {
    // Un accent collé à part de sa lettre (nom copié depuis un Mac) : d’un seul tenant, comme tapé.
    backend.searchMessages(text.normalize("NFC"), roomId, files).then(
      (found) => {
        if (turn === indexTurn) setState({ indexHits: { key, ...found } });
      },
      // Index indisponible : la recherche garde les messages chargés.
      () => {},
    );
  }, INDEX_DELAY);
}

/** L’état de l’index, demandé quand le panneau s’ouvre : l’événement a pu passer avant. */
export function refreshIndexState() {
  backend.searchIndexState().then(
    (searchIndex) => setState({ searchIndex }),
    () => {},
  );
}

export const setSearch = (patch: Partial<SearchFilters>) => setState((st) => ({ search: { ...st.search, ...patch } }));

/** « Mentions » : le panneau de recherche, « Mentions de moi » allumé ; un second clic le ferme. */
export function openMentions() {
  if (state.rhs?.kind === "search" && state.search.mentions) return closeRhs();
  closeRhs();
  setState({ search: { ...NO_FILTERS, mentions: true }, rhs: { kind: "search" } });
}

/** Ouvre la liste des membres du canal ouvert ou de l’équipe ; un second clic la ferme. */
export function openMembers(scope: "channel" | "team", toggle = true) {
  const rhs = state.rhs;
  if (rhs?.kind === "members" && rhs.scope === scope) {
    if (toggle) closeRhs();
    return;
  }
  closeRhs();
  setState({ rhs: { kind: "members", scope } });
}

export function showThreads() {
  setState({ view: "threads" });
  void refreshParticipated();
}
export const openModal = (modal: Modal, room: string | null = null) => setState({ modal, modalRoom: room });
export const closeModal = () => {
  setState({ modal: null, modalRoom: null });
  // Fermer la question des fichiers non nettoyés (Échap, clic à côté), c’est ne pas les envoyer (#450).
  settleUncleaned(false);
};

export function toggleSection(id: string) {
  const collapsed = { ...state.collapsed, [id]: !state.collapsed[id] };
  setState({ collapsed });
  // La démo garde les siennes en mémoire, à part de celles du compte.
  if (backend.mode === "tauri") persist(COLLAPSED_KEY, collapsed);
}

export function setDraft(key: string, value: string) {
  setState((s) => {
    const draftTimes = { ...s.draftTimes };
    const drafts = { ...s.drafts, [key]: value };
    if (value.trim()) {
      draftTimes[key] = Date.now();
      return { drafts, draftTimes };
    }
    delete draftTimes[key];
    // Envoyé ou effacé : plus rien à rappeler (#1962).
    const { [key]: _gone, ...maybeSent } = s.maybeSent;
    return { drafts, draftTimes, maybeSent };
  });
  keepDraft(key);
  schedulePreview(key, value);
}

// -------------------------------------------------------------- brouillons

/**
 * Brouillons des zones de saisie (#317) : le moteur les garde dans la base
 * chiffrée du compte, pour qu’ils survivent à un redémarrage de la page (mort du
 * processus de rendu sous Android, rechargement par iOS) ou de l’app. Chaque zone
 * de saisie reprend le sien à l’ouverture de son canal ou de son fil. Il est rangé
 * peu après la dernière frappe, tout de suite quand le texte est vidé (envoi), et
 * quand l’app quitte l’écran : le système peut alors l’arrêter sans prévenir.
 *
 * Un message envoyé y reste jusqu’à ce que le moteur l’ait pris (#1651) : il n’est avant cela
 * ni dans la zone de saisie ni dans la file d’envoi, et l’arrêt de l’app le perdrait.
 */
const DRAFT_DELAY = 500;
/** Zones de saisie dont le brouillon est gardé, par clé de timeline : sa lecture, et où il se range. */
const draftPlaces = new Map<
  string,
  { loaded: Promise<void>; direct?: true; save: (to: Backend, draft: Draft | null) => Promise<void> }
>();
/** Ce que le moteur garde pour chaque zone : rien n’est réécrit tant que rien ne change. */
const draftsKept = new Map<string, string>();
const draftTimers = new Map<string, number>();
/** Écritures une à une : un brouillon vidé à l’envoi n’est jamais remplacé par une écriture plus ancienne. */
let draftWrites: Promise<void> = Promise.resolve();
/**
 * Celles des premiers messages (#1655), à part : le moteur les range sous le verrou des messages
 * enregistrés, qu’un serveur lent retient. Chacune attend les écritures des canaux déjà demandées.
 */
let directWrites: Promise<void> = Promise.resolve();
/** Change à chaque fin de session : une réponse qui arrive après est ignorée. */
let draftTurn = 0;

/** Reprend le brouillon gardé par le moteur : une fois par zone de saisie, après un redémarrage de la page. */
function restoreDraft(roomId: string, threadRoot: string | null) {
  const key = tlKey(roomId, threadRoot);
  if (draftPlaces.has(key)) return;
  const turn = draftTurn;
  const loaded = backend.draftLoad(roomId, threadRoot).then(
    (kept) => {
      // Ce qui a été tapé entre-temps l’emporte, et sera rangé à son tour.
      if (turn !== draftTurn || state.drafts[key] !== undefined) return;
      draftsKept.set(key, JSON.stringify(kept));
      if (!kept) return;
      const { text, refs } = editableMentions(kept.text, kept.html);
      setState((s) => ({ drafts: { ...s.drafts, [key]: text }, mentionRefs: { ...s.mentionRefs, [key]: refs } }));
    },
    () => {
      // Illisible : la zone de saisie part vide, et la prochaine frappe le remplace.
    },
  );
  draftPlaces.set(key, { loaded, save: (to, draft) => to.draftSave(roomId, threadRoot, draft) });
}

/** Conversation pas encore créée (#1655) : sans salon, son brouillon se range avec la personne. */
function keepDirectDraft(person: Person, userId: string) {
  const key = directKey(userId);
  setState((s) => ({ directPeople: { ...s.directPeople, [key]: person } }));
  draftPlaces.set(key, {
    loaded: Promise.resolve(),
    direct: true,
    save: (to, draft) => to.directDraftSave(person, draft?.text ?? null),
  });
}

/** Premiers messages commencés déjà demandés au moteur, pour cette session. */
let directRead = false;

/** Reprend les premiers messages commencés : une fois, après un redémarrage de la page. */
async function restoreDirectDrafts() {
  if (directRead) return;
  directRead = true;
  const turn = draftTurn;
  try {
    const list: DirectDraft[] = await backend.directDrafts();
    if (turn !== draftTurn) return;
    for (const { person, text } of list) {
      if (!person.userId) continue;
      const key = directKey(person.userId);
      // Ce qui a été tapé entre-temps l’emporte.
      if (state.drafts[key] !== undefined) continue;
      draftsKept.set(key, JSON.stringify({ text, html: null }));
      keepDirectDraft(person, person.userId);
      setState((s) => ({ drafts: { ...s.drafts, [key]: text } }));
    }
  } catch {
    // Illisibles : la prochaine frappe les remplace.
  }
}

/** Ajoute un texte venu d’une autre app (#962) à la suite du brouillon du canal, sans en rien perdre. */
export async function appendDraft(roomId: string, text: string) {
  const key = tlKey(roomId, null);
  restoreDraft(roomId, null);
  await draftPlaces.get(key)?.loaded;
  const before = (state.drafts[key] ?? "").trimEnd();
  setDraft(key, before ? `${before}\n${text}` : text);
}

/** Range le brouillon de cette zone : peu après la dernière frappe, ou tout de suite s’il est vide. */
function keepDraft(key: string) {
  if (!draftPlaces.has(key)) return;
  window.clearTimeout(draftTimers.get(key));
  if (!state.drafts[key]?.trim()) return writeDraft(key);
  draftTimers.set(key, window.setTimeout(() => writeDraft(key), DRAFT_DELAY));
}

function writeDraft(key: string) {
  window.clearTimeout(draftTimers.get(key));
  draftTimers.delete(key);
  const place = draftPlaces.get(key);
  if (!place) return;
  const { text, refs } = draftToKeep(key);
  const draft = text.trim() ? { text, html: draftHtml(text, refs) } : null;
  const value = JSON.stringify(draft);
  if (draftsKept.get(key) === value) return;
  draftsKept.set(key, value);
  const target = backend;
  const before = place.direct ? Promise.all([directWrites, draftWrites]) : draftWrites;
  const writing = before
    .then(() => place.save(target, draft))
    .catch(() => {
      // Pas rangé (session finie, salon quitté) : la prochaine frappe réessaiera.
      if (draftsKept.get(key) === value) draftsKept.delete(key);
    });
  if (place.direct) directWrites = writing;
  else draftWrites = writing;
}

/** Range tout de suite les brouillons en attente. */
const flushDrafts = () => [...draftTimers.keys()].forEach(writeDraft);

if (typeof document !== "undefined") {
  document.addEventListener("visibilitychange", () => document.visibilityState === "hidden" && flushDrafts());
  window.addEventListener("offline", onNetworkChange);
  window.addEventListener("online", onNetworkChange);
}

function resetDrafts() {
  draftTimers.forEach((timer) => window.clearTimeout(timer));
  draftTimers.clear();
  draftPlaces.clear();
  draftsKept.clear();
  untaken.clear();
  directRead = false;
  draftTurn++;
}

const setMentionRefs = (key: string, refs: MentionRef[]) =>
  setState((s) => ({ mentionRefs: { ...s.mentionRefs, [key]: refs } }));

/** Le compte ouvert, ou null. */
const account = () => (state.session.kind === "ready" ? state.session.userId : null);

/**
 * L’agent tape dans la zone de saisie de `key` quand son texte passe de `draft` à `next` : le
 * curseur reste où il était, au lieu de sauter à la fin. Seul le texte après `from` s’est décalé.
 * Le champ prend `next` tout de suite : React, qui l’affiche ensuite, n’y touche plus.
 */
function keepCaret(key: string, draft: string, next: string, from: number) {
  const el = document.activeElement as HTMLTextAreaElement | null;
  // Pas ce champ, ou un message en cours de modification à sa place, au téléphone.
  if (!el?.matches?.(`.composer[data-draft="${CSS.escape(key)}"] textarea`) || el.value !== draft) return;
  const moved = (at: number) => (at < from ? at : Math.max(from, next.length - (draft.length - at)));
  const [start, end] = [moved(el.selectionStart), moved(el.selectionEnd)];
  el.value = next;
  el.setSelectionRange(start, end);
}

/** Textes refusés déjà revenus en tête d’une zone de saisie. */
const givenBack = new Map<string, string>();

/** Remet `text` dans `draft` : après `kept`, les textes déjà revenus, et devant ce qui s’est tapé depuis. */
function putBack(kept: string, draft: string, text: string) {
  // Retouché, continué ou envoyé depuis, un texte revenu ne compte plus : il est à l’agent.
  const before = draft === kept || draft.startsWith(`${kept}\n\n`) ? kept : "";
  const head = before ? `${before}\n\n${text}` : text;
  const since = draft.slice(before.length).replace(/^\n+/, "");
  return { from: before.length, head, next: since.trim() ? `${head}\n\n${since}` : head };
}

/**
 * Un message refusé revient dans sa zone de saisie, avant ce qui s’y est tapé depuis : le refus
 * peut venir plusieurs secondes après (#1631). Rien si `author` n’est plus le compte ouvert.
 * Plusieurs refus de suite reviennent dans l’ordre des messages. Avec `maybeSent`, la zone de
 * saisie rappelle que ce texte est peut-être déjà parti (#1962).
 */
function giveBack(author: string | null, key: string, text: string, refs: MentionRef[], maybeSent = false) {
  if (account() !== author) return;
  const draft = state.drafts[key] ?? "";
  const { from, head, next } = putBack(givenBack.get(key) ?? "", draft, text);
  keepCaret(key, draft, next, from);
  setDraft(key, next);
  setMentionRefs(key, [...refs, ...(state.mentionRefs[key] ?? [])]);
  if (maybeSent) setState((s) => ({ maybeSent: { ...s.maybeSent, [key]: true } }));
  givenBack.set(key, head);
}

/** Messages envoyés que le moteur n’a pas encore pris (#1651), par zone de saisie, dans leur ordre. */
const untaken = new Map<string, { text: string; refs: MentionRef[] }[]>();

/**
 * Garde `text` dans le brouillon rangé, sans le montrer : à appeler avant de vider la zone de
 * saisie. Rend de quoi l’en retirer, une fois le message pris ou refusé.
 */
function holdText(key: string, text: string, refs: MentionRef[]) {
  const mine = { text, refs };
  untaken.set(key, [...(untaken.get(key) ?? []), mine]);
  return (taken: boolean) => {
    const waiting = untaken.get(key) ?? [];
    // La session a changé : ce brouillon n’est plus le nôtre.
    if (!waiting.includes(mine)) return;
    untaken.set(key, waiting.filter((other) => other !== mine));
    // Refusé, il reste rangé : il revient dans la zone de saisie, qui le range à son tour.
    if (taken) writeDraft(key);
  };
}

/** Le brouillon à ranger : ce que montrerait la zone de saisie si les messages en attente étaient refusés. */
function draftToKeep(key: string): { text: string; refs: MentionRef[] } {
  let text = state.drafts[key] ?? "";
  let refs = state.mentionRefs[key] ?? [];
  let head = givenBack.get(key) ?? "";
  for (const waiting of untaken.get(key) ?? []) {
    ({ head, next: text } = putBack(head, text, waiting.text));
    refs = [...waiting.refs, ...refs];
  }
  return { text, refs };
}

/** En deçà, l’attente d’un envoi ne se dit pas : le message est presque toujours déjà affiché. */
export const SENDING_SHOWN = 500;
/** Le lecteur d’écran ne le dit que plus tard : un aperçu un peu long ne le fait pas parler. */
export const SENDING_SPOKEN = 2000;

/**
 * Envois en cours par clé de timeline, affichés ou non, et si cette attente a été annoncée.
 * Remplacé au changement de compte.
 */
let underway = new Map<string, { count: number; spoken: boolean }>();

/** La phrase de l’attente : sous la zone de saisie, et une fois au lecteur d’écran. */
export const sendingText = (count: number) => (count > 1 ? `Envoi de ${count} messages…` : "Envoi en cours…");

/**
 * Suit un envoi jusqu’à ce que le moteur l’ait pris, ou refusé (#1631). Un message peut attendre
 * celui d’avant plusieurs secondes : il n’est alors ni dans la zone de saisie ni dans la
 * conversation, et la zone de saisie le dit.
 */
async function followed<T>(roomId: string, threadRoot: string | null, sent: Promise<T>): Promise<T> {
  const key = tlKey(roomId, threadRoot);
  const mine = underway;
  const show = (now: number) =>
    setState((s) => {
      const { [key]: _before, ...rest } = s.sending;
      return { sending: now > 0 ? { ...rest, [key]: now } : rest };
    });
  const wait = mine.get(key) ?? { count: 0, spoken: false };
  mine.set(key, wait);
  wait.count++;
  if (state.sending[key]) show(wait.count);
  const shown = window.setTimeout(() => {
    if (mine === underway && !state.sending[key]) show(wait.count);
  }, SENDING_SHOWN);
  const spoken = window.setTimeout(() => {
    if (mine !== underway || wait.spoken) return;
    wait.spoken = true;
    announce(sendingText(wait.count));
  }, SENDING_SPOKEN);
  try {
    return await sent;
  } finally {
    window.clearTimeout(shown);
    window.clearTimeout(spoken);
    if (--wait.count === 0) mine.delete(key);
    if (mine === underway && state.sending[key]) show(wait.count);
  }
}

/** Le texte à envoyer comme un message : tel quel, ou celui de « /shrug » ; null pour une autre commande. */
function writtenText(parsed: ReturnType<typeof parseCommand>): string | null {
  if (parsed.kind === "text") return parsed.text;
  if (parsed.kind !== "command" || parsed.command.name !== "shrug") return null;
  return parsed.arg ? `${parsed.arg} ${SHRUG}` : SHRUG;
}

/** À partir de ce nombre de membres, « @room » demande une confirmation (#1827). */
export const ROOM_NOTICE_MIN = 20;

/** « @room » dans ce texte, hors du code. */
const saysRoom = (text: string) => !!withMentions(text, []).mentions?.room;

/**
 * Ce texte préviendrait tout un grand canal : la fenêtre de confirmation s’ouvre, et rien ne part.
 * Sans le droit de le faire, le serveur ne prévient personne : rien à demander. Droit pas encore
 * lu : on demande, plutôt que de déranger deux cents personnes par erreur.
 */
function asksRoomNotice(roomId: string, threadRoot: string | null, text: string, body: string | null, at?: number): boolean {
  const count = channelById(state, roomId)?.memberCount ?? 0;
  if (count < ROOM_NOTICE_MIN || !saysRoom(text) || state.mentionable[roomId]?.canMentionRoom === false) return false;
  setState({ roomNotice: { roomId, threadRoot, body, count, at }, modal: "notify-room", modalRoom: roomId });
  return true;
}

/** « Envoyer » dans la confirmation de « @room » (#1827) : le message part, ou la modification s’enregistre. */
export function confirmRoomNotice() {
  const notice = state.roomNotice;
  setState({ roomNotice: null, modal: null, modalRoom: null });
  if (!notice) return;
  const { roomId, threadRoot, body, at, scheduled } = notice;
  if (scheduled) void sendNow(scheduled.key, scheduled.resend, true);
  else if (at) void scheduleMessage(at, true);
  else if (body === null) void saveEdit(tlKey(roomId, threadRoot), true);
  else void send(roomId, threadRoot, body, true);
}

/** Envoie le texte et les fichiers joints ; `confirmed` : « @room » a déjà été confirmé. */
export async function send(roomId: string, threadRoot: string | null, body: string, confirmed = false) {
  const author = account();
  // Ce qui se garde et revient en cas de refus : le texte tapé, avec son « / » ou son « // ».
  const typed = body.trim();
  let text = typed;
  const key = tlKey(roomId, threadRoot);
  const files = (state.composerFiles[key] ?? []).some((f) => f.state === "ready");
  if (!text && !files) return;
  // Commandes « / » (#742) : jamais envoyées comme texte par erreur.
  const parsed = parseCommand(text);
  if (parsed.kind === "unknown") return notify(unknownCommand(parsed.name));
  const written = writtenText(parsed);
  if (written !== null) text = written;
  // Avant de vider la zone de saisie : « Annuler » laisse le texte et les fichiers. « /me » compte
  // aussi, le seul autre texte qu’une commande envoie dans ce canal.
  const shown = written === null && parsed.kind === "command" ? (parsed.command.name === "me" ? parsed.arg : "") : text;
  if (!confirmed && asksRoomNotice(roomId, threadRoot, shown, body)) return;
  // Refusé, le texte revient avec son rappel (#1962).
  const maybeSent = !!state.maybeSent[key];
  if (written === null && parsed.kind === "command") {
    const refs = state.mentionRefs[key] ?? [];
    // Rendue telle quelle : l’espace après « /invite » laisse taper la suite.
    const release = holdText(key, body, refs);
    setDraft(key, "");
    setMentionRefs(key, []);
    // Une erreur imprévue vaut un refus : le texte gardé finit toujours par être retiré ou rendu.
    const failure = await runCommand(parsed.command.name, parsed.arg, roomId, threadRoot, refs).catch(errorText);
    release(failure === null);
    if (failure !== null) {
      giveBack(author, key, body, refs, maybeSent);
      if (failure) notify(failure);
    }
    return;
  }
  // Canal ouvert sur un ancien message (#614) : le message envoyé se verra au direct.
  if (!threadRoot && state.timelines[key]?.focus) void backToLive(roomId);
  const refs = state.mentionRefs[key] ?? [];
  // L’aperçu proposé part avec le message, si son lien y est encore (#16).
  const preview = state.composerPreviews[key];
  const previews = preview && text.includes(preview.url) ? [preview] : null;
  if (state.removedPreviews[key])
    setState((s) => {
      const { [key]: _gone, ...rest } = s.removedPreviews;
      return { removedPreviews: rest };
    });
  // Gardé dès maintenant : les fichiers joints, qui partent avant lui, peuvent prendre du temps.
  const release = text ? holdText(key, typed, refs) : null;
  setDraft(key, "");
  setMentionRefs(key, []);
  let reply: Replying | undefined;
  // Dès les fichiers : une erreur imprévue vaut un refus, et le texte gardé finit toujours par être rendu.
  try {
    // Les fichiers joints d’abord, chacun en événement à part, puis le texte (#146).
    if (files) await sendComposerFiles(key, roomId, threadRoot);
    if (!text) return;
    // Le compte a changé pendant l’envoi des fichiers : le texte n’est pas pour le suivant.
    if (account() !== author) return;
    const { markdown, mentions } = withMentions(text, refs);
    // Réponse citée (#603) : elle part avec le texte, pas avec les fichiers joints.
    reply = state.replying[key];
    if (reply) cancelReply(key);
    await followed(
      roomId,
      threadRoot,
      backend.sendMessage(roomId, threadRoot, markdown, mentions, previews, reply?.eventId ?? null),
    );
    release?.(true);
    // Réponse dans un fil : il fait désormais partie de « Mes fils ».
    if (threadRoot) refreshRoomThreadsSoon(roomId, 3000);
  } catch (e) {
    release?.(false);
    if (typed) giveBack(author, key, typed, refs, maybeSent);
    const quoted = reply;
    if (quoted && account() === author) setState((s) => ({ replying: { [key]: quoted, ...s.replying } }));
    notify(`Message non envoyé : ${errorText(e)}`);
  }
}

// ---------------------------------------------------------------- commandes « / » (#742)

/** La personne nommée au début de `arg` : une mention choisie dans la liste, ou un identifiant Matrix. */
function personArg(arg: string, refs: MentionRef[]): { person: Person; rest: string } | null {
  const person = (userId: string, name: string): Person => ({
    userId,
    name,
    avatar: null,
    email: null,
    external: !onOtherServer(state) && isExternalUser(userId),
  });
  // Le texte le plus long d’abord : « @Marie Dupont (Atlas) » n’est pas « @Marie Dupont » (#1981).
  const ref = [...refs]
    .sort((a, b) => b.label.length - a.label.length)
    .find((r) => r.userId !== undefined && arg.startsWith(r.label));
  if (ref?.userId !== undefined)
    return { person: person(ref.userId, ref.label.replace(/^@/, "")), rest: arg.slice(ref.label.length).trim() };
  const match = /^(@[^\s:]+:\S+)\s*([\s\S]*)$/.exec(arg);
  return match ? { person: person(match[1], personName(state, match[1])), rest: match[2].trim() } : null;
}

/** Rejoint ou ouvre un canal : par son lien, son adresse (#…:serveur), son identifiant, ou son nom dans l’équipe. */
async function joinCommand(arg: string): Promise<string | null> {
  const name = arg.replace(/^[#~]/, "");
  if (!name) return "Nommez le canal après /join, par exemple « /join annonces ».";
  const link = parsePermalink(arg);
  const id = link?.kind === "room" ? link.id : /^[#!][^\s:]+:\S+$/.test(arg) ? arg : null;
  if (link?.kind === "user") return "Ce lien mène à une personne : utilisez /msg.";
  const known = [...state.channels, ...state.replaced].find((c) =>
    id ? isPermalinkTo(c, { kind: "room", id }) : inTeam(c, state.teamId) && fold(c.name) === fold(name),
  );
  if (known && !known.invited) {
    await openChannel(known.id, true);
    return null;
  }
  if (id) return (await joinChannel(id, [])) ? null : "";
  let found: BrowseItem | undefined;
  try {
    found = (await browseTeam(state.teamId)).find((c) => fold(c.name) === fold(name));
  } catch (e) {
    return errorText(e);
  }
  if (!found) return `Aucun canal « ${name} » dans cette équipe.`;
  return (await joinChannel(found.id, [])) ? null : "";
}

/**
 * « /msg » : ouvre la conversation avec cette personne, et y envoie `rest`, et lui seul. Ce qui se
 * prépare dans cette conversation (brouillon, fichiers joints, citation) reste en place (#1654).
 */
async function messageCommand(person: Person, rest: string, refs: MentionRef[]): Promise<string | null> {
  const author = account();
  const parsed = parseCommand(rest);
  if (parsed.kind === "unknown") return unknownCommand(parsed.name);
  const text = writtenText(parsed);
  // Sa conversation se crée : on reste ici, où la commande revient.
  if (rest && startingWith.has(person.userId ?? "")) return stillStarting(person);
  const roomId = await messagePerson(person);
  // Rien à envoyer, ou le compte a changé pendant l’ouverture.
  if (!rest || account() !== author) return null;
  // Pas encore de conversation : le premier message la crée.
  if (!roomId) return text === null ? COMMANDS_NEED_CHANNEL : startConversation(person, text);
  // Dans cette conversation-là, même si l’agent en a déjà ouvert une autre.
  if (parsed.kind === "command" && text === null)
    return runCommand(parsed.command.name, parsed.arg, roomId, null, refs);
  if (!text) return null;
  if (state.timelines[tlKey(roomId, null)]?.focus) void backToLive(roomId);
  const { markdown, mentions } = withMentions(text, refs);
  try {
    await followed(roomId, null, backend.sendMessage(roomId, null, markdown, mentions, null, null));
    return null;
  } catch (e) {
    return `Message non envoyé : ${errorText(e)}`;
  }
}

/**
 * Exécute une commande de la zone de saisie. Rend le message à afficher si elle ne peut pas
 * se faire, le texte restant alors dans la zone ; une chaîne vide si l’erreur est déjà affichée.
 */
async function runCommand(
  name: string,
  arg: string,
  roomId: string,
  threadRoot: string | null,
  refs: MentionRef[],
): Promise<string | null> {
  const channel = channelById(state, roomId);
  switch (name) {
    case "me":
      if (!arg) return "Écrivez l’action après /me, par exemple « /me arrive dans 5 minutes ».";
      try {
        const { markdown, mentions } = withMentions(arg, refs);
        await followed(roomId, threadRoot, backend.sendEmote(roomId, threadRoot, markdown, mentions));
        return null;
      } catch (e) {
        return `Message non envoyé : ${errorText(e)}`;
      }
    case "msg": {
      const target = personArg(arg, refs);
      if (!target) return "Nommez la personne après /msg : tapez « @ » puis choisissez-la dans la liste.";
      return messageCommand(target.person, target.rest, refs);
    }
    case "join":
      // Choisi dans la liste de « # » (#1812) : ce canal-là, même dans une autre équipe.
      return joinCommand(refs.find((r) => r.label === arg)?.href ?? arg);
    case "leave":
      if (!channel || channel.invited) return "Ce canal ne peut pas être quitté d’ici.";
      openModal("leave-channel", roomId);
      return null;
    case "mute": {
      if (!channel) return "Ce canal n’a pas de notifications à couper.";
      const muted = channel.notify === "mute";
      const refusal = await setNotifyMode(roomId, muted ? null : "mute");
      return refusal === null ? null : "";
    }
    case "invite": {
      const target = personArg(arg, refs);
      if (!target) return "Nommez la personne après /invite : tapez « @ » puis choisissez-la dans la liste.";
      const refusal = await invitePerson(roomId, target.person);
      if (refusal) return refusal;
      notify(`Invitation envoyée à ${target.person.name}.`);
      return null;
    }
    case "header": {
      if (!channel) return "Ce canal n’a pas de description à changer.";
      const refusal = await saveRoomSettings(roomId, channel.name, arg);
      if (refusal) return refusal;
      notify(arg ? "Description du canal changée." : "Description du canal effacée.");
      return null;
    }
    case "visio":
      return startVisio(roomId, threadRoot);
    case "date": {
      if (threadRoot || !channel) return "/date va à un jour d’un canal : tapez-la dans le canal, pas dans un fil.";
      if (!arg) {
        openModal("go-to-date", roomId);
        return null;
      }
      const day = parseDay(arg, Date.now());
      if (day === null) return `Date incomprise : « ${arg} ». Écrivez par exemple « /date hier » ou « /date 14/12/2026 ».`;
      const failure = await goToDate(roomId, day);
      // La commande a été comprise : elle ne revient pas dans la zone de saisie.
      if (failure) notify(failure);
      return null;
    }
    case "dnd": {
      const quiet = !!state.doNotDisturb;
      await (quiet ? stopDoNotDisturb() : startDoNotDisturb(null));
      // Refusé : l’erreur est déjà affichée.
      if (!!state.doNotDisturb === quiet) return "";
      notify(state.doNotDisturb ? "« Ne pas déranger » activé." : "« Ne pas déranger » arrêté.");
      return null;
    }
    default:
      return unknownCommand(name);
  }
}

// ---------------------------------------------------------------- répondre en citant (#603)

/** Messages auxquels on peut répondre en citant : envoyés, et ni supprimés ni illisibles. */
const REPLYABLE = new Set(["text", "notice", "emote", "image", "file", "video", "audio"]);

export const canReply = (m: Message) => Boolean(m.eventId) && !m.sendState && REPLYABLE.has(m.kind);

/** Début du message cité, comme le moteur l’écrit dans le bloc de citation (#602). */
function replyExcerpt(m: Message): string {
  if (m.kind === "image") return "Image";
  if (m.kind === "video") return "Vidéo";
  if (m.kind === "audio") return "Message audio";
  if (m.kind === "file") return m.attachment?.name ?? m.body;
  return quotePreview(m.body).replace(/\s+/g, " ");
}

/** « Répondre en citant » : la zone de saisie du canal ou du fil répond à `m`, et prend le focus. */
export function startReply(roomId: string, threadRoot: string | null, m: Message) {
  if (!canReply(m)) return;
  const key = tlKey(roomId, threadRoot);
  const reply: Replying = { eventId: m.eventId!, senderName: m.senderName, excerpt: replyExcerpt(m) };
  setState((s) => ({ replying: { ...s.replying, [key]: reply } }));
  window.setTimeout(() =>
    document.querySelector<HTMLTextAreaElement>(`.composer[data-draft="${CSS.escape(key)}"] textarea`)?.focus(),
  );
}

/** Le bouton ✕ du bandeau « En réponse à », ou Échap dans la zone de saisie. */
export function cancelReply(key: string) {
  setState((s) => {
    if (!s.replying[key]) return {};
    const replying = { ...s.replying };
    delete replying[key];
    return { replying };
  });
}

// ---------------------------------------------------------------- fichiers joints (#146)

/** Fichier joint à une zone de saisie, en mémoire seulement. */
export interface ComposerFile {
  id: string;
  file: File;
  /** Aperçu d’une image (adresse blob:), rendu à la mémoire quand la carte part. */
  preview: string | null;
  width: number | null;
  height: number | null;
  /** Prêt, en cours d’envoi, ou refusé : trop volumineux, ou refusé à l’envoi. */
  state: "ready" | "sending" | "error";
  percent: number;
  error: string | null;
  /** Précision de l’erreur, en infobulle. */
  errorTitle: string | null;
}

/** Question posée avant d’envoyer des photos ou des vidéos que le moteur n’a pas pu nettoyer de leur position (#450). */
export interface UncleanedQuestion {
  /** Noms des fichiers, tels que leurs cartes les montrent. */
  names: string[];
}

let attachedCount = 0;
/** Réponse attendue à la question des fichiers non nettoyés : envoyer quand même, ou non. */
let uncleanedAnswer: ((send: boolean) => void) | null = null;

/** Lit une fois la limite du serveur ; sans elle, le moteur refusera ce qui la dépasse. */
export async function loadUploadLimit(): Promise<number | null> {
  if (state.uploadLimit === null) {
    try {
      setState({ uploadLimit: await backend.uploadLimit() });
    } catch {
      // Le moteur compare de toute façon chaque fichier à la limite.
    }
  }
  return state.uploadLimit;
}

/** La limite du serveur, relue si elle manque encore ; sans elle, le plafond de repli. */
async function uploadLimitOrFallback(): Promise<number> {
  return (await loadUploadLimit()) ?? FALLBACK_UPLOAD_LIMIT;
}

/** Fichier refusé avant d’être lu : sa taille dépasse la limite. */
const tooBig = (size: number, limit: number): Pick<ComposerFile, "state" | "error" | "errorTitle"> => ({
  state: "error",
  error: `Trop volumineux : ${formatMib(size)}`,
  errorTitle: `${formatMib(limit)} au plus par fichier`,
});

/** Un nom de fichier dans une annonce : tel que sa carte le montre, isolé s’il peut déranger l’ordre de la phrase (#379). */
function announcedName(file: File): string {
  const name = attachmentName(fileName(file));
  return needsIsolation(name) ? `\u2068${name}\u2069` : name;
}

/**
 * Annonce les fichiers refusés ou qui ne sont pas partis (RGAA 7.5, #452) : leur carte le
 * dit, mais seulement à qui la voit. Une seule annonce pour tous : la région `status` n’en
 * garde qu’une.
 */
function announceRefused(tooBigFiles: File[], limit: number, notSent: File[] = []) {
  const parts: string[] = [];
  if (tooBigFiles.length) {
    const each = tooBigFiles.length > 1 ? " par fichier" : "";
    parts.push(`${frenchList(tooBigFiles.map(announcedName))} : trop volumineux, ${formatMib(limit)} au plus${each}`);
  }
  if (notSent.length) {
    const verb = notSent.length > 1 ? "n’ont pas pu être envoyés" : "n’a pas pu être envoyé";
    parts.push(`${frenchList(notSent.map(announcedName))} ${verb}`);
  }
  if (parts.length) notify(parts.join(". "));
}

const setComposerFiles = (key: string, files: ComposerFile[]) =>
  setState({ composerFiles: { ...state.composerFiles, [key]: files } });

function updateComposerFile(id: string, change: Partial<ComposerFile>) {
  for (const [key, files] of Object.entries(state.composerFiles)) {
    if (files.some((f) => f.id === id)) setComposerFiles(key, files.map((f) => (f.id === id ? { ...f, ...change } : f)));
  }
}

/** Dimensions d’une image, ou null si la WebView ne sait pas la lire. */
async function imageSize(file: File): Promise<{ width: number; height: number } | null> {
  try {
    const bitmap = await createImageBitmap(file);
    const size = { width: bitmap.width, height: bitmap.height };
    bitmap.close();
    return size;
  } catch {
    return null;
  }
}

/** Joint des fichiers à une zone de saisie : trombone, glisser-déposer ou image collée. */
export async function attachFiles(key: string, files: File[]) {
  if (!files.length) return;
  const limit = await uploadLimitOrFallback();
  // Android : une photo prise passe en mémoire, et le téléphone n’en garde rien (#383).
  const picked = await takeCameraPhotos(files, limit);
  const added = await Promise.all(
    picked.map(async (file): Promise<ComposerFile> => {
      const refused = file.size > limit;
      const size = !refused && PREVIEWABLE.has(file.type) ? await imageSize(file) : null;
      return {
        id: `fichier-${++attachedCount}`,
        file,
        preview: size ? URL.createObjectURL(file) : null,
        width: size?.width ?? null,
        height: size?.height ?? null,
        percent: 0,
        ...(refused ? tooBig(file.size, limit) : { state: "ready" as const, error: null, errorTitle: null }),
      };
    }),
  );
  setComposerFiles(key, [...(state.composerFiles[key] ?? []), ...added]);
  announceRefused(picked.filter((file) => file.size > limit), limit);
}

export function removeComposerFile(key: string, id: string) {
  const files = state.composerFiles[key] ?? [];
  const gone = files.find((f) => f.id === id);
  if (gone?.preview) URL.revokeObjectURL(gone.preview);
  setComposerFiles(key, files.filter((f) => f.id !== id));
}

/** Déconnexion, changement de moteur : rien ne reste des fichiers joints. */
function forgetComposerFiles() {
  settleUncleaned(false);
  for (const files of Object.values(state.composerFiles)) {
    for (const f of files) if (f.preview) URL.revokeObjectURL(f.preview);
  }
}

/** Envoie les fichiers prêts, un par un. Un fichier envoyé quitte la zone de
 * saisie ; un fichier refusé y reste, en rouge, et ne part pas. Une photo ou
 * une vidéo que le moteur n’a pas pu nettoyer de sa position attend l’accord de
 * l’agent : une seule question pour toutes, après les autres fichiers. Sans
 * accord, elles restent jointes, et rien ne part (#450). */
async function sendComposerFiles(key: string, roomId: string, threadRoot: string | null) {
  const refused = noneRefused();
  const held: ComposerFile[] = [];
  for (const f of (state.composerFiles[key] ?? []).filter((f) => f.state === "ready")) {
    if ((await sendComposerFile(key, f, roomId, threadRoot, false, refused)) === "uncleaned") held.push(f);
  }
  announceRefused(refused.tooBig, refused.limit, refused.notSent);
  if (!held.length || !(await askUncleaned(held.map((f) => attachmentName(fileName(f.file)))))) return;
  // Après « Envoyer quand même », les refus de ce second envoi ont leur annonce (#452).
  const after = noneRefused();
  for (const f of held) {
    // Retiré de la zone de saisie pendant la question : il ne part pas.
    if (!(state.composerFiles[key] ?? []).some((c) => c.id === f.id && c.state === "ready")) continue;
    await sendComposerFile(key, f, roomId, threadRoot, true, after);
  }
  announceRefused(after.tooBig, after.limit, after.notSent);
}

/** Fichiers refusés pendant un envoi, pour une seule annonce (#452). */
interface Refused {
  tooBig: File[];
  notSent: File[];
  /** Limite du serveur, relue avant chaque fichier. */
  limit: number;
}

const noneRefused = (): Refused => ({ tooBig: [], notSent: [], limit: 0 });

/** Envoie un fichier joint. Retenu par le moteur (#450), il reste prêt dans la zone de saisie. */
async function sendComposerFile(
  key: string,
  f: ComposerFile,
  roomId: string,
  threadRoot: string | null,
  sendUncleaned: boolean,
  refused: Refused,
): Promise<SendOutcome | null> {
  // Contrôlé avant de lire le fichier en mémoire : la limite a pu arriver depuis.
  const limit = await uploadLimitOrFallback();
  refused.limit = limit;
  if (f.file.size > limit) {
    updateComposerFile(f.id, tooBig(f.file.size, limit));
    refused.tooBig.push(f.file);
    return null;
  }
  updateComposerFile(f.id, { state: "sending", percent: 0 });
  try {
    const file = {
      id: f.id,
      roomId,
      threadRoot,
      name: fileName(f.file),
      mimetype: f.file.type,
      width: f.width,
      height: f.height,
      sendUncleaned,
    };
    const outcome = await backend.sendFile(file, await f.file.arrayBuffer());
    if (outcome === "uncleaned") updateComposerFile(f.id, { state: "ready", percent: 0 });
    else removeComposerFile(key, f.id);
    return outcome;
  } catch (e) {
    updateComposerFile(f.id, { state: "error", error: "Refusé à l’envoi", errorTitle: errorText(e) });
    refused.notSent.push(f.file);
    return null;
  }
}

// ---------------------------------------------------------------- message vocal (#964)

/** Le micro, demandé juste avant l’enregistrement : le moteur n’accorde que cette demande-là. */
export const allowMicrophone = (): Promise<void> => backend.allowMicrophone();

/** L’enregistrement est fini : le moteur retire l’accord du micro, quoi qu’ait gardé la WebView. */
export const microphoneDone = (): Promise<void> => backend.microphoneDone().catch(() => {});

/** Extension du fichier d’un message vocal, selon ce que le navigateur a enregistré. */
function voiceExtension(mimetype: string): string {
  if (mimetype.includes("ogg")) return "ogg";
  if (mimetype.includes("webm")) return "webm";
  if (mimetype.includes("mp4") || mimetype.includes("aac")) return "m4a";
  return "audio";
}

/**
 * Envoie un message vocal enregistré dans la zone de saisie (#964), comme ceux de Tchap :
 * le moteur y ajoute la marque des vocaux, la durée (ms) et l’onde (de 0 à 1). Rend l’erreur.
 */
export async function sendVoice(
  roomId: string,
  threadRoot: string | null,
  audio: Blob,
  duration: number,
  waveform: number[],
): Promise<string | null> {
  const limit = await uploadLimitOrFallback();
  if (audio.size > limit) return `Message vocal trop long : ${formatMib(audio.size)} pour ${formatMib(limit)} au plus.`;
  const mimetype = audio.type.split(";")[0] || "audio/webm";
  const file = {
    id: `vocal-${Date.now()}`,
    roomId,
    threadRoot,
    name: `Message vocal.${voiceExtension(mimetype)}`,
    mimetype,
    width: null,
    height: null,
    sendUncleaned: false,
    voice: { duration: Math.round(duration), waveform },
  };
  // Canal ouvert sur un ancien message (#614) : le message envoyé se verra au direct.
  if (!threadRoot && state.timelines[tlKey(roomId, null)]?.focus) void backToLive(roomId);
  try {
    await backend.sendFile(file, await audio.arrayBuffer());
    return null;
  } catch (e) {
    return `Message vocal non envoyé : ${errorText(e)}`;
  }
}

/** Pose la question, une fois pour tous les fichiers retenus ; la réponse dit s’ils partent. */
function askUncleaned(names: string[]): Promise<boolean> {
  // Une question restée ouverte : sans réponse, ses fichiers ne partent pas.
  settleUncleaned(false);
  return new Promise((resolve) => {
    uncleanedAnswer = resolve;
    setState({ uncleaned: { names }, modal: "uncleaned-files", modalRoom: null });
  });
}

/** Réponse de l’agent : envoyer quand même les fichiers non nettoyés, ou non (#450). */
export function answerUncleaned(send: boolean) {
  if (state.modal === "uncleaned-files") setState({ modal: null, modalRoom: null });
  settleUncleaned(send);
}

/** Rend la réponse attendue, s’il y en a une, et oublie la question. */
function settleUncleaned(send: boolean) {
  const resolve = uncleanedAnswer;
  uncleanedAnswer = null;
  if (state.uncleaned) setState({ uncleaned: null });
  resolve?.(send);
}

// ---------------------------------------------------------------- mentions

/** Mention choisie dans la liste d’une zone de saisie ; `editing` : dans la modification en cours. */
export function addMention(key: string, ref: MentionRef, editing: boolean) {
  const add = (list: MentionRef[]) => [...list.filter((r) => r.label !== ref.label), ref];
  setState((s) => {
    const edit = s.editing[key];
    if (editing && edit) return { editing: { ...s.editing, [key]: { ...edit, mentions: add(edit.mentions) } } };
    return { mentionRefs: { ...s.mentionRefs, [key]: add(s.mentionRefs[key] ?? []) } };
  });
}

const mentionableLoading = new Set<string>();

/** Les membres lus pour les mentions sont à jour : aucun changement depuis, et moins de 5 minutes. */
export function mentionableFresh(s: State, roomId: string): boolean {
  const known = s.mentionable[roomId];
  return !!known && known.version === s.membersVersion && Date.now() - known.loadedAt < 5 * 60_000;
}

/**
 * Membres d’un canal pour la liste des mentions : à la première « @ », puis après un changement
 * de membres ou de rôle (`membersVersion`), et au plus toutes les 5 minutes. Un changement survenu
 * pendant une lecture attend la suivante : celle-ci range l’ancienne version.
 */
export async function loadMentionable(roomId: string) {
  if (mentionableFresh(state, roomId) || mentionableLoading.has(roomId)) return;
  mentionableLoading.add(roomId);
  try {
    const version = state.membersVersion;
    const members = await backend.members(roomId);
    const entry: Mentionable = {
      people: members.members,
      canMentionRoom: members.canMentionRoom,
      canInvite: members.canInvite,
      externalAllowed: members.externalAllowed,
      loadedAt: Date.now(),
      version,
    };
    setState((s) => ({ mentionable: { ...s.mentionable, [roomId]: entry } }));
  } catch {
    // Membres illisibles : la liste propose ceux qui ont écrit dans le canal.
  } finally {
    mentionableLoading.delete(roomId);
  }
}

// ---------------------------------------------------------------- modifier et supprimer

/** Ses messages texte déjà partis : les seuls qu’on peut modifier. */
export const canEdit = (m: Message) => m.own && !!m.eventId && !m.sendState && (m.kind === "text" || m.kind === "emote");

/** Le sien, ou celui d’un autre pour un modérateur. Droits pas encore lus : seulement le sien. */
export function canDelete(s: State, roomId: string, m: Message) {
  if (!m.eventId || m.sendState || m.kind === "redacted" || m.kind === "membership") return false;
  const rights = s.rights[roomId];
  return m.own ? (rights?.canRedactOwn ?? true) : !!rights?.canRedactOthers;
}

export async function loadRights(roomId: string) {
  try {
    const rights = await backend.roomRights(roomId);
    setState((s) => ({ rights: { ...s.rights, [roomId]: rights } }));
  } catch {
    // Droits illisibles : on garde la règle par défaut (seulement ses messages).
  }
}

/** Le message passe dans la zone de saisie de sa timeline, le brouillon attend à côté. */
export function startEdit(roomId: string, threadRoot: string | null, m: Message) {
  if (!canEdit(m) || !m.eventId) return;
  const key = tlKey(roomId, threadRoot);
  // Les personnes citées par un lien redeviennent « @Nom » : leur lien reste à l’enregistrement.
  // Un HTML sans `<mx-reply>` montre une citation tapée : elle reste dans ce qu’on modifie.
  const typed = m.html != null && !m.html.includes("<mx-reply>");
  const { text, refs } = editableMentions(typed ? m.body : stripReplyFallback(m.body), m.html);
  const editing: Editing = { roomId, threadRoot, eventId: m.eventId, original: text, text, mentions: refs };
  setState((s) => ({ editing: { ...s.editing, [key]: editing } }));
}

/** Flèche du haut dans une zone de saisie vide : son dernier message, comme dans Mattermost. */
export function editLast(roomId: string, threadRoot: string | null): boolean {
  const items = state.timelines[tlKey(roomId, threadRoot)]?.items ?? [];
  const last = [...items].reverse().find(canEdit);
  if (!last) return false;
  startEdit(roomId, threadRoot, last);
  return true;
}

export function setEditText(key: string, text: string) {
  setState((s) => (s.editing[key] ? { editing: { ...s.editing, [key]: { ...s.editing[key], text } } } : {}));
}

export function cancelEdit(key: string) {
  setState((s) => {
    if (!s.editing[key]) return {};
    const editing = { ...s.editing };
    delete editing[key];
    return { editing };
  });
}

/**
 * Un texte vide ne supprime pas le message : la suppression passe par sa confirmation. Un « @room »
 * ajouté demande la sienne (#1827), et la modification reste ouverte ; déjà là, il ne prévient pas
 * de nouveau.
 */
export async function saveEdit(key: string, confirmed = false) {
  const edit = state.editing[key];
  const text = edit?.text.trim();
  if (!edit || !text) return;
  if (!confirmed && !saysRoom(edit.original) && asksRoomNotice(edit.roomId, edit.threadRoot, text, null)) return;
  cancelEdit(key);
  if (text === edit.original.trim()) return;
  const { markdown, mentions } = withMentions(text, edit.mentions);
  try {
    await backend.editMessage(edit.roomId, edit.threadRoot, edit.eventId, markdown, mentions);
  } catch (e) {
    // Le texte revient dans la zone de saisie, pour réessayer.
    setState((s) => ({ editing: { ...s.editing, [key]: { ...edit, text } } }));
    notify(`Modification non enregistrée : ${errorText(e)}`);
  }
}

const FORWARDABLE = new Set(["text", "notice", "emote", "image", "file", "video", "audio"]);

/** Un message déjà parti, avec un contenu qu’on peut renvoyer (#616). */
export const canForward = (m: Message) => !!m.eventId && !m.sendState && FORWARDABLE.has(m.kind);

export function askForward(roomId: string, threadRoot: string | null, m: Message) {
  if (!m.eventId) return;
  const encrypted = channelById(state, roomId)?.encrypted ?? true;
  const forwarding: Forwarding = {
    roomId,
    threadRoot,
    eventId: m.eventId,
    sender: m.sender,
    senderName: m.senderName,
    senderAvatar: m.senderAvatar,
    ts: m.ts,
    body: stripReplyFallback(m.body) || m.attachment?.name || "",
    encryptedFile: !!m.attachment && encrypted,
  };
  setState({ forwarding, modal: "forward-message", modalRoom: roomId });
}

/** Transfère le message choisi vers `toRoomId` (#616) ; rend l’erreur à afficher, ou null. */
export async function forwardTo(toRoomId: string): Promise<string | null> {
  const target = state.forwarding;
  if (!target) return null;
  try {
    await backend.forwardMessage(target.roomId, target.threadRoot, target.eventId, toRoomId);
  } catch (e) {
    return errorText(e);
  }
  setState({ forwarding: null, modal: null, modalRoom: null });
  const to = channelById(state, toRoomId);
  notify(!to ? "Message transféré." : isDirect(to) ? `Message transféré à ${to.name}.` : `Message transféré dans ${channelTitle(to)}.`);
  return null;
}

/**
 * Ce qui se signale : les messages qu’on peut transférer, et aussi un message illisible ou
 * un sondage. Un message illisible abusif est justement un cas où le motif sert.
 */
const REPORTABLE = new Set<string>([...FORWARDABLE, "utd", "poll"]);

/** Un message d’un autre, déjà parti : il peut se signaler à la modération (#784). */
export const canReport = (m: Message) => !!m.eventId && !m.sendState && !m.own && REPORTABLE.has(m.kind);

export function askReport(roomId: string, m: Message) {
  if (!m.eventId) return;
  const reporting: Reporting = {
    roomId,
    eventId: m.eventId,
    sender: m.sender,
    senderName: m.senderName,
    senderAvatar: m.senderAvatar,
    ts: m.ts,
    body: stripReplyFallback(m.body) || m.attachment?.name || "",
    encrypted: channelById(state, roomId)?.encrypted ?? true,
  };
  setState({ reporting, modal: "report-message", modalRoom: roomId });
}

/** Un message modifié, déjà sur le serveur : ses versions peuvent se relire (#965). */
export const canSeeVersions = (m: Message) => m.edited && !!m.eventId && !m.sendState;

/** « (modifié) » : ouvre l’historique des modifications du message. */
export function askVersions(roomId: string, m: Message) {
  if (!m.eventId) return;
  setState({
    versionsOf: { roomId, eventId: m.eventId, senderName: m.senderName },
    modal: "message-versions",
    modalRoom: roomId,
  });
}

/** Les versions d’un message, de la plus récente à celle d’origine : lues sur le serveur à chaque ouverture. */
export const loadMessageVersions = (roomId: string, eventId: string): Promise<MessageVersion[]> =>
  backend.messageVersions(roomId, eventId);

/** Envoie le signalement à la modération de Tchap ; rend l’erreur à afficher, ou null. */
export async function confirmReport(reason: string): Promise<string | null> {
  const target = state.reporting;
  if (!target) return null;
  try {
    await backend.reportMessage(target.roomId, target.eventId, reason);
  } catch (e) {
    return errorText(e);
  }
  // La fenêtre « Signaler » de ce message, si elle est encore là : fermée entre-temps, une
  // autre fenêtre ouverte depuis reste ouverte.
  if (state.reporting === target) {
    setState(
      state.modal === "report-message" ? { reporting: null, modal: null, modalRoom: null } : { reporting: null },
    );
  }
  notify("Message signalé à la modération de Tchap.");
  return null;
}

export function askDelete(roomId: string, threadRoot: string | null, m: Message) {
  if (!m.eventId) return;
  const deleting: Deleting = {
    roomId,
    threadRoot,
    eventId: m.eventId,
    own: m.own,
    sender: m.sender,
    senderName: m.senderName,
    senderAvatar: m.senderAvatar,
    ts: m.ts,
    body: stripReplyFallback(m.body),
  };
  setState({ deleting, modal: "delete-message", modalRoom: roomId });
}

/** Supprime le message confirmé ; rend l’erreur à afficher, ou null. */
export async function confirmDelete(): Promise<string | null> {
  const target = state.deleting;
  if (!target) return null;
  try {
    await backend.redactMessage(target.roomId, target.threadRoot, target.eventId);
  } catch (e) {
    return errorText(e);
  }
  // Un message supprimé pendant qu’on le modifiait : la modification s’arrête.
  Object.entries(state.editing).forEach(([key, edit]) => edit.eventId === target.eventId && cancelEdit(key));
  setState({ deleting: null, modal: null, modalRoom: null });
  return null;
}

/** Renvoie un message refusé par le serveur (#1940) ; refusé de nouveau, le moteur le redit. Vrai si c’est fait. */
export const resendMessage = (roomId: string, threadRoot: string | null, id: string) =>
  onUnsent(backend.resendMessage(roomId, threadRoot, id), "Envoi en cours…");

/** Supprime un message refusé : il n’a jamais quitté l’appareil. Vrai si c’est fait. */
export const discardMessage = (roomId: string, threadRoot: string | null, id: string) =>
  onUnsent(backend.discardMessage(roomId, threadRoot, id), "Message supprimé.");

async function onUnsent(done: Promise<void>, said: string): Promise<boolean> {
  try {
    await done;
  } catch (e) {
    notify(errorText(e));
    return false;
  }
  announce(said);
  return true;
}

/** Chargements d'historique en cours : un second appel attend la fin du premier. */
const paginating = new Map<string, Promise<void>>();
// ---------------------------------------------------------------- aller au message (#614)

/**
 * Un canal qui se rouvre montre ses derniers messages gardés, puis ceux du moteur, qui les
 * remplacent (#1489). Avant d’y chercher un message, on attend cette réponse, 5 secondes au
 * plus : trouvé parmi les messages gardés, il disparaîtrait avec eux (#1501). Faux si l’on a
 * quitté le canal entre-temps.
 */
async function answered(roomId: string): Promise<boolean> {
  const key = tlKey(roomId, null);
  for (let tries = 0; tries < 100 && state.timelines[key]?.loading && state.timelines[key].items.length; tries++) {
    await new Promise((resolve) => window.setTimeout(resolve, 50));
  }
  return state.channelId === roomId;
}

/**
 * Ouvre le canal (ou le fil) sur un message : résultat de recherche, lien, citation d’une
 * réponse. Déjà chargé, il est montré tout de suite ; sinon, au bureau, le moteur ouvre le canal
 * centré sur lui, et « Aller aux messages récents » ramène au direct.
 */
export async function goToMessage(
  roomId: string,
  eventId: string,
  threadRoot: string | null = null,
  /** Le message est à l’écran (#2004) : pas appelé s’il reste introuvable. */
  onShown?: () => void,
) {
  // Au téléphone, « Enregistrés », « Rappels », « Épinglés » ou un fil ouvert sont des couches
  // par-dessus le canal : on les referme, sinon le message s’ouvre dessous, sans rien montrer
  // (#1538). Vers un fil, il prend leur place. Au bureau, le panneau reste ouvert.
  if (IS_MOBILE && !threadRoot && state.rhs && state.rhs.kind !== "search") closeRhs();
  // Le fil est déjà ouvert à droite (la citation d’une de ses réponses) : on y va sans changer le
  // canal affiché, qui peut être un autre (#1841).
  const rhs = state.rhs;
  const inPanel = !IS_MOBILE && rhs?.kind === "thread" && rhs.roomId === roomId && rhs.rootId === threadRoot;
  if (inPanel) return showMessage(eventId, true, onShown);
  if (threadRoot) await openThread(roomId, threadRoot);
  else if (state.channelId !== roomId || state.view !== "channel") await openChannel(roomId, true, true);
  if (!threadRoot && !(await answered(roomId))) return;
  const key = tlKey(roomId, threadRoot);
  const loaded = state.timelines[key]?.items.some((m) => m.eventId === eventId);
  // Le téléphone n’a pas encore de quoi revenir au direct : il garde le canal tel quel.
  if (!loaded && !threadRoot && !IS_MOBILE) {
    try {
      await backend.timelineFocus(roomId, eventId);
    } catch (e) {
      // Quitté entre-temps : l’échec ne regarde plus personne (#1611).
      if (state.channelId === roomId) notify(`Impossible d’aller à ce message : ${errorText(e)}`);
      return;
    }
  }
  // Quitté entre-temps : rien à chercher dans le nouveau canal (#1555).
  if (state.channelId !== roomId) return;
  showMessage(eventId, threadRoot !== null, onShown);
}

// --------------------------------------------------- le message visé par un lien (#1814)

/** Une carte montrée de nouveau après ce délai relit son message : il a pu être modifié ou supprimé. */
const LINKED_FRESH = 60_000;
/** Lectures en même temps : un canal peut avoir beaucoup de liens à l’écran. */
const LINKED_AT_ONCE = 4;
/** Quand chaque message a été demandé, par `linkedKey`. */
const linkedAsked = new Map<string, number>();
const linkedWaiting: (() => void)[] = [];
let linkedRunning = 0;

export const linkedKey = (roomId: string, eventId: string) => `${roomId}|${eventId}`;

/** Lit le message visé par un lien, pour sa carte. Un échec laisse le lien seul jusqu’à la prochaine fois. */
export async function loadLinked(roomId: string, eventId: string) {
  const key = linkedKey(roomId, eventId);
  const now = Date.now();
  if (now - (linkedAsked.get(key) ?? -Infinity) < LINKED_FRESH) return;
  linkedAsked.set(key, now);
  // Le changement de compte vide `linkedAsked` : ce qui répond après ne compte plus.
  const current = () => linkedAsked.get(key) === now;
  if (linkedRunning >= LINKED_AT_ONCE) await new Promise<void>((resume) => linkedWaiting.push(resume));
  if (!current()) return void linkedWaiting.shift()?.();
  linkedRunning++;
  // Sans réponse du serveur, ce que la carte montrait reste.
  const found = await backend.linkedMessage(roomId, eventId).catch(() => undefined);
  linkedRunning--;
  linkedWaiting.shift()?.();
  if (!current()) return;
  if (found === undefined) linkedAsked.delete(key);
  setState((s) => ({ linked: { ...s.linked, [key]: found === undefined ? (s.linked[key] ?? null) : found } }));
}

// ---------------------------------------------------------------- aller à une date (#968)

/**
 * Ouvre le canal sur le premier message d’un jour (minuit, en ms), ou du jour suivant qui en
 * a, comme « Aller au message » (#614). Le serveur donne le premier événement à partir de
 * cet instant ; ce peut être une réaction ou un changement d’état, qui ne s’affiche pas :
 * le premier message montré à partir de ce jour en tient lieu. Rend l’erreur à afficher.
 */
export async function goToDate(roomId: string, day: number): Promise<string | null> {
  const from = state.channelId;
  let eventId: string;
  try {
    eventId = await backend.eventAt(roomId, day);
  } catch (e) {
    if (state.channelId !== from) return null;
    return `Impossible d’aller à cette date : ${errorText(e)}`;
  }
  // Un autre canal choisi pendant la recherche : on y reste (#1555).
  if (state.channelId !== from) return null;
  if (state.channelId !== roomId || state.view !== "channel") await openChannel(roomId, true, true);
  if (!(await answered(roomId))) return null;
  const key = tlKey(roomId, null);
  const loaded = state.timelines[key]?.items.some((m) => m.eventId === eventId);
  // Le téléphone n’a pas de quoi revenir au direct : il cherche dans ce qui est chargé.
  if (!loaded && !IS_MOBILE) {
    try {
      await backend.timelineFocus(roomId, eventId);
    } catch (e) {
      if (state.channelId !== roomId) return null;
      return `Impossible d’aller à cette date : ${errorText(e)}`;
    }
  }
  // La timeline centrée arrive peu après : on l’attend jusqu’à 5 secondes.
  for (let tries = 0; tries < 100; tries++) {
    if (state.channelId !== roomId) return null;
    const first = state.timelines[key]?.items.find((m) => m.eventId && m.ts >= day);
    if (first?.eventId) {
      showMessage(first.eventId);
      return null;
    }
    await new Promise((resolve) => window.setTimeout(resolve, 50));
  }
  return "Aucun message affiché à partir de cette date.";
}

/** Un message très long replié (#789) se déplie quand on y mène : on y vient pour le lire. */
function unfold(message: HTMLElement) {
  message.querySelector<HTMLButtonElement>('.msg-more[aria-expanded="false"]')?.click();
}

/**
 * Met le message en vue, au centre, et le signale deux secondes : il peut mettre un moment à
 * venir. Celui qui a lancé un fil ouvert est deux fois à l’écran, dans le canal et en tête du
 * panneau : `inThread` dit lequel on veut. Sans cela, celui du panneau serait pris pour l’autre
 * tant que le canal se charge (#1673).
 */
function showMessage(eventId: string, inThread = false, onShown?: () => void) {
  let tries = 0;
  const look = () => {
    const wanted = `.msg[data-event-id="${CSS.escape(eventId)}"]`;
    const el = document.querySelector<HTMLElement>(inThread ? `.rhs ${wanted}` : `${wanted}:not(.rhs *)`);
    if (el) {
      unfold(el);
      el.scrollIntoView({ block: "center" });
      // Le focus va au message (RGAA 12.8) : la liste au clavier en fait le message choisi
      // (tabindex 0, `messagelist.ts`), et ↑/↓ repartent de lui.
      el.focus({ preventScroll: true });
      el.classList.add("found");
      window.setTimeout(() => el.classList.remove("found"), 2000);
      onShown?.();
    } else if (++tries < 100) window.setTimeout(look, 50);
  };
  window.setTimeout(look, 50);
}

/** « Aller aux messages récents » : le canal ouvert sur un message revient au direct (#614). */
export async function backToLive(roomId: string) {
  const key = tlKey(roomId, null);
  if (!state.timelines[key]?.focus) return;
  setTimeline(key, { focus: null, loading: true });
  try {
    await backend.timelineClose(roomId, null);
    forgetWriters(roomId);
    if (state.channelId !== roomId) return;
    await backend.timelineOpen(roomId, null);
  } catch (e) {
    setTimeline(key, { loading: false, error: errorText(e) });
  }
}

/** Canal ouvert sur un message : les messages suivants, vers le dernier (#614). */
export async function loadNewer(roomId: string) {
  const key = tlKey(roomId, null);
  const focus = state.timelines[key]?.focus;
  if (!focus || focus.atEnd) return;
  try {
    await backend.timelinePaginateForward(roomId);
  } catch (e) {
    notify(errorText(e));
  }
}

export function loadOlder(roomId: string, threadRoot: string | null): Promise<void> {
  const key = tlKey(roomId, threadRoot);
  const running = paginating.get(key);
  if (running) return running;
  const timeline = state.timelines[key];
  if (!timeline || timeline.atStart || timeline.loading) return Promise.resolve();
  const run = Promise.resolve()
    .then(() => backend.timelinePaginate(roomId, threadRoot))
    .then((atStart) => {
      if (atStart) setTimeline(key, { atStart: true });
    })
    .catch((e) => notify(errorText(e)))
    .finally(() => paginating.delete(key));
  paginating.set(key, run);
  return run;
}

const strip = (key: string) => key.replace(/️/g, "");

/** Vote à un sondage (#627) ; un nouveau choix remplace le précédent, comme dans Tchap. */
/** Crée un sondage (#637) ; rend l’erreur à afficher, ou null. */
export async function createPoll(roomId: string, poll: NewPoll): Promise<string | null> {
  try {
    await backend.pollCreate(roomId, poll);
  } catch (e) {
    return errorText(e);
  }
  setState({ modal: null, modalRoom: null });
  return null;
}

/** Clôt son sondage (#637) : plus de vote, résultats visibles de tous. */
export function endPoll(roomId: string, threadRoot: string | null, message: Message) {
  if (!message.eventId || !message.poll || message.poll.ended || !message.own) return;
  void backend.pollEnd(roomId, threadRoot, message.eventId).catch((e) => notify(errorText(e)));
}

export function votePoll(roomId: string, threadRoot: string | null, message: Message, answers: string[]) {
  if (!message.eventId || !message.poll || message.poll.ended) return;
  void backend.pollVote(roomId, threadRoot, message.eventId, answers).catch((e) => notify(errorText(e)));
}

/** Réagit, ou ôte sa réaction. `say` : le dire aux lecteurs d’écran, si rien sous le focus ne le dit (#1960). */
export function react(roomId: string, threadRoot: string | null, message: Message, key = "👍", say = false) {
  if (!message.eventId) return;
  // Réutilise la variante déjà présente (avec ou sans sélecteur de variante).
  const existing = message.reactions.find((r) => strip(r.key) === strip(key));
  const reaction = existing?.key ?? key;
  const said = `Réaction ${reaction} ${existing?.mine ? "retirée" : "ajoutée"}.`;
  void backend.toggleReaction(roomId, threadRoot, message.eventId, reaction).then(
    () => say && announce(said),
    (e) => notify(errorText(e)),
  );
}

export const savedKey = (m: Message) => m.eventId ?? m.id;

/**
 * Enregistre un message, ou le retire. Au bureau, le bouton garde le focus et change de nom :
 * seul le téléphone, dont la feuille se ferme, le dit en plus (#1960).
 */
export function toggleSaved(roomId: string, threadRoot: string | null, m: Message) {
  if (!savedReady()) return;
  const key = savedKey(m);
  if (state.saved.some((x) => x.key === key)) return removeSaved(key, IS_MOBILE);
  // Les autres appareils ne connaissent que les messages envoyés.
  if (!m.eventId) return notify("Message pas encore envoyé : enregistrez-le dans un instant.");
  const entry: SavedMessage = {
    key,
    roomId,
    threadRoot,
    sender: m.sender,
    senderName: m.senderName,
    senderAvatar: m.senderAvatar,
    body: m.body,
    ts: m.ts,
  };
  setState({ saved: [entry, ...state.saved] });
  writeSaved((target) => target.savedAdd(entry), IS_MOBILE ? "Message enregistré." : null);
}

export function removeSaved(key: string, say = true) {
  if (!savedReady()) return;
  setState({ saved: state.saved.filter((x) => x.key !== key) });
  writeSaved((target) => target.savedRemove(key), say ? "Message retiré des enregistrés." : null);
}

/** Le journal des mentions de l’appareil (#629), lu à l’ouverture de la session. */
function loadMentionLog() {
  const target = backend;
  Promise.resolve()
    .then(() => target.mentionsList())
    .then(
      (mentionLog) => {
        if (target === backend) setState({ mentionLog });
      },
      (e) => console.warn("mentions récentes indisponibles\u00a0:", errorText(e)),
    );
}

// ---------------------------------------------------------------- ne pas déranger (#645)

let doNotDisturbEnd: number | undefined;
const MINUTE_MS = 60_000;

/** « Ne pas déranger » en cours ; à son heure de fin, la marque s’efface d’elle-même. Rend ce qui est en cours. */
function showDoNotDisturb(quiet: DoNotDisturb | null) {
  window.clearTimeout(doNotDisturbEnd);
  setState({ doNotDisturb: quiet });
  refreshQuiet();
  if (quiet?.until != null) {
    // setTimeout ne va pas au-delà de 24 jours : on revérifie alors.
    const wait = Math.min(Math.max(0, quiet.until - Date.now()), 2 ** 31 - 1);
    doNotDisturbEnd = window.setTimeout(() => void loadDoNotDisturb(), wait);
  }
  return quiet;
}

/** Les heures choisies (#1813) ; null aussi quand les notifications sont coupées : rien ne reprendra. */
let notifyHours: NotifyHours | null = null;
let quietCheck: number | undefined;

/**
 * Ce que le menu du compte dit du silence en cours (#1813). Revu chaque minute tant qu’il dépend de
 * l’heure : une minuterie posée jusqu’à la reprise prendrait le retard d’une mise en veille.
 */
function refreshQuiet() {
  window.clearTimeout(quietCheck);
  const now = Date.now();
  const quiet = quietAt(state.doNotDisturb, notifyHours, now);
  if (quiet?.until !== state.quiet?.until || quiet?.scheduled !== state.quiet?.scheduled) setState({ quiet });
  if (notifyHours?.enabled || quiet?.until != null)
    quietCheck = window.setTimeout(refreshQuiet, Math.min(MINUTE_MS, Math.max(0, (quiet?.until ?? Infinity) - now)));
}

function loadNotifyHours() {
  const target = backend;
  return Promise.resolve()
    .then(() => target.notificationPrefs())
    .then((prefs) => {
      if (target !== backend) return;
      notifyHours = (prefs.enabled && prefs.hours) || null;
      refreshQuiet();
    })
    // Une réponse illisible compte aussi comme un échec : le menu n’annonce rien.
    .catch((e) => console.warn("heures des notifications indisponibles\u00a0:", errorText(e)));
}

function loadDoNotDisturb() {
  const target = backend;
  return Promise.resolve()
    .then(() => target.doNotDisturb())
    .then(
      (quiet) => {
        if (target === backend) showDoNotDisturb(quiet);
      },
      (e) => console.warn("«\u00a0Ne pas déranger\u00a0» indisponible\u00a0:", errorText(e)),
    );
}

/** « Ne pas déranger » jusqu’à `until` (ms), ou sans fin (null). Rend ce qui est en cours, ou null si refusé. */
export async function startDoNotDisturb(until: number | null): Promise<DoNotDisturb | null> {
  try {
    return showDoNotDisturb(await backend.setDoNotDisturb({ until }));
  } catch (e) {
    notify(errorText(e));
    return null;
  }
}

/** Arrête « Ne pas déranger » : les bannières et les sons reviennent. */
export async function stopDoNotDisturb() {
  try {
    showDoNotDisturb(await backend.setDoNotDisturb(null));
  } catch (e) {
    notify(errorText(e));
  }
}

/** Lit la liste de la session ouverte, une fois ; après un échec, nouvel essai au prochain changement d’état. */
function loadSaved() {
  if (savedLoad !== "idle") return;
  savedLoad = "loading";
  const turn = savedTurn;
  const target = backend;
  readSaved(target).then(
    (saved) => {
      if (turn !== savedTurn) return;
      savedLoad = "ready";
      setState({ saved });
      if (savedStale) reloadSaved(target, turn);
    },
    (e) => {
      if (turn !== savedTurn) return;
      savedLoad = "idle";
      console.warn("messages enregistrés indisponibles :", errorText(e));
    },
  );
}

/**
 * Liste de la session. Au premier lancement après #101, l’ancienne liste de la
 * WebView passe d’abord dans la base du compte, puis quitte le disque. Si la
 * reprise échoue, elle est retentée au lancement suivant ; une fin de session
 * l’efface de toute façon, sauf si la session reste rangée (`kept`).
 */
async function readSaved(target: Backend): Promise<SavedMessage[]> {
  // La démo ne touche pas à l’ancienne liste : elle appartient au compte.
  if (target.mode !== "tauri") return target.savedList();
  const legacy = load<unknown>(LEGACY_SAVED_KEY, null);
  if (Array.isArray(legacy) && legacy.length > 0) {
    try {
      const saved = await target.savedImport(legacy);
      forget(LEGACY_SAVED_KEY);
      return saved;
    } catch (e) {
      console.warn("reprise des messages enregistrés impossible :", errorText(e));
      return target.savedList();
    }
  }
  forget(LEGACY_SAVED_KEY);
  return target.savedList();
}

/** Fin de session ou changement de moteur : la liste lue n'est plus la bonne. */
function resetSaved() {
  savedTurn += 1;
  savedLoad = "idle";
  savedPending = 0;
  savedStale = false;
}

/**
 * Confie un ajout ou un retrait au moteur, l’un après l’autre. Il rend la liste du
 * compte : celle du dernier envoi remplace la copie affichée. Après un échec, ou
 * une liste venue d’un autre appareil pendant les envois, la liste est relue.
 * `said` : la phrase des lecteurs d’écran, une fois l’envoi réussi.
 */
function writeSaved(change: (target: Backend) => Promise<SavedMessage[]>, said: string | null) {
  const target = backend;
  const turn = savedTurn;
  savedPending += 1;
  savedWrites = savedWrites.then(async () => {
    if (turn !== savedTurn) return;
    try {
      const saved = await change(target);
      if (turn === savedTurn && savedPending === 1) setState({ saved });
      if (turn === savedTurn && said) announce(said);
    } catch (e) {
      notify(errorText(e));
      savedStale = true;
    } finally {
      if (turn === savedTurn) {
        savedPending -= 1;
        if (savedPending === 0 && savedStale) reloadSaved(target, turn);
      }
    }
  });
}

/** Relit la liste du moteur ; rien n’en change si un envoi est parti entre-temps. */
function reloadSaved(target: Backend, turn: number) {
  savedStale = false;
  target.savedList().then(
    (saved) => {
      if (turn === savedTurn && savedPending === 0) setState({ saved });
    },
    (e) => console.warn("messages enregistrés indisponibles :", errorText(e)),
  );
}

/** La liste a changé sur un autre appareil : elle remplace la copie affichée, sauf pendant une lecture ou un envoi. */
function onSavedMessages(saved: SavedMessage[]) {
  if (savedLoad === "idle") return;
  if (savedLoad === "loading" || savedPending > 0) savedStale = true;
  else setState({ saved });
}

/** Tant que la liste de la session n'est pas lue, rien ne change : l'écriture effacerait la liste rangée. */
function savedReady(): boolean {
  if (savedLoad === "ready") return true;
  loadSaved();
  notify("Messages enregistrés en cours de chargement : réessayez dans un instant.");
  return false;
}

export const browseTeam = (teamId: string): Promise<BrowseItem[]> => backend.browse(teamId);

export async function joinChannel(roomId: string, via: string[]): Promise<boolean> {
  try {
    await backend.join(roomId, via);
    pendingOpen = { id: roomId, exact: false };
    if (channelById(state, roomId)?.invited === false) {
      pendingOpen = null;
      void openChannel(roomId, true);
    }
    return true;
  } catch (e) {
    notify(errorText(e));
    return false;
  }
}

/** « Aller au nouveau canal » (#1139) : l’ouvre, ou le rejoint d’abord. L’ancien n’est pas quitté. */
export async function goToReplacement(c: Channel) {
  if (!c.replacedBy) return;
  if (channelById(state, c.replacedBy)) return openChannel(c.replacedBy, true);
  // Le moteur sait par quels serveurs passer : ceux de l’ancien canal.
  await joinChannel(c.replacedBy, []);
}

/** Équipe rejointe par une invitation : elle s’ouvre dès que la liste la porte (#1080). */
let pendingTeam: string | null = null;

function openJoinedTeam() {
  const team = pendingTeam && state.teams.find((t) => t.id === pendingTeam);
  if (!team) return;
  pendingTeam = null;
  selectTeam(team.id);
  announce(`Équipe ${team.name} rejointe.`);
}

/**
 * Répond à une invitation à une équipe (#1080). Rend l’erreur à afficher, ou null. L’invitation
 * quitte la liste tout de suite ; l’équipe acceptée arrive avec la synchronisation.
 */
export async function answerTeamInvite(id: string, accept: boolean): Promise<string | null> {
  try {
    if (accept) await backend.join(id, []);
    else await backend.leave(id);
  } catch (e) {
    return errorText(e);
  }
  setState({ teamInvites: state.teamInvites.filter((t) => t.id !== id) });
  if (accept) {
    pendingTeam = id;
    openJoinedTeam();
  }
  return null;
}

export async function declineInvite(roomId: string) {
  try {
    await backend.leave(roomId);
    announce("Invitation refusée.");
    // La liste a pu arriver avant la réponse, et un autre canal s’ouvrir : il reste ouvert.
    if (state.channelId === roomId) setState({ channelId: null });
  } catch (e) {
    notify(errorText(e));
  }
}

/**
 * Vous êtes le seul administrateur du canal (#604) : en partant, personne ne pourra
 * plus changer ses réglages. Faux en cas de doute : l’avertissement n’est qu’un conseil.
 */
export async function soleAdmin(roomId: string): Promise<boolean> {
  const me = state.session.kind === "ready" ? state.session.userId : null;
  try {
    const { myRole, members } = await backend.members(roomId);
    return myRole === "admin" && !members.some((m) => m.role === "admin" && !m.invited && m.userId !== me);
  } catch {
    return false;
  }
}

/**
 * Quitte un canal rejoint, après confirmation (#604) ; rend l’erreur à afficher, ou null.
 * Ouvert, il se ferme : le bureau passe au premier canal de l’équipe, le téléphone revient à la liste.
 */
export async function leaveChannel(roomId: string): Promise<string | null> {
  leaving.add(roomId);
  try {
    await backend.leave(roomId);
  } catch (e) {
    leaving.delete(roomId);
    return errorText(e);
  }
  setState({ modal: null, modalRoom: null });
  // Un de ses fils ouvert à côté d’un autre canal (#1841) : il part avec lui.
  if (state.rhs?.kind === "thread" && state.rhs.roomId === roomId) closeRhs();
  if (state.channelId === roomId) {
    closeChannel();
    const rest = state.channels.filter((c) => c.id !== roomId);
    const next = autoOpen ? firstChannel(rest, state.teamId) : undefined;
    if (next) void openChannel(next.id);
  }
  return null;
}

// ---------------------------------------------------------------- personnes ignorées (#783)

/** Relit la liste du compte ; en cas d’échec, celle déjà connue reste. */
export async function loadIgnoredUsers() {
  try {
    setState({ ignoredUsers: await backend.ignoredUsers(), ignoredKnown: true });
  } catch (e) {
    console.warn("personnes ignorées illisibles :", errorText(e));
  }
}

/** Ouvre la confirmation « Ignorer cette personne ». */
export const askIgnore = (person: { userId: string; name: string }) =>
  setState({ ignoring: { userId: person.userId, name: person.name }, modal: "ignore-person", modalRoom: null });

/** Ignore une personne, ou cesse de l’ignorer. Rend le message d’erreur, ou null. */
export async function setUserIgnored(userId: string, name: string, ignored: boolean): Promise<string | null> {
  try {
    setState({ ignoredUsers: await backend.setUserIgnored(userId, ignored), ignoredKnown: true });
  } catch (e) {
    return errorText(e);
  }
  notify(ignored ? `Vous ignorez maintenant ${name}.` : `Vous n’ignorez plus ${name}.`);
  return null;
}

export const canCreateChannels = () => typeof backend.createChannel === "function";

export const loadMembers = (roomId: string): Promise<Members> => backend.members(roomId);
export const searchPeople = (term: string): Promise<Person[]> => backend.searchPeople(term);

/** Change à la déconnexion et au changement de session : une lecture partie avant ne s’y range pas. */
let knownFor = {};
/** Équipes en cours de lecture. */
const knownLoading = new Set<string>();

/**
 * Les personnes connues, à l’ouverture d’une recherche (#1582) : lues sur l’appareil, sans requête
 * au serveur. Les membres des canaux de l’équipe ouverte sont gardés 5 minutes, sauf changement de
 * membres ; l’ancienne liste sert en attendant la nouvelle.
 */
export async function loadKnownPeople() {
  await Promise.all([loadKnownIgnored(), loadKnownTeam(state.teamId)]);
}

/** Les personnes ignorées, si aucune lecture ne les a encore données. */
async function loadKnownIgnored() {
  if (state.ignoredKnown) return;
  const session = knownFor;
  let ignored: string[] = [];
  try {
    ignored = await backend.knownIgnored();
  } catch (e) {
    // Sans cette liste, la recherche marche quand même.
    console.warn("personnes ignorées illisibles sur l’appareil :", errorText(e));
  }
  if (session === knownFor && !state.ignoredKnown) setState({ ignoredUsers: ignored, ignoredKnown: true });
}

async function loadKnownTeam(teamId: string) {
  const known = state.knownTeams[teamId];
  const version = state.membersVersion;
  const fresh = known && known.version === version && Date.now() - known.loadedAt < 5 * 60_000;
  if (fresh || knownLoading.has(teamId)) return;
  const session = knownFor;
  const rooms = state.channels.filter((c) => !isDirect(c) && !c.invited && inTeam(c, teamId)).map((c) => c.id);
  knownLoading.add(teamId);
  try {
    const found = await backend.knownPeople(rooms);
    if (session !== knownFor) return;
    const people = found.sort((a, b) => collator.compare(a.name, b.name));
    setState((s) => ({ knownTeams: { ...s.knownTeams, [teamId]: { people, loadedAt: Date.now(), version } } }));
  } catch (e) {
    // Restent les conversations privées et l’annuaire.
    console.warn("personnes connues illisibles :", errorText(e));
  } finally {
    if (session === knownFor) knownLoading.delete(teamId);
  }
}

/** Invite une personne. Renvoie le message d’erreur, ou null si l’invitation est partie. */
export async function invitePerson(roomId: string, person: Person): Promise<string | null> {
  try {
    await backend.invite(roomId, person);
    setState((s) => ({ membersVersion: s.membersVersion + 1 }));
    return null;
  } catch (e) {
    return errorText(e);
  }
}

/** Change le rôle d’un membre. Renvoie le message d’erreur, ou null. */
export async function setMemberRole(roomId: string, userId: string, role: MemberRole): Promise<string | null> {
  try {
    await backend.setRole(roomId, userId, role);
    setState((s) => ({ membersVersion: s.membersVersion + 1 }));
    return null;
  } catch (e) {
    return errorText(e);
  }
}

/** Retire un membre ou annule son invitation. Renvoie le message d’erreur, ou null. */
export async function removeMember(roomId: string, userId: string): Promise<string | null> {
  try {
    await backend.removeMember(roomId, userId);
    setState((s) => ({ membersVersion: s.membersVersion + 1 }));
    return null;
  } catch (e) {
    return errorText(e);
  }
}

export const loadRoomSettings = (roomId: string): Promise<RoomSettings> => backend.roomSettings(roomId);

export const loadNotificationPrefs = (): Promise<NotificationPrefs> => backend.notificationPrefs();
export async function saveNotificationPrefs(prefs: NotificationPrefs): Promise<void> {
  await backend.setNotificationPrefs(prefs);
  notifyHours = (prefs.enabled && prefs.hours) || null;
  refreshQuiet();
}

/** Linux (#993) : le moteur vient de montrer une bannière sans son ; la page joue son son. */
function onNotificationSound(cue: SoundCue) {
  // Le moteur joue le son d’Alpaga : il a pu oublier un son choisi disparu, que la page
  // garde encore en mémoire.
  if (cue.custom === null) forgetChosenSound();
  playCue(cue, () => backend.notificationSound()).catch((e) => {
    const reason = errorText(e);
    console.warn("son de la bannière non joué\u00a0:", reason);
    // Le journal du moteur le garde (#1293) : la console de la page n’y va pas.
    backend
      .notificationSoundFailed(reason)
      .catch((err) => console.warn("son non joué, absent du journal\u00a0:", errorText(err)));
  });
}

/** Arrête le son en cours : « Jouer un son » vient d’être décoché (#993). */
export const stopNotificationSound = stopSound;

/** Fait entendre le son réglé, depuis les réglages ; rejetée si la webview ne peut pas le lire. */
export async function previewNotificationSound(prefs: NotificationPrefs): Promise<void> {
  // Un clic : le son choisi est relu dans le moteur, qui dit s’il a disparu depuis.
  forgetChosenSound();
  const blob = await soundBlob(prefs.customSound?.type ?? null, () => backend.notificationSound());
  await playBlob(blob, prefs.volume);
}

/**
 * Retient un fichier de l’ordinateur comme son des bannières (#993), une fois vérifié :
 * un son, de 2 Mo au plus, que la webview sait lire. Rend les réglages à jour ; l’erreur
 * dit pourquoi il est refusé.
 */
export async function chooseNotificationSound(file: File): Promise<NotificationPrefs> {
  if (!file.type.startsWith("audio/")) throw new Error("Ce fichier n’est pas un son.");
  if (file.size === 0) throw new Error("Ce fichier est vide.");
  if (file.size > MAX_SOUND_BYTES) throw new Error("Ce fichier dépasse 2\u00a0Mo\u00a0: choisissez un son plus court.");
  await checkPlayable(file);
  const name = soundName(file.name);
  const prefs = await backend.setNotificationSound(await file.arrayBuffer(), { name, type: file.type });
  forgetChosenSound();
  announce(`Son des notifications\u00a0: ${prefs.customSound?.name ?? name}.`);
  return prefs;
}

/** Revient au son d’Alpaga pour les bannières (#993) ; rend les réglages à jour. */
export async function resetNotificationSound(): Promise<NotificationPrefs> {
  const prefs = await backend.resetNotificationSound();
  stopSound();
  forgetChosenSound();
  announce("Son des notifications\u00a0: le son d’Alpaga.");
  return prefs;
}

// « Ouvrir Alpaga à l’ouverture de session » (#778, #895) : un réglage de l’ordinateur, pas du
// compte. La démo lancée dans l’app lit et écrit donc la vraie case ; dans un navigateur, la
// démo la simule.
const realAutostart = () => isTauri() && backend.mode === "demo";
export const loadAutostart = (): Promise<boolean> =>
  realAutostart() ? autostartEnabled() : backend.autostartEnabled();
export const saveAutostart = (enabled: boolean): Promise<void> =>
  realAutostart() ? setAutostart(enabled) : backend.setAutostart(enabled);

/** Mots-clés de notification du compte (#785) : ceux de Tchap, sur tous les appareils. */
export const loadNotifyKeywords = (): Promise<string[]> => backend.notifyKeywords();

/** Ajoute un mot-clé ; rend la liste à jour. L’erreur dit pourquoi il est refusé. */
export async function addNotifyKeyword(keyword: string): Promise<string[]> {
  const list = await backend.addNotifyKeyword(keyword);
  announce(`Mot-clé « ${keyword.trim()} » ajouté.`);
  return list;
}

/** Retire un mot-clé ; rend la liste à jour. */
export async function removeNotifyKeyword(keyword: string): Promise<string[]> {
  const list = await backend.removeNotifyKeyword(keyword);
  announce(`Mot-clé « ${keyword} » retiré.`);
  return list;
}
export const sendTestNotification = (): Promise<void> => backend.testNotification();

export const loadAccount = (): Promise<Account> => backend.account();
export const saveRedList = (hidden: boolean): Promise<void> => backend.setRedList(hidden);

/** Nouvelle photo de profil ; le menu du compte la montre aussitôt. */
export async function changeAvatar(data: Uint8Array, mime: string): Promise<string> {
  const avatar = await backend.setAvatar(data, mime);
  showMyAvatar(avatar);
  return avatar;
}

export async function removeAvatar(): Promise<void> {
  await backend.removeAvatar();
  showMyAvatar(null);
}

function showMyAvatar(avatar: string | null) {
  setState((s) => (s.session.kind === "ready" ? { session: { ...s.session, avatar } } : {}));
}

/** Enregistre le nom et la description ; l’écran suit sans attendre la synchronisation. */
export async function saveRoomSettings(roomId: string, name: string, topic: string): Promise<string | null> {
  try {
    await backend.updateRoomSettings(roomId, name, topic);
    const [n, t] = [name.trim(), topic.trim()];
    setState((s) => ({
      teams: s.teams.map((x) => (x.id === roomId ? { ...x, name: n } : x)),
      channels: s.channels.map((c) => (c.id === roomId ? { ...c, name: n, topic: t } : c)),
    }));
    return null;
  } catch (e) {
    return errorText(e);
  }
}

/** Ouvre le canal aux externes (définitif). */
export async function openToExternals(roomId: string): Promise<boolean> {
  try {
    await backend.openToExternals(roomId);
    setState((s) => ({ membersVersion: s.membersVersion + 1 }));
    return true;
  } catch (e) {
    notify(errorText(e));
    return false;
  }
}

export async function createChannel(input: NewChannel): Promise<boolean> {
  if (!backend.createChannel) return false;
  try {
    const { id, filed, already } = await backend.createChannel(input);
    pendingOpen = { id, exact: false };
    // Pas rangé dans l’équipe, il existe quand même : la fenêtre se ferme aussi, car un second
    // essai en créerait un autre, public pour un forum (#1750).
    setState({ modal: null });
    const what = `${input.access === "forum" ? "Le forum" : "Le canal"} « ${input.name} »`;
    if (!filed) notify(`${what} a été créé, mais n’a pas pu être rangé dans l’équipe.`);
    else if (already) notify(`${what} avait bien été créé à votre essai précédent : Alpaga l’ouvre.`);
    return true;
  } catch (e) {
    notify(errorText(e));
    return false;
  }
}

const idsOf = (people: Person[]) => people.flatMap((p) => p.userId ?? []);

/** La conversation déjà ouverte avec exactement ces personnes (#1777), remplacée ou non ; null sinon. */
export async function groupWith(people: Person[]): Promise<Channel | null> {
  const id = await backend.groupRoom(idsOf(people)).catch(() => null);
  return (id && channelById(state, state.replaced.find((c) => c.id === id)?.replacedBy ?? id)) || null;
}

/**
 * Écrire à plusieurs (#1777) : Tchap refuse une conversation directe à plus de deux. Un canal hors
 * équipe, sur invitation et chiffré, avec ces personnes, rangé dans les messages directs du compte ;
 * s’il y en a déjà un avec exactement elles, il s’ouvre. Elles s’invitent après sa création : une
 * invitation refusée se dit, sans faire recommencer le reste. Rend faux si rien n’est créé.
 */
export async function createChannelWith(people: Person[], name: string): Promise<boolean> {
  if (!backend.createChannel) return false;
  const author = account();
  const existing = await groupWith(people);
  if (account() !== author) return true;
  if (existing) {
    await openChannel(existing.id, true);
    return true;
  }
  let id: string;
  try {
    const external = people.some((p) => p.external);
    ({ id } = await backend.createChannel({ teamId: null, name, topic: "", access: "invite", external }));
  } catch (e) {
    notify(errorText(e));
    return false;
  }
  if (account() !== author) return true;
  pendingOpen = { id, exact: false };
  // Il existe : un second essai en créerait un autre.
  setState({ modal: null });
  // Sans l’attendre : un serveur en peine le ferait durer, et personne ne serait invité.
  const filing = backend.markGroup(id, idsOf(people)).then(
    () => true,
    () => false,
  );
  const missing: string[] = [];
  let reason = "";
  for (const person of people) {
    const failure = await invitePerson(id, person);
    if (account() !== author) return true;
    if (failure === null) continue;
    missing.push(person.name);
    reason = failure;
  }
  if (missing.length)
    notify(
      `Le canal est créé, mais sans ${frenchList(missing)} : ${reason.replace(/\.$/, "")}. Réessayez depuis la liste des membres, par « Inviter ».`,
    );
  else if (!(await filing) && account() === author) notify(`Le canal est créé, mais n’a pas pu être rangé dans « Messages directs ».`);
  return true;
}

// ---------------------------------------------------------------- sections

/** Ordre des sections quand rien n’est enregistré : Canaux, puis Messages directs. */
export const DEFAULT_SECTION_ORDER = ["channels", "dms"];

export const sectionOrderOf = (s: State) => (s.sectionOrder.length ? s.sectionOrder : DEFAULT_SECTION_ORDER);

/** Équipe où une section a été créée (celle où elle reste visible même vide). */
export const sectionHome = (section: Section, teams: Team[]) =>
  section.spaceId && teams.some((t) => t.id === section.spaceId) ? section.spaceId : OTHER_TEAM;

/** Le canal une fois rangé : une seule place à la fois, comme dans Element. */
function placed(c: Channel, target: Placement): Channel {
  const free = { ...c, favourite: false, lowPriority: false, section: null };
  if (target === "fav") return { ...free, favourite: true };
  if (target === "low") return { ...free, lowPriority: true };
  if (target === "none") return free;
  return { ...free, section: target };
}

/**
 * Le canal une fois ses notifications réglées : coupé, il n’a plus ni non-lu ni
 * mention, et @room n’y est plus ignoré (ce réglage ne survit pas à une sourdine, #500).
 */
function notified(c: Channel, mode: NotifyMode | null): Channel {
  return mode === "mute"
    ? { ...c, notify: mode, unread: false, mentions: 0, ignoreRoomMention: false }
    : { ...c, notify: mode };
}

/**
 * Changements envoyés à Tchap : l’écran les montre aussitôt, et les garde
 * jusqu’à ce que la synchronisation les rapporte.
 */
const pendingPlaces = new Map<string, { target: Placement; token: object }>();
const pendingNotify = new Map<string, { mode: NotifyMode | null; token: object }>();
const pendingHidden = new Map<string, { hidden: boolean; token: object }>();
const pendingRoomMention = new Map<string, { ignored: boolean; token: object }>();
let pendingLayout: { sections: Section[]; sectionOrder: string[]; token: object } | null = null;
let pendingTeams: { order: string[]; token: object } | null = null;
const SETTLE_MS = 1500;

function withPending(update: RoomsUpdate): Partial<State> {
  const channels =
    pendingPlaces.size || pendingNotify.size || pendingRoomMention.size || pendingHidden.size
      ? update.channels.map((c) => {
          const place = pendingPlaces.get(c.id);
          const chosen = pendingNotify.get(c.id);
          const room = pendingRoomMention.get(c.id);
          const listed = pendingHidden.get(c.id);
          // Un message arrivé pendant l’enregistrement la garde dans la liste.
          const kept = listed ? { ...c, hidden: listed.hidden && canHide(c) } : c;
          const shown = place ? placed(kept, place.target) : kept;
          const told = room ? { ...shown, ignoreRoomMention: room.ignored } : shown;
          return chosen ? notified(told, chosen.mode) : told;
        })
      : update.channels;
  return {
    teams: pendingTeams ? teamsIn(pendingTeams.order, update.teams) : update.teams,
    teamInvites: update.teamInvites ?? [],
    replaced: update.replaced ?? [],
    channels,
    sections: pendingLayout?.sections ?? update.sections ?? [],
    sectionOrder: pendingLayout?.sectionOrder ?? update.sectionOrder ?? [],
  };
}

/** Après un refus : la liste revient à ce que le moteur sait. */
async function resyncRooms() {
  try {
    onRooms(await backend.roomsSnapshot());
  } catch {
    // La prochaine mise à jour remettra la liste d’aplomb.
  }
}

/** Range un canal dans les Favoris, la Basse priorité, une section, ou nulle part. */
export async function placeChannel(roomId: string, target: Placement) {
  const token = {};
  pendingPlaces.set(roomId, { target, token });
  setState((s) => ({ channels: s.channels.map((c) => (c.id === roomId ? placed(c, target) : c)) }));
  const release = () => {
    if (pendingPlaces.get(roomId)?.token === token) pendingPlaces.delete(roomId);
  };
  try {
    await backend.setChannelSection(roomId, target);
    window.setTimeout(release, SETTLE_MS);
  } catch (e) {
    release();
    notify(`Rangement impossible : ${errorText(e)}`);
    await resyncRooms();
  }
}

/**
 * « Masquer de la liste » (#1825) se propose-t-il ? Pour une conversation privée seulement, et ni
 * en favori ni non lue : ce que l’on a mis en avant, ou qui attend, ne se masque pas par erreur.
 */
export const canHide = (c: Channel) => isDirect(c) && !c.invited && !c.favourite && !c.unread && !c.mentions;

/**
 * Masque une conversation privée de la liste, ou l’y remet (#1825), sur tous les appareils. Le
 * moteur la fait revenir au message suivant. Masquée alors qu’elle est ouverte, elle laisse la
 * place à un autre canal, comme quand on la quitte.
 */
export async function setConversationHidden(roomId: string, hidden: boolean) {
  const token = {};
  pendingHidden.set(roomId, { hidden, token });
  setState((s) => ({ channels: s.channels.map((c) => (c.id === roomId ? { ...c, hidden } : c)) }));
  const release = () => {
    if (pendingHidden.get(roomId)?.token === token) pendingHidden.delete(roomId);
  };
  if (hidden && state.channelId === roomId) {
    closeChannel();
    const next = autoOpen ? firstChannel(state.channels, state.teamId) : undefined;
    if (next) void openChannel(next.id);
  }
  try {
    await backend.setConversationHidden(roomId, hidden);
    const name = channelById(state, roomId)?.name;
    if (hidden && name) announce(`${name} : conversation masquée de la liste. Elle y reviendra au prochain message.`);
    window.setTimeout(release, SETTLE_MS);
  } catch (e) {
    release();
    // Rouverte mais pas encore remise dans la liste : la conversation s’affiche, rien à dire.
    if (hidden) notify(`Conversation non masquée : ${errorText(e)}`);
    await resyncRooms();
  }
}

/**
 * Notifications d’un canal : tous les messages, mentions et mots-clés, aucune,
 * ou le réglage par défaut du compte (`null`). Le choix vaut aussi dans Tchap
 * web et sur le téléphone.
 *
 * Rend le refus de Tchap, ou `null` ; ou `ROOM_MENTION_LOST`, quand le niveau est
 * enregistré sans le réglage de @room. Depuis un menu, ce texte s’affiche dans le message
 * bref de l’app ; `quiet` : l’appelant le montre lui-même (fenêtre et feuille
 * « Notifications de … », #500).
 */
export async function setNotifyMode(roomId: string, mode: NotifyMode | null, quiet = false): Promise<string | null> {
  const token = {};
  pendingNotify.set(roomId, { mode, token });
  // La sourdine efface le réglage de @room, même encore en attente de la synchronisation.
  if (mode === "mute") pendingRoomMention.delete(roomId);
  const roomMention = pendingRoomMention.get(roomId);
  setState((s) => ({ channels: s.channels.map((c) => (c.id === roomId ? notified(c, mode) : c)) }));
  const release = () => {
    if (pendingNotify.get(roomId)?.token === token) pendingNotify.delete(roomId);
  };
  try {
    const kept = await backend.setNotifyMode(roomId, mode);
    window.setTimeout(release, SETTLE_MS);
    if (kept !== false) return null;
    // La case montre ce que le moteur sait, pas un choix d’avant encore en attente ; un
    // choix fait depuis, lui, reste affiché.
    if (roomMention && pendingRoomMention.get(roomId) === roomMention) pendingRoomMention.delete(roomId);
    if (!quiet) notify(ROOM_MENTION_LOST);
    await resyncRooms();
    return ROOM_MENTION_LOST;
  } catch (e) {
    release();
    const refusal = `Réglage des notifications impossible : ${errorText(e)}`;
    if (!quiet) notify(refusal);
    await resyncRooms();
    return refusal;
  }
}

/** Le niveau d’un canal est enregistré, mais « ignorer @room » n’a pas pu être remis (#1194). */
export const ROOM_MENTION_LOST =
  "Le niveau est enregistré, mais Tchap n’a pas gardé le réglage qui ignore @room. Vérifiez-le dans les notifications du canal.";

/**
 * Ce que disent la fenêtre et la feuille « Notifications de … » quand un réglage n’est pas
 * passé : le refus de Tchap, suivi de ce qu’il advient du choix.
 */
export const notifyRefusal = (refusal: string) =>
  refusal === ROOM_MENTION_LOST ? refusal : `${refusal.replace(/\.$/, "")}. Votre choix précédent est conservé.`;

/** Choix des notifications d’un canal, dans l’ordre des menus (bureau et mobile). */
export const NOTIFY_CHOICES: { mode: NotifyMode | null; label: string }[] = [
  { mode: null, label: "Par défaut" },
  { mode: "all", label: "Tous les messages" },
  { mode: "mentions", label: "Mentions et mots-clés" },
  { mode: "mute", label: "Aucune" },
];

/** Un niveau de notification, tel que le disent la fenêtre du bureau et la feuille du téléphone (#500). */
export interface NotifyLevel {
  mode: NotifyMode | null;
  /** Bureau : libellé du bouton radio. Les menus rapides gardent celui de `NOTIFY_CHOICES`. */
  title: string;
  /** Bureau : explication, sous le libellé. */
  desc: string;
  /** Téléphone : libellé de la rangée. */
  shortTitle: string;
  /** Téléphone : seconde ligne de la rangée, quand le libellé ne suffit pas. */
  shortDesc?: string;
  /** Fin de l’annonce d’un réglage enregistré : « Notifications de #général : tous les messages ». */
  spoken: string;
}

/**
 * Les quatre niveaux de la fenêtre et de la feuille « Notifications de … » (#500), dans
 * l’ordre de `NOTIFY_CHOICES`. La sourdine est le quatrième niveau, pas une case à part.
 * Dans une conversation privée, à deux ou à plusieurs, « Par défaut » vaut « Tous les
 * messages », et on parle de conversation plutôt que de canal.
 */
export function notifyLevels(c: Pick<Channel, "kind">): NotifyLevel[] {
  const direct = c.kind === "dm" || c.kind === "group";
  return [
    {
      mode: null,
      title: "Par défaut",
      desc: direct ? "Dans un message direct : tous les messages." : "Dans un canal : les mentions et vos mots-clés.",
      shortTitle: "Par défaut",
      shortDesc: direct ? "Tous les messages" : "Mentions et mots-clés",
      spoken: "par défaut",
    },
    {
      mode: "all",
      title: "Tous les messages",
      desc: "Une notification à chaque nouveau message.",
      shortTitle: "Tous les messages",
      spoken: "tous les messages",
    },
    {
      mode: "mentions",
      title: "Mentions et mots-clés",
      desc: "Seulement quand on vous mentionne ou qu’un de vos mots-clés apparaît. Les autres messages restent comptés comme non lus.",
      shortTitle: "Mentions et mots-clés",
      spoken: "mentions et mots-clés",
    },
    {
      mode: "mute",
      title: "Aucune : mettre en sourdine",
      desc: direct
        ? "Ni notification ni non-lu : la conversation passe en retrait dans la liste."
        : "Ni notification ni non-lu : le canal passe en retrait dans la liste. Une mention de votre nom garde sa pastille rouge.",
      shortTitle: "Aucune (sourdine)",
      shortDesc: "Ni notification ni non-lu",
      spoken: "aucune, en sourdine",
    },
  ];
}

/** Titre de la fenêtre et de la feuille : « Notifications de #général », « Notifications de Marie Lefèvre ». */
export const notifyTitle = (c: Channel) => `Notifications de ${channelTitle(c)}`;

/** Ce que le réglage d’un canal couvre : tout le compte. La feuille du téléphone le dit ainsi. */
export const NOTIFY_SCOPE = "Sur tous vos appareils et dans Tchap web";

/** Le même, en sous-titre de la fenêtre du bureau : « Pour ce canal, sur tous vos appareils et dans Tchap web ». */
export const notifyScope = (c: Pick<Channel, "kind">) =>
  `${c.kind === "dm" || c.kind === "group" ? "Pour cette conversation" : "Pour ce canal"}, sur tous vos appareils et dans Tchap web`;

/** Annonce d’un niveau enregistré, pour `announce` : « Notifications de #général : tous les messages ». */
export function notifySaved(c: Channel, mode: NotifyMode | null): string {
  const level = notifyLevels(c).find((x) => x.mode === mode);
  return `${notifyTitle(c)} : ${level?.spoken ?? ""}`;
}

/**
 * « Ignorer @room » dans un canal (#500) : libellés de la case du bureau et de
 * l’interrupteur du téléphone (`short…`). Pas pour un message direct ni une
 * conversation à plusieurs ; sans objet en sourdine.
 */
export const ROOM_MENTION = {
  title: "Ignorer les mentions de tout le canal (@room)",
  desc: "Un message adressé à tout le canal compte comme un message ordinaire. Les mentions de votre nom vous préviennent toujours.",
  muted: "Sans objet : le canal est en sourdine.",
  shortTitle: "Ignorer les mentions @room",
  shortDesc: "Les mentions de votre nom restent",
  shortMuted: "Sans objet : le canal est en sourdine",
};

/** Annonce d’un réglage de @room enregistré, pour `announce`. */
export function roomMentionSaved(c: Channel, ignored: boolean): string {
  return `${notifyTitle(c)} : mentions de tout le canal ${ignored ? "ignorées" : "rétablies"}`;
}

/**
 * Ignore @room dans un canal, ou non (#500). Le choix vaut aussi dans Tchap web
 * et sur le téléphone. Rend le refus de Tchap, que l’appelant montre, ou `null`.
 */
export async function setRoomMentionIgnored(roomId: string, ignored: boolean): Promise<string | null> {
  const token = {};
  pendingRoomMention.set(roomId, { ignored, token });
  setState((s) => ({
    channels: s.channels.map((c) => (c.id === roomId ? { ...c, ignoreRoomMention: ignored } : c)),
  }));
  const release = () => {
    if (pendingRoomMention.get(roomId)?.token === token) pendingRoomMention.delete(roomId);
  };
  try {
    await backend.setRoomMentionIgnored(roomId, ignored);
    window.setTimeout(release, SETTLE_MS);
    return null;
  } catch (e) {
    release();
    await resyncRooms();
    return `Réglage de @room impossible : ${errorText(e)}`;
  }
}

async function changeLayout(sections: Section[], sectionOrder: string[], save: () => Promise<unknown>) {
  const token = {};
  pendingLayout = { sections, sectionOrder, token };
  setState({ sections, sectionOrder });
  const release = () => {
    if (pendingLayout?.token === token) pendingLayout = null;
  };
  try {
    await save();
    window.setTimeout(release, SETTLE_MS);
    return null;
  } catch (e) {
    release();
    await resyncRooms();
    return errorText(e);
  }
}

/** Nom d’une section personnelle, pour dire ce qu’elle devient (#1922). */
const sectionName = (id: string) => state.sections.find((x) => x.id === id)?.name ?? "";

/**
 * Nouvelle section, notée dans l’équipe affichée ; `roomId` : canal à y
 * ranger aussitôt. Renvoie le message d’erreur, ou null.
 */
export async function createSection(name: string, roomId: string | null): Promise<string | null> {
  const teamId = state.teamId && state.teamId !== OTHER_TEAM ? state.teamId : null;
  try {
    await backend.createSection(name.trim(), teamId, roomId ? [roomId] : []);
    const filed = channelById(state, roomId);
    announce(`Section « ${name.trim()} » créée.${filed ? ` ${filed.name} y est rangé.` : ""}`);
    return null;
  } catch (e) {
    return errorText(e);
  }
}

export async function renameSection(id: string, name: string): Promise<string | null> {
  const n = name.trim();
  const before = sectionName(id);
  const sections = state.sections.map((x) => (x.id === id ? { ...x, name: n } : x));
  const failure = await changeLayout(sections, state.sectionOrder, () => backend.renameSection(id, n));
  if (!failure) announce(`Section « ${before} » renommée « ${n} ».`);
  return failure;
}

export async function deleteSection(id: string): Promise<string | null> {
  const name = sectionName(id);
  const sections = state.sections.filter((x) => x.id !== id);
  const order = state.sectionOrder.filter((x) => x !== id);
  const failure = await changeLayout(sections, order, () => backend.deleteSection(id));
  if (!failure) announce(`Section « ${name} » supprimée.`);
  return failure;
}

/** Monte ou descend une section d’un cran parmi celles affichées (`shown`, dans l’ordre). */
export async function moveSection(id: string, shown: string[], step: -1 | 1) {
  const neighbour = shown[shown.indexOf(id) + step];
  if (!shown.includes(id) || !neighbour) return;
  const name = sectionName(id);
  const order = sectionOrderOf(state).filter((x) => x !== id);
  const at = order.indexOf(neighbour);
  order.splice(step < 0 ? at : at + 1, 0, id);
  const failure = await changeLayout(state.sections, order, () => backend.setSectionOrder(order));
  if (failure) notify(`Déplacement impossible : ${failure}`);
  else announce(`Section « ${name} » ${step < 0 ? "montée" : "descendue"} d’un cran.`);
}

/**
 * Met une équipe avant une autre dans la colonne de gauche (#1816), ou à la fin (`before` nul).
 * Le choix est gardé dans le compte : il vaut sur tous ses appareils, et dans Tchap web.
 */
export async function placeTeam(id: string, before: string | null) {
  const ids = state.teams.map((t) => t.id);
  const order = ids.filter((x) => x !== id);
  const at = before === null ? order.length : order.indexOf(before);
  if (!ids.includes(id) || at < 0) return;
  order.splice(at, 0, id);
  if (order.every((x, i) => x === ids[i])) return;
  const token = {};
  pendingTeams = { order, token };
  setState((s) => ({ teams: teamsIn(order, s.teams) }));
  announce(`${state.teams[at].name}, équipe ${at + 1} sur ${order.length}`);
  const release = () => {
    if (pendingTeams?.token === token) pendingTeams = null;
  };
  try {
    await backend.setTeamOrder(order);
    window.setTimeout(release, SETTLE_MS);
  } catch (e) {
    // Un autre déplacement est parti depuis : c’est lui qui dira ce qu’il en est.
    if (pendingTeams?.token !== token) return;
    release();
    await resyncRooms();
    notify(`Déplacement impossible : ${errorText(e)}`);
  }
}

/** Monte ou descend une équipe d’un cran. */
export function moveTeam(id: string, step: -1 | 1) {
  const ids = state.teams.map((t) => t.id);
  const at = ids.indexOf(id);
  if (at < 0 || at + step < 0 || at + step >= ids.length) return;
  void placeTeam(id, ids[step < 0 ? at - 1 : at + 2] ?? null);
}

// ------------------------------------------------- conversations directes

/** Brouillon d’une conversation directe pas encore créée. */
export const directKey = (userId: string) => `direct:${userId}`;

/**
 * Écrire à une personne, comme dans Element : la conversation à deux qui
 * existe déjà s’ouvre ; sinon un brouillon, et la conversation ne sera créée
 * qu’au premier message. Rend la conversation ouverte, ou null pour ce brouillon.
 */
export async function messagePerson(person: Person): Promise<string | null> {
  const userId = person.userId;
  if (!userId) return null;
  let existing: string | null = null;
  try {
    existing = await backend.directRoom(userId);
  } catch {
    // Le premier message la retrouvera de toute façon.
  }
  if (existing && channelById(state, existing)) {
    // Remplacée par une nouvelle version : c’est elle qui s’ouvre.
    const roomId = state.replaced.find((c) => c.id === existing)?.replacedBy ?? existing;
    await openChannel(roomId, true);
    // Créée entre-temps, d’un autre appareil par exemple : le message commencé l’y suit (#1655).
    const started = state.drafts[directKey(userId)];
    if (started?.trim()) {
      await appendDraft(roomId, started);
      // Rangé dans le canal avant d’être effacé d’ici : Alpaga peut se fermer entre les deux.
      writeDraft(tlKey(roomId, null));
      setDraft(directKey(userId), "");
    }
    return roomId;
  }
  keepDirectDraft(person, userId);
  const rhs = state.rhs;
  // Le fil ouvert à droite reste, comme en changeant de canal (#1841).
  const staleThread = (IS_MOBILE || isNarrow()) && rhs?.kind === "thread" ? rhs : null;
  if (staleThread) void backend.timelineClose(staleThread.roomId, staleThread.rootId).catch(() => {});
  setState({
    view: "direct",
    directDraft: person,
    modal: null,
    modalRoom: null,
    // Les membres d’un canal ne concernent pas ce brouillon.
    rhs: staleThread || rhs?.kind === "members" ? null : rhs,
  });
  return null;
}

/** Adresses e-mail déjà demandées, pour la fiche d’une personne (#503). */
const emails = new Map<string, Promise<string | null>>();

/** Adresse e-mail d’une personne, demandée une fois par session ; un échec se redemande. */
export function personEmail(userId: string): Promise<string | null> {
  let found = emails.get(userId);
  if (!found) {
    found = backend.personEmail(userId);
    found.catch(() => emails.delete(userId));
    emails.set(userId, found);
  }
  return found;
}

/**
 * Canaux en commun avec une personne (#1815), sans les conversations privées : d’après
 * l’appareil, parmi tous les siens. Avec `unsure`, le serveur est interrogé, pour ceux-là seulement.
 */
export function sharedRooms(userId: string, unsure?: string[]): Promise<SharedRooms> {
  const all = () => state.channels.filter((c) => !isDirect(c) && !c.invited).map((c) => c.id);
  return backend.sharedRooms(userId, unsure ?? all(), !!unsure);
}

/** Avant la conversation, pas de commande (#742) ; « // » envoie le texte tel quel. */
const COMMANDS_NEED_CHANNEL =
  "Les commandes s’utilisent dans un canal. Pour envoyer ce texte tel quel, commencez-le par « // ».";

/** Premier message : crée la conversation (ou retrouve celle qui existe), puis l’ouvre. */
export async function sendFirstMessage(body: string) {
  const person = state.directDraft;
  const parsed = parseCommand(body);
  if (parsed.kind !== "text") {
    notify(parsed.kind === "unknown" ? unknownCommand(parsed.name) : COMMANDS_NEED_CHANNEL);
    return;
  }
  const text = parsed.text;
  if (!person?.userId || !text || state.directSending) return;
  const key = directKey(person.userId);
  const author = account();
  // Gardé jusqu’à ce que la conversation existe : Alpaga peut se fermer avant (#1655).
  const release = holdText(key, body, []);
  setDraft(key, "");
  const failure = await startConversation(person, text);
  release(failure === null);
  if (failure === null) return;
  giveBack(author, key, body, []);
  notify(failure);
}

/**
 * Personnes dont la conversation se crée. `directSending` ne suffit pas : ouvrir un canal le remet
 * à faux, et un second message partirait créer une autre conversation (#1654). Remplacé au
 * changement de compte.
 */
let startingWith = new Set<string>();

const stillStarting = (person: Person) =>
  `La conversation avec ${person.name} s’ouvre : renvoyez le message dans un instant.`;

/** Crée la conversation avec son premier message, puis l’ouvre. Rend l’erreur à afficher, ou null. */
async function startConversation(person: Person, text: string): Promise<string | null> {
  const { userId } = person;
  if (!userId || !text) return null;
  const starting = startingWith;
  if (starting.has(userId)) return stillStarting(person);
  starting.add(userId);
  // Jusqu’à l’ouverture de la conversation : un second message en créerait une autre.
  setState({ directSending: true });
  let roomId: string;
  try {
    roomId = await backend.startDirect(userId, text);
  } catch (e) {
    setState({ directSending: false });
    return `Message non envoyé : ${errorText(e)}`;
  } finally {
    starting.delete(userId);
  }
  if (channelById(state, roomId)?.invited === false) {
    void openChannel(roomId, true);
    return null;
  }
  pendingOpen = { id: roomId, exact: false };
  window.setTimeout(() => {
    if (state.view !== "direct" || state.directDraft !== person || !state.directSending) return;
    setState({ directSending: false });
    notify("Message envoyé : la conversation apparaîtra dans Messages directs.");
  }, 20000);
  return null;
}

// ------------------------------------------------------------------ mobile

/** Mobile : aucun canal n’est ouvert d’office (à appeler avant boot()). */
export function setAutoOpen(value: boolean) {
  autoOpen = value;
}

/** Mobile : retour à la liste des canaux. Bureau : le canal ouvert vient d’être quitté. */
export function closeChannel() {
  const s = state;
  const thread = s.rhs?.kind === "thread" && (IS_MOBILE || s.rhs.roomId === s.channelId);
  if (thread || (s.rhs?.kind === "members" && s.rhs.scope === "channel")) closeRhs();
  const left = s.channelId;
  if (left) {
    void closeInEngine(left).catch(() => {});
    // En sortir comme en changeant de canal (#1535) : la garde du « non lu » tombe, et la marque
    // « non lu à partir d’ici » relue pendant cette visite aussi. La liste garde le canal non lu
    // jusqu’au retour, qui le lit.
    if (heldUnread === left) heldUnread = null;
    if (unreadFromSeen.has(left)) forgetUnreadFrom(left);
  }
  setState({ channelId: null });
}

// ------------------------------------------- épinglés : visio et signets

/**
 * Épingle un lien dans le canal (visio du canal, signet) : il y est envoyé
 * puis épinglé, et Tchap le montre aussi. `replace` : message épinglé qui
 * laisse sa place. Rend l’erreur, ou null.
 */
export async function pinLink(
  roomId: string,
  url: string,
  title: string | null,
  replace: string | null = null,
): Promise<string | null> {
  try {
    await backend.pinLink(roomId, url, title, replace);
    return null;
  } catch (e) {
    return errorText(e);
  }
}

/** Épingle un message du canal ou le retire des épinglés (il reste dans le canal). */
export async function setPinned(roomId: string, eventId: string, pinned: boolean) {
  try {
    await backend.setPinned(roomId, eventId, pinned);
    if (!pinned) notify("Retiré des épinglés. Le message reste dans le canal.");
  } catch (e) {
    notify(errorText(e));
  }
}

/**
 * Visio en un clic (#840), comme la commande /visio de Tchap web : tire une nouvelle salle
 * Visio et pose son lien dans la conversation, ou dans le fil. Le lien vaut clé d’accès à la
 * salle : il ne part que là, dans un message qui dit ce qu’il ouvre. Rend l’erreur, ou null.
 */
export async function startVisio(roomId: string, threadRoot: string | null = null): Promise<string | null> {
  const pose = await postVisioLink(roomId, threadRoot);
  return "error" in pose ? pose.error : null;
}

/**
 * « Lancer une réunion Visio » au téléphone (#961) : la salle et le lien de `startVisio`, rendus
 * pour être ouverts dans le navigateur. Rend l’erreur sinon.
 */
export async function launchVisio(roomId: string): Promise<{ url: string } | { error: string }> {
  return postVisioLink(roomId, null);
}

async function postVisioLink(roomId: string, threadRoot: string | null): Promise<{ url: string } | { error: string }> {
  const url = newVisioUrl();
  try {
    const text = `Réunion Visio : rejoignez la salle ${url}`;
    await followed(roomId, threadRoot, backend.sendMessage(roomId, threadRoot, text));
    return { url };
  } catch (e) {
    return { error: `Lien de la réunion Visio non envoyé : ${errorText(e)}` };
  }
}

/** Partage un lien sans l’épingler (pour qui n’a pas le droit d’épingler). Rend l’erreur, ou null. */
export async function shareLink(roomId: string, url: string, title: string | null): Promise<string | null> {
  const label = title?.trim().replace(/[[\]\\]/g, "\\$&");
  try {
    await backend.sendMessage(roomId, null, label ? `[${label}](<${url}>)` : url);
    return null;
  } catch (e) {
    return errorText(e);
  }
}

/** Les serveurs du lien d’un canal, pour un identifiant qui n’en porte pas (#850). */
export const linkServers = (roomId: string) =>
  roomServers(
    channelById(state, roomId),
    state.session.kind === "ready" ? state.session.userId : null,
  );

/**
 * Lien d’un canal cité avec « # » (#1812). La démo n’a pas de vrais identifiants : son adresse les
 * remplace, et la pastille s’ouvre.
 */
export const channelLink = (c: Channel) =>
  roomPermalink(c.id.startsWith("!") ? c.id : (c.aliases[0] ?? c.id), linkServers(c.id));

/** Copie le lien de partage d’un canal : il ouvre le canal dans Tchap, ou dans Alpaga. */
export async function copyChannelLink(roomId: string) {
  try {
    await copyText(roomPermalink(roomId, linkServers(roomId)));
    notify("Lien du canal copié : collé dans un document, il ouvre le canal dans Tchap.");
  } catch (e) {
    notify(errorText(e));
  }
}

export async function copyMessageText(m: Message) {
  try {
    await copyText(stripReplyFallback(m.body));
    notify("Texte copié.");
  } catch (e) {
    notify(errorText(e));
  }
}

export async function copyMessageLink(roomId: string, eventId: string) {
  try {
    await copyText(messagePermalink(roomId, eventId, linkServers(roomId)));
    notify("Lien du message copié : collé dans un document, il ouvre le message dans Tchap.");
  } catch (e) {
    notify(errorText(e));
  }
}

/** Nom des auteurs des messages chargés, calculé une fois par état des fils. */
const senderNames = new WeakMap<Record<string, TimelineState>, Map<string, string>>();

/**
 * Nom d’une personne citée par un lien : celui qu’elle porte dans les messages
 * chargés (son nom de membre, comme dans Element), sinon celui tiré de son
 * identifiant. Jamais le texte du lien : n’importe qui pourrait y écrire
 * « Directeur général » en pointant sur son propre compte. Ni le nom d’une
 * conversation à deux, que celui qui l’a créée peut choisir.
 */
export function personName(s: State, userId: string): string {
  let names = senderNames.get(s.timelines);
  if (!names) {
    names = new Map();
    for (const timeline of Object.values(s.timelines)) {
      for (const m of timeline.items) names.set(m.sender, m.senderName);
    }
    senderNames.set(s.timelines, names);
  }
  return names.get(userId) || nameFromId(userId);
}

/**
 * Lien vers un message : le canal s’ouvre tout de suite, puis le fil si le message en est une
 * réponse, ce que le lien ne dit pas (#1646). Sans réponse du serveur, le canal suffit.
 */
async function goToLinkedMessage(roomId: string, eventId: string) {
  if (state.channelId !== roomId || state.view !== "channel") await openChannel(roomId, true, true);
  const inChannel = state.timelines[tlKey(roomId, null)]?.items.some((m) => m.eventId === eventId);
  const threadRoot = inChannel ? null : await backend.threadOf(roomId, eventId).catch(() => null);
  // Un autre canal choisi pendant la recherche : on y reste (#1555).
  if (state.channelId === roomId && state.view === "channel") await goToMessage(roomId, eventId, threadRoot);
}

/**
 * Lien vers une conversation ou une personne Tchap, cliqué dans un message :
 * il s’ouvre dans Alpaga quand c’est possible, sinon dans Tchap (navigateur).
 */
export function openPermalink(target: Permalink, href: string) {
  if (target.kind === "user") {
    const me = state.session.kind === "ready" ? state.session.userId : null;
    if (target.id === me) return;
    void messagePerson({
      userId: target.id,
      name: personName(state, target.id),
      avatar: null,
      email: null,
      external: !onOtherServer(state) && isExternalUser(target.id),
    });
    return;
  }
  const known = [...state.channels, ...state.replaced].find((c) => isPermalinkTo(c, target));
  if (known) {
    // Lien vers un message : le canal s'ouvre sur lui (#614).
    if (target.eventId) void goToLinkedMessage(known.id, target.eventId);
    else void openChannel(known.id, true);
    return;
  }
  // Un lien matrix.to vers un salon Tchap s’ouvre dans Tchap web, pas sur matrix.to.
  notify("Vous n’êtes pas membre de ce canal : il s’ouvre dans Tchap, dans votre navigateur.");
  openExternal(/^https:\/\/matrix\.to\//i.test(href) ? roomPermalink(target.id, permalinkServers(href)) : href);
}
