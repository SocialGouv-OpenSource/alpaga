#!/usr/bin/env node
// Range les lignes de docs/ajouts/ dans le guide et la recette (#1933), puis efface ces fichiers.
//
//   node outils/ranger-ajouts.mjs              range (outils/preparer-version.sh, à chaque version)
//   node outils/ranger-ajouts.mjs --verifier   dit si tout se rangerait, sans rien écrire
//
// Chaque PR pose son propre fichier : deux PR n'écrivent plus au même endroit. Sa forme est dans
// docs/ajouts/README.md. Au moindre doute (section inconnue, ligne mal écrite), rien n'est écrit,
// et toutes les erreurs sont dites d'un coup. Lancé à la racine du dépôt, sans dépendance.
import { readdirSync, readFileSync, rmSync, writeFileSync } from "node:fs";

const DOSSIER = "docs/ajouts";
const DOCUMENTS = { guide: "docs/guide.md", recette: "docs/recette.md" };

const erreurs = [];
/** Un titre se compare sans tenir compte de l'apostrophe ni de l'espace tapées. */
const simple = (texte) => texte.normalize("NFC").replace(/['’]/g, "’").replace(/\s+/gu, " ").trim();
const retrait = (ligne) => ligne.length - ligne.trimStart().length;
/** Le texte d'une ligne de liste, sans son tiret, sa case ni ses étoiles. */
const contenu = (ligne) => simple(ligne.replace(/^\s*- (\[.\] )?/, "").replaceAll("**", ""));

/** Les sections d'un document : leur titre, et les lignes de leur début à leur fin (exclue). */
function sections(lignes) {
  const trouvees = [];
  let code = false;
  lignes.forEach((ligne, i) => {
    if (ligne.startsWith("```")) code = !code;
    const titre = code ? null : /^#{1,6} (.+)$/.exec(ligne);
    if (!titre) return;
    if (trouvees.length) trouvees.at(-1).fin = i;
    trouvees.push({ titre: simple(titre[1]), debut: i + 1, fin: lignes.length });
  });
  return trouvees;
}

/** Les blocs d'un ajout : document, section, ligne à suivre et lignes à ranger. */
function blocs(nom) {
  const trouves = [];
  const dire = (i, quoi) => erreurs.push(`${DOSSIER}/${nom}, ligne ${i + 1} : ${quoi}`);
  const lignes = readFileSync(`${DOSSIER}/${nom}`, "utf8").split(/\r?\n/);
  lignes.forEach((ligne, i) => {
    const bloc = trouves.at(-1);
    if (!ligne.trim()) return;
    if (ligne.startsWith("#")) {
      const titre = /^# (guide|recette) : (.+)$/u.exec(simple(ligne));
      if (!titre) dire(i, "un titre s'écrit « # guide : Section » ou « # recette : Section ».");
      trouves.push({ nom, i, document: titre?.[1], section: titre?.[2], apres: null, lignes: [] });
    } else if (!bloc) dire(i, "il manque le titre « # guide : Section » ou « # recette : Section ».");
    else if (/^après\s*:/u.test(ligne.normalize("NFC"))) {
      if (bloc.apres || bloc.lignes.length) dire(i, "« après : » s'écrit une fois, juste sous le titre.");
      bloc.apres = simple(ligne.normalize("NFC").replace(/^après\s*:/u, "")).replaceAll("**", "");
      if (!bloc.apres) dire(i, "« après : » attend le début d'une ligne de la section.");
    } else {
      const premiere = !bloc.lignes.length;
      if (!/^\s*- \S/.test(ligne)) dire(i, "chaque ligne à ranger commence par « - ».");
      else if (bloc.document === "recette" && retrait(ligne) === 0 && !ligne.startsWith("- [ ] "))
        dire(i, "une ligne de la recette commence par « - [ ] ».");
      else if (premiere && retrait(ligne) > 0 && !bloc.apres)
        dire(i, "une ligne en retrait complète une autre ligne : dire laquelle avec « après : ».");
      bloc.lignes.push(ligne.trimEnd());
    }
  });
  if (!trouves.length && !erreurs.some((e) => e.startsWith(`${DOSSIER}/${nom},`))) dire(0, "le fichier est vide.");
  for (const bloc of trouves) if (!bloc.lignes.length) dire(bloc.i, "aucune ligne à ranger sous ce titre.");
  return trouves;
}

/** Où va un bloc : le rang de la ligne du document devant laquelle il s'insère. */
function place(bloc, chemin, lignes) {
  const dire = (quoi) => void erreurs.push(`${DOSSIER}/${bloc.nom}, ligne ${bloc.i + 1} : ${quoi}`);
  const toutes = sections(lignes);
  const memes = toutes.filter((s) => s.titre === bloc.section);
  if (!memes.length)
    return dire(`pas de section « ${bloc.section} » dans ${chemin}. Il y a : ${toutes.map((s) => s.titre).join(" ; ")}.`);
  if (memes.length > 1) return dire(`plusieurs sections « ${bloc.section} » dans ${chemin}.`);
  const [{ debut, fin }] = memes;
  const rangs = [];
  for (let i = debut; i < fin; i++) if (/^\s*- /.test(lignes[i])) rangs.push(i);
  for (const ligne of bloc.lignes)
    if (rangs.some((i) => lignes[i].trim() === ligne.trim())) return dire(`déjà dans ${chemin} : « ${ligne.trim().slice(0, 60)} ».`);

  let suivie;
  if (bloc.apres) {
    const choix = rangs.filter((i) => contenu(lignes[i]).startsWith(bloc.apres));
    if (choix.length !== 1)
      return dire(`« ${bloc.apres} » commence ${choix.length ? `${choix.length} lignes` : "aucune ligne"} de « ${bloc.section} » : il en faut une.`);
    suivie = choix[0];
  } else {
    suivie = rangs.filter((i) => retrait(lignes[i]) === 0).at(-1);
    if (suivie === undefined) return dire(`« ${bloc.section} » n'a pas de liste dans ${chemin}.`);
  }
  // Après la ligne suivie et celles qui la complètent, en retrait.
  const niveau = retrait(lignes[suivie]);
  let i = suivie + 1;
  for (let j = i; j < fin; j++) {
    if (!lignes[j].trim()) continue; // Un paragraphe en retrait peut suivre une ligne vide.
    if (retrait(lignes[j]) <= niveau) break;
    i = j + 1;
  }
  return i;
}

const verifier = process.argv[2] === "--verifier";
if (process.argv.length > (verifier ? 3 : 2)) {
  console.error("usage : node outils/ranger-ajouts.mjs [--verifier]");
  process.exit(2);
}

const noms = readdirSync(DOSSIER).filter((nom) => nom !== "README.md" && !nom.startsWith("."));
const bons = noms.filter((nom) => /^[0-9]+(-[a-z0-9-]+)?\.md$/.test(nom));
for (const nom of noms) if (!bons.includes(nom)) erreurs.push(`${DOSSIER}/${nom} : le nom est le numéro du ticket, comme 1933.md.`);
bons.sort((a, b) => parseInt(a) - parseInt(b) || (a < b ? -1 : 1));

const aRanger = bons.flatMap(blocs);
const vues = new Map();
for (const bloc of aRanger)
  for (const ligne of bloc.lignes) {
    const cle = `${bloc.document} ${ligne}`;
    if (vues.has(cle) && retrait(ligne) === 0) erreurs.push(`${DOSSIER}/${bloc.nom} : aussi dans ${vues.get(cle)} : « ${ligne.slice(0, 60)} ».`);
    vues.set(cle, bloc.nom);
  }
const ecrits = [];
for (const [document, chemin] of Object.entries(DOCUMENTS)) {
  const lignes = readFileSync(chemin, "utf8").split("\n");
  // Les places se cherchent toutes dans le document d'avant ; au même endroit, l'ordre est celui des tickets.
  const ajouts = new Map();
  for (const bloc of aRanger.filter((b) => b.document === document && b.lignes.length)) {
    const i = place(bloc, chemin, lignes);
    if (i !== undefined) ajouts.set(i, [...(ajouts.get(i) ?? []), ...bloc.lignes]);
  }
  if (ajouts.size) {
    const texte = lignes.flatMap((l, i) => [...(ajouts.get(i) ?? []), l]);
    ecrits.push([chemin, [...texte, ...(ajouts.get(lignes.length) ?? [])].join("\n")]);
  }
}

if (erreurs.length) {
  console.error(`Rien n'est rangé :\n${erreurs.map((e) => `- ${e}`).join("\n")}`);
  process.exit(1);
}
if (!verifier) {
  for (const [chemin, texte] of ecrits) writeFileSync(chemin, texte);
  for (const nom of bons) rmSync(`${DOSSIER}/${nom}`);
}
const total = aRanger.reduce((n, bloc) => n + bloc.lignes.length, 0);
console.log(bons.length ? `${verifier ? "Prêt à ranger" : "Rangé"} : ${total} ligne(s) de ${bons.length} fichier(s).` : `Aucun ajout dans ${DOSSIER}.`);
