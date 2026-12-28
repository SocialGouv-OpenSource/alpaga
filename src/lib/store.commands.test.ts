// Commandes « / » (#742) : chaque commande marche ou dit pourquoi elle ne peut pas, et rien ne
// part comme texte par erreur. Ici, un faux moteur note les appels du store.

import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { Backend, BackendEvents, BrowseItem, Channel } from "./types";

const ROOM = "!canal:exemple.org";
const OTHER = "!autre:exemple.org";
const PERSON = "@marie:exemple.org";

let events: BackendEvents | null = null;
let channels: Channel[] = [];
/** Appels du store au moteur, avec leurs arguments. */
const calls: unknown[][] = [];
/** Ce que le moteur attend avant de refuser un message ; null : il les prend. */
let refusal: Promise<void> | null = null;
const note =
  (name: string, result?: unknown) =>
  async (...args: unknown[]) => {
    calls.push([name, ...args]);
    if (refusal && name.startsWith("send")) {
      await refusal;
      throw new Error("refusé");
    }
    return result;
  };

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
        setNotifyMode: note("setNotifyMode"),
        browse: note("browse", browsed),
        join: note("join"),
        invite: note("invite"),
        updateRoomSettings: note("updateRoomSettings"),
        directRoom: note("directRoom", null),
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
    vi.clearAllTimers();
    vi.useRealTimers();
    vi.unstubAllGlobals();
  });

  it("/me : une action, pas un message", async () => {
    await type("/me arrive dans 5 minutes");
    expect(calls).toEqual([["sendEmote", ROOM, null, "arrive dans 5 minutes"]]);
    expect(getState().drafts[ROOM]).toBe("");
  });

  it("/me sans action : rien ne part, le texte reste, et la raison s'affiche", async () => {
    await type("/me");
    expect(calls).toEqual([]);
    expect(getState().drafts[ROOM]).toBe("/me");
    expect(getState().toast).toMatch(/après \/me/);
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
    expect(getState().drafts[ROOM]).toBe(`${text}\nLa suite`);
    expect(getState().toast).toBe("Message non envoyé\u00a0: refusé");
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

  it("/invite d'une personne nommée par son identifiant", async () => {
    await type(`/invite ${PERSON}`);
    expect(names()).toEqual(["invite"]);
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

  it("/leave demande confirmation avant de quitter", async () => {
    await type("/leave");
    expect(calls).toEqual([]);
    expect(getState().modal).toBe("leave-channel");
    expect(getState().modalRoom).toBe(ROOM);
  });
});
