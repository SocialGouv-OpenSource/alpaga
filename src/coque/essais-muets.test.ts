// Les essais des onglets ne font sortir aucun son (#1618) : la page de leur `test` et celles de
// `pageMuette` sont muettes, comme les fenêtres qu'elles ouvrent (#1633), ce que les deux
// `sans-son.spec.ts` (`e2e/coque` et `e2e/commun`) vérifient dans les navigateurs. Ici,
// on lit les fichiers du dossier : aucun ne crée de page autrement, pas même un essai à venir.

import { expect, it } from "vitest";

/** Tout le dossier, sans liste à tenir. */
const fichiers = import.meta.glob<string>("../../e2e/coque/**/*.ts", { query: "?raw", import: "default", eager: true });
const OUTILS = "../../e2e/coque/outils.ts";
/** Sa configuration, qui n'ouvre aucune page. */
const REGLAGES = "../../e2e/coque/playwright.config.ts";

/**
 * Les lignes qui ouvriraient une page sans la sourdine : une page créée, ou un `test` pris à
 * Playwright plutôt qu'à `outils.ts`. De Playwright, un essai ne prend que des types et `expect`.
 */
const bruyantes = (texte: string) =>
  texte.split("\n").flatMap((ligne, i) => {
    const cree = /\b(newPage|launchPersistentContext)\b/.test(ligne);
    const pris = /["'](@playwright\/|playwright)/.test(ligne) && !/^import (type \{[^}]*\}|\{( *(type \w+|expect),?)* *\}) from "@playwright\/test";$/.test(ligne);
    return cree || pris ? [i + 1] : [];
  });

it("aucun essai des onglets n'ouvre de page sans la rendre muette : passer par `pageMuette`", () => {
  const lus = Object.entries(fichiers).filter(([nom]) => nom !== OUTILS && nom !== REGLAGES);
  expect(lus.length, "aucun essai lu : le dossier a changé de place").toBeGreaterThan(0);
  expect(lus.filter(([, texte]) => !texte.trim()).map(([nom]) => nom), "lus vides").toEqual([]);
  expect(lus.flatMap(([nom, texte]) => bruyantes(texte).map((n) => `${nom}:${n}`))).toEqual([]);
});

it("`outils.ts` ne crée de page que dans `pageMuette`", () => {
  expect(fichiers[OUTILS].match(/\.newPage\(/g)).toHaveLength(1);
});

it("la lecture reconnaît une page créée à la main et un `test` pris ailleurs, et laisse les types", () => {
  const essai = [
    'import { type Browser, type Page } from "@playwright/test";',
    'import type { Page } from "@playwright/test";',
    'import { expect, type Page } from "@playwright/test";',
    'import { expect, pageMuette, test } from "./outils";',
    "const page = await pageMuette(contexte);",
    'import { expect, test } from "@playwright/test";',
    'import { chromium } from "playwright";',
    "const page = await contexte.newPage();",
    'const [autre] = await Promise.all([page.waitForEvent("popup"), lien.click()]);',
  ];
  expect(bruyantes(essai.join("\n"))).toEqual([6, 7, 8]);
});
