// @vitest-environment jsdom
//
// Bandeau d'un appel de groupe et « Rejoindre l'appel » (#1161) : ce que le chat montre selon le
// réglage, le chiffrement et les réponses du moteur, ici remplacé. Données fictives uniquement.

import { act } from "react";
import { createRoot, type Root } from "react-dom/client";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import type { Channel } from "../lib/types";

const CANAL = { id: "!a:exemple.fr", name: "essais", kind: "team", encrypted: true, callParticipants: 2 } as Channel;
const AUTRE = { id: "!b:exemple.fr", name: "atelier", kind: "team", encrypted: true } as Channel;

// Le thème, chargé avec les dialogues, lit les préférences du système : jsdom n'en a pas.
vi.hoisted(() => {
  window.matchMedia = (() => ({ matches: false, addEventListener: () => {} })) as unknown as typeof window.matchMedia;
});

let allume = true;
vi.mock("../coque/reglage", () => ({ useCases: () => [{ cle: "appel", actif: allume }] }));

/** Ce que le chat a demandé au moteur, et ce que le moteur répondra à « Rejoindre ». */
let demandes: [string, unknown?][];
let reponses: (object | Error)[];
/** L'événement du moteur : l'appel ouvert, ou rien. */
let dire: (appel: object | null) => void;
vi.mock("@tauri-apps/api/core", () => ({
  invoke: async (commande: string, args?: unknown) => {
    demandes.push(args === undefined ? [commande] : [commande, args]);
    if (commande === "call_current") return null;
    if (commande !== "call_join") return undefined;
    const reponse = reponses.shift() ?? { suite: "ouvert" };
    if (reponse instanceof Error) throw reponse.message;
    return reponse;
  },
}));
vi.mock("@tauri-apps/api/event", () => ({
  listen: async (_: string, recevoir: (event: { payload: unknown }) => void) => {
    dire = (payload) => recevoir({ payload });
    return () => {};
  },
}));

let container: HTMLDivElement;
let root: Root;
let store: typeof import("../lib/store");

const attendre = () => act(() => new Promise<void>((fini) => setTimeout(fini)));
const bandeau = () => container.querySelector<HTMLElement>('[aria-label="Appel de groupe"]');
const boutons = () => [...container.querySelectorAll("button")].map((b) => b.textContent);
const toucher = async (texte: string) => {
  const bouton = [...container.querySelectorAll("button")].find((b) => b.textContent === texte);
  if (!bouton) throw new Error(`pas de bouton « ${texte} » : ${boutons().join(" | ")}`);
  await act(async () => bouton.click());
  await attendre();
};
const moteurDit = async (appel: object | null) => {
  await act(async () => dire(appel));
};

/** Le bandeau de ce canal, et le dialogue des questions, comme l'app les pose. */
async function montrer(canal: Channel = CANAL) {
  const { CallBanner, CallQuestionDialog } = await import("./CallBanner");
  const Question = () => (store.useStore((s) => s.modal) === "call-question" ? <CallQuestionDialog /> : null);
  await act(async () =>
    root.render(
      <>
        <CallBanner c={canal} />
        <Question />
      </>,
    ),
  );
  await attendre();
}

beforeEach(async () => {
  (globalThis as { IS_REACT_ACT_ENVIRONMENT?: boolean }).IS_REACT_ACT_ENVIRONMENT = true;
  vi.resetModules();
  allume = true;
  demandes = [];
  reponses = [];
  store = await import("../lib/store");
  store.setState({ channels: [CANAL, AUTRE] });
  container = document.body.appendChild(document.createElement("div"));
  root = createRoot(container);
});

afterEach(() => {
  act(() => root.unmount());
  container.remove();
});

it("réglage éteint : le bandeau mène à Tchap web, et le moteur n'est pas interrogé", async () => {
  allume = false;
  await montrer();
  expect(boutons()).toEqual(["Ouvrir dans Tchap web"]);
  expect(demandes).toEqual([]);
});

it("un canal en clair, ou de chiffrement inconnu, ne se rejoint pas dans Alpaga", async () => {
  await montrer({ ...CANAL, encrypted: false });
  expect(boutons()).toEqual(["Ouvrir dans Tchap web"]);
});

it("rejoindre, revenir, quitter : le même bouton, et l'entrée et la sortie annoncées", async () => {
  await montrer();
  expect(boutons()).toEqual(["Rejoindre l’appel"]);
  const bouton = container.querySelector("button");
  await toucher("Rejoindre l’appel");
  expect(demandes).toContainEqual(["call_join", { roomId: CANAL.id, anyway: false }]);

  await moteurDit({ roomId: CANAL.id, joined: true });
  expect(bandeau()?.textContent).toContain("Vous êtes dans l’appel");
  expect(boutons()).toEqual(["Revenir à l’appel"]);
  expect(container.querySelector("button")).toBe(bouton);
  expect(store.getState().spoken).toBe("Vous avez rejoint l’appel de #essais");

  await moteurDit(null);
  expect(boutons()).toEqual(["Rejoindre l’appel"]);
  expect(store.getState().spoken).toBe("Vous avez quitté l’appel");
});

it("un échec dit sa raison, propose de réessayer et Tchap web", async () => {
  reponses = [new Error("Le serveur d’appel n’a pas pu être lu.")];
  await montrer();
  await toucher("Rejoindre l’appel");
  const alerte = container.querySelector('[role="alert"]');
  expect(alerte?.textContent).toBe("Impossible de rejoindre l’appel · Le serveur d’appel n’a pas pu être lu.");
  expect(boutons()).toEqual(["Réessayer", "Ouvrir dans Tchap web"]);
  await toucher("Réessayer");
  expect(container.querySelector('[role="alert"]')).toBeNull();
});

it("un échec ne resurgit pas à l'appel suivant du canal", async () => {
  reponses = [new Error("Le serveur d’appel n’a pas pu être lu.")];
  await montrer();
  await toucher("Rejoindre l’appel");
  await montrer({ ...CANAL, callParticipants: 0 });
  expect(bandeau()).toBeNull();
  await montrer();
  expect(boutons()).toEqual(["Rejoindre l’appel"]);
});

it("un serveur sans appels de groupe : la phrase, sans bouton", async () => {
  reponses = [{ suite: "sansService" }];
  await montrer();
  await toucher("Rejoindre l’appel");
  expect(bandeau()?.textContent).toContain("Votre serveur ne permet pas de le rejoindre.");
  expect(boutons()).toEqual([]);
});

it("un autre appel est ouvert : on le quitte seulement si la personne le dit", async () => {
  reponses = [{ suite: "dejaOuvert" }, { suite: "dejaOuvert" }];
  await montrer();
  await moteurDit({ roomId: AUTRE.id, joined: true });
  await toucher("Rejoindre l’appel");
  expect(container.querySelector('[role="alertdialog"] h2')?.textContent).toBe("Quitter l’appel de #atelier\u00a0?");
  await toucher("Annuler");
  expect(demandes.map(([commande]) => commande)).not.toContain("call_hang_up");

  demandes = [];
  await toucher("Rejoindre l’appel");
  await toucher("Quitter et rejoindre");
  expect(demandes).toEqual([
    ["call_join", { roomId: CANAL.id, anyway: false }],
    ["call_hang_up"],
    ["call_join", { roomId: CANAL.id, anyway: false }],
  ]);
});

it("des participants passent par un autre service : on entre seulement après l'avoir lu", async () => {
  reponses = [{ suite: "autreService", participants: 2 }];
  await montrer();
  await toucher("Rejoindre l’appel");
  expect(container.querySelector('[role="alertdialog"]')?.textContent).toContain("2 participants passent par un autre");
  await toucher("Rejoindre quand même");
  expect(demandes[demandes.length - 1]).toEqual(["call_join", { roomId: CANAL.id, anyway: true }]);
});
