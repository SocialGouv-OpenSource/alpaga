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

const { getState, OTHER_TEAM, setState, useStore } = await import("../lib/store");
const { noThreads, useThreadsMissing, useThreadsPlace } = await import("./useThreads");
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
      {place}|{noThreads(place, mine, useThreadsMissing(mine ? "mine" : "all", useStore((s) => s.allThreadsLoading)))}
    </>
  );
}
const texte = async (mine: boolean) => {
  await act(async () => root.render(<Vue mine={mine} />));
  return document.body.firstElementChild!.innerHTML.replace(/&nbsp;/g, " ");
};

it("deux équipes : le nom de l’équipe ouverte, et où trouver les autres fils", async () => {
  setState({ teams: [equipe("!a:exemple.fr", "Projets"), equipe("!b:exemple.fr", "Réseau")], teamId: "!b:exemple.fr" });
  expect(await texte(true)).toBe(
    "dans l’équipe Réseau|Aucun fil pour l’instant dans l’équipe Réseau : répondez dans un fil, il apparaîtra ici. " +
      "Pour voir les fils d’une autre équipe, ouvrez cette équipe.",
  );
  expect(await texte(false)).toBe("dans l’équipe Réseau|Aucun fil trouvé dans l’équipe Réseau.");
});

it("une seule équipe : les textes d’avant, sans rien de plus", async () => {
  setState({ teams: [equipe("!a:exemple.fr", "Projets")], teamId: "!a:exemple.fr" });
  expect(await texte(true)).toBe("|Aucun fil pour l’instant : répondez dans un fil, il apparaîtra ici.");
  expect(await texte(false)).toBe("|Aucun fil trouvé dans vos canaux.");
});

it("les canaux sans équipe se disent « hors équipe » ; un nom écrit en arabe est isolé du texte autour (#333)", async () => {
  const seul = { ...depart.channels[0], id: "!c:exemple.fr", kind: "team" as const, teamIds: [], unreadThreads: [] };
  setState({ teams: [equipe("!a:exemple.fr", "مشروع")], channels: [seul], teamId: OTHER_TEAM });
  expect(await texte(true)).toMatch(/^dans vos canaux hors équipe\|Aucun fil pour l’instant dans vos canaux hors équipe : /);
  setState({ teamId: "!a:exemple.fr" });
  expect(await texte(true)).toMatch(/^dans l’équipe <bdi>مشروع<\/bdi>\|/);
});

it("des canaux refusés : la vue vide le dit à la suite, et la fin de la recherche l’annonce une fois (#1644)", async () => {
  const canal = { ...depart.channels[0], id: "!c:exemple.fr", kind: "team" as const, teamIds: ["!a:exemple.fr"], unreadThreads: [], invited: false };
  const phrase = "Alpaga n’a pas pu chercher dans 1 canal : des fils peuvent manquer.";
  setState({ teams: [equipe("!a:exemple.fr", "Projets")], channels: [canal], teamId: "!a:exemple.fr", allThreadsLoading: true });
  expect(await texte(false)).toBe("|Aucun fil trouvé dans vos canaux.");
  expect(getState().spoken).toBeNull();

  await act(async () => setState({ allThreadsLoading: false, allThreadsMissing: [canal.id, "!ailleurs:exemple.fr"] }));
  expect(await texte(false)).toBe(`|Aucun fil trouvé dans vos canaux. ${phrase}`);
  expect(getState().spoken).toBe(phrase.replace(" :", "\u00a0:"));

  // La vue rouverte sur une recherche déjà finie : la phrase se lit, elle ne s’annonce plus.
  setState({ spoken: null });
  await act(async () => root.unmount());
  root = createRoot(document.body.firstElementChild!);
  expect(await texte(false)).toContain(phrase);
  expect(getState().spoken).toBeNull();
});
