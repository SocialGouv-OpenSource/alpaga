// Textes lus par les lecteurs d’écran (#134) : quels messages sont annoncés,
// et comment.

import { describe, expect, it } from "vitest";
import { arrivalPlace, arrivals, arrivalsText, channelRowLabel, firstLook, pageTitle, sessionScreen, teamRowLabel } from "./a11y";
import type { Channel, Message } from "./types";

const NOW = Date.UTC(2026, 11, 13, 9, 0);

function msg(id: string, extra: Partial<Message> = {}): Message {
  return {
    id,
    eventId: `$${id}`,
    sender: "@karim:exemple.fr",
    senderName: "Karim Benali",
    senderAvatar: null,
    ts: NOW,
    body: `Texte ${id}`,
    html: null,
    kind: "text",
    attachment: null,
    own: false,
    highlighted: false,
    edited: false,
    reactions: [],
    thread: null,
    sendState: null,
    readers: [],
    readersCount: 0,
    ...extra,
  };
}

function channel(extra: Partial<Channel> = {}): Channel {
  return {
    id: "!canal:exemple.fr",
    teamIds: [],
    name: "migration-tchap",
    avatar: null,
    kind: "team",
    peer: null,
    external: false,
    encrypted: true,
    topic: "",
    memberCount: 12,
    unread: false,
    mentions: 0,
    unreadThreads: [],
    ...extra,
  } as Channel;
}

const ids = (list: Message[]) => list.map((m) => m.id);

describe("messages qui arrivent", () => {
  it("ce qui est là à l’ouverture n’est pas annoncé", () => {
    const items = [msg("a"), msg("b")];
    const seen = firstLook("k", items, NOW);
    expect(arrivals(seen, items)).toEqual([]);
  });

  it("un message ajouté à la fin est annoncé une seule fois", () => {
    const items = [msg("a"), msg("b")];
    const seen = firstLook("k", items, NOW);
    const next = [...items, msg("c")];
    expect(ids(arrivals(seen, next))).toEqual(["c"]);
    // Même liste (réaction, modification) : rien de nouveau.
    expect(arrivals(seen, next.map((m) => ({ ...m, edited: true })))).toEqual([]);
  });

  it("l’historique chargé plus haut n’est pas annoncé", () => {
    const items = [msg("c"), msg("d")];
    const seen = firstLook("k", items, NOW);
    const older = [msg("a", { ts: NOW - 86_400_000 }), msg("b", { ts: NOW - 86_000_000 })];
    expect(arrivals(seen, [...older, ...items])).toEqual([]);
    // Et le message suivant l’est toujours.
    expect(ids(arrivals(seen, [...older, ...items, msg("e")]))).toEqual(["e"]);
  });

  it("vos messages, les arrivées et les messages supprimés ne sont pas annoncés", () => {
    const items = [msg("a")];
    const seen = firstLook("k", items, NOW);
    const next = [
      ...items,
      msg("moi", { own: true }),
      msg("entree", { kind: "membership" }),
      msg("efface", { kind: "redacted" }),
    ];
    expect(arrivals(seen, next)).toEqual([]);
    expect(ids(arrivals(seen, [...next, msg("b")]))).toEqual(["b"]);
  });

  it("le rattrapage d’une conversation ancienne n’est pas annoncé", () => {
    const items = [msg("a", { ts: NOW - 7_200_000 })];
    const seen = firstLook("k", items, NOW);
    const next = [...items, msg("vieux", { ts: NOW - 3_600_000 }), msg("juste-avant", { ts: NOW - 5_000 })];
    expect(ids(arrivals(seen, next))).toEqual(["juste-avant"]);
  });

  it("un fil rechargé (dernier message disparu) n’annonce rien", () => {
    const seen = firstLook("k", [msg("a"), msg("b")], NOW);
    expect(arrivals(seen, [msg("x"), msg("y"), msg("z")])).toEqual([]);
    // La suite repart du nouveau dernier message.
    expect(ids(arrivals(seen, [msg("x"), msg("y"), msg("z"), msg("w")]))).toEqual(["w"]);
  });

  it("un fil vide à l’ouverture annonce le premier message", () => {
    const seen = firstLook("k", [], NOW);
    expect(ids(arrivals(seen, [msg("a")]))).toEqual(["a"]);
  });
});

describe("phrases lues", () => {
  it("auteur, lieu, début du texte", () => {
    const place = arrivalPlace(channel(), false);
    expect(arrivalsText([msg("a", { body: "Le plan est **validé**." })], place)).toEqual([
      "Karim Benali dans #migration-tchap\u00a0: Le plan est validé.",
    ]);
  });

  it("mention, fil, message direct", () => {
    expect(arrivalsText([msg("a", { highlighted: true, body: "relis ça" })], "dans #migration-tchap")).toEqual([
      "Karim Benali vous mentionne dans #migration-tchap\u00a0: relis ça",
    ]);
    expect(arrivalPlace(channel(), true)).toBe("dans le fil");
    const direct = arrivalPlace(channel({ kind: "dm", name: "Karim Benali" }), false);
    expect(arrivalsText([msg("a", { body: "Tu as deux minutes ?" })], direct)).toEqual([
      "Karim Benali\u00a0: Tu as deux minutes ?",
    ]);
  });

  it("fichier, image et texte long coupé à un mot", () => {
    expect(arrivalsText([msg("a", { kind: "file", body: "planning.pdf" })], "")).toEqual([
      "Karim Benali\u00a0: fichier planning.pdf",
    ]);
    expect(arrivalsText([msg("a", { kind: "image", body: "photo.jpg" })], "")).toEqual(["Karim Benali\u00a0: une image"]);
    const [long] = arrivalsText([msg("a", { body: "mot ".repeat(100) })], "");
    expect(long.endsWith("mot…")).toBe(true);
    expect(long.length).toBeLessThan(170);
  });

  it("plus de trois messages d’un coup : une seule phrase", () => {
    const burst = ["a", "b", "c", "d", "e"].map((id) => msg(id));
    expect(arrivalsText(burst, "dans #migration-tchap")).toEqual(["5 nouveaux messages dans #migration-tchap"]);
    expect(arrivalsText(burst, "")).toEqual(["5 nouveaux messages de Karim Benali"]);
    expect(arrivalsText(burst.slice(0, 3), "dans le fil")).toHaveLength(3);
  });
});

describe("noms des rangées", () => {
  it("le nom dit la pastille, le point, l’icône et EXT", () => {
    expect(channelRowLabel(channel(), false)).toBe("migration-tchap");
    expect(channelRowLabel(channel({ unread: true }), false)).toBe("migration-tchap, non lu");
    // Un message commencé et pas envoyé (#652).
    expect(channelRowLabel(channel({ unread: true }), false, true)).toBe("migration-tchap, brouillon, non lu");
    expect(channelRowLabel(channel({ kind: "invite", mentions: 2, unread: true }), false)).toBe(
      "migration-tchap, sur invitation, 2 mentions",
    );
    expect(channelRowLabel(channel({ kind: "forum", invited: true }), true)).toBe(
      "migration-tchap, forum public, externes autorisés, invitation à rejoindre",
    );
    // Appel de groupe en cours (#1160) : dit seulement là où la rangée le montre, même en sourdine.
    expect(channelRowLabel(channel({ callParticipants: 3 }), false)).toBe("migration-tchap");
    expect(channelRowLabel(channel({ callParticipants: 3 }), false, false, 3)).toBe(
      "migration-tchap, appel de groupe en cours, 3 participants",
    );
    expect(channelRowLabel(channel({ notify: "mute", unread: true }), false, false, 1)).toBe(
      "migration-tchap, notifications coupées, appel de groupe en cours, 1 participant",
    );
    expect(channelRowLabel(channel({ unread: true, unreadCount: 2 }), false, false, 2)).toBe(
      "migration-tchap, appel de groupe en cours, 2 participants, 2 non lus",
    );
    // Réponses dans un fil où l'on n'a pas participé (#1740) : dit là où la rangée porte leur point.
    expect(channelRowLabel(channel(), false, false, 0, true)).toBe("migration-tchap, nouvelles réponses dans un fil");
    expect(channelRowLabel(channel({ unread: true }), false, false, 0, true)).toBe("migration-tchap, non lu");
    expect(channelRowLabel(channel({ notify: "mute" }), false)).toBe("migration-tchap, notifications coupées");
    // En sourdine (#391) : ni nombre ni « non lu », seulement les mentions.
    expect(channelRowLabel(channel({ notify: "mute", unread: true, unreadCount: 3 }), false)).toBe(
      "migration-tchap, notifications coupées",
    );
    expect(channelRowLabel(channel({ notify: "mute", unread: true, mentions: 2 }), false)).toBe(
      "migration-tchap, notifications coupées, 2 mentions",
    );
  });

  it("le nombre de non-lus, quand le moteur le donne ; les mentions d’abord (#358)", () => {
    expect(channelRowLabel(channel({ unread: true, unreadCount: 1 }), false)).toBe("migration-tchap, 1 non lu");
    expect(channelRowLabel(channel({ unread: true, unreadCount: 150 }), false)).toBe("migration-tchap, 150 non lus");
    expect(channelRowLabel(channel({ unread: true, unreadCount: 3, mentions: 1 }), false)).toBe(
      "migration-tchap, 1 mention",
    );
    // Réponses de fil seules, ou salon marqué non lu : pas de nombre.
    expect(channelRowLabel(channel({ unread: true, unreadCount: 0 }), false)).toBe("migration-tchap, non lu");
  });

  it("conversation privée : ses messages non lus, que compte la pastille rouge (#491)", () => {
    const dm = (extra: Partial<Channel>) => channelRowLabel(channel({ name: "Marie Lefèvre", kind: "dm", ...extra }), false);
    expect(dm({})).toBe("Marie Lefèvre");
    expect(dm({ unread: true, unreadCount: 3 })).toBe("Marie Lefèvre, 3 non lus");
    expect(dm({ kind: "group", unread: true, unreadCount: 1 })).toBe("Marie Lefèvre, 1 non lu");
    // Jamais moins que ses mentions.
    expect(dm({ unread: true, unreadCount: 1, mentions: 2 })).toBe("Marie Lefèvre, 2 non lus");
    // Marquée non lue, sans message compté : « non lu », sans annoncer de message (un point).
    expect(dm({ unread: true, unreadCount: 0 })).toBe("Marie Lefèvre, non lu");
    // Une réponse de fil ne compte pas (#502) : marquée non lue, elle se dit sans nombre.
    expect(dm({ unread: true, unreadCount: 0, unreadThreads: ["$fil"] })).toBe("Marie Lefèvre, non lu");
    // Un canal réglé sur « Tous les messages » se dit comme un canal : ses mentions, sinon
    // ses non-lus. Une conversation réglée sur les mentions aussi.
    expect(channelRowLabel(channel({ notify: "all", unread: true, unreadCount: 4 }), false)).toBe(
      "migration-tchap, 4 non lus",
    );
    expect(channelRowLabel(channel({ notify: "all", unread: true, unreadCount: 4, mentions: 1 }), false)).toBe(
      "migration-tchap, 1 mention",
    );
    expect(dm({ notify: "mentions", unread: true, unreadCount: 3, mentions: 1 })).toBe("Marie Lefèvre, 1 mention");
    expect(dm({ notify: "mentions", unread: true, unreadCount: 3 })).toBe("Marie Lefèvre, 3 non lus");
    // En sourdine : les mentions seules.
    expect(dm({ notify: "mute", unread: true, unreadCount: 3 })).toBe("Marie Lefèvre, notifications coupées");
    // Une invitation n’a pas de messages à compter.
    expect(dm({ invited: true, unread: true })).toBe("Marie Lefèvre, invitation à rejoindre");
  });

  it("équipes du rail", () => {
    expect(teamRowLabel("Projet Atlas", 0, false)).toBe("Projet Atlas");
    expect(teamRowLabel("Projet Atlas", 0, true)).toBe("Projet Atlas, non lu");
    expect(teamRowLabel("Projet Atlas", 1, true)).toBe("Projet Atlas, 1 mention");
  });
});

describe("titre de la page (RGAA 8.6)", () => {
  it("l’écran, puis l’app ; l’app seule sans écran", () => {
    expect(pageTitle("#général")).toBe("#général – Alpaga");
    expect(pageTitle(undefined)).toBe("Alpaga");
  });
  it("les écrans sans session ont le titre de leur h1", () => {
    expect(sessionScreen("loggedOut")).toBe("Connexion");
    expect(sessionScreen("loggingIn")).toBe("Connexion en cours");
    expect(sessionScreen("needsRecovery")).toBe("Vérifiez cette session");
    expect(sessionScreen("loading")).toBeUndefined();
  });
});
