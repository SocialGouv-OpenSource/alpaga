// Les pages des onglets sont embarquées telles quelles, sans passer par Vite : rien ne les traduit
// pour un moteur ancien. WebKit ne lit les assertions arrière que depuis macOS 13.3. Avant, une
// seule d'entre elles suffit pour qu'il refuse tout le fichier.

import { expect, it } from "vitest";

/** Tous les scripts et toutes les pages du moteur, où qu'ils soient : aucune liste à tenir. */
const fichiers = import.meta.glob<string>("../../src-tauri/src/**/*.{js,html}", { query: "?raw", import: "default", eager: true });
/** Les lignes qui en portent une, même dans une chaîne : `new RegExp` échouerait aussi. */
const lignes = (texte: string) => texte.split("\n").flatMap((ligne, i) => (/\(\?<[=!]/.test(ligne) ? [i + 1] : []));

it("aucune page embarquée n'a d'assertion arrière", () => {
  const lus = Object.entries(fichiers);
  expect(lus.length, "aucun fichier lu : le dossier a changé de place").toBeGreaterThan(0);
  expect(lus.filter(([, texte]) => !texte.trim()).map(([nom]) => nom), "lus vides").toEqual([]);
  expect(lus.flatMap(([nom, texte]) => lignes(texte).map((n) => `${nom}:${n}`))).toEqual([]);
});

it("la lecture les reconnaît, et laisse les assertions avant et les groupes nommés", () => {
  expect(lignes('a\nx.split(/(?<=-)/u)\nnew RegExp("(?<!g)n")\n/(?=a)(?!b)(?<nom>c)/')).toEqual([2, 3]);
});
