// @vitest-environment jsdom
// Le champ du secret d'une intégration, dans les réglages : ce qu'il montre selon ce que dit le
// moteur, et ce qu'il fait au clavier. La valeur ne se relit jamais.

import { act } from "react";
import { type Root, createRoot } from "react-dom/client";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { Case, Secret } from "./CasesOnglets";
import { type SecretAttendu, reglage } from "./reglage";

let boite: HTMLDivElement;
let racine: Root;
let garder: ReturnType<typeof vi.fn<(cle: string, secret: string, pour: string) => Promise<void>>>;

const poser = (etat: SecretAttendu["etat"], pour = "marees.exemple.fr") =>
  racine.render(<Secret cle="notes" secret={{ libelle: "Clé d’accès", pour, etat }} garder={garder} />);
const rendre = (etat: SecretAttendu["etat"]) => act(async () => poser(etat));
const champ = () => boite.querySelector("input");
const boutons = () => [...boite.querySelectorAll("button")].map((b) => b.textContent);
const cliquer = (nom: string) => act(async () => [...boite.querySelectorAll("button")].find((b) => b.textContent === nom)?.click());
const supprimer = async () => {
  await cliquer("Supprimer la clé et les données lues");
  await cliquer("Confirmer la suppression");
};
const ecrire = (texte: string) =>
  act(async () => {
    Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, "value")?.set?.call(champ(), texte);
    champ()?.dispatchEvent(new Event("input", { bubbles: true }));
  });

beforeEach(() => {
  vi.stubGlobal("IS_REACT_ACT_ENVIRONMENT", true);
  boite = document.body.appendChild(document.createElement("div"));
  racine = createRoot(boite);
  garder = vi.fn(() => Promise.resolve());
});
afterEach(() => {
  act(() => racine.unmount());
  boite.remove();
});

it("sans clé : un champ masqué, nommé, qui dit où elle ira", async () => {
  await rendre("absent");
  expect(boite.querySelector('[role="status"]')?.textContent).toBe("Aucune clé n’est enregistrée.");
  expect([champ()?.type, champ()?.labels?.[0].textContent, champ()?.autocomplete]).toEqual(["password", "Clé d’accès", "off"]);
  expect(document.getElementById(champ()?.getAttribute("aria-describedby") ?? "")?.textContent).toContain("envoyée à marees.exemple.fr seulement");
  expect(boutons()).toEqual(["Enregistrer la clé"]);
  expect(boite.querySelector("button")?.disabled).toBe(true);
});

it("gardée par le poste, sans compte : une phrase le dit avant la saisie, et le champ la porte", async () => {
  const phrase = "Cette clé sera gardée par ce poste, sans compte. Toute personne qui ouvre cette session de l’ordinateur verra les données.";
  const rendreAu = (etat: SecretAttendu["etat"], sansCompte: boolean) =>
    act(async () => racine.render(<Secret cle="notes" secret={{ libelle: "Clé d’accès", pour: "marees.exemple.fr", etat, sansCompte }} garder={garder} />));
  const decrit = () => (champ()?.getAttribute("aria-describedby") ?? "").split(" ").map((id) => document.getElementById(id)?.textContent);
  await rendreAu("absent", true);
  expect(decrit()[0]).toBe(phrase);
  expect(boite.innerHTML.indexOf(phrase)).toBeLessThan(boite.innerHTML.indexOf("<input"));
  await rendreAu("absent", false);
  expect(boite.textContent).not.toContain(phrase);
  // Déjà gardée, on ne saisit rien : la phrase revient avec le champ.
  await rendreAu("garde", true);
  expect(boite.textContent).not.toContain(phrase);
  await cliquer("Remplacer la clé");
  expect(decrit()[0]).toBe(phrase);
});

it("enregistrée : le champ se vide et disparaît, le focus reste dans le formulaire", async () => {
  // Comme dans l'app : l'état relu au moteur arrive avant la fin du geste.
  garder.mockImplementation(async () => poser("garde"));
  await rendre("absent");
  await ecrire("cle-fictive");
  await act(async () => boite.querySelector("form")?.requestSubmit());
  expect(garder.mock.calls).toEqual([["notes", "cle-fictive", "marees.exemple.fr"]]);
  expect(document.activeElement?.textContent).toBe("Remplacer la clé");
  expect(champ()).toBeNull();
  expect(boite.innerHTML).not.toContain("cle-fictive");
  expect(boutons()).toEqual(["Remplacer la clé", "Supprimer la clé et les données lues"]);
});

it("remplacer ouvre un champ vide, qui prend le focus ; annuler le referme", async () => {
  await rendre("garde");
  await cliquer("Remplacer la clé");
  expect(champ()?.value).toBe("");
  expect(document.activeElement).toBe(champ());
  await cliquer("Annuler");
  expect(champ()).toBeNull();
  expect(document.activeElement?.textContent).toBe("Remplacer la clé");
  expect(garder).not.toHaveBeenCalled();
});

it("remplacée : le champ dit que celle d'avant sert encore, puis l'état dit que c'est fait", async () => {
  garder.mockImplementation(async () => poser("garde"));
  await rendre("garde");
  await cliquer("Remplacer la clé");
  expect(champ()?.labels?.[0].textContent).toBe("Clé d’accès (nouvelle)");
  expect(document.getElementById(champ()?.getAttribute("aria-describedby") ?? "")?.textContent).toContain("Celle d’avant sert tant que");
  await ecrire("autre-cle");
  await act(async () => boite.querySelector("form")?.requestSubmit());
  expect(boite.querySelector('[role="status"]')?.textContent).toBe("La nouvelle clé est enregistrée.");
});

it("supprimer demande d'abord : la question est lue avec le bouton qui garde, et rien ne part", async () => {
  await rendre("garde");
  await cliquer("Supprimer la clé et les données lues");
  expect(boutons()).toEqual(["Garder la clé", "Confirmer la suppression"]);
  expect(document.activeElement?.textContent).toBe("Garder la clé");
  expect(document.getElementById(document.activeElement?.getAttribute("aria-describedby") ?? "")?.textContent).toContain("seront effacées de ce poste");
  await cliquer("Garder la clé");
  expect(garder).not.toHaveBeenCalled();
  expect(boutons()).toEqual(["Remplacer la clé", "Supprimer la clé et les données lues"]);
  expect(document.activeElement?.textContent).toBe("Remplacer la clé");
});

it("supprimer confie une clé vide, et rend le champ", async () => {
  garder.mockImplementation(async () => poser("absent"));
  await rendre("garde");
  await supprimer();
  expect(garder.mock.calls).toEqual([["notes", "", "marees.exemple.fr"]]);
  expect(document.activeElement).toBe(champ());
});

it("la clé effacée, pas les données : l'état change, l'erreur reste, le focus n'est pas perdu", async () => {
  garder.mockImplementation(async () => {
    poser("absent");
    throw new Error("La clé est effacée, mais pas les dernières données lues.");
  });
  await rendre("garde");
  await act(async () => boite.querySelector<HTMLElement>("button:last-of-type")?.focus());
  await supprimer();
  expect(boite.querySelector('[role="status"]')?.textContent).toBe("Aucune clé n’est enregistrée.");
  expect(boite.querySelector('[role="alert"]')?.textContent).toContain("mais pas les dernières données lues.");
  expect(document.activeElement).toBe(champ());
});

it("un refus se dit, et la saisie reste", async () => {
  garder.mockRejectedValueOnce(new Error("Cette clé n’a pas la forme attendue."));
  await rendre("absent");
  await ecrire("deux mots");
  await act(async () => boite.querySelector("form")?.requestSubmit());
  expect(boite.querySelector('[role="alert"]')?.textContent).toContain("Cette clé n’a pas la forme attendue.");
  expect(champ()?.value).toBe("deux mots");
  // L'erreur est reliée au champ : elle se relit en y revenant.
  expect(champ()?.getAttribute("aria-invalid")).toBe("true");
  const decrit = champ()?.getAttribute("aria-describedby")?.split(" ") ?? [];
  expect(decrit.map((id) => document.getElementById(id)?.textContent)[0]).toContain("pas la forme attendue");
});

it("clé d'un autre serveur, trousseau muet : chacun sa phrase", async () => {
  await rendre("autre");
  expect(boite.textContent).toContain("celle d’un autre serveur");
  await rendre("illisible");
  expect(boite.textContent).toContain("Alpaga n’a pas pu lire la clé sur ce poste.");
});

it("le serveur a changé entre-temps : le nouveau s'affiche, et la clé ne part qu'une fois lui montré", async () => {
  // Comme dans l'app : après un refus, l'état est relu au moteur.
  garder.mockImplementationOnce(async () => {
    poser("absent", "autre.exemple.fr");
    throw new Error("Le serveur a changé dans la configuration de ce poste.");
  });
  await rendre("absent");
  await ecrire("cle-fictive");
  await act(async () => boite.querySelector("form")?.requestSubmit());
  expect(boite.querySelector('[role="alert"]')?.textContent).toContain("Le serveur a changé");
  expect(boite.textContent).toContain("envoyée à autre.exemple.fr seulement");
  expect(champ()?.value).toBe("cle-fictive");
  await act(async () => boite.querySelector("form")?.requestSubmit());
  expect(garder.mock.calls.map(([, , pour]) => pour)).toEqual(["marees.exemple.fr", "autre.exemple.fr"]);
});

it("une clé qui reste : rien à saisir, on ne peut que l'effacer", async () => {
  await rendre("reste");
  expect(boite.querySelector('[role="status"]')?.textContent).toBe("Une clé est encore gardée sur ce poste.");
  expect(champ()).toBeNull();
  expect(boutons()).toEqual(["Supprimer la clé et les données lues"]);
});

it("ce que le moteur n'a pas pu effacer : l'état le dit, et ce qu'on peut faire", async () => {
  garder.mockImplementation(async () => poser("absent"));
  await rendre("a-effacer");
  const etat = boite.querySelector('[role="status"]')?.textContent;
  expect(etat).toContain("n’a pas encore pu être effacé en entier");
  expect(etat).toContain("Pour ne pas attendre, déverrouillez le trousseau s’il ne l’est pas, puis choisissez «\u00a0Supprimer la clé et les données lues\u00a0».");
  expect(champ()).toBeNull();
  expect(boutons()).toEqual(["Supprimer la clé et les données lues"]);
  // Elle partira de toute façon : on ne propose pas de la garder.
  await cliquer("Supprimer la clé et les données lues");
  expect(boutons()).toEqual(["Annuler", "Confirmer la suppression"]);
  await cliquer("Annuler");
  expect(garder).not.toHaveBeenCalled();
  await supprimer();
  expect(garder.mock.calls).toEqual([["notes", "", "marees.exemple.fr"]]);
  expect(document.activeElement).toBe(champ());
});

it("éteinte, une intégration montre la clé qui reste ; effacée, le focus revient à la case", async () => {
  const montrer = (etat?: SecretAttendu["etat"]) =>
    racine.render(
      <Case
        c={{ cle: "notes", titre: "Notes", description: "", actif: false, secret: etat && { libelle: "Clé d’accès", pour: "", etat } }}
      />,
    );
  const efface = vi.spyOn(reglage, "garder").mockImplementation(async () => montrer());
  // Un moteur qui dirait autre chose d'une intégration éteinte n'ouvre pas de champ.
  await act(async () => montrer("absent"));
  expect(boite.querySelector("form")).toBeNull();
  await act(async () => montrer("a-effacer"));
  expect(boutons()).toEqual(["Supprimer la clé et les données lues"]);
  await act(async () => montrer("reste"));
  await act(async () => boite.querySelector<HTMLElement>("form button")?.focus());
  await supprimer();
  expect(efface.mock.calls).toEqual([["notes", "", ""]]);
  expect(boite.querySelector("form")).toBeNull();
  expect(document.activeElement).toBe(boite.querySelector('input[type="checkbox"]'));
  efface.mockRestore();
});
