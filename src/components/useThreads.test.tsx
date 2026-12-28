// @vitest-environment jsdom
// Ce que « Fils de discussion » dit de l'équipe ouverte (#1643) : l'en-tête et la vue vide.
import { act } from "react";
import { createRoot, type Root } from "react-dom/client";
import { afterEach, beforeEach, expect, it } from "vitest";

window.matchMedia ??= ((media: string) => ({
  media,
  matches: false,
  addEventListener() {},
  removeEventListener() {},
})) as unknown as typeof window.matchMedia;

const { getState, OTHER_TEAM, setState } = await import("../lib/store");
const { noThreads, useThreadsPlace } = await import("./useThreads");
const depart = getState();
let root: Root;
beforeEach(() => {
  (globalThis as Record<string, unknown>).IS_REACT_ACT_ENVIRONMENT = true;
  document.body.innerHTML = "<div></div>";
  root = createRoot(document.body.firstElementChild!);
});
afterEach(async () => {
  await act(async () => root.unmount());
  setState(depart);
});

const equipe = (id: string, name: string) => ({ id, name, avatar: null, memberCount: 3, canAddChannels: true });
function Vue({ mine }: { mine: boolean }) {
  const place = useThreadsPlace();
  return (
    <>
      {place}|{noThreads(place, mine)}
    </>
  );
}
const texte = async (mine: boolean) => {
  await act(async () => root.render(<Vue mine={mine} />));
  return document.body.firstElementChild!.innerHTML.replaceAll("&nbsp;", " ");
};

it("deux équipes : le nom de l’équipe ouverte, et où trouver les autres fils", async () => {
  setState({ teams: [equipe("!a:exemple.fr", "Projets"), equipe("!b:exemple.fr", "Réseau")], teamId: "!b:exemple.fr" });
  expect(await texte(true)).toBe(
    "dans l’équipe Réseau|Aucun fil pour l’instant dans l’équipe Réseau : répondez dans un fil, il apparaîtra ici. " +
      "Pour voir les fils d’une autre équipe, ouvrez cette équipe.",
  );
  expect(await texte(false)).toContain("dans l’équipe Réseau. Ouvrez un canal : ses fils apparaîtront ici. Pour voir");
});

it("une seule équipe : les textes d’avant, sans rien de plus", async () => {
  setState({ teams: [equipe("!a:exemple.fr", "Projets")], teamId: "!a:exemple.fr" });
  expect(await texte(true)).toBe("|Aucun fil pour l’instant : répondez dans un fil, il apparaîtra ici.");
  expect(await texte(false)).toBe("|Aucun fil pour l’instant. Ouvrez un canal : ses fils apparaîtront ici.");
});

it("les canaux sans équipe se disent « hors équipe » ; un nom écrit en arabe est isolé du texte autour (#333)", async () => {
  const seul = { ...depart.channels[0], id: "!c:exemple.fr", kind: "team" as const, teamIds: [], unreadThreads: [] };
  setState({ teams: [equipe("!a:exemple.fr", "مشروع")], channels: [seul], teamId: OTHER_TEAM });
  expect(await texte(true)).toMatch(/^dans vos canaux hors équipe\|Aucun fil pour l’instant dans vos canaux hors équipe : /);
  setState({ teamId: "!a:exemple.fr" });
  expect(await texte(true)).toMatch(/^dans l’équipe <bdi>مشروع<\/bdi>\|/);
});
