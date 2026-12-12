// Types partagés avec le moteur Rust (src-tauri/src/model.rs).

export type SessionState =
  | { kind: "loading" }
  | { kind: "loggedOut"; error?: string | null }
  | { kind: "loggingIn"; homeserver: string }
  | { kind: "syncing"; userId: string }
  | { kind: "needsRecovery"; userId: string; error?: string | null }
  | { kind: "ready"; userId: string; displayName: string; verified: boolean };

export interface Team {
  id: string;
  name: string;
  memberCount: number;
  /** L’utilisateur peut y ranger un nouveau canal (sur Tchap : les administrateurs de l’espace). */
  canAddChannels: boolean;
}

/** `team` : ouvert aux membres de l'espace ; `invite` : sur invitation ; `forum` : public. */
export type ChannelKind = "team" | "invite" | "forum" | "dm" | "group";

export interface Channel {
  id: string;
  teamIds: string[];
  name: string;
  kind: ChannelKind;
  /** Pour un message direct : l'identifiant Matrix de l'autre personne. */
  peer: string | null;
  external: boolean | null;
  encrypted: boolean;
  topic: string;
  memberCount: number;
  unread: boolean;
  mentions: number;
  favourite: boolean;
  lowPriority: boolean;
  invited: boolean;
  order: number;
  /** Catégorie personnelle (démo uniquement pour l'instant). */
  category?: string;
}

export interface RoomsUpdate {
  teams: Team[];
  channels: Channel[];
}

export interface Reaction {
  key: string;
  count: number;
  mine: boolean;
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
  | "utd"
  | "redacted"
  | "membership"
  | "other";

export interface Message {
  id: string;
  eventId: string | null;
  sender: string;
  senderName: string;
  ts: number;
  body: string;
  kind: MessageKind;
  own: boolean;
  highlighted: boolean;
  edited: boolean;
  reactions: Reaction[];
  thread: ThreadInfo | null;
  sendState: "sending" | "failed" | null;
}

export interface TimelineUpdate {
  roomId: string;
  threadRoot: string | null;
  items: Message[];
  atStart: boolean;
}

export interface RoomMeta {
  roomId: string;
  external: boolean | null;
}

export interface BrowseItem {
  id: string;
  name: string;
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
  access: "team" | "invite";
  external: boolean;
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
  | { stage: "requested" }
  | { stage: "accepted" }
  | { stage: "emojis"; emojis: SasEmoji[] }
  | { stage: "confirmed" }
  | { stage: "done" }
  | { stage: "cancelled"; reason: string };

export interface BackendEvents {
  session(state: SessionState): void;
  rooms(update: RoomsUpdate): void;
  timeline(update: TimelineUpdate): void;
  roomMeta(meta: RoomMeta): void;
  verification(update: VerificationUpdate): void;
}

/** Ce que l'interface attend d'un moteur : Tchap réel (Tauri) ou démo. */
export interface Backend {
  readonly mode: "tauri" | "demo";
  sessionState(): Promise<SessionState>;
  roomsSnapshot(): Promise<RoomsUpdate>;
  login(homeserver: string): Promise<void>;
  cancelLogin(): Promise<void>;
  recover(key: string): Promise<void>;
  skipRecovery(): Promise<void>;
  /** Vérification depuis un autre appareil, par comparaison d'emojis. */
  verificationStart(): Promise<void>;
  verificationConfirm(): Promise<void>;
  verificationMismatch(): Promise<void>;
  verificationCancel(): Promise<void>;
  logout(): Promise<void>;
  timelineOpen(roomId: string, threadRoot: string | null): Promise<void>;
  timelineClose(roomId: string, threadRoot: string | null): Promise<void>;
  timelinePaginate(roomId: string, threadRoot: string | null): Promise<boolean>;
  sendMessage(roomId: string, threadRoot: string | null, body: string): Promise<void>;
  toggleReaction(roomId: string, threadRoot: string | null, eventId: string, key: string): Promise<void>;
  markRead(roomId: string): Promise<void>;
  browse(spaceId: string): Promise<BrowseItem[]>;
  join(roomId: string, via: string[]): Promise<void>;
  leave(roomId: string): Promise<void>;
  /** Pastille sur l'icône de l'application (Mac) : mentions et messages directs non lus. */
  setBadge?(count: number): Promise<void>;
  /** Création de canal : pour l'instant dans la démo seulement. */
  createChannel?(input: NewChannel): Promise<string>;
  /** Abonnement aux événements ; résolu une fois les écouteurs en place. */
  on(handlers: BackendEvents): Promise<() => void>;
}
