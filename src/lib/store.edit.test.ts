// Modifier son propre message (#1021) : la zone de saisie part du texte du message, sans la
// citation de repli d’une réponse, mais avec la citation que l’auteur a tapée en tête.

import { beforeEach, describe, expect, it, vi } from "vitest";
import type { Message } from "./types";

/** La modification partie attend cette réponse du serveur : un refus. */
const engine = vi.hoisted(() => {
  vi.stubGlobal("window", globalThis);
  return { refuse: () => {}, reason: "", edits: [] as string[] };
});

vi.mock("./demo", () => ({
  createDemoBackend: () =>
    new Proxy(
      {
        editMessage: (_room: string, _thread: string | null, _event: string, body: string) => {
          engine.edits.push(body);
          return new Promise((_done, refused) => (engine.refuse = () => refused(new Error(engine.reason))));
        },
      },
      { get: (methods, name) => Reflect.get(methods, name) ?? (async () => undefined) },
    ),
}));

const { cancelEdit, getState, onSession, saveEdit, setEditText, startEdit } = await import("./store");

const QUOTED = "> <@julie:exemple.gouv.fr> On se voit ?\n\nOui, à 14 h";

function editedText(html: string | null): string | undefined {
  const m = { id: "e1", eventId: "$e1", own: true, kind: "text", body: QUOTED, html, sender: "@moi:exemple.org", senderName: "Moi", ts: 1 } as unknown as Message;
  startEdit("!canal:exemple.org", null, m);
  return Object.values(getState().editing)[0]?.text;
}

it("garde la citation tapée en tête quand le HTML la montre (#1021)", () => {
  const typed = "<blockquote>\n<p>&lt;@julie:exemple.gouv.fr&gt; On se voit ?</p>\n</blockquote>\n<p>Oui, à 14 h</p>";
  expect(editedText(typed)).toBe(QUOTED);
});

it("ôte la citation de repli d’une réponse, avec ou sans HTML (#1021)", () => {
  const reply = "<mx-reply><blockquote>Dans une réponse à <a href=\"https://matrix.to/#/@julie:exemple.gouv.fr\">@julie</a><br>On se voit ?</blockquote></mx-reply>Oui, à 14 h";
  expect(editedText(reply)).toBe("Oui, à 14 h");
  expect(editedText(null)).toBe("Oui, à 14 h");
});

describe("refusée par le serveur", () => {
  const ROOM = "!canal:exemple.org";
  const edit = (id: string, body = `texte de ${id}`) =>
    startEdit(ROOM, null, { id, eventId: id, own: true, kind: "text", body, html: null } as unknown as Message);
  const editing = () => getState().editing[ROOM];

  /** Modifie `$a`, et rend la main avant la réponse du serveur. */
  function save() {
    edit("$a");
    setEditText(ROOM, "a corrigé");
    const saving = saveEdit(ROOM);
    return async () => {
      engine.refuse();
      await saving;
    };
  }

  beforeEach(() => {
    onSession({ kind: "loggedOut", error: null, kept: false });
    Object.assign(engine, { edits: [], reason: "le serveur l'a refusée." });
  });

  it("le texte revient dans la zone de saisie", async () => {
    await save()();
    expect(editing()).toMatchObject({ eventId: "$a", original: "texte de $a", text: "a corrigé" });
  });

  it("une autre modification en cours reste, et le texte refusé attend la suivante du même message (#2078)", async () => {
    const refused = save();
    edit("$b");
    setEditText(ROOM, "b, un long texte");
    await refused();
    expect(editing()).toMatchObject({ eventId: "$b", text: "b, un long texte" });
    expect(getState().toast).toMatch(/l'a refusée\. Modifiez de nouveau ce message pour retrouver votre texte\.$/);
    cancelEdit(ROOM);
    edit("$a");
    expect(editing()).toMatchObject({ original: "texte de $a", text: "a corrigé" });
    // Une seule fois : abandonné, il ne revient plus.
    cancelEdit(ROOM);
    edit("$a");
    expect(editing()?.text).toBe("texte de $a");
  });

  it("une erreur sans point final reste séparée de la consigne (#2078)", async () => {
    engine.reason = "canal inconnu";
    const refused = save();
    edit("$b");
    await refused();
    expect(getState().toast).toMatch(/canal inconnu\. Modifiez de nouveau/);
  });

  it("le texte refusé s’oublie à la fin de la session (#2078)", async () => {
    const refused = save();
    edit("$b");
    await refused();
    onSession({ kind: "loggedOut", error: null, kept: false });
    edit("$a");
    expect(editing()?.text).toBe("texte de $a");
  });

  it("le même message, déjà repris, garde ce qui s’y écrit, et la correction refusée peut repartir (#2078)", async () => {
    const refused = save();
    // Le canal montre déjà la modification : c’est d’elle qu’on repart.
    edit("$a", "a corrigé");
    setEditText(ROOM, "a corrigé, encore");
    await refused();
    expect(editing()).toMatchObject({ original: "texte de $a", text: "a corrigé, encore" });
    setEditText(ROOM, "a corrigé");
    void saveEdit(ROOM);
    expect(engine.edits).toEqual(["a corrigé", "a corrigé"]);
  });

  it("le compte a changé entre-temps : rien ne revient (#2078)", async () => {
    const refused = save();
    onSession({ kind: "ready", userId: "@autre:exemple.org", displayName: "Autre", avatar: null, verified: true });
    await refused();
    expect(editing()).toBeUndefined();
  });
});
