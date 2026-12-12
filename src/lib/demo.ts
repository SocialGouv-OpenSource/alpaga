// Moteur de démonstration : mêmes écrans, données fictives, aucun réseau.

import type {
  Backend,
  BackendEvents,
  BrowseItem,
  Channel,
  Message,
  NewChannel,
  SessionState,
  Team,
  ThreadInfo,
} from "./types";
import { SAS_EMOJIS } from "./sas";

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

const TEAMS: Team[] = [
  { id: "!dn:demo", name: "Direction du numérique", memberCount: 186, canAddChannels: true },
  { id: "!atlas:demo", name: "Projet Atlas", memberCount: 34, canAddChannels: true },
  { id: "!dev:demo", name: "Communauté dev", memberCount: 152, canAddChannels: false },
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
    favourite: false,
    lowPriority: false,
    invited: false,
    order: 0,
    ...seed,
  };
}

const DN = ["!dn:demo"];
const ATLAS = ["!atlas:demo"];
const DEV = ["!dev:demo"];

function joinedChannels(): Channel[] {
  return [
    channel({ id: "produit", teamIds: DN, name: "équipe-produit", kind: "invite", favourite: true, unread: true, mentions: 2, topic: "Roadmap, démos et arbitrages produit", memberCount: 9 }),
    channel({ id: "migration", teamIds: DN, name: "migration-tchap", kind: "team", category: "Migration Mattermost", topic: "Bascule Mattermost → Tchap : planning, questions, entraide", memberCount: 42 }),
    channel({ id: "support", teamIds: DN, name: "support-utilisateurs", kind: "team", category: "Migration Mattermost", unread: true, topic: "Questions des agents sur leurs outils", memberCount: 64 }),
    channel({ id: "general", teamIds: DN, name: "général", kind: "team", topic: "Informations de la direction", memberCount: 186 }),
    channel({ id: "annonces", teamIds: DN, name: "annonces", kind: "team", unread: true, topic: "Annonces officielles", memberCount: 186 }),
    channel({ id: "incidents", teamIds: DN, name: "incidents-prod", kind: "invite", unread: true, mentions: 1, topic: "Incidents de production et astreinte", memberCount: 14 }),
    channel({ id: "presta", teamIds: DN, name: "prestataires", kind: "invite", external: true, topic: "Échanges avec les prestataires", memberCount: 11 }),
    channel({ id: "cafe", teamIds: DN, name: "café", kind: "team", topic: "Hors sujet bienvenu", memberCount: 97 }),
    channel({ id: "atlas-gen", teamIds: ATLAS, name: "atlas-général", kind: "team", topic: "Projet Atlas : informations générales", memberCount: 28 }),
    channel({ id: "atlas-dev", teamIds: ATLAS, name: "atlas-dev", kind: "team", unread: true, topic: "Développement et revues de code", memberCount: 12 }),
    channel({ id: "atlas-copil", teamIds: ATLAS, name: "atlas-copil", kind: "invite", external: true, topic: "Comité de pilotage avec les partenaires", memberCount: 8 }),
    channel({ id: "dev-gen", teamIds: DEV, name: "dev-général", kind: "team", topic: "Communauté des développeurs", memberCount: 140 }),
    channel({ id: "dev-front", teamIds: DEV, name: "front-end", kind: "team", unread: true, topic: "Interfaces, accessibilité, performances", memberCount: 61 }),
    channel({ id: "dev-ops", teamIds: DEV, name: "ops-ci", kind: "team", topic: "Intégration continue, déploiements, observabilité", memberCount: 44 }),
    channel({ id: "dm-ml", peer: "@ml:demo", name: "Marie Lefèvre", kind: "dm", favourite: true, unread: true, mentions: 1, order: 1 }),
    channel({ id: "dm-kb", peer: "@kb:demo", name: "Karim Benali", kind: "dm", order: 2 }),
    channel({ id: "dm-grp", name: "Sophie Martin, Luc Petit", kind: "group", memberCount: 3, order: 3 }),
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

function todayAt(hhmm: string): number {
  const [h, m] = hhmm.split(":").map(Number);
  const d = new Date();
  d.setHours(h, m, 0, 0);
  return d.getTime();
}

function message(id: string, who: string, at: string, body: string, reactions: [string, number][] = []): Message {
  return {
    id,
    eventId: `$${id}`,
    sender: who === "me" ? ME : `@${who}:demo`,
    senderName: PEOPLE[who],
    ts: todayAt(at),
    body,
    kind: "text",
    own: who === "me",
    highlighted: body.includes("@vous"),
    edited: false,
    reactions: reactions.map(([key, count]) => ({ key, count, mine: false })),
    thread: null,
    sendState: null,
  };
}

function seedMessages(): Record<string, Message[]> {
  return {
    migration: [
      message("m1", "jm", "09:12", "Bonjour à tous ! Les créations de canaux Mattermost sont gelées depuis ce matin. Les canaux actifs seront recréés dans l’espace de la direction d’ici vendredi.", [["👍", 12], ["✅", 5]]),
      message("m2", "kb", "09:20", "Pour les notifications GitLab et Sentry, on passe par un bot dédié. Elles arriveront toujours dans #incidents-prod."),
      message("m3", "sm", "09:31", "Canaux à migrer en priorité :\n- équipe-produit\n- incidents-prod\n- support-utilisateurs", [["✅", 3]]),
      message("m4", "tg", "10:05", "Les prestataires gardent-ils leur accès ?"),
      message("m5", "jm", "10:07", "Oui : ils rejoignent les canaux ouverts aux externes, sur invitation nominative."),
    ],
    produit: [
      message("p1", "sm", "08:55", "Démo vendredi 14 h : qui présente le nouveau parcours de création de canal ?"),
      message("p2", "ml", "09:02", "Backlog mis à jour : la recherche dans les salons chiffrés passe en **priorité 1**.", [["👍", 4]]),
    ],
    incidents: [
      message("i1", "kb", "08:47", "Pic d’erreurs 502 sur l’API de prise de rendez-vous depuis 8 h 40.\n```\nupstream timed out (110: Connection timed out) while reading response header\n```"),
      message("i2", "kb", "11:30", "Retour à la normale. Merci à tous pour la réactivité.", [["✅", 6]]),
    ],
    general: [message("g1", "nh", "08:30", "Rappel : séminaire de direction le 18 décembre. Programme dans #annonces.")],
    annonces: [
      message("a1", "jm", "08:00", "À partir du 5 janvier, Tchap devient la messagerie de la direction. Mattermost passera en lecture seule le même jour."),
    ],
    "dm-ml": [message("d1", "ml", "10:20", "Tu as cinq minutes pour un point sur la migration ?")],
    "atlas-dev": [message("x1", "lp", "09:48", "Revue de code ouverte sur le module d’import. Qui peut regarder avant midi ?")],
    "dev-front": [
      message("f1", "tg", "10:12", "Retour d’expérience jeudi sur les tests d’accessibilité automatisés, 30 minutes en visio."),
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
      message("p1r1", "tg", "09:05", "Je peux m’en charger si la maquette est prête jeudi."),
      message("p1r2", "sm", "09:10", "@vous tu peux relire la maquette avant jeudi ?"),
    ],
    $i1: [
      message("i1r1", "lp", "08:52", "Le pod redémarre en boucle, je regarde."),
      message("i1r2", "lp", "09:30", "Corrigé : quota mémoire relevé, surveillance renforcée jusqu’à midi."),
      message("i1r3", "kb", "11:32", "@vous incident clos, post-mortem demain 10 h."),
    ],
  };
}

export function createDemoBackend(): Backend {
  let handlers: BackendEvents | null = null;
  let session: SessionState = { kind: "ready", userId: ME, displayName: "Vous", verified: true };
  const channels = joinedChannels();
  const browseOnly = browseOnlyChannels();
  const messages = seedMessages();
  const replies = seedReplies();
  let counter = 0;

  const later = (fn: () => void) => window.setTimeout(fn, 0);
  const snapshot = () => ({ teams: TEAMS, channels: channels.map((c) => ({ ...c })) });
  const emitRooms = () => handlers?.rooms(snapshot());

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

  function emitTimeline(roomId: string, threadRoot: string | null) {
    const items = threadRoot
      ? [findRoot(roomId, threadRoot), ...(replies[threadRoot] ?? [])].filter((m): m is Message => !!m)
      : (messages[roomId] ?? []).map((m) => ({ ...m, thread: threadInfo(m.eventId) }));
    handlers?.timeline({ roomId, threadRoot, items: items.map((m) => ({ ...m })), atStart: true });
  }

  function findMessage(roomId: string, eventId: string): Message | undefined {
    return findRoot(roomId, eventId) ?? Object.values(replies).flat().find((m) => m.eventId === eventId);
  }

  return {
    mode: "demo",
    sessionState: async () => session,
    roomsSnapshot: async () => snapshot(),
    login: async () => {},
    cancelLogin: async () => {},
    recover: async () => {},
    skipRecovery: async () => {},
    verificationStart: async () => {
      stopVerify();
      step(0, () => handlers?.verification({ stage: "requested" }));
      step(1800, () => handlers?.verification({ stage: "accepted" }));
      step(2600, () => handlers?.verification({ stage: "emojis", emojis: randomEmojis() }));
    },
    verificationConfirm: async () => {
      stopVerify();
      handlers?.verification({ stage: "confirmed" });
      step(1200, () => handlers?.verification({ stage: "done" }));
      step(2400, () => {
        session = { kind: "ready", userId: ME, displayName: "Vous", verified: true };
        handlers?.session(session);
      });
    },
    verificationMismatch: async () => {
      stopVerify();
      handlers?.verification({
        stage: "cancelled",
        reason: "Les emojis ne correspondaient pas : par sécurité, la vérification est annulée.",
      });
    },
    verificationCancel: async () => stopVerify(),
    logout: async () => {
      session = { kind: "loggedOut", error: null };
      later(() => handlers?.session(session));
    },
    timelineOpen: async (roomId, threadRoot) => {
      later(() => {
        emitTimeline(roomId, threadRoot);
        // Les fils du canal sont « chargés » aussi : mentions et recherche les voient.
        if (!threadRoot)
          (messages[roomId] ?? []).forEach((m) => m.eventId && replies[m.eventId] && emitTimeline(roomId, m.eventId));
      });
    },
    timelineClose: async () => {},
    timelinePaginate: async () => true,
    sendMessage: async (roomId, threadRoot, body) => {
      const sent: Message = {
        ...message(`me${++counter}`, "me", "00:00", body),
        ts: Date.now(),
        highlighted: false,
      };
      if (threadRoot) (replies[threadRoot] ??= []).push(sent);
      else (messages[roomId] ??= []).push(sent);
      later(() => {
        emitTimeline(roomId, null);
        if (threadRoot) emitTimeline(roomId, threadRoot);
      });
    },
    toggleReaction: async (roomId, threadRoot, eventId, key) => {
      const target = findMessage(roomId, eventId);
      if (!target) return;
      const existing = target.reactions.find((r) => r.key === key);
      if (!existing) target.reactions = [...target.reactions, { key, count: 1, mine: true }];
      else if (existing.mine)
        target.reactions = target.reactions
          .map((r) => (r.key === key ? { ...r, count: r.count - 1, mine: false } : r))
          .filter((r) => r.count > 0);
      else target.reactions = target.reactions.map((r) => (r.key === key ? { ...r, count: r.count + 1, mine: true } : r));
      later(() => {
        emitTimeline(roomId, null);
        if (threadRoot) emitTimeline(roomId, threadRoot);
      });
    },
    markRead: async (roomId) => {
      const target = channels.find((c) => c.id === roomId);
      if (target && (target.unread || target.mentions)) {
        target.unread = false;
        target.mentions = 0;
        later(emitRooms);
      }
    },
    browse: async (spaceId): Promise<BrowseItem[]> =>
      [...channels, ...browseOnly]
        .filter((c) => c.teamIds.includes(spaceId) && c.kind === "team")
        .map((c) => ({
          id: c.id,
          name: c.name,
          topic: c.topic,
          memberCount: c.memberCount,
          joined: channels.includes(c),
          kind: "team" as const,
          via: [],
        })),
    join: async (roomId) => {
      const index = browseOnly.findIndex((c) => c.id === roomId);
      if (index >= 0) {
        channels.push({ ...browseOnly[index], memberCount: browseOnly[index].memberCount + 1 });
        browseOnly.splice(index, 1);
        later(emitRooms);
      }
    },
    leave: async (roomId) => {
      const index = channels.findIndex((c) => c.id === roomId);
      if (index >= 0) {
        browseOnly.push(channels[index]);
        channels.splice(index, 1);
        later(emitRooms);
      }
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
          topic: input.topic,
          memberCount: 1,
          order: 0,
        }),
      );
      messages[id] = [];
      later(emitRooms);
      return id;
    },
    on: async (next) => {
      handlers = next;
      return () => {
        if (handlers === next) handlers = null;
      };
    },
  };
}
