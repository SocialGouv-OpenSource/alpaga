// Les règles du parcours d'essai (branche jetable), sans app ni machine particulière :
//   node --test outils/essai-source/regles.essai.mjs
import assert from "node:assert/strict";
import { mkdtempSync, readFileSync, readdirSync, rmSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { test } from "node:test";
import { chronometrer, surveiller } from "./chrono.mjs";
import { BRUTES, lectures } from "./lectures.mjs";
import { ouvertes } from "./ouvrir-les-barrieres.mjs";

/** Les postes et les pages les fabriquent, `lectures.mjs` les attend. Personne d'autre n'y touche. */
const FABRIQUE = new Set(["lectures.mjs", "pages.mjs", "poste-mac.mjs", "poste-windows.mjs", "regles.essai.mjs"]);
const [NOMS, SANS_COMMENTAIRE] = [`(${BRUTES.join("|")})`, /^\s*(\/\/|\*|\/\*).*/];
const DIRECTE = new RegExp(`\\b${NOMS}\\s*\\(|\\bposte\\??\\.${NOMS}\\b|["']${NOMS}["']`);
const directes = (texte) => texte.split("\n").flatMap((ligne, i) => (DIRECTE.test(ligne.replace(SANS_COMMENTAIRE, "")) ? [`${i + 1} : ${ligne.trim()}`] : []));

/** Un texte à changer qui ne se trouve plus ne se voyait qu'à la seconde compilation. */
test("les retouches de la seconde app s'appliquent à ce code", () => {
  for (const [fichier, texte] of Object.entries(ouvertes(process.platform))) assert.notEqual(texte, readFileSync(fichier, "utf8"), fichier);
});

test("la page ne se lit que par une attente", () => {
  const fautes = readdirSync(import.meta.dirname)
    .filter((nom) => nom.endsWith(".mjs") && !FABRIQUE.has(nom))
    .flatMap((nom) => directes(readFileSync(join(import.meta.dirname, nom), "utf8")).map((faute) => `${nom}:${faute}`));
  assert.deepEqual(fautes, []);
});

test("un seul guet tourne en fond, au rythme que la machine a prouvé tenir", () => {
  const guets = readdirSync(import.meta.dirname).filter((nom) => nom.endsWith(".mjs") && nom !== "regles.essai.mjs").flatMap((nom) => readFileSync(join(import.meta.dirname, nom), "utf8").match(/setInterval\([\s\S]*?\n\s*\}, (\w+)\)/g) ?? []);
  assert.equal(guets.length, 1);
  assert.match(guets[0], /, GUET\)$/);
});

test("un geste trop long arrête tout avant la compilation, et se dit pendant un sujet", async (t) => {
  const travail = mkdtempSync(join(tmpdir(), "chrono-"));
  const lignes = [];
  const notes = { dire: (ligne) => lignes.push(ligne) };
  // Une horloge factice : la vraie, sur une machine chargée, allonge les gestes au hasard.
  let horloge = 0;
  t.mock.method(performance, "now", () => horloge);
  const occuper = (...durees) => () => void (horloge += durees.length > 1 ? durees.shift() : durees[0]);
  try {
    await chronometrer({ fenetres: occuper(5), provoquerUneDemande: () => {} }, { travail, notes });
    await assert.rejects(chronometrer({ fenetres: occuper(400), provoquerUneDemande: () => {} }, { travail, notes }), /fenetres prend 0\.40 s, pour 0\.35 s/);
    // Sous Windows, sans guet, le même geste est isolé : il a plus de temps.
    await chronometrer({ fenetres: occuper(400) }, { travail, notes });
  } finally {
    rmSync(travail, { recursive: true });
  }
  const poste = { fenetres: occuper(20, 30), nom: "poste" };
  const dire = surveiller(poste);
  poste.fenetres();
  poste.fenetres();
  dire(notes);
  // Le plus long des deux, pas leur somme.
  assert.match(lignes.at(-1), /fenetres 0\.03 s au pire, 2 fois/);
});

test("la règle voit une lecture directe", () => {
  for (const faute of ["if (await poste.voit('onglet', x)) y();", "const { textes } = poste; textes ();", 'poste["mesures"](a)', "const lire = poste.ecrit;"]) assert.equal(directes(faute).length, 1, faute);
  assert.equal(directes("  // ce que poste.voit(x) rendrait").length, 0);
});

/** Un poste dont deux lectures sur trois ne répondent rien, pire qu'une page neuve. */
const sourd = (texte, boutons = []) => {
  let tour = 0;
  const parle = () => tour++ % 3 === 1;
  return lectures({ textes: async () => (parle() ? texte : ""), voit: async (_, nom) => parle() && boutons.includes(nom), ecrit: async () => (parle() ? "x" : "") }, { pas: 20 });
};

/** Joue ceci sous une horloge factice, qui n'avance que quand rien d'autre n'est à faire. */
async function horsDuTemps(t, jouer) {
  t.mock.timers.enable({ apis: ["setTimeout", "Date"] });
  let fini = false;
  const jeu = jouer().finally(() => (fini = true));
  while (!fini) {
    await new Promise((suite) => setImmediate(suite));
    t.mock.timers.tick(5);
  }
  return jeu;
}

test("une page qui ne répond qu'une fois sur trois ne trompe aucune lecture", (t) => horsDuTemps(t, async () => {
  const page = sourd("Le PARC 3 produits", ["Fermer"]);
  assert.ok(await page.montre(["PARC", /\d produits/], 1));
  assert.equal(await page.montre("Autre", 0.4), null);
  assert.ok(await page.cache("Autre", { avec: "PARC", secondes: 0.4 }));
  assert.equal(await page.cache("produits", { avec: "PARC", secondes: 0.4 }), null);
  assert.equal(await page.jamais("Autre", { avec: "PARC", secondes: 0.4 }), true);
  assert.equal(await page.jamais("produits", { avec: "PARC", secondes: 0.4 }), false);
  assert.ok(await page.la("onglet", "Fermer", { secondes: 0.4 }));
  assert.equal(await page.partie("onglet", "Fermer", 1), false);
  assert.equal(await page.partie("onglet", "Ouvrir", 1), true);
  assert.equal(await page.lequel("chat", ["Ouvrir", "Fermer"], 1), "Fermer");
  assert.ok(await page.porte("Champ", "x", 1));
}));

test("une page muette ne prouve aucune absence", (t) => horsDuTemps(t, async () => {
  const page = sourd("");
  assert.equal(await page.cache("Autre", { avec: "PARC", secondes: 0.4 }), null);
  assert.equal(await page.jamais("Autre", { avec: "PARC", secondes: 0.4 }), false);
}));

test("sur Mac, chaque geste dit ses touches de commande", () => {
  const code = readFileSync(join(import.meta.dirname, "mac.swift"), "utf8");
  assert.equal(code.split(".post(tap:").length - 1, 1, "un seul endroit envoie les gestes : `envoyer`");
  assert.match(code, /geste\.flags = commandes\r?\n\s*geste\.post\(tap:/);
});
