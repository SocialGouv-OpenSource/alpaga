// Modifier son propre message (#1021) : la zone de saisie part du texte du message, sans la
// citation de repli d’une réponse, mais avec la citation que l’auteur a tapée en tête.

import { expect, it, vi } from "vitest";
import type { Message } from "./types";

vi.mock("./demo", () => ({
  createDemoBackend: () => new Proxy({}, { get: () => async () => undefined }),
}));

const { getState, startEdit } = await import("./store");

const QUOTED = "> <@julie:agent.tchap.gouv.fr> On se voit ?\n\nOui, à 14 h";

function editedText(html: string | null): string | undefined {
  const m = { id: "e1", eventId: "$e1", own: true, kind: "text", body: QUOTED, html, sender: "@moi:exemple.org", senderName: "Moi", ts: 1 } as unknown as Message;
  startEdit("!canal:exemple.org", null, m);
  return Object.values(getState().editing)[0]?.text;
}

it("garde la citation tapée en tête quand le HTML la montre (#1021)", () => {
  const typed = "<blockquote>\n<p>&lt;@julie:agent.tchap.gouv.fr&gt; On se voit ?</p>\n</blockquote>\n<p>Oui, à 14 h</p>";
  expect(editedText(typed)).toBe(QUOTED);
});

it("ôte la citation de repli d’une réponse, avec ou sans HTML (#1021)", () => {
  const reply = "<mx-reply><blockquote>Dans une réponse à <a href=\"https://matrix.to/#/@julie:agent.tchap.gouv.fr\">@julie</a><br>On se voit ?</blockquote></mx-reply>Oui, à 14 h";
  expect(editedText(reply)).toBe("Oui, à 14 h");
  expect(editedText(null)).toBe("Oui, à 14 h");
});
