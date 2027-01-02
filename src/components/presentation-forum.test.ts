// Ce que dit le début d’un forum (#1830) : jamais plus large que le vrai.

import { expect, it } from "vitest";
import type { Channel } from "../lib/types";
import { channelIntro } from "./ui";

const forum = (ownServerOnly?: boolean) => ({ kind: "forum", topic: "", encrypted: false, ownServerOnly }) as Channel;

it("un forum fermé aux autres serveurs ne se dit pas ouvert à tous", () => {
  expect(channelIntro(forum(true), "", null)).toBe("Forum ouvert aux agents de votre serveur Tchap, et à eux seuls.");
});

it("les autres forums sont ouverts à tous les agents de Tchap", () => {
  for (const c of [forum(false), forum()]) expect(channelIntro(c, "", null)).toBe("Forum ouvert à tous les agents de Tchap.");
});
