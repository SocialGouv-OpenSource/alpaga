// Types partagés avec le moteur Rust (src-tauri/src/model.rs).

/**
 * Index local de tout l’historique, salons chiffrés compris (#25) : absent (la recherche
 * ne voit que les messages chargés sur l’appareil), en cours (`progress` : 0 à 100) ou à jour.
 */
/**
 * Index de l’appareil (#672) : aucun hors du bureau, la remontée de l’historique en cours
 * (sans avancement connu, sauf `progress`), puis à jour.
 */
/** `unavailable` : l’index ne peut pas être gardé sur le disque, comme sous Windows pour l’instant (#736). */
export type SearchIndex =
  | { kind: "none" }
  | { kind: "building"; progress?: number }
  /** Déjà indexé une fois en entier : seuls s’ajoutent les messages reçus app fermée (#1078). */
  | { kind: "updating" }
  | { kind: "ready" }
  | { kind: "unavailable" };

export type SessionState =
  | { kind: "loading" }
  /**
   * `kept` : une session reste rangée dans le trousseau, illisible pour l’instant
   * (accès refusé) ; elle reprendra au lancement suivant. Rien de ce que
   * l’interface garde pour elle n’est effacé. `notice` : une information, pas
   * une erreur, comme l’absence de trousseau (#589).
   */
  | { kind: "loggedOut"; error?: string | null; kept?: boolean; notice?: string | null }
  /** `url` : la page de connexion, dès qu’elle est connue, à copier si le navigateur ne s’ouvre pas (#501). */
  | { kind: "loggingIn"; homeserver: string; url?: string | null }
  | { kind: "syncing"; userId: string }
  /**
   * Écran de secours : Alpaga s’est fermé plusieurs fois de suite à l’ouverture. Il attend le choix
   * de la personne, sans ouvrir la session. Aucun autre champ : l’écran ne dépend de rien du compte.
   */
  | { kind: "rescue" }
  /** `otherServer` : comme pour `ready`, l’écran ne parle pas de Tchap (#1726). */
  | { kind: "needsRecovery"; userId: string; error?: string | null; otherServer?: boolean }
  /**
   * `keysMissing` : le compte a une sauvegarde des clés que cet appareil ne sait pas ouvrir (#551) ;
   * même vérifié, il ne déchiffre pas l’ancien historique sans la clé de récupération.
   */
  | {
      kind: "ready";
      userId: string;
      displayName: string;
      avatar: string | null;
      verified: boolean;
      keysMissing?: boolean;
      /** Un serveur Matrix hors Tchap (#1179) : ce qui est propre à Tchap se cache. */
      otherServer?: boolean;
    };

export interface Team {
  id: string;
  name: string;
  /** Adresse `mxc://` de l’avatar de l’espace. */
  avatar: string | null;
  memberCount: number;
  /** L’utilisateur peut y ranger un nouveau canal (sur Tchap : les administrateurs de l’espace). */
  canAddChannels: boolean;
}

/** `team` : ouvert aux membres de l'espace ; `invite` : sur invitation ; `forum` : public. */
export type ChannelKind = "team" | "invite" | "forum" | "dm" | "group";

/** Notifications d’un canal : tous les messages, mentions et mots-clés, ou aucune. */
export type NotifyMode = "all" | "mentions" | "mute";

export interface Channel {
  id: string;
  teamIds: string[];
  name: string;
  /** Avatar du salon ; pour un message direct, celui de l’autre personne. */
  avatar: string | null;
  kind: ChannelKind;
  /** Forum fermé aux autres serveurs de Tchap, comme ceux d’Intradef (#1830). Absent : non. */
  ownServerOnly?: boolean;
  /** Pour un message direct : l'identifiant Matrix de l'autre personne. */
  peer: string | null;
  external: boolean | null;
  encrypted: boolean;
  topic: string;
  memberCount: number;
  unread: boolean;
  /**
   * Messages non lus de la conversation principale, hors fils (#366), comptés par le SDK
   * parmi ceux qu’il a reçus. `unread` peut être vrai avec 0 : réponses de fil seules, salon
   * marqué non lu, messages pas encore reçus. 0 pour un canal en sourdine (#24). La démo le
   * simule (`DEMO_FIRST_NEW`, #358).
   */
  unreadCount?: number;
  mentions: number;
  /** Fils qui ont des réponses non lues (identifiants des racines). */
  unreadThreads: string[];
  /**
   * Heure de la dernière réponse non lue de chacun de ces fils, par racine (#1740). Un fil
   * gardé pour une modification seule n’y est pas. La démo ne la donne que sur demande.
   */
  unreadThreadTs?: Record<string, number>;
  favourite: boolean;
  lowPriority: boolean;
  /**
   * Réglage des notifications propre au canal, rangé dans les règles de
   * notification du compte (Tchap web et Element le montrent aussi). `null` :
   * le réglage par défaut du compte. Coupé, le canal n’a ni non-lu ni mention.
   */
  notify: NotifyMode | null;
  /**
   * @room ne vaut plus une mention dans ce canal (#500) : rangé dans les règles
   * du compte, comme le niveau, donc valable aussi dans Tchap web et sur le
   * téléphone. Ne survit pas à une sourdine. Absent : non.
   */
  ignoreRoomMention?: boolean;
  /**
   * Personnes dans l’appel de groupe en cours dans ce salon, lancé depuis Tchap web (#1160).
   * Absent ou 0 : pas d’appel.
   */
  callParticipants?: number;
  invited: boolean;
  order: number;
  /** Section personnelle où le canal est rangé. */
  section: string | null;
  /**
   * Conversation privée masquée de la liste, sans l’avoir quittée (#1825) : elle y revient au
   * message suivant, ou quand on l’ouvre. Jamais en favori ni non lue. Absent : non.
   */
  hidden?: boolean;
  /** Adresses du salon (`#nom:serveur`) : un lien Tchap peut le désigner ainsi. */
  aliases: string[];
  /** Remplacé par une nouvelle version (`m.room.tombstone`, #1139) : le canal où aller. */
  replacedBy?: string | null;
}

/** Section personnelle de la barre latérale, au format d’Element : Tchap web montre les mêmes. */
export interface Section {
  /** Étiquette posée sur ses canaux (`element.io.section.…`). */
  id: string;
  name: string;
  /** Équipe où elle a été créée : elle y reste visible même vide (null : hors espace). */
  spaceId: string | null;
}

/** Où ranger un canal : Favoris, Basse priorité, une section (son identifiant) ou nulle part (`none`). */
export type Placement = "fav" | "low" | "none" | (string & {});

/** Invitation en attente à une équipe (#1080). Celles à un canal sont des canaux `invited`. */
export interface TeamInvite {
  id: string;
  name: string;
  /** Adresse `mxc://` de l’avatar de l’espace. */
  avatar: string | null;
  topic: string;
  /** Nom de la personne qui invite, si l’invitation le dit. */
  inviter: string | null;
}

export interface RoomsUpdate {
  teams: Team[];
  /** Absent : aucune. */
  teamInvites?: TeamInvite[];
  channels: Channel[];
  /**
   * Canaux remplacés dont on a rejoint la suite (#1139) : hors de la liste, mais leurs
   * messages restent à lire. Leur `replacedBy` est dans `channels`. Absent : aucun.
   */
  replaced?: Channel[];
  /** Sections personnelles, dans leur ordre. */
  sections: Section[];
  /** Ordre des sections déplaçables : sections personnelles, `channels` (Canaux) et `dms` (Messages directs). */
  sectionOrder: string[];
}

/** Une personne qui a réagi à un message. */
/** Aperçu d’un lien écrit dans la zone de saisie, lu par le moteur (#16, lot 4). */
export interface PagePreview {
  url: string;
  title: string | null;
  description: string | null;
  image: string | null;
}

/** Aperçu d’un lien du message, préparé par l’expéditeur (#16, MSC4095). */
export interface LinkPreview {
  url: string;
  title: string | null;
  description: string | null;
  /** Une vignette est jointe : `previewSrc` la demande au moteur. */
  image?: boolean;
}

export interface ReactionSender {
  userId: string;
  name: string;
  /** Avatar de la personne, s’il est connu (#377). */
  avatar?: string | null;
}

export interface Reaction {
  key: string;
  count: number;
  mine: boolean;
  /** Qui a réagi, de la première à la dernière réaction, vous compris. Au-delà des 50 premières, `count` dit combien d’autres. */
  senders: ReactionSender[];
}

export interface ThreadInfo {
  count: number;
  latestTs: number | null;
  latestSender: string | null;
}

export type MessageKind =
  | "text"
  | "notice"
  | "emote"
  | "image"
  | "file"
  | "video"
  | "audio"
  | "location"
  | "utd"
  | "redacted"
  | "membership"
  | "poll"
  | "other";

/** Messages qu’on peut épingler : du texte ou un fichier, pas un message supprimé ou illisible. */
export const PINNABLE = new Set<MessageKind>(["text", "notice", "emote", "image", "file", "video", "audio"]);

/** Position partagée (`m.location`, #782), lue par le moteur dans son adresse `geo:`. */
export interface SharedLocation {
  latitude: number;
  longitude: number;
  /** Précision, en mètres, si l’envoyeur l’a donnée. */
  uncertainty: number | null;
}

/** Sondage de Tchap ou d’Element (#627), avec ses votes : un par personne, le dernier. */
export interface Poll {
  question: string;
  /** Votes visibles pendant le sondage ; sinon, seulement à la clôture. */
  disclosed: boolean;
  /** Réponses qu’on peut cocher : 1 pour un choix unique. */
  maxSelections: number;
  answers: PollAnswer[];
  /** Personnes qui ont voté. */
  voters: number;
  ended: boolean;
}

/** Sondage à créer (#637) : de 2 à 20 réponses. */
export interface NewPoll {
  question: string;
  answers: string[];
  disclosed: boolean;
  maxSelections: number;
}

/** Fichiers d’un canal (#671). */
export interface RoomFiles {
  roomId: string;
  files: { message: Message; threadRoot: string | null }[];
  /** Tout l’historique a été parcouru. */
  atStart: boolean;
  /** Date du plus ancien message parcouru : la recherche est allée jusque-là. */
  searchedSince: number | null;
}

export interface PollAnswer {
  id: string;
  text: string;
  votes: number;
  /** Choisie par l’utilisateur. */
  mine: boolean;
}

/**
 * Pièce jointe d’une image, d’un fichier, d’une vidéo ou d’un son : ce que
 * l’envoyeur en dit. Le fichier reste dans le moteur, qui le fait analyser
 * par l’antivirus de Tchap avant de le télécharger (`mediaScan`, `mediaSrc`).
 */
export interface Attachment {
  name: string;
  /** Taille en octets. */
  size: number | null;
  mimetype: string | null;
  /** Dimensions d’une image ou d’une vidéo, en pixels. */
  width: number | null;
  height: number | null;
}

/**
 * Verdict de l’antivirus de Tchap sur une pièce jointe. Un serveur hors Tchap n’en a pas
 * (#1724) : « unscanned » avant le clic de la personne, « accepted » après.
 */
export type MediaVerdict = "clean" | "blocked" | "unscanned" | "accepted";

/** Personne dont le dernier accusé de lecture porte sur un message. */
export interface Reader {
  userId: string;
  name: string;
  avatar: string | null;
}

/** Une personne dont la lecture s’arrête à un message, dans la fenêtre « Lu par » (#2010). */
export interface MessageReader extends Reader {
  /** Heure de lecture, en millisecondes ; null si le serveur ne l’a pas dite. */
  ts: number | null;
}

export interface Message {
  id: string;
  eventId: string | null;
  sender: string;
  senderName: string;
  senderAvatar: string | null;
  ts: number;
  body: string;
  /** Mise en forme HTML (titres, listes, tableaux, mentions…), nettoyée par le moteur. */
  html: string | null;
  kind: MessageKind;
  /** Pièce jointe ; le corps est alors sa légende, s’il diffère du nom du fichier. */
  attachment: Attachment | null;
  /** Aperçus de liens joints par l’expéditeur (#16) ; absents sinon. */
  linkPreviews?: LinkPreview[];
  own: boolean;
  highlighted: boolean;
  edited: boolean;
  reactions: Reaction[];
  thread: ThreadInfo | null;
  sendState: "sending" | "failed" | null;
  /** Lecteurs arrêtés sur ce message, les plus récents d’abord (les premiers seulement). */
  readers: Reader[];
  readersCount: number;
  /** Message auquel celui-ci répond en le citant (#602) ; absent sinon. */
  replyTo?: ReplyTo;
  /** Sondage (#627) ; absent pour un autre message. */
  poll?: Poll;
  /** Position partagée depuis Tchap ou Element (#782). */
  location?: SharedLocation;
  /** L’appareil qui a chiffré le message est à signaler (#1730) ; absent sinon. */
  deviceWarning?: DeviceWarning;
}

/**
 * Pourquoi signaler l’appareil d’un message (#1730) : son propriétaire ne l’a pas vérifié, il
 * est inconnu ou supprimé, ou il est à un autre compte que l’auteur.
 */
export type DeviceWarning = "unsignedDevice" | "unknownDevice" | "mismatchedSender";

/** Message cité par une réponse (#602), retrouvé par le moteur. */
export interface ReplyTo {
  eventId: string;
  sender: string | null;
  senderName: string | null;
  /** Début du message cité, sur une ligne : son texte, ou ce qu’il est (« Image », nom du fichier…). */
  excerpt: string | null;
  /** `loading` tant que le moteur le cherche, `missing` s’il est introuvable. */
  state: "loading" | "ready" | "missing";
}

export interface TimelineUpdate {
  roomId: string;
  threadRoot: string | null;
  items: Message[];
  atStart: boolean;
  /**
   * Canal seulement (#366) : `id` du premier message après la dernière position lue du
   * compte (`m.fully_read`, partagée avec Tchap web), pour le repère « Nouveaux messages ».
   * Absent ou null si tout est lu, ou si cette position n’est pas parmi les messages chargés.
   */
  readMarker?: string | null;
  /** Canal ouvert sur un message (#614) : le message visé ; absent pour le direct. */
  focus?: TimelineFocus;
}

/** Canal ouvert sur un message (#614). Les nouveaux messages n’y arrivent pas. */
export interface TimelineFocus {
  eventId: string;
  /** La suite est chargée jusqu’au dernier message. */
  atEnd: boolean;
}

export interface RoomMeta {
  roomId: string;
  external: boolean | null;
}

/** Fil où l’utilisateur a participé, d’après le serveur (tous les salons rejoints). */
export interface ParticipatedThread {
  roomId: string;
  root: Message;
  /** Réponses plus récentes que le dernier accusé de lecture connu du fil. */
  unread: boolean;
}

/** Choix de suivre un fil, ou de ne plus le suivre ; il l’emporte sur la participation (#1773). */
export interface ThreadFollow {
  roomId: string;
  rootId: string;
  followed: boolean;
}

export interface ParticipatedUpdate {
  items: ParticipatedThread[];
  /** Recherche en cours dans les salons : la liste peut encore s’allonger. */
  loading: boolean;
  /** Salons dont le serveur a refusé les fils : il peut en manquer. */
  missing?: string[];
}

/** Messages épinglés d’un canal : la visio du canal et ses signets. */
export interface PinsUpdate {
  roomId: string;
  items: Message[];
  /** L’utilisateur peut épingler (sur Tchap, par défaut : les administrateurs du canal). */
  canPin: boolean;
  /** La lecture est finie : chaque épinglé du canal est dans `items`. Faux tant qu’il en manque un (#1382). */
  complete: boolean;
}

/** Droits de suppression dans un canal, d’après ses niveaux de pouvoir Matrix. */
export interface RoomRights {
  /** Ses propres messages : presque partout, sauf dans un canal en lecture seule. */
  canRedactOwn: boolean;
  /** Les messages des autres : les modérateurs et les administrateurs. */
  canRedactOthers: boolean;
}

/** Message enregistré : de quoi l’afficher dans « Messages enregistrés » et y revenir. */
export interface SavedMessage {
  key: string;
  roomId: string;
  threadRoot: string | null;
  sender: string;
  senderName: string;
  /** Absent des enregistrements faits avant l’arrivée des avatars. */
  senderAvatar?: string | null;
  body: string;
  ts: number;
}

/** Un résultat de l’index (#672), avec sa pièce jointe (#1829) : `body` est alors la légende, sinon le nom du fichier. */
export interface FoundMessage extends SavedMessage {
  attachment: Attachment | null;
}

/** Ce que rend l’index ; `partial` : il s’est arrêté à une limite avant la fin, d’autres messages répondent peut-être. */
export interface FoundMessages {
  hits: FoundMessage[];
  partial: boolean;
}

export interface BrowseItem {
  id: string;
  name: string;
  avatar: string | null;
  topic: string;
  memberCount: number;
  joined: boolean;
  kind: "team" | "invite" | "space";
  via: string[];
}

export interface NewChannel {
  teamId: string | null;
  name: string;
  topic: string;
  /** `forum` : ouvert à tous les agents de Tchap, non chiffré (#1750). Sur Tchap seulement. */
  access: "team" | "invite" | "forum";
  external: boolean;
}

/**
 * Le canal qui vient d’être créé. `filed` faux : il existe, mais l’équipe a refusé de le ranger (#1750).
 * `already` : un essai précédent, resté sans réponse, l’avait déjà créé (#1830).
 */
export interface CreatedChannel {
  id: string;
  filed: boolean;
  already: boolean;
}

/** Rôle Tchap dans un canal : administrateur (100), modérateur (50) ou membre. */
export type MemberRole = "admin" | "moderator" | "member";

export interface Member {
  userId: string;
  name: string;
  avatar: string | null;
  role: MemberRole;
  /** Invité, pas encore entré. */
  invited: boolean;
  external: boolean;
  /** L’utilisateur peut changer le rôle de ce membre. */
  canChangeRole: boolean;
  /** L’utilisateur peut retirer ce membre (ou annuler son invitation). */
  canRemove: boolean;
}

/** Canaux en commun avec une personne (#1815), parmi ceux demandés. */
export interface SharedRooms {
  /** La personne y est. */
  roomIds: string[];
  /** L’appareil ne connaît pas tous leurs membres : elle y est peut-être. */
  unsure: string[];
}

/** Membres d’un canal ou d’une équipe et ce que l’utilisateur peut y faire. */
export interface Members {
  members: Member[];
  canInvite: boolean;
  /** Le canal accepte les externes (règle Tchap « unrestricted »). */
  externalAllowed: boolean;
  /** Conversation privée Tchap (règle « direct ») : elle reste à deux. */
  direct: boolean;
  /** L’utilisateur peut ouvrir le canal aux externes (définitif). */
  canOpenToExternals: boolean;
  myRole: MemberRole;
  /** Droit de prévenir tout le canal par « @room » (modérateurs par défaut sur Tchap). */
  canMentionRoom: boolean;
}

/**
 * Mentions d’un message, comme Element : le texte brut garde « @Prénom Nom »,
 * le Markdown envoyé à côté a les liens matrix.to, et l’événement le champ
 * `m.mentions`, qui notifie les personnes citées (et tout le canal pour @room).
 */
export interface OutgoingMentions {
  plain: string;
  userIds: string[];
  room: boolean;
}

/** Nom et description d’un canal ou d’une équipe, et droit de les modifier. */
export interface RoomSettings {
  name: string;
  topic: string;
  canEditName: boolean;
  canEditTopic: boolean;
}

/** Écran « Mon compte » : ce que le serveur permet de changer, et les réglages du compte. */
export interface Account {
  /** Tchap déduit le nom de l’adresse e-mail et en refuse la modification. */
  canSetName: boolean;
  canSetAvatar: boolean;
  /** Liste rouge : introuvable dans l’annuaire (null : le serveur n’a pas répondu). */
  redList: boolean | null;
  /** Page de compte du serveur (mot de passe, adresses, appareils). */
  accountUrl: string | null;
  /** Pages qu’elle sait ouvrir directement (`org.matrix.profile`…). */
  accountActions: string[];
  /** Lien qui ouvre une conversation avec soi (signature mail). */
  permalink: string;
}

/** Personne trouvée dans l’annuaire Tchap ou par adresse e-mail (userId nul : pas encore de compte). */
export interface Person {
  userId: string | null;
  name: string;
  avatar: string | null;
  email: string | null;
  external: boolean;
}

/** Le premier message d’une conversation directe pas encore créée, gardé avec la personne (#1655). */
export interface DirectDraft {
  person: Person;
  text: string;
}

/** Un emoji de la comparaison entre appareils. */
export interface SasEmoji {
  /** Position dans la table de la spécification Matrix (nom en français). */
  index: number;
  symbol: string;
  description: string;
}

/** Étape de la vérification de cette session depuis un autre appareil. */
export type VerificationUpdate =
  /** Demande d’un autre appareil du compte (#1725), sous le nom qu’il se donne. */
  | { stage: "received"; device: string }
  | { stage: "requested" }
  | { stage: "accepted" }
  | { stage: "emojis"; emojis: SasEmoji[] }
  | { stage: "confirmed" }
  | { stage: "done" }
  | { stage: "cancelled"; reason: string };

/** Réglages des notifications système, propres à cet ordinateur. */
export interface NotificationPrefs {
  /** Bannières pour les messages privés, les mentions et les mots-clés. */
  enabled: boolean;
  sound: boolean;
  /** Texte du message dans la bannière ; sinon, seulement son auteur. */
  preview: boolean;
  /** Ce que compte la pastille de l'app (#358). */
  badge: "mentions" | "all";
  /** Linux (#993) : volume du son des bannières, de 0 à 100. */
  volume: number;
  /**
   * Linux (#993) : le son choisi pour les bannières ; null, le son d'Alpaga. Il ne
   * change que par `setNotificationSound` et `resetNotificationSound`.
   */
  customSound: ChosenSound | null;
  /**
   * Alpaga joue lui-même le son des bannières (Linux, #993) : la fenêtre montre son volume
   * et le son choisi. Sur Mac et Windows, la bannière garde le son du système. Lu, jamais
   * renvoyé.
   */
  ownSound: boolean;
  /** « Me prévenir seulement à ces heures » (#1813) ; absent : jamais réglé. */
  hours?: NotifyHours | null;
}

/** Les jours et les heures où cet appareil prévient (#1813) ; en dehors, ni bannière ni son. */
export interface NotifyHours {
  enabled: boolean;
  /** Du lundi (1) au dimanche (7) : le jour où la plage commence. */
  days: number[];
  /** « HH:MM », heure de l’appareil. Une fin avant le début, ou égale, est le lendemain. */
  from: string;
  to: string;
}

/** Un son choisi pour les bannières (#993) : son nom et son type. */
export interface ChosenSound {
  name: string;
  type: string;
}

/** Linux (#993) : le son d'une bannière à jouer ; `custom`, le type du son choisi. */
export interface SoundCue {
  volume: number;
  custom: string | null;
}

export interface BackendEvents {
  session(state: SessionState): void;
  rooms(update: RoomsUpdate): void;
  timeline(update: TimelineUpdate): void;
  /** Messages épinglés du canal ouvert. */
  pins(update: PinsUpdate): void;
  /** Les droits d’un salon ouvert ont changé (#1681) : un rôle donné ou retiré pendant la visite. */
  rightsChanged(roomId: string): void;
  roomMeta(meta: RoomMeta): void;
  verification(update: VerificationUpdate): void;
  /** Clic sur une notification système : ouvrir ce canal. */
  openRoom(roomId: string): void;
  /** Fils où l’utilisateur a participé (« Mes fils »), au fil de la recherche. */
  participatedThreads(update: ParticipatedUpdate): void;
  /** Fils suivis ou non (#1773) : un choix a changé, ici ou sur un autre appareil du compte. */
  threadFollows(list: ThreadFollow[]): void;
  /** Suite de `threadsAll`. */
  allThreads(update: ParticipatedUpdate): void;
  /** Messages enregistrés : la liste a changé sur un autre appareil du compte. */
  savedMessages(list: SavedMessage[]): void;
  /** Mentions récentes (#629) : le journal de l’appareil a changé. */
  recentMentions(list: SavedMessage[]): void;
  /** Index de l’appareil (#672) : la remontée de l’historique commence, ou finit. */
  searchIndex(index: SearchIndex): void;
  /** Rappels (#661) : la liste a changé (un rappel ajouté, annulé ou échu). */
  reminders(list: Reminder[]): void;
  /** Messages programmés (#1776) : l’un d’eux est parti, ou n’a pas pu partir. */
  scheduledMessages(list: Scheduled[]): void;
  /** Un rappel vient d’échoir : sa bannière est montrée ; un clic ouvrira son salon. */
  reminderDue(reminder: Reminder): void;
  /** Linux (#993) : une bannière vient d’être montrée, sans son ; la page joue son son. */
  notificationSound(cue: SoundCue): void;
  /** Synthèse (#1018) : son état a changé (exécution lancée ou finie, synthèse écrite, réglage). */
  digest(state: DigestState): void;
  /** Moteur de synthèse (#1023) : avancée de son téléchargement. */
  iterionProgress(progress: EngineProgress): void;
  /** Message du moteur pour un bandeau : un refus tardif du serveur, par exemple. */
  notice(message: string): void;
  /** Avancée de l’envoi d’un fichier joint. */
  uploadProgress(progress: UploadProgress): void;
  /** La synchronisation marche (`true`) ou est en panne (#563). */
  syncStatus(online: boolean): void;
  /** Bureau (#700) : la synchronisation repart après la veille ou un changement de réseau ; `null` une fois à jour. */
  syncResuming(reason: SyncResuming | null): void;
  /** Mac : un choix de la barre des menus que l’interface fait elle-même (#636). */
  menu(action: string): void;
  /** Qui écrit dans un canal ouvert (#605), sans l’utilisateur. */
  typing(update: TypingUpdate): void;
}

/** Noms lisibles des personnes qui écrivent dans un canal ouvert (#605). */
export interface TypingUpdate {
  roomId: string;
  names: string[];
}

/** Fichier joint à envoyer, décrit pour le moteur. */
export interface OutgoingFile {
  /** Identifiant donné par la page, repris dans l’avancée de l’envoi. */
  id: string;
  roomId: string;
  threadRoot: string | null;
  name: string;
  /** Type donné par le navigateur ; vide quand il ne le connaît pas. */
  mimetype: string;
  /** Dimensions d’une image. */
  width: number | null;
  height: number | null;
  /** L’agent a choisi de l’envoyer quand même : photo ou vidéo que le moteur n’a pas pu nettoyer de sa position (#450). */
  sendUncleaned: boolean;
  /** Message vocal enregistré dans Alpaga (#964) : sa durée (ms) et son onde, de 0 à 1. */
  voice?: { duration: number; waveform: number[] } | null;
}

/** Issue d’un envoi : parti, ou retenu, sans rien envoyer, parce que le moteur n’a pas pu le nettoyer de sa position (#450). */
export type SendOutcome = "sent" | "uncleaned";

/** Une version d’un message (#965) : son texte d’origine, ou celui d’une modification. */
/** Le message visé par un lien (#1814) : ce que montre sa carte. */
export interface LinkedMessage {
  sender: string;
  senderName: string;
  senderAvatar: string | null;
  /** Début du texte, sur une ligne et sans marques, ou ce qu’est le message (« Image »). */
  excerpt: string;
  ts: number;
  threadRoot: string | null;
}

export interface MessageVersion {
  eventId: string;
  ts: number;
  /** Absent si cette version n’a pas pu être déchiffrée. */
  body: string | null;
  /** Le message tel qu’il a été envoyé, avant toute modification. */
  original: boolean;
}

/** Version plus récente de l’app de bureau, trouvée par le moteur (#10). */
export interface AvailableUpdate {
  version: string;
  /** Notes de version de `latest.json`, s’il y en a : des sections du journal (`releaseNotes.ts`). */
  notes: string | null;
  /** Mac : cette version demande un macOS plus récent, et ne s’installe pas ici (#1431). */
  needs?: MacNeeds | null;
}

/** Le macOS que demande une version (« 14 »), et celui de ce Mac (« 13.6 »). */
export interface MacNeeds {
  minimum: string;
  system: string;
}

/**
 * Comment cette installation reçoit ses nouvelles versions (#918) : seule (`auto`), à la main
 * depuis le site pour le paquet `.deb` (`manual`), ou pas du tout en développement (`dev`).
 */
export type UpdateMode = "auto" | "manual" | "dev";

/** Avancée du téléchargement d’une mise à jour, en octets. */
export interface UpdateProgress {
  downloaded: number;
  total: number | null;
}

/** « Ne pas déranger » (#645) : ni bannière ni son jusqu’à `until` (ms) ; null : sans fin. */
export interface DoNotDisturb {
  until: number | null;
}

/** Rapports d’erreur de l’appareil (#1693, `Status` de `rapports.rs`). */
export interface ErrorReports {
  /** Cette version a une adresse où envoyer. Sinon, rien ne s’affiche. */
  available: boolean;
  /** Le choix de l’agent ; `null` s’il n’a pas choisi. */
  choice: boolean | null;
  /** Les erreurs sont relevées et envoyées en ce moment. */
  on: boolean;
  /** Le dernier rapport parti, tel que le serveur l’a reçu. */
  last: string | null;
}

/** Un abonnement push du compte (#681), tel que le serveur Tchap le connaît. */
export interface PusherInfo {
  appId: string;
  appName: string;
  deviceName: string;
  /** `http`, `email`, ou un autre genre. */
  kind: string;
  url: string | null;
  format: string | null;
  /** Fin du jeton de l’appareil, « …ab12cd » ; jamais le jeton entier. */
  pushkeyEnd: string;
}

/** « Me le rappeler » (#661) : le message, et l’heure du rappel (ms). */
export interface Reminder {
  key: string;
  roomId: string;
  roomName: string;
  threadRoot: string | null;
  sender: string;
  senderName: string;
  senderAvatar?: string | null;
  body: string;
  ts: number;
  at: number;
  /** Échu (#2004) : sa bannière a été montrée. Il reste dans la liste jusqu’à ce qu’on l’ouvre, le retire ou le reporte. */
  due?: boolean;
}

/** Où en est un message programmé. `retrying` : sans réponse claire, un autre essai suit. `missed`, `refused` et `doubtful` attendent une décision de l’agent. */
export type ScheduledFate = "waiting" | "sending" | "retrying" | "missed" | "refused" | "doubtful";

/** Un message à envoyer plus tard (#1776). */
export interface Scheduled {
  key: string;
  roomId: string;
  roomName: string;
  threadRoot: string | null;
  /** Le texte tapé et ses mentions, comme un brouillon, pour le modifier. */
  text: string;
  html: string | null;
  /** Ce qui part. */
  markdown: string;
  mentions: OutgoingMentions | null;
  /** Message cité. */
  reply: { eventId: string; senderName: string; excerpt: string } | null;
  at: number;
  fate: ScheduledFate;
  /** Pourquoi il a été refusé. */
  reason: string | null;
  /** L’agent a confirmé que « @room » préviendrait tout un grand canal ; sinon, l’envoi le revérifie. */
  roomConfirmed: boolean;
  /** « @room » préviendrait un grand canal sans que l’agent l’ait confirmé : à demander avant l’envoi. Dit par le moteur. */
  asksRoom: boolean;
}

/** Service du modèle qui écrit les synthèses (#1018) : son adresse, le modèle et l’effort demandé. */
export interface DigestService {
  baseUrl: string;
  /** Vide tant qu’aucun n’est choisi : le moteur le choisit à la confirmation de la clé (#1670). */
  model: string;
  effort: string | null;
}

/** Un modèle que le service propose (#1670). */
export interface DigestModel {
  id: string;
  /** Il sait appeler un outil, ce que la synthèse lui demande ; `null` : le service ne le dit pas. */
  tools: boolean | null;
}

/** Les modèles que le service propose, et le DeepSeek à préférer à celui choisi ; `null` : aucun. */
export interface DigestModels {
  models: DigestModel[];
  suggested: string | null;
}

/**
 * Canaux que la synthèse a le droit de lire : ceux choisis, ou « Tous ». En « Tous », `rooms` sont
 * les canaux admis au moment du choix, rangés par le moteur ; un canal rejoint ensuite attend
 * d’être ajouté, ou écarté (`dismissed`).
 */
export type DigestScope = { kind: "selected"; rooms: string[] } | { kind: "all"; rooms: string[]; dismissed: string[] };

/**
 * Les canaux envoyés au moteur : au passage à « Tous », les canaux admis que la fenêtre a montrés,
 * que le moteur vérifie un à un ; ensuite, les réglages reçus, tels quels.
 */
export type DigestScopeSent = DigestScope | { kind: "all"; rooms: string[] };

/** Quand le moteur écrit une synthèse : à la demande, toutes les `hours` heures, ou chaque jour à l’heure `at`. */
export type DigestSchedule = { kind: "manual" } | { kind: "every"; hours: number } | { kind: "daily"; at: string };

/** Réponses de l’assistant, d’où vient la consigne (`brief`). */
export interface DigestAnswers {
  role: string;
  matters: string[];
  mattersMore: string;
  ignore: string[];
  ignoreMore: string;
  length: string;
  grouping: string;
}

export interface DigestConfig {
  service: DigestService;
  scope: DigestScope;
  /** Consigne de filtre et de synthèse, que l’agent peut modifier. */
  brief: string;
  answers: DigestAnswers;
  schedule: DigestSchedule;
  /** Une bannière à chaque synthèse. */
  banner: boolean;
}

/** Les réglages tels que la page les envoie au moteur (`digestConfigure`, `digestPreview`). */
export type DigestConfigSent = Omit<DigestConfig, "scope"> & { scope: DigestScopeSent };

/** Message d’où vient un point d’une synthèse : de quoi l’afficher et l’ouvrir. */
export interface DigestSource {
  roomId: string;
  roomName: string;
  eventId: string;
  threadRoot: string | null;
  sender: string;
  senderName: string;
  ts: number;
  excerpt: string;
}

/** Un point d’une synthèse. Titre, résumé et extraits sont du texte brut, écrit par un modèle. */
export interface DigestItem {
  title: string;
  summary: string;
  /** `act` : demande une action de l’agent ; `info` : à savoir. */
  importance: "act" | "important" | "info";
  sources: DigestSource[];
}

/** Une synthèse datée (`ts`, ms). */
export interface DigestEntry {
  id: string;
  ts: number;
  title: string;
  items: DigestItem[];
  /** Période couverte (ms). */
  from: number;
  to: number;
  /** Combien de canaux et de messages ont été lus. */
  rooms: number;
  messages: number;
  /** Des messages sont restés hors de la synthèse : faute de place, ou la lecture d’un canal arrêtée avant son repère. */
  truncated: boolean;
}

/** Dernière exécution : son erreur, ou si elle a trouvé de quoi écrire une synthèse. */
export interface DigestRun {
  ts: number;
  error: string | null;
  found: boolean;
}

/**
 * Pourquoi la synthèse ne lit pas un salon : le compte ne l’a pas rejoint, c’est un espace, un
 * message direct, un salon ouvert aux externes, ou sa règle d’accès n’est pas connue.
 */
export type DigestExclusion = "notJoined" | "space" | "direct" | "external" | "unknownRule";

/** Un salon rejoint, et ce qui empêche la synthèse de le lire : `null` si elle le peut. */
export interface DigestJoinedRoom {
  roomId: string;
  exclusion: DigestExclusion | null;
}

/** Un canal des réglages que la synthèse ne lit pas, et pourquoi. */
export interface DigestExcludedRoom {
  roomId: string;
  reason: DigestExclusion;
}

/** La Synthèse (#1018), telle que le moteur la connaît. La clé du service n’y est jamais. */
export interface DigestState {
  /** Le compte dont c’est l’état : un événement d’un autre compte que celui de la session est laissé. */
  userId: string;
  available: boolean;
  enabled: boolean;
  /** Une clé sert l’adresse des réglages, et cette adresse est confirmée. */
  hasKey: boolean;
  /**
   * L’adresse qui attend la fenêtre de confirmation, où l’agent confirme l’adresse et saisit la
   * clé : à confirmer, ou déjà confirmée et en attente d’une nouvelle clé.
   */
  pendingAddress: string | null;
  config: DigestConfig | null;
  /** Les salons rejoints, hors espaces, et si la synthèse peut les lire : la page ne refait pas ce jugement. */
  joinedRooms: DigestJoinedRoom[];
  /** « Tous » : les canaux admis rejoints depuis, ni ajoutés ni écartés. */
  pendingRooms: string[];
  /** Les canaux des réglages que la synthèse ne lit pas, à cette lecture. */
  excludedRooms: DigestExcludedRoom[];
  /** De la plus ancienne à la plus récente. */
  entries: DigestEntry[];
  running: boolean;
  lastRun: DigestRun | null;
  /** Date (ms) jusqu’à laquelle l’agent a vu les synthèses : non lue si `entry.ts > seen`. */
  seen: number;
}

/** Le moteur de synthèse, un programme à part que l’app télécharge (#1018). */
export interface Engine {
  /** Faux sur le téléphone, et sur un système sans moteur. */
  supported: boolean;
  version: string;
  /** Taille du téléchargement, en octets. */
  size: number;
  installed: boolean;
}

/** Avancée du téléchargement du moteur de synthèse, en octets. */
export interface EngineProgress {
  downloaded: number;
  total: number;
}

/** Avancée de l’envoi d’un fichier joint, de 0 à 100. */
export interface UploadProgress {
  id: string;
  percent: number;
}

/** Ce que l'interface attend d'un moteur : Tchap réel (Tauri) ou démo. */
export interface Backend {
  readonly mode: "tauri" | "demo";
  /** Adresse d’image d’un avatar `mxc://` (vignette servie par le moteur). */
  avatarSrc(mxc: string): string | null;
  /**
   * Adresse de l’image d’un message, à demander après le feu vert de
   * l’antivirus : sa vignette, ou l’image entière (`full`, visionneuse).
   */
  mediaSrc(eventId: string, full?: boolean): string | null;
  /** Vignette de l’aperçu de lien de ce rang dans le message (#16). */
  previewSrc(eventId: string, index: number): string | null;
  /** Verdict de l’antivirus de Tchap sur la pièce jointe d’un message affiché. */
  mediaScan(eventId: string): Promise<MediaVerdict>;
  /** Hors Tchap (#1724) : la personne a cliqué pour avoir cette pièce jointe, non analysée. Refusé sur Tchap. */
  mediaAccept(eventId: string): Promise<MediaVerdict>;
  /** Image entière d’un message, après le feu vert de l’antivirus (copie). */
  mediaImage(eventId: string): Promise<ArrayBuffer>;
  /** Son ou vidéo d’un message, après le feu vert de l’antivirus, à lire en mémoire (#779). */
  mediaPlay(eventId: string): Promise<ArrayBuffer>;
  /** Enregistre la pièce jointe d’un message dans Téléchargements ; rend le nom du fichier écrit. */
  mediaSave(eventId: string): Promise<string>;
  /** Montre dans son dossier le fichier enregistré pour ce message. */
  mediaReveal(eventId: string): Promise<void>;
  /** Plus grande pièce jointe que le serveur accepte, en octets. */
  uploadLimit(): Promise<number>;
  /** Envoie un fichier joint dans le canal ou le fil ; l’avancée arrive par `uploadProgress`. */
  sendFile(file: OutgoingFile, bytes: ArrayBuffer): Promise<SendOutcome>;
  /** Message vocal (#964) : l’agent vient de cliquer sur le micro, la prochaine demande de micro passe, une fois. */
  allowMicrophone(): Promise<void>;
  /** L’enregistrement est fini, envoyé ou jeté : le micro est refusé, et le moteur arrête une capture restée ouverte. */
  microphoneDone(): Promise<void>;
  /**
   * Téléphone : copie déchiffrée de la pièce jointe d’un message, que le système partage
   * ou enregistre (#336) ; rend son chemin. Elle remplace la précédente.
   */
  mediaExport(eventId: string): Promise<string>;
  /** iPhone : la feuille de partage d’iOS pour la pièce jointe d’un message (#336). */
  mediaShare(eventId: string): Promise<void>;
  sessionState(): Promise<SessionState>;
  roomsSnapshot(): Promise<RoomsUpdate>;
  login(homeserver: string): Promise<void>;
  /** Hors Tchap (#1179) : l’adresse à proposer, ou `null` si le poste ne le permet pas (le cas de tous les agents). */
  otherServer(): Promise<{ adresse: string } | null>;
  /** Connexion à un serveur hors Tchap. L’erreur rendue est une phrase à montrer. */
  loginPassword(address: string, user: string, password: string): Promise<void>;
  /** La même, par la page du serveur dans le navigateur (#1856) : aucun mot de passe ne passe par Alpaga. */
  loginBrowser(address: string): Promise<void>;
  cancelLogin(): Promise<void>;
  recover(key: string): Promise<void>;
  skipRecovery(): Promise<void>;
  /** Écran de secours, « Ouvrir quand même » : ouvre la session comme au lancement. */
  openAnyway(): Promise<void>;
  /** Vérification depuis un autre appareil, par comparaison d'emojis. */
  verificationStart(): Promise<void>;
  /** « Accepter » une demande reçue d’un autre appareil (#1725). */
  verificationAccept(): Promise<void>;
  verificationConfirm(): Promise<void>;
  verificationMismatch(): Promise<void>;
  verificationCancel(): Promise<void>;
  logout(): Promise<void>;
  /** Quitte l’application (#557) ; sans effet dans un navigateur. */
  quit(): Promise<void>;
  timelineOpen(roomId: string, threadRoot: string | null): Promise<void>;
  timelineClose(roomId: string, threadRoot: string | null): Promise<void>;
  timelinePaginate(roomId: string, threadRoot: string | null): Promise<boolean>;
  /** Ouvre le canal sur un message (#614) : une timeline centrée, sans les nouveaux messages. */
  timelineFocus(roomId: string, eventId: string): Promise<void>;
  /** Aller à une date (#968) : le premier événement du salon à partir de `ts` (ms). */
  eventAt(roomId: string, ts: number): Promise<string>;
  /** Canal ouvert sur un message : la suite, vers le dernier ; vrai quand elle est entière. */
  timelinePaginateForward(roomId: string): Promise<boolean>;
  /** `body` est du Markdown ; avec des mentions, il porte leurs liens et `mentions` le texte brut. */
  sendMessage(
    roomId: string,
    threadRoot: string | null,
    body: string,
    mentions?: OutgoingMentions | null,
    linkPreviews?: PagePreview[] | null,
    /** Message cité (#603) : la réponse porte `m.in_reply_to`, comme dans Tchap. */
    replyTo?: string | null,
  ): Promise<void>;
  /** « /me » (#742) : une action à la troisième personne (`m.emote`), en Markdown. */
  sendEmote(roomId: string, threadRoot: string | null, body: string, mentions: OutgoingMentions | null): Promise<void>;
  /** Aperçu d’un lien écrit dans la zone de saisie (#16) : la page lue par le moteur. */
  linkPreview(url: string): Promise<PagePreview | null>;
  toggleReaction(roomId: string, threadRoot: string | null, eventId: string, key: string): Promise<void>;
  /** Remplace le texte d’un de ses messages (Markdown), cherché dans le canal ou le fil `threadRoot`. */
  editMessage(
    roomId: string,
    threadRoot: string | null,
    eventId: string,
    body: string,
    mentions?: OutgoingMentions | null,
  ): Promise<void>;
  /** Supprime un message pour tout le monde : le sien, ou celui d’un autre pour un modérateur. */
  redactMessage(roomId: string, threadRoot: string | null, eventId: string): Promise<void>;
  /** Renvoie un message refusé par le serveur (#1940) ; `id` : celui de sa ligne, il n’a pas d’`eventId`. */
  resendMessage(roomId: string, threadRoot: string | null, id: string): Promise<void>;
  /** Supprime un message refusé, resté sur l’appareil. */
  discardMessage(roomId: string, threadRoot: string | null, id: string): Promise<void>;
  /** Transfère un message vers un autre canal ou une conversation (#616), tel quel. */
  forwardMessage(roomId: string, threadRoot: string | null, eventId: string, toRoomId: string): Promise<void>;
  /** Signale un message à la modération du serveur (#784) ; `reason` : le motif, vide s’il n’y en a pas. */
  reportMessage(roomId: string, eventId: string, reason: string): Promise<void>;
  /** Les versions d’un message modifié (#965), de la plus récente à celle d’origine. Lues sur le serveur. */
  messageVersions(roomId: string, eventId: string): Promise<MessageVersion[]>;
  /** Toutes les personnes dont la lecture s’arrête au message, la plus récente d’abord (#2010). */
  messageReaders(roomId: string, threadRoot: string | null, eventId: string): Promise<MessageReader[]>;
  /**
   * Le message visé par un lien (#1814) ; rien s’il n’y a rien à montrer (canal pas rejoint, message
   * supprimé, illisible ou d’une personne ignorée). Refusé si le serveur n’a pas répondu.
   */
  linkedMessage(roomId: string, eventId: string): Promise<LinkedMessage | null>;
  /** Vote à un sondage (#627), ou change son vote : `answers` remplace le vote précédent. */
  pollVote(roomId: string, threadRoot: string | null, pollId: string, answers: string[]): Promise<void>;
  /** Crée un sondage dans le canal (#637), au format de Tchap. */
  pollCreate(roomId: string, poll: NewPoll): Promise<void>;
  /** Clôt son sondage (#637). */
  pollEnd(roomId: string, threadRoot: string | null, pollId: string): Promise<void>;
  roomRights(roomId: string): Promise<RoomRights>;
  /**
   * Fichiers du canal (#671), les plus récents d’abord, trouvés en remontant son historique sur
   * l’appareil ; `more` : une page d’historique de plus. Sans lui, la liste déjà trouvée.
   */
  roomFiles(roomId: string, more: boolean): Promise<RoomFiles>;
  /**
   * Messages enregistrés du compte, des plus récents aux plus anciens : la liste
   * suit le compte sur tous ses appareils, le texte reste chiffré sur chacun (la
   * démo : en mémoire).
   */
  savedList(): Promise<SavedMessage[]>;
  /**
   * Mentions récentes (#629) : les derniers messages qui mentionnent l’utilisateur, gardés
   * chiffrés sur l’appareil depuis cette version, des plus récents aux plus anciens.
   */
  mentionsList(): Promise<SavedMessage[]>;
  /**
   * Recherche dans l’index de l’appareil (#672), dans un canal ou partout : des messages de
   * tout l’historique indexé, des plus récents aux plus anciens. Vide hors du bureau.
   */
  searchMessages(text: string, roomId: string | null, files: boolean): Promise<FoundMessages>;
  /** Où en est l’index de l’appareil. */
  searchIndexState(): Promise<SearchIndex>;
  /** Rappels à venir (#661), du plus proche au plus lointain, gardés chiffrés sur l’appareil. */
  remindersList(): Promise<Reminder[]>;
  /** Ajoute un rappel (un par message, le dernier choisi) ; rend la liste. */
  reminderAdd(reminder: Reminder): Promise<Reminder[]>;
  reminderRemove(key: string): Promise<Reminder[]>;
  /** Messages à envoyer plus tard (#1776), du plus proche au plus lointain, gardés chiffrés sur l’appareil. */
  scheduledList(): Promise<Scheduled[]>;
  /** Programme un message ; rend la liste. */
  scheduledAdd(message: Omit<Scheduled, "key" | "fate" | "reason" | "asksRoom">): Promise<Scheduled[]>;
  /** L’annule, ou le reprend pour le modifier. Refusé s’il part ou s’il est parti. */
  scheduledRemove(key: string): Promise<Scheduled[]>;
  /**
   * L’envoie sans attendre ; une erreur dit pourquoi il n’est pas parti. `resend` : l’agent sait qu’il est
   * peut-être déjà parti. `notifyRoom` : il confirme « @room ».
   */
  scheduledSendNow(key: string, resend: boolean, notifyRoom: boolean): Promise<Scheduled[]>;
  /** Synthèse (#1018) : réglages, synthèses gardées et dernière exécution. */
  digestState(): Promise<DigestState>;
  /** L’agent a vu les synthèses jusqu’à `ts` (ms) ; rend l’état. */
  digestSeen(ts: number): Promise<DigestState>;
  /** Écrit une synthèse maintenant ; rend l’état une fois l’exécution finie. */
  digestRunNow(): Promise<DigestState>;
  /**
   * Enregistre les réglages et active la Synthèse (#1023) ; rend l’état. Le moteur valide tout
   * et refuse par une phrase. La clé n’y passe pas : une adresse qui n’est pas la confirmée
   * attend la fenêtre de confirmation, que le moteur ouvre (`pendingAddress`).
   */
  digestConfigure(config: DigestConfigSent): Promise<DigestState>;
  /** Ouvre la fenêtre de confirmation, pour saisir la clé de l’adresse des réglages ; rend l’état. */
  digestRequestKey(): Promise<DigestState>;
  /** Désactive la Synthèse et efface réglages, clé et synthèses ; rend l’état. */
  digestDisable(): Promise<DigestState>;
  /** « Tous » : un canal rejoint depuis est ajouté à ceux que la synthèse lit ; rend l’état. */
  digestRoomInclude(roomId: string): Promise<DigestState>;
  /** « Tous » : un canal rejoint depuis est écarté, ou un canal lu est retiré ; rend l’état. */
  digestRoomDismiss(roomId: string): Promise<DigestState>;
  /**
   * Les modèles que propose le service à cette adresse, avec la clé confirmée pour elle, et celui
   * que le moteur conseille à la place de `model` (vide : aucun choisi).
   */
  digestModels(baseUrl: string, model: string): Promise<DigestModels>;
  /** Une synthèse d’essai des dernières 24 heures, non enregistrée, avec la clé confirmée ; `null` : rien à signaler. */
  digestPreview(config: DigestConfigSent): Promise<DigestEntry | null>;
  /** Le moteur de synthèse : pris en charge ici, déjà téléchargé ? */
  iterionState(): Promise<Engine>;
  /** Télécharge le moteur de synthèse (événement `iterionProgress`) ; rend son état. */
  iterionInstall(): Promise<Engine>;
  /** Enregistre un message envoyé, en tête de liste ; rend la liste. */
  savedAdd(message: SavedMessage): Promise<SavedMessage[]>;
  /** Retire un message de la liste, sur tous les appareils ; rend la liste. */
  savedRemove(key: string): Promise<SavedMessage[]>;
  /**
   * Reprend la liste que l’interface gardait en clair avant #101, pour les seuls
   * salons du compte, et rend la liste complète.
   */
  savedImport(legacy: unknown[]): Promise<SavedMessage[]>;
  /**
   * Envoie un lien dans le canal et l’épingle (visio du canal, signet) ; rend
   * l’identifiant du message. `replace` : message épinglé qui laisse sa place.
   */
  pinLink(roomId: string, url: string, title: string | null, replace: string | null): Promise<string>;
  /** Épingle un message, ou le retire des épinglés (il reste dans le canal). */
  setPinned(roomId: string, eventId: string, pinned: boolean): Promise<void>;
  /** Accusé de lecture du canal, ou d'un de ses fils (`threadRoot`). */
  markRead(roomId: string, threadRoot?: string | null): Promise<void>;
  /** Marque le canal comme non lu à la main (#498), ou retire cette marque. */
  setMarkedUnread(roomId: string, unread: boolean): Promise<void>;
  browse(spaceId: string): Promise<BrowseItem[]>;
  join(roomId: string, via: string[]): Promise<void>;
  leave(roomId: string): Promise<void>;
  /**
   * Personnes ignorées par le compte (#783), comme dans Tchap : leurs identifiants, triés.
   * `setUserIgnored` rend la liste à jour.
   */
  ignoredUsers(): Promise<string[]>;
  setUserIgnored(userId: string, ignored: boolean): Promise<string[]>;
  /** Signale qu’on écrit dans le canal, ou qu’on a cessé (#605). */
  typing(roomId: string, typing: boolean): Promise<void>;
  members(roomId: string): Promise<Members>;
  /** Annuaire Tchap (par nom) ou recherche par adresse e-mail. */
  searchPeople(term: string): Promise<Person[]>;
  /**
   * Membres de ces canaux que l’app connaît déjà (#1582), chacun une fois, sans les personnes
   * ignorées : lus sur l’appareil, sans requête au serveur. Un canal jamais ouvert n’y donne
   * souvent que ceux qui y ont écrit récemment.
   */
  knownPeople(roomIds: string[]): Promise<Person[]>;
  /**
   * Canaux en commun avec une personne (#1815), parmi ceux-ci, d’après l’appareil. `ask` demande
   * au serveur les membres de ceux qu’il ne connaît pas tous : une requête par canal.
   */
  sharedRooms(userId: string, roomIds: string[], ask: boolean): Promise<SharedRooms>;
  /** Personnes ignorées, telles que l’appareil les connaît : sans requête au serveur (#1582). */
  knownIgnored(): Promise<string[]>;
  /** Adresse e-mail d'une personne, vérifiée par le serveur d'identité de Tchap ; null si inconnue (#503). */
  personEmail(userId: string): Promise<string | null>;
  invite(roomId: string, person: Person): Promise<void>;
  /** Ouvre le canal aux externes : définitif. */
  openToExternals(roomId: string): Promise<void>;
  setRole(roomId: string, userId: string, role: MemberRole): Promise<void>;
  /** Retire un membre, ou annule son invitation. */
  removeMember(roomId: string, userId: string): Promise<void>;
  roomSettings(roomId: string): Promise<RoomSettings>;
  updateRoomSettings(roomId: string, name: string, topic: string): Promise<void>;
  notificationPrefs(): Promise<NotificationPrefs>;
  /** Diagnostic (#681) : les abonnements push du compte, en lecture seule, sans jeton entier. */
  pushers(): Promise<PusherInfo[]>;
  /** Rapports d’erreur (#1695) : où en est l’envoi, sur cet appareil. */
  errorReports(): Promise<ErrorReports>;
  /** Les accepte, ou les coupe et efface ceux qui attendent. */
  setErrorReports(send: boolean): Promise<ErrorReports>;
  /** « Ne pas déranger » en cours sur cet appareil (#645), ou null. */
  doNotDisturb(): Promise<DoNotDisturb | null>;
  /** L’active jusqu’à `until` (ou sans fin), ou l’arrête (null) ; rend ce qui est en cours. */
  setDoNotDisturb(quiet: DoNotDisturb | null): Promise<DoNotDisturb | null>;
  setNotificationPrefs(prefs: NotificationPrefs): Promise<void>;
  /** Linux (#993) : les octets du son choisi pour les bannières. */
  notificationSound(): Promise<ArrayBuffer>;
  /** Linux (#1293) : la page n’a pas pu jouer le son d’une bannière ; le journal du moteur le note, avec la raison. */
  notificationSoundFailed(reason: string): Promise<void>;
  /** Retient ce son pour les bannières ; rend les réglages à jour. L’erreur dit pourquoi il est refusé. */
  setNotificationSound(bytes: ArrayBuffer, sound: ChosenSound): Promise<NotificationPrefs>;
  /** Revient au son d’Alpaga ; rend les réglages à jour. */
  resetNotificationSound(): Promise<NotificationPrefs>;
  /** « Ouvrir Alpaga à l’ouverture de session » (#778), au bureau : ce que le système a enregistré. */
  autostartEnabled(): Promise<boolean>;
  /** Déclare Alpaga au système, ou l’en retire. Rejetée quand le système refuse. */
  setAutostart(enabled: boolean): Promise<void>;
  /** Mise à jour de l’app de bureau (#10) : une version plus récente, ou null. Dans le contrat depuis #913. */
  updateCheck(): Promise<AvailableUpdate | null>;
  /** L’installe. Mac et Linux : Alpaga redémarre et la promesse ne se résout jamais. Windows : l’installateur le ferme. */
  updateInstall(): Promise<void>;
  /** Suit l’avancée du téléchargement de la mise à jour ; rend de quoi arrêter de la suivre. */
  onUpdateProgress(handler: (progress: UpdateProgress) => void): Promise<() => void>;
  /** Cette installation se met-elle à jour seule (#918) ? Pas le paquet `.deb`, ni en développement. */
  updateMode(): Promise<UpdateMode>;
  /**
   * Mots-clés de notification du compte (#785), par ordre alphabétique : des règles du compte,
   * les mêmes que dans Tchap. Ajouter et retirer rendent la liste à jour.
   */
  notifyKeywords(): Promise<string[]>;
  addNotifyKeyword(keyword: string): Promise<string[]>;
  removeNotifyKeyword(keyword: string): Promise<string[]>;
  testNotification(): Promise<void>;
  account(): Promise<Account>;
  /** Photo déjà recadrée ; rend sa nouvelle adresse `mxc://`. */
  setAvatar(data: Uint8Array, mime: string): Promise<string>;
  removeAvatar(): Promise<void>;
  setRedList(hidden: boolean): Promise<void>;
  /**
   * Le canal et le fil à l’écran : pas de notification pour eux tant que la fenêtre a le focus.
   * Le fil peut être d’un autre canal (#1841).
   */
  setActiveRoom(roomId: string | null, thread: { roomId: string; rootId: string } | null): Promise<void>;
  /** Création de canal (absente d’un moteur qui ne la gère pas). */
  createChannel?(input: NewChannel): Promise<CreatedChannel>;
  /** Conversation directe déjà ouverte avec cette personne (à deux), s’il y en a une. */
  directRoom(userId: string): Promise<string | null>;
  /** Conversation à plusieurs déjà ouverte avec exactement ces personnes (#1777), s’il y en a une. */
  groupRoom(userIds: string[]): Promise<string | null>;
  /** Range un canal dans les messages directs du compte, avec ces personnes (#1777). */
  markGroup(roomId: string, userIds: string[]): Promise<void>;
  /**
   * Premier message à une personne : dans la conversation directe existante,
   * sinon dans une nouvelle, créée pour ce message comme dans Element. Rend son identifiant.
   */
  startDirect(userId: string, body: string): Promise<string>;
  /** Nouvelle section dans une équipe (null : hors espace), avec des canaux à y ranger ; rend son identifiant. */
  createSection(name: string, teamId: string | null, roomIds: string[]): Promise<string>;
  renameSection(id: string, name: string): Promise<void>;
  /** Supprime une section : ses canaux retournent dans Canaux. */
  deleteSection(id: string): Promise<void>;
  setSectionOrder(order: string[]): Promise<void>;
  /** Ordre des équipes (#1816), gardé dans le compte comme le fait Element. */
  setTeamOrder(teamIds: string[]): Promise<void>;
  /** Range un canal ; il quitte sa place précédente (une seule à la fois, comme dans Element). */
  setChannelSection(roomId: string, target: Placement): Promise<void>;
  /** Masque une conversation privée de la liste, ou l’y remet, sur tous les appareils (#1825). */
  setConversationHidden(roomId: string, hidden: boolean): Promise<void>;
  /**
   * Règle les notifications d’un canal (`null` : réglage par défaut du compte). Faux : le
   * niveau est enregistré, mais @room, qui était ignoré, ne l’est peut-être plus (#1194).
   */
  setNotifyMode(roomId: string, mode: NotifyMode | null): Promise<boolean>;
  /** Ignore @room dans un canal, ou non (#500). Refusé pour un canal en sourdine. */
  setRoomMentionIgnored(roomId: string, ignored: boolean): Promise<void>;
  /**
   * Fils où l’utilisateur a participé, dans tous les salons rejoints : ce qui
   * est déjà connu, puis la suite par l’événement `participatedThreads`.
   */
  threadsParticipated(): Promise<ParticipatedUpdate>;
  /**
   * Les 20 fils les plus récemment actifs de chacun de ces salons, avec ou sans
   * l’utilisateur (#1644) : ce qui est déjà connu, puis la suite par l’événement `allThreads`.
   */
  threadsAll(roomIds: string[]): Promise<ParticipatedUpdate>;
  /** Fils que l’utilisateur a choisi de suivre, ou de ne plus suivre (#1773). */
  threadFollows(): Promise<ThreadFollow[]>;
  /** Change ce choix sur tous les appareils du compte ; rend la liste. */
  threadFollow(roomId: string, rootId: string, followed: boolean): Promise<ThreadFollow[]>;
  /** Redemande au serveur les fils d’un salon où l’utilisateur a participé. */
  threadsRefresh(roomId: string): Promise<void>;
  /** Brouillon de la zone de saisie du canal, ou de son fil `threadRoot` (#317). */
  draftLoad(roomId: string, threadRoot: string | null): Promise<Draft | null>;
  /** Range ce brouillon dans la base chiffrée du compte ; null, ou un texte vide, l’efface. */
  draftSave(roomId: string, threadRoot: string | null, draft: Draft | null): Promise<void>;
  /** Premiers messages commencés, dans des conversations directes pas encore créées (#1655). */
  directDrafts(): Promise<DirectDraft[]>;
  /** Range celui de cette personne, chiffré dans la base du compte ; null, ou un texte vide, l’efface. */
  directDraftSave(person: Person, text: string | null): Promise<void>;
  /** Abonnement aux événements ; résolu une fois les écouteurs en place. */
  on(handlers: BackendEvents): Promise<() => void>;
}

/** Brouillon d’une zone de saisie, gardé par le moteur pour survivre à un redémarrage de la page ou de l’app. */
export interface Draft {
  /** Le texte, mentions comprises (« @Prénom Nom »). */
  text: string;
  /** Le même en HTML, où chaque mention choisie est un lien matrix.to ; null sans mention. */
  html: string | null;
}

/** Pourquoi la synchronisation repart, au bureau (#700). */
export type SyncResuming = "veille" | "reseau";
