// Commandes « / » (#742) : chaque commande marche ou dit pourquoi elle ne peut pas, et rien ne
// part comme texte par erreur. Ici, un faux moteur note les appels du store.

import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { Backend, BackendEvents, BrowseItem, Channel, Draft, Message } from "./types";

const ROOM = "!canal:exemple.org";
const OTHER = "!autre:exemple.org";
const PERSON = "@marie:exemple.org";
const DIRECT = "!directe:exemple.org";

let events: BackendEvents | null = null;
let channels: Channel[] = [];
/** Appels du store au moteur, avec leurs arguments. */
const calls: unknown[][] = [];
/** Ce que le moteur attend avant de refuser un message ; null : il les prend. */
let refusal: Promise<void> | null = null;
/** Ce que chacun des prochains messages attend avant d'être pris, dans l'ordre. */
const turns: Promise<void>[] = [];
const note =
  (name: string, result?: unknown) =>
  async (...args: unknown[]) => {
    calls.push([name, ...args]);
    if (refusal && name.startsWith("send")) {
      await refusal;
      throw new Error("refusé");
    }
    if (name.startsWith("send")) await turns.shift();
    return result;
  };

/** Brouillons rangés par le moteur : ce que l'app retrouverait si elle s'arrêtait maintenant. */
const stored = new Map<string, Draft>();
/** La conversation directe avec PERSON, si elle existe. */
let direct: string | null = null;
/** Ce que la création d'une conversation attend. */
let creating: Promise<void> | null = null;
/** Ce que l'ouverture d'un canal attend. */
let opening: Promise<void> | null = null;
/** Ce que la lecture d'un brouillon rangé attend. */
let loading: Promise<void> | null = null;

const browsed: BrowseItem[] = [
  { id: OTHER, name: "Annonces", avatar: null, topic: "", memberCount: 3, joined: false, kind: "team", via: [] },
];

vi.mock("./demo", () => ({
  createDemoBackend: (): Backend =>
    new Proxy(
      {
        mode: "demo",
        on: async (next: BackendEvents) => {
          events = next;
          return () => {};
        },
        sessionState: async () => ({ kind: "ready", userId: "@moi:exemple.org", displayName: "Moi", avatar: null, verified: true }),
        roomsSnapshot: async () => ({ teams: [], channels, sections: [], sectionOrder: [] }),
        threadsParticipated: async () => ({ items: [], loading: false }),
        savedMessages: async () => [],
        sendMessage: note("sendMessage"),
        sendEmote: note("sendEmote"),
        editMessage: note("editMessage"),
        setNotifyMode: note("setNotifyMode"),
        browse: note("browse", browsed),
        join: note("join"),
        invite: note("invite"),
        updateRoomSettings: note("updateRoomSettings"),
        directRoom: async (...args: unknown[]) => {
          calls.push(["directRoom", ...args]);
          return direct;
        },
        timelineOpen: async () => opening,
        startDirect: async (...args: unknown[]) => {
          calls.push(["startDirect", ...args]);
          if (refusal) throw new Error("refusé");
          await creating;
          return DIRECT;
        },
        draftLoad: async (roomId: string, threadRoot: string | null) => {
          await loading;
          return stored.get(`${roomId}|${threadRoot}`) ?? null;
        },
        draftSave: async (roomId: string, threadRoot: string | null, draft: Draft | null) => {
          if (draft) stored.set(`${roomId}|${threadRoot}`, draft);
          else stored.delete(`${roomId}|${threadRoot}`);
        },
      } as Record<string, unknown>,
      { get: (target, name: string) => (name in target ? target[name] : async () => undefined) },
    ) as unknown as Backend,
}));

const store = await import("./store");
const { enterDemo, getState, onSession, openChannel, send, setDraft } = store;

const channel = (id: string, over: Partial<Channel> = {}): Channel => ({
  id,
  teamIds: [],
  name: id,
  avatar: null,
  kind: "team",
  peer: null,
  external: null,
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
  ...over,
});

/** Tape `text` dans la zone de saisie du canal, puis l'envoie. */
async function type(text: string) {
  setDraft(ROOM, text);
  await send(ROOM, null, text);
  await vi.advanceTimersByTimeAsync(10);
}
const names = () => calls.map((c) => c[0]);

describe("commandes « / » (#742)", () => {
  beforeEach(async () => {
    vi.useFakeTimers();
    vi.stubGlobal("window", globalThis);
    vi.stubGlobal("document", { hasFocus: () => true });
    channels = [channel(ROOM, { name: "général", topic: "Ancienne" })];
    const started = enterDemo();
    await vi.advanceTimersByTimeAsync(2_000);
    await started;
    await openChannel(ROOM);
    calls.length = 0;
  });

  afterEach(() => {
    refusal = null;
    turns.length = 0;
    stored.clear();
    loading = null;
    opening = null;
    creating = null;
    direct = null;
    vi.clearAllTimers();
    vi.useRealTimers();
    vi.unstubAllGlobals();
  });

  /** Le prochain message attend ; rend ce qui le fait entrer dans la conversation, ou refuser. */
  const held = () => {
    let take = () => {};
    let refuse = (_: Error) => {};
    turns.push(new Promise<void>((resolve, reject) => ([take, refuse] = [resolve, reject])));
    return { take: () => take(), refuse: () => refuse(new Error("refusé")) };
  };

  it("/me : une action, pas un message", async () => {
    await type("/me arrive dans 5 minutes");
    expect(calls).toEqual([["sendEmote", ROOM, null, "arrive dans 5 minutes", null]]);
    expect(getState().drafts[ROOM]).toBe("");
  });

  it("/me : une personne choisie et « @room » partent comme des mentions, pas dans du code (#1843)", async () => {
    store.setState({ mentionRefs: { [ROOM]: [{ label: "@Marie Lefèvre", userId: "@marie:exemple.fr" }] } });
    await type("/me salue @Marie Lefèvre et @room");
    await type("/me explique `@room`");
    const link = "[Marie Lefèvre](<https://matrix.to/#/@marie:exemple.fr>)";
    const mentions = { plain: "salue @Marie Lefèvre et @room", userIds: ["@marie:exemple.fr"], room: true };
    expect(calls).toEqual([
      ["sendEmote", ROOM, null, `salue ${link} et @room`, mentions],
      ["sendEmote", ROOM, null, "explique `@room`", null],
    ]);
  });

  it("/me sans action : rien ne part, le texte reste, et la raison s'affiche", async () => {
    await type("/me");
    expect(calls).toEqual([]);
    expect(getState().drafts[ROOM]).toBe("/me");
    expect(getState().toast).toMatch(/après \/me/);
  });

  it("envoi en cours (#1631) : dit après une demi-seconde, annoncé une fois après deux, compté, et parti à la fin", async () => {
    const [first, second] = [held(), held()];
    const one = send(ROOM, null, "Bonjour");
    await vi.advanceTimersByTimeAsync(store.SENDING_SHOWN - 1);
    expect(getState().sending).toEqual({});
    await vi.advanceTimersByTimeAsync(1);
    expect(getState().sending).toEqual({ [ROOM]: 1 });
    expect(getState().spoken).toBeNull();
    await vi.advanceTimersByTimeAsync(store.SENDING_SPOKEN - store.SENDING_SHOWN);
    expect(getState().spoken).toBe("Envoi en cours…");
    await vi.advanceTimersByTimeAsync(6_000);
    expect(getState().spoken).toBeNull();

    // Le second change le nombre affiché, sans nouvelle annonce.
    const two = send(ROOM, null, "La suite");
    await vi.advanceTimersByTimeAsync(store.SENDING_SPOKEN);
    expect(getState().sending).toEqual({ [ROOM]: 2 });
    expect(getState().spoken).toBeNull();
    first.take();
    await one;
    expect(getState().sending).toEqual({ [ROOM]: 1 });
    second.refuse();
    await two;
    expect(getState().sending).toEqual({});
    expect(getState().toast).toBe("Message non envoyé\u00a0: refusé");
  });

  it("envoi rapide (#1631) : rien ne s'affiche, ni avant ni après", async () => {
    const { take } = held();
    const sending = send(ROOM, null, "Bonjour");
    await vi.advanceTimersByTimeAsync(store.SENDING_SHOWN - 1);
    take();
    await sending;
    await vi.advanceTimersByTimeAsync(5_000);
    expect(getState().sending).toEqual({});
  });

  it("envoi en cours dans un fil (#1631) : pas sous la zone de saisie du canal", async () => {
    const { take } = held();
    const sending = send(ROOM, "$racine", "Bonjour");
    await vi.advanceTimersByTimeAsync(store.SENDING_SHOWN);
    expect(getState().sending).toEqual({ [store.tlKey(ROOM, "$racine")]: 1 });
    take();
    await sending;
    expect(getState().sending).toEqual({});
  });

  it.each([
    ["déjà dit", 500],
    ["pas encore dit", 100],
  ])("envoi en cours, %s, au changement de compte (#1631) : rien ne passe au suivant", async (_, elapsed) => {
    const { take } = held();
    const sending = send(ROOM, null, "Bonjour");
    await vi.advanceTimersByTimeAsync(elapsed);
    onSession({ kind: "loggedOut", error: null });
    onSession({ kind: "ready", userId: "@suivant:exemple.org", displayName: "Suivant", avatar: null, verified: true });
    expect(getState().sending).toEqual({});
    await vi.advanceTimersByTimeAsync(5_000);
    expect(getState().sending).toEqual({});
    take();
    await sending;
    expect(getState().sending).toEqual({});
  });

  it("commande inconnue : rien ne part, le texte reste", async () => {
    await type("/statut en réunion");
    expect(calls).toEqual([]);
    expect(getState().drafts[ROOM]).toBe("/statut en réunion");
    expect(getState().toast).toMatch(/Commande inconnue.*\/statut/);
  });

  it.each([
    ["un message", "Bonjour"],
    ["une action", "/me arrive"],
  ])("%s refusé après coup : son texte revient, devant ce qui s'est tapé depuis (#1631)", async (_, text) => {
    let refuse = () => {};
    refusal = new Promise((resolve) => (refuse = resolve));
    setDraft(ROOM, text);
    const sending = send(ROOM, null, text);
    await vi.advanceTimersByTimeAsync(10);
    expect(getState().drafts[ROOM]).toBe("");
    setDraft(ROOM, "La suite");
    refuse();
    await sending;
    // Un avis répété s'efface 100 ms avant de revenir (`notify`).
    await vi.advanceTimersByTimeAsync(200);
    expect(getState().drafts[ROOM]).toBe(`${text}\n\nLa suite`);
    expect(getState().toast).toBe("Message non envoyé\u00a0: refusé");
  });

  it("deux messages refusés de suite reviennent dans leur ordre, avec leurs mentions et la première citation (#1631)", async () => {
    const mention = (name: string) => ({ label: `@${name}`, userId: `@${name.toLowerCase()}:exemple.org` });
    const quoted = (eventId: string) =>
      ({ eventId, senderName: "Marie", body: "Extrait", kind: "text", sendState: null }) as Message;
    vi.stubGlobal("document", { hasFocus: () => true, querySelector: () => null });
    vi.stubGlobal("CSS", { escape: (text: string) => text });
    const [first, second] = [held(), held()];
    const go = (text: string, name: string, cited: string) => {
      store.setDraft(ROOM, text);
      store.addMention(ROOM, mention(name), false);
      store.startReply(ROOM, null, quoted(cited));
      return send(ROOM, null, text);
    };
    const one = go("Un @Anne", "Anne", "$un");
    const two = go("Deux @Bruno", "Bruno", "$deux");
    setDraft(ROOM, "Trois @Chloe");
    store.addMention(ROOM, mention("Chloe"), false);
    first.refuse();
    await one;
    second.refuse();
    await two;
    expect(getState().drafts[ROOM]).toBe("Un @Anne\n\nDeux @Bruno\n\nTrois @Chloe");
    expect(getState().mentionRefs[ROOM].map((ref) => ref.label).sort()).toEqual(["@Anne", "@Bruno", "@Chloe"]);
    expect(getState().replying[ROOM]?.eventId).toBe("$un");
  });

  it("un texte revenu puis continué est à l'agent : le refus suivant passe devant, sans le couper (#1631)", async () => {
    const [first, second] = [held(), held()];
    const one = send(ROOM, null, "Oui");
    const two = send(ROOM, null, "Bonjour");
    first.refuse();
    await one;
    expect(getState().drafts[ROOM]).toBe("Oui");
    setDraft(ROOM, "Oui, merci");
    second.refuse();
    await two;
    expect(getState().drafts[ROOM]).toBe("Bonjour\n\nOui, merci");
  });

  it("refusé après un changement de compte : le texte ne passe pas au compte suivant (#1631)", async () => {
    let refuse = () => {};
    refusal = new Promise((resolve) => (refuse = resolve));
    setDraft(ROOM, "Bonjour");
    const sending = send(ROOM, null, "Bonjour");
    await vi.advanceTimersByTimeAsync(10);
    onSession({ kind: "loggedOut", error: null });
    onSession({ kind: "ready", userId: "@suivant:exemple.org", displayName: "Suivant", avatar: null, verified: true });
    refuse();
    await sending;
    expect(getState().drafts[ROOM] ?? "").toBe("");
  });

  /** Le texte que la zone de saisie retrouverait si l'app s'arrêtait maintenant. */
  const keptText = async () => {
    await vi.advanceTimersByTimeAsync(0);
    return stored.get(`${ROOM}|null`)?.text ?? null;
  };

  it("app arrêtée pendant l'attente (#1651) : le texte est gardé, sans se montrer, puis oublié une fois pris", async () => {
    const [first, second] = [held(), held()];
    const mention = { label: "@Marie", userId: PERSON };
    setDraft(ROOM, "Un @Marie");
    store.addMention(ROOM, mention, false);
    const one = send(ROOM, null, "Un @Marie");
    expect(await keptText()).toBe("Un @Marie");
    expect(stored.get(`${ROOM}|null`)?.html).toContain(PERSON);
    // Ni dans la zone de saisie, ni dans « Brouillons », ni au crayon du canal.
    expect(getState().drafts[ROOM]).toBe("");
    expect(store.draftList(getState())).toEqual([]);
    expect(store.hasDraft(getState(), ROOM)).toBe(false);

    const two = send(ROOM, null, "Deux");
    expect(await keptText()).toBe("Un @Marie\n\nDeux");
    setDraft(ROOM, "En train de taper");
    await vi.advanceTimersByTimeAsync(600);
    expect(await keptText()).toBe("Un @Marie\n\nDeux\n\nEn train de taper");

    first.take();
    await one;
    expect(await keptText()).toBe("Deux\n\nEn train de taper");
    second.take();
    await two;
    expect(await keptText()).toBe("En train de taper");
    expect(getState().drafts[ROOM]).toBe("En train de taper");
    expect(names()).toEqual(["sendMessage", "sendMessage"]);
  });

  it("un message refusé pendant que le suivant attend (#1651) : les deux sont gardés, dans leur ordre", async () => {
    const [first, second] = [held(), held()];
    const [one, two] = [send(ROOM, null, "Un"), send(ROOM, null, "Deux")];
    first.refuse();
    await one;
    await vi.advanceTimersByTimeAsync(600);
    expect(getState().drafts[ROOM]).toBe("Un");
    expect(await keptText()).toBe("Un\n\nDeux");
    second.refuse();
    await two;
    await vi.advanceTimersByTimeAsync(600);
    expect(getState().drafts[ROOM]).toBe("Un\n\nDeux");
    expect(await keptText()).toBe("Un\n\nDeux");
  });

  it.each(["/me arrive", "/me arrive ", "//me en toutes lettres"])("%s (#1651) : gardé et rendu comme il a été tapé", async (text) => {
    const { refuse } = held();
    setDraft(ROOM, text);
    const sending = send(ROOM, null, text);
    expect(await keptText()).toBe(text);
    refuse();
    await sending;
    expect(getState().drafts[ROOM]).toBe(text);
  });

  it.each([
    ["une commande", "/visio"],
    ["l'envoi des fichiers joints", "Voici le compte rendu"],
  ])("erreur imprévue dans %s (#1651) : le texte revient, et ne reste pas gardé à part", async (_, text) => {
    const panne = () => {
      throw new Error("imprévu");
    };
    vi.stubGlobal("crypto", { getRandomValues: panne, randomUUID: panne });
    if (text !== "/visio") {
      const file = { get size() { return panne(); } } as unknown as File;
      const joined = { id: "f1", file, preview: null, width: null, height: null, percent: 0, error: null, errorTitle: null };
      store.setState({ composerFiles: { [ROOM]: [{ ...joined, state: "ready" }] } });
    }
    setDraft(ROOM, text);
    await send(ROOM, null, text);
    expect(calls).toEqual([]);
    expect(getState().drafts[ROOM]).toBe(text);
    // L'agent l'efface : rien n'en reste.
    setDraft(ROOM, "");
    expect(await keptText()).toBeNull();
    store.setState({ composerFiles: {} });
  });

  it("pris après un changement de compte (#1651) : le brouillon gardé du suivant ne bouge pas", async () => {
    const { take } = held();
    const sending = send(ROOM, null, "Bonjour");
    await vi.advanceTimersByTimeAsync(10);
    onSession({ kind: "loggedOut", error: null });
    stored.set(`${ROOM}|null`, { text: "Du suivant", html: null });
    onSession({ kind: "ready", userId: "@suivant:exemple.org", displayName: "Suivant", avatar: null, verified: true });
    // Son brouillon est encore en cours de lecture : rien ne doit l'effacer.
    let read = () => {};
    loading = new Promise((resolve) => (read = resolve));
    events?.rooms({ teams: [], channels, sections: [], sectionOrder: [] });
    take();
    await sending;
    expect(await keptText()).toBe("Du suivant");
    read();
    await vi.advanceTimersByTimeAsync(0);
    expect(getState().drafts[ROOM]).toBe("Du suivant");
  });

  it("« // » envoie le texte avec un seul « / »", async () => {
    await type("//me reste du texte");
    expect(names()).toEqual(["sendMessage"]);
    expect(calls[0][3]).toBe("/me reste du texte");
  });

  it("/shrug : le message suivi du haussement d'épaules", async () => {
    await type("/shrug tant pis");
    expect(names()).toEqual(["sendMessage"]);
    expect(calls[0][3]).toBe("tant pis ¯\\\\\\_(ツ)\\_/¯");
  });

  it("/mute coupe les notifications du canal, puis les rétablit", async () => {
    await type("/mute");
    expect(calls).toEqual([["setNotifyMode", ROOM, "mute"]]);
    channels = [channel(ROOM, { name: "général", notify: "mute" })];
    events?.rooms({ teams: [], channels, sections: [], sectionOrder: [] });
    calls.length = 0;
    await type("/mute");
    expect(calls).toEqual([["setNotifyMode", ROOM, null]]);
  });

  it("/visio pose dans le canal le lien d'une nouvelle salle Visio (#840)", async () => {
    await type("/visio");
    expect(names()).toEqual(["sendMessage"]);
    expect(calls[0].slice(1, 3)).toEqual([ROOM, null]);
    expect(calls[0][3]).toMatch(/^Réunion Visio\u00a0: rejoignez la salle https:\/\/visio\.numerique\.gouv\.fr\/[a-z]{3}-[a-z]{4}-[a-z]{3}$/);
    expect(getState().drafts[ROOM]).toBe("");
    // Une autre salle à chaque fois.
    await type("/visio");
    expect(calls[1][3]).not.toBe(calls[0][3]);
  });

  it("/header change la description, le nom reste", async () => {
    await type("/header Points du lundi");
    expect(calls).toEqual([["updateRoomSettings", ROOM, "général", "Points du lundi"]]);
  });

  it("/join rejoint un canal de l'équipe par son nom", async () => {
    await type("/join annonces");
    expect(calls).toEqual([["browse", getState().teamId], ["join", OTHER, []]]);
  });

  it("/join d'un canal introuvable dit pourquoi", async () => {
    await type("/join nulle-part");
    expect(names()).toEqual(["browse"]);
    expect(getState().toast).toMatch(/Aucun canal.*nulle-part/);
    expect(getState().drafts[ROOM]).toBe("/join nulle-part");
  });

  it("/join d'un canal choisi dans la liste de « # » ouvre celui-là, pas son homonyme (#1812)", async () => {
    const homonym = "!homonyme:exemple.org";
    channels = [...channels, channel(OTHER, { name: "annonces" }), channel(homonym, { name: "annonces" })];
    events?.rooms({ teams: [], channels, sections: [], sectionOrder: [] });
    for (const id of [homonym, OTHER]) {
      const label = `#annonces (équipe de ${id})`;
      await openChannel(ROOM);
      setDraft(ROOM, `/join ${label} `);
      store.addMention(ROOM, { label, href: store.channelLink(channel(id)) }, false);
      await send(ROOM, null, `/join ${label} `);
      await vi.advanceTimersByTimeAsync(10);
      expect(getState().channelId).toBe(id);
    }
    // Déjà membre : il s’ouvre, sans rien chercher ni rejoindre, et rien ne part comme un message.
    expect(calls).toEqual([]);
  });

  it("/invite d'une personne nommée par son identifiant", async () => {
    await type(`/invite ${PERSON}`);
    expect(names()).toEqual(["invite"]);
    expect((calls[0][2] as { userId: string }).userId).toBe(PERSON);
  });

  it("/invite distingue deux personnes du même nom déjà choisies (#1981)", async () => {
    const text = "/invite @Marie Dupont (Atlas)";
    setDraft(ROOM, text);
    store.addMention(ROOM, { label: "@Marie Dupont", userId: "@autre:exemple.org" }, false);
    store.addMention(ROOM, { label: "@Marie Dupont (Atlas)", userId: PERSON }, false);
    await send(ROOM, null, text);
    await vi.advanceTimersByTimeAsync(10);
    expect((calls[0][2] as { userId: string }).userId).toBe(PERSON);
  });

  it("/invite sans personne dit comment la choisir", async () => {
    await type("/invite Marie");
    expect(calls).toEqual([]);
    expect(getState().toast).toMatch(/Nommez la personne/);
  });

  it("/msg ouvre la conversation directe avec la personne", async () => {
    await type(`/msg ${PERSON}`);
    expect(names()).toEqual(["directRoom"]);
    expect(getState().view).toBe("direct");
    expect(getState().directDraft?.userId).toBe(PERSON);
  });

  describe("/msg avec un texte (#1654)", () => {
    const quoted = { eventId: "$cité", senderName: "Marie", body: "Extrait", kind: "text", sendState: null } as Message;
    /** Une conversation directe où un brouillon, un fichier et une citation attendent. */
    const prepared = () => {
      direct = DIRECT;
      channels = [...channels, channel(DIRECT, { kind: "dm", peer: PERSON }), channel(OTHER)];
      events?.rooms({ teams: [], channels, sections: [], sectionOrder: [] });
      vi.stubGlobal("document", { hasFocus: () => true, querySelector: () => null });
      vi.stubGlobal("CSS", { escape: (text: string) => text });
      setDraft(DIRECT, "Brouillon commencé");
      store.startReply(DIRECT, null, quoted);
      const file = { id: "f1", file: new File(["x"], "notes.txt"), preview: null, width: null, height: null };
      const joined = { ...file, state: "ready" as const, percent: 0, error: null, errorTitle: null };
      store.setState({ composerFiles: { [DIRECT]: [joined] } });
    };
    const intact = () => {
      expect(getState().drafts[DIRECT]).toBe("Brouillon commencé");
      expect(getState().replying[DIRECT]?.eventId).toBe("$cité");
      expect(getState().composerFiles[DIRECT]).toMatchObject([{ id: "f1", state: "ready" }]);
    };
    afterEach(() => store.setState({ composerFiles: {}, replying: {} }));

    it("seul le texte de la commande part ; ce qui se prépare dans la conversation reste", async () => {
      prepared();
      await type(`/msg ${PERSON} Bonjour`);
      expect(names()).toEqual(["directRoom", "sendMessage"]);
      expect(calls[1]).toEqual(["sendMessage", DIRECT, null, "Bonjour", null, null, null]);
      expect(getState().channelId).toBe(DIRECT);
      expect(getState().drafts[ROOM]).toBe("");
      intact();
    });

    it("refusé : la commande revient là où elle a été tapée, sans toucher au brouillon", async () => {
      prepared();
      refusal = Promise.resolve();
      await type(`/msg ${PERSON} Bonjour`);
      expect(getState().drafts[ROOM]).toBe(`/msg ${PERSON} Bonjour`);
      expect(getState().toast).toBe("Message non envoyé\u00a0: refusé");
      intact();
    });

    it("un autre canal choisi pendant l'ouverture : le texte part quand même à la personne nommée", async () => {
      prepared();
      let open = () => {};
      opening = new Promise((resolve) => (open = resolve));
      const sending = type(`/msg ${PERSON} Bonjour`);
      await vi.advanceTimersByTimeAsync(10);
      void openChannel(OTHER, true);
      open();
      await sending;
      expect(calls.filter(([name]) => name === "sendMessage").map((call) => call[1])).toEqual([DIRECT]);
      intact();
    });

    it("conversation pas encore créée : son brouillon reste, et un refus rend la commande", async () => {
      setDraft(store.directKey(PERSON), "Premier message commencé");
      refusal = Promise.resolve();
      await type(`/msg ${PERSON} Bonjour`);
      expect(calls[1]).toEqual(["startDirect", PERSON, "Bonjour"]);
      expect(getState().drafts[ROOM]).toBe(`/msg ${PERSON} Bonjour`);
      expect(getState().drafts[store.directKey(PERSON)]).toBe("Premier message commencé");
      expect(getState().directSending).toBe(false);
    });

    it("deux de suite vers quelqu'un sans conversation : une seule se crée, et la seconde commande revient", async () => {
      let created = () => {};
      creating = new Promise((resolve) => (created = resolve));
      const first = type(`/msg ${PERSON} Bonjour`);
      await vi.advanceTimersByTimeAsync(10);
      // De retour dans le canal pendant la création.
      await openChannel(ROOM, true);
      void type(`/msg ${PERSON} La suite`);
      await vi.advanceTimersByTimeAsync(10);
      const started = () => calls.filter(([name]) => name === "startDirect").length;
      expect(started()).toBe(1);
      expect(getState().drafts[ROOM]).toBe(`/msg ${PERSON} La suite`);
      expect(getState().channelId).toBe(ROOM);
      expect(getState().view).toBe("channel");
      expect(getState().toast).toMatch(/^La conversation avec .* s’ouvre/);

      // Depuis la conversation qui s'ouvre, un second message attend aussi.
      await type(`/msg ${PERSON}`);
      setDraft(store.directKey(PERSON), "Encore");
      await store.sendFirstMessage("Encore");
      expect(started()).toBe(1);
      expect(getState().drafts[store.directKey(PERSON)]).toBe("Encore");
      created();
      await first;

      // Un refus ou une fin laisse la place au message suivant.
      creating = null;
      await openChannel(ROOM, true);
      await type(`/msg ${PERSON} La suite`);
      expect(started()).toBe(2);
    });
  });

  it("/leave demande confirmation avant de quitter", async () => {
    await type("/leave");
    expect(calls).toEqual([]);
    expect(getState().modal).toBe("leave-channel");
    expect(getState().modalRoom).toBe(ROOM);
  });

  describe("« @room » dans un grand canal (#1827)", () => {
    /** Le canal ouvert, à `memberCount` membres, avec ou sans le droit de prévenir tout le monde. */
    const grand = (memberCount: number, canMentionRoom?: boolean) =>
      store.setState((s) => {
        const mentionable: typeof s.mentionable = {};
        if (canMentionRoom !== undefined)
          mentionable[ROOM] = {
            people: [],
            canMentionRoom,
            canInvite: false,
            externalAllowed: false,
            loadedAt: Date.now(),
            version: s.membersVersion,
          };
        return { channels: s.channels.map((c) => (c.id === ROOM ? { ...c, memberCount } : c)), mentionable };
      });
    const demande = () => getState().modal === "notify-room";

    it("demande avant d’envoyer ; « Annuler » laisse le texte, « Envoyer » l’envoie une fois", async () => {
      grand(214, true);
      await type("@room réunion à 10 h");
      expect(demande()).toBe(true);
      expect(getState().roomNotice).toMatchObject({ count: 214, threadRoot: null });
      expect(calls).toEqual([]);
      store.closeModal();
      expect(getState().drafts[ROOM]).toBe("@room réunion à 10 h");

      await type("@room réunion à 10 h");
      store.confirmRoomNotice();
      await vi.advanceTimersByTimeAsync(10);
      expect(names()).toEqual(["sendMessage"]);
      expect(calls[0][4]).toMatchObject({ room: true });
      expect(getState().drafts[ROOM]).toBe("");
      expect(demande()).toBe(false);
    });

    it("à partir de 20 membres, dans un fil et pour « /me » aussi", async () => {
      grand(19, true);
      await type("@room bonjour");
      expect(demande()).toBe(false);
      grand(20, true);
      await type("/me prévient @room");
      expect(demande()).toBe(true);
      store.closeModal();
      await send(ROOM, "$racine", "@room bonjour");
      expect(getState().roomNotice).toMatchObject({ threadRoot: "$racine" });
      expect(names()).toEqual(["sendMessage"]);
    });

    it("ne demande rien dans du code, ni sans le droit de prévenir ; droit pas encore lu, il demande", async () => {
      grand(214, true);
      await type("`@room` prévient tout le monde");
      expect(demande()).toBe(false);
      grand(214, false);
      await type("@room bonjour");
      expect(demande()).toBe(false);
      expect(names()).toEqual(["sendMessage", "sendMessage"]);
      grand(214);
      await type("@room bonjour");
      expect(demande()).toBe(true);
    });

    it("une modification demande si elle ajoute « @room », pas s’il y était déjà", async () => {
      grand(214, true);
      const modifier = async (original: string, text: string) => {
        store.setState({ editing: { [ROOM]: { roomId: ROOM, threadRoot: null, eventId: "$un", original, text, mentions: [] } } });
        await store.saveEdit(ROOM);
      };
      await modifier("@room à 10 h", "@room à 11 h");
      expect(demande()).toBe(false);
      expect(names()).toEqual(["editMessage"]);

      await modifier("à 10 h", "@room à 10 h");
      expect(demande()).toBe(true);
      // La modification reste ouverte : « Annuler » y revient.
      expect(getState().editing[ROOM]?.text).toBe("@room à 10 h");
      expect(names()).toEqual(["editMessage"]);
      store.confirmRoomNotice();
      await vi.advanceTimersByTimeAsync(10);
      expect(names()).toEqual(["editMessage", "editMessage"]);
      expect(getState().editing[ROOM]).toBeUndefined();
    });
  });
});
