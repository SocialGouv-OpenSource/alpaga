// Parcours d'essai de la source (branche jetable) : la vraie app, de la clé saisie aux produits
// affichés, sur une machine jetable de GitHub. Ce que chaque point prouve, et ce qu'il ne prouve pas,
// est dans la note coque-source-parcours.md.
//
//   node outils/essai-source/parcours.mjs verifier <travail>
//       ce que la machine permet, avant de compiler (une minute). Sans l'accessibilité ou l'outil du
//       Mac, rien ne se pilote : tout s'arrête. Trousseau, certificat et proxy ne servent qu'à la
//       source : un avertissement, et la suite se joue. Sous Windows, le détecteur de
//       fenêtres s'éprouve aussi, avec Edge (`detecteur.mjs`) : aveugle, tout s'arrête. Un geste du
//       système trop long arrête tout aussi (`chrono.mjs`) ;
//   node outils/essai-source/parcours.mjs nettoyer
//       retire le proxy d'essai s'il est resté : il couperait les téléchargements de la suite ;
//   node outils/essai-source/parcours.mjs jouer <app> <sortie> <travail>
//       le parcours : les points 1 à 7 ;
//   node outils/essai-source/parcours.mjs micro <app> <sortie> <travail> <fermee|ouverte>
//       qui refuse le micro à la page et à un cadre (Windows) ;
//   node outils/essai-source/parcours.mjs ecran <app> <sortie> <travail> <app|filtre|aucune>
//       l'écran demandé après un vrai clic, et ce que le système en montre ;
//   node outils/essai-source/parcours.mjs onglet <app> <sortie> <travail>
//       le moteur d'un onglet épinglé s'arrête d'un coup : l'onglet reste, vide, et se rouvre ;
//   node outils/essai-source/parcours.mjs dock <app> <sortie> <travail> <app|aucune>
//       la page en plein écran, la souris menée au bord bas : le Dock vient-il (Mac) ;
//   node outils/essai-source/parcours.mjs tardive <app> <sortie> <travail> <app|aucune>
//       la session se ferme pendant qu'une page s'ouvre : reste-t-elle devant l'écran de connexion ;
//   node outils/essai-source/parcours.mjs zoom <app> <sortie> <travail>
//       la taille du texte, réglée d'un onglet puis du chat : la page suit, sous la barre (#1240) ;
//   node outils/essai-source/parcours.mjs voix <app> <sortie> <travail>
//       la coque coupe le micro, et la page dit pourquoi, même si elle met du temps à revenir (Windows).
//
// « TÉMOIN » : la même vérification sur un cas mauvais. Elle doit le voir, sinon elle ne prouve rien.
// Un échec dit à qui la faute : « la coque » (ce qu'on éprouve), « l'essai » (un témoin ou une
// condition de l'essai n'y est pas : le reste du point ne prouve rien), « à trancher » (un geste n'a
// pas abouti ; l'image et le journal de l'app le diront).
//
// Les pages ne se lisent que par `lectures.mjs`, qui attend et réessaie.

import { execFileSync } from "node:child_process";
import { randomBytes } from "node:crypto";
import { existsSync, mkdirSync, mkdtempSync, readFileSync, readdirSync, renameSync, rmSync, writeFileSync } from "node:fs";
import http from "node:http";
import { tmpdir } from "node:os";
import { dirname, join, resolve } from "node:path";
import { certificat } from "./certificat.mjs";
import { GUET, chronometrer, surveiller } from "./chrono.mjs";
import { aLaMachine, attendre, change, dormir, porteurs, propre, rang, seulementSurGitHub } from "./commun.mjs";
import { detecteur, detecteurDuDock, observerFenetreVide, partDeBande } from "./detecteur.mjs";
import { lectures } from "./lectures.mjs";
import { CHEMIN, grist, matrix, proxy } from "./serveurs.mjs";

const CASE = "~^Le PARC \\(essai\\)";
const OUVRIR = "~(?i)^ouvrir le parc$";
const COMPTE = "~^Mon compte";
/** L'onglet du chat, dans la barre. */
const CHAT = "~^Chat($|[ :,])";
/** Ce qui dit que la page du PARC est là. */
const FERMER = "~^Fermer l’onglet Le PARC";
/** L'onglet du PARC, dans la barre, quel que soit son état. */
const ONGLET = "~^Le PARC($|,)";
const PAGE = "~^(Actualiser|Lecture…)$";
/** Le même, sans configuration : la page n'a rien à relire, et cache « Actualiser ». */
const PAGE_SEULE = "~^(Plein écran|Quitter le plein écran)$";
const FICHIER = "source-parc.json";
/** Ce qui dit qu'une clé est gardée ; puis le nom qu'il prend quand tout est à effacer (#1248). */
const TRACE = "trace-parc.json";
const MARQUE = "trace-parc.effacer";

/** Ce que l'app lirait dans un Grist inventé. */
const configuration = (serveur) => ({
  serveur,
  document: "docInvente",
  table: "Produits",
  colonnes: { nom: "Nom", departement: "Equipe", phase: "Etape", audience: "Public" },
  phases: { Maintien: 1, Cadrage: 4 },
  audiences: { Petit: 0, Grand: 3 },
  titre: "Le PARC",
  entete: "Organisation fictive",
  source: "Table inventée",
});
const ligne = (Nom, Equipe) => ({ Nom, Equipe, Etape: "Maintien", Public: "Petit" });
// Des noms absents du jeu de démonstration : les voir, c'est avoir lu ce serveur.
const MATIN = [ligne("Parcours Un", "Rade"), ligne("Parcours Deux", "Rade"), ligne("Parcours Trois", "Côte")];
const SOIR = [...MATIN, ligne("Parcours Quatre", "Côte")];

/** Le compte des vérifications. Un point qui casse n'empêche pas les suivants. */
export function carnet({ ecrire = console.log } = {}) {
  const compte = { bons: 0, echecs: [], nonJoues: [] };
  const secrets = [];
  const dire = (ligne) => ecrire(secrets.reduce((reste, secret) => reste.replaceAll(secret, "<inventé>"), ligne));
  const rendu = {
    /** Ce texte ne sortira pas : ni au journal du lancement, ni dans les fichiers publiés. */
    taire: (secret) => secrets.push(secret),
    secrets,
    compte,
    dire,
    voir(quoi, bon, faute = "la coque") {
      if (bon) compte.bons++;
      else compte.echecs.push(`[${faute}] ${quoi}`);
      dire(bon ? `OK : ${quoi}` : `::error::ÉCHEC, ${faute} : ${quoi}`);
      return !!bon;
    },
    temoin(quoi, vu) {
      return rendu.voir(`TÉMOIN, ${quoi}`, vu, "l'essai");
    },
    /** Ce que l'essai doit avoir obtenu pour que la suite prouve quelque chose. */
    condition(quoi, vu) {
      return rendu.voir(`CONDITION, ${quoi}`, vu, "l'essai");
    },
    casse(quoi, erreur) {
      return rendu.voir(`${quoi} : ${erreur.message}`, false, erreur.faute ?? "à trancher");
    },
    observer: (quoi) => dire(`OBSERVÉ : ${quoi}`),
    nonJoue(quoi, raison) {
      compte.nonJoues.push(quoi);
      dire(`::warning::NON JOUÉ : ${quoi} (${raison})`);
    },
    bilan() {
      dire(`=== Bilan : ${compte.bons} bons, ${compte.echecs.length} en échec, ${compte.nonJoues.length} non joués`);
      compte.echecs.forEach((quoi) => dire(`  échec : ${quoi}`));
      compte.nonJoues.forEach((quoi) => dire(`  non joué : ${quoi}`));
      return compte.echecs.length || compte.nonJoues.length ? 1 : 0;
    },
  };
  return rendu;
}

/** Les gestes d'une personne dans l'app, les mêmes pour les deux parcours. */
function pas(poste) {
  const lire = lectures(poste);
  const { montre, la, lequel } = lire;
  return {
    ...lire,
    async demo() {
      await poste.cliquer("chat", "Mode démo");
      if (!(await la("chat", COMPTE, { secondes: 30 }))) throw new Error("la démo ne s'affiche pas");
    },
    async reglages() {
      // Déjà ouverts : le bouton du compte est derrière eux.
      if (await montre("Regrouper les non-lus en tête", 1)) return;
      // Sans onglet, il n'y a pas de barre, et le compte est déjà là.
      if ((await lequel("chat", [CHAT, COMPTE])) === CHAT) await poste.cliquer("chat", CHAT);
      await poste.cliquer("chat", COMPTE);
      await poste.cliquer("chat", "Apparence");
      if (!(await montre("Regrouper les non-lus en tête"))) throw new Error("les réglages ne s'affichent pas");
    },
    async ouvrir(page = PAGE) {
      await poste.cliquer("chat", OUVRIR);
      if (!(await la("onglet", page, { secondes: 30 }))) throw new Error("la page du PARC ne s'affiche pas");
    },
    /** Depuis l'écran de connexion. Le compte et le serveur sont inventés, la session est celle du moteur. */
    async entrer(qui, motDePasse) {
      await poste.cliquer("chat", "Autre serveur");
      await poste.saisir("chat", "Identifiant", qui);
      await poste.saisir("chat", "Mot de passe", motDePasse);
      await poste.cliquer("chat", "Se connecter");
      if (!(await la("chat", COMPTE, { secondes: 60 }))) throw new Error("la session ne s'ouvre pas");
    },
  };
}

/** L'app est-elle partie d'elle-même ? Le dit en clair, avec ce que le système en sait. */
async function direLaFin(poste, { dire }) {
  if (!poste.disparue()) return false;
  dire("OBSERVÉ : l'app s'est fermée d'elle-même, sans que le parcours l'ait demandé");
  const lignes = await Promise.resolve().then(() => poste.fin()).catch((erreur) => [`raison illisible : ${erreur.message}`]);
  lignes.forEach((ligne) => dire(`  ${ligne}`));
  // Dit une fois : le poste l'oublie.
  poste.tuer();
  return true;
}

/** Après une erreur : ce qui se lisait à l'écran, ou pourquoi il n'y a plus rien à lire. */
async function direOuOnEnEst(poste, notes) {
  if (await direLaFin(poste, notes)) return;
  if (poste.vit()) notes.dire(`À l'écran : ${(await pas(poste).enCeMoment()).slice(0, 1500)}`);
}

/** Retire le proxy d'essai, même s'il n'a été posé qu'à moitié. Ne lève jamais. */
async function sansProxy(poste, { dire }) {
  for (let essai = 1; essai <= 3; essai++) {
    try {
      poste.retirerProxy();
    } catch (erreur) {
      dire(`Proxy, essai ${essai} : ${erreur.message}`);
    }
    if (await attendre(() => !poste.proxyPose(), 10)) return true;
  }
  return false;
}

/** Le parcours entier, sur ce poste. */
export async function jouer(celui, { travail, notes = carnet() }) {
  const poste = { ...celui };
  for (const geste of ["approuve", "approuver", "poserProxy", "retirerProxy", "proxyPose", "clePresente", "remplacerLaCle", "provoquerUneDemande"])
    if (poste[geste]) poste[geste] = aLaMachine(poste[geste]);
  const { voir, observer, dire, nonJoue } = notes;
  const temoin = notes.temoin.bind(notes);
  // Inventés à chaque lancement.
  const cle = `cle-inventee-${randomBytes(12).toString("hex")}`;
  const motDePasse = `mdp-invente-${randomBytes(6).toString("hex")}`;
  notes.taire(cle);
  notes.taire(motDePasse);
  let papiers;
  try {
    papiers = certificat(mkdtempSync(join(travail, "certificat-")));
  } catch (erreur) {
    notes.condition(`un certificat inventé se fabrique : ${erreur.message}`, false);
    nonJoue("toute la source", "pas de certificat, donc pas de serveur inventé");
    return notes;
  }
  const g = await grist({ cle, certificat: papiers, produits: MATIN });
  const relais = await proxy({ cle, hote: `localhost:${g.port}` });
  const tchap = await matrix({ utilisateurs: ["essai", "voisin"], motDePasse });
  const config = (nom) => join(poste.config, nom);
  const garde = join(poste.donnees, FICHIER);
  const trace = join(poste.donnees, TRACE);
  const marque = join(poste.donnees, MARQUE);
  const tout = () => poste.clePresente() && existsSync(garde) && existsSync(trace);
  const plusRien = () => !poste.clePresente() && ![garde, trace, marque].some((nom) => existsSync(nom));
  const poser = (nom, contenu) => {
    mkdirSync(poste.config, { recursive: true });
    writeFileSync(config(nom), JSON.stringify(contenu, null, 2));
  };

  const { montre, cache, jamais, la, partie, lequel, demo, reglages, ouvrir, ...suite } = pas(poste);
  /** Ce qui se lit dans les réglages ouverts, et la date de la dernière lecture dans la page. */
  const [DES_REGLAGES, LU_LE] = ["Regrouper les non-lus en tête", /lu le \d/];
  // Deux demandes sont espacées de 5 s : plus tôt, la page reçoit ce qui vient d'être lu.
  const actualiser = async () => {
    await dormir(6000);
    await poste.cliquer("onglet", "Actualiser");
  };
  const lancer = async (nom) => {
    await poste.lancer(nom);
    await demo();
  };
  // Le réglage d'Alpaga pour un serveur hors Tchap (#1179). Le compte et le serveur sont inventés ; la
  // session, son moteur et ses événements sont ceux de l'app. Sans session, pas de clé (#1248).
  const entrer = (qui) => suite.entrer(qui, motDePasse);
  /** La suppression se confirme : le premier bouton seul n'efface rien. */
  const supprimer = async () => {
    await poste.cliquer("chat", "Supprimer la clé et les données lues");
    await poste.cliquer("chat", "Confirmer la suppression");
  };
  /** Ouvre l'app, qui reprend sa session. Sans session, `qui` se connecte, après `avant`. */
  const lancerConnecte = async (nom, qui = null, avant = null) => {
    poser("autre-serveur.json", { actif: true, adresse: tchap.adresse });
    await poste.lancer(nom);
    const vu = { [COMPTE]: "session", "Autre serveur": "connexion" }[await lequel("chat", [COMPTE, "Autre serveur"], 40)];
    if (vu === "session" && !qui) return;
    if (vu !== "connexion" || !qui) throw new Error(vu ? `l'app s'ouvre sur « ${vu} »` : "l'app ne montre ni session ni connexion");
    if (avant) await avant();
    await entrer(qui);
  };
  /** Une clé au trousseau et des produits lus, depuis les réglages. */
  const ranger = async () => {
    await reglages();
    // Un effacement raté plus haut a déjà son échec : il ne cache pas ce qui suit.
    if (existsSync(marque) || existsSync(trace)) {
      await supprimer();
      await montre("Aucune clé n’est enregistrée.");
    }
    await poste.saisir("chat", "Clé d’accès à Grist", cle);
    await poste.cliquer("chat", "Enregistrer la clé");
    if (!(await montre("Une clé est enregistrée."))) throw new Error("la clé ne s'enregistre pas");
    await ouvrir();
    await actualiser();
    if (!(await attendre(tout, 25))) throw new Error("rien à effacer : le point ne prouverait rien");
  };
  const image = (nom) => {
    try {
      poste.photo(nom);
    } catch (erreur) {
      dire(`Image impossible (${nom}) : ${erreur.message}`);
    }
  };
  // Toute fenêtre neuve est notée, sans savoir laquelle serait la question du trousseau : c'est le
  // dernier point qui l'apprendra.
  const programme = (fenetre) => fenetre.split("|")[1];
  const guets = new Map();
  let guetEnPanne = false;
  const guetter = async (quand, corps) => {
    // Sous Windows, il n'y a pas de question à guetter, et lister les fenêtres y arrête le parcours plus
    // d'une seconde à chaque fois : la page paraîtrait ne plus répondre.
    if (!poste.provoquerUneDemande) return corps();
    const deja = new Set(poste.fenetres().map(rang));
    const vues = [];
    guets.set(quand, vues);
    const guet = setInterval(() => {
      try {
        vues.push(...poste.fenetres().filter((fenetre) => !deja.has(rang(fenetre))).map(programme));
      } catch {
        guetEnPanne = true;
      }
    }, GUET);
    try {
      return await corps();
    } finally {
      clearInterval(guet);
    }
  };
  // Ce qu'un point attend de ceux d'avant. Sans cela, il accuserait la coque à tort : il n'est pas joué.
  let https = false;
  const besoins = {
    app: () => poste.vit() || "l'app du point d'avant n'est plus ouverte",
    https: () => https || "le certificat inventé n'a pas été approuvé par la machine",
    produits: () => existsSync(garde) || "aucun produit n'a été lu ni gardé",
  };
  /** Un point. S'il casse, ce qui se lisait à l'écran est dit, et l'app est fermée pour le suivant. */
  const point = async (titre, demande, corps) => {
    dire(`=== ${titre}`);
    const manque = demande.map((quoi) => besoins[quoi]()).find((rendu) => rendu !== true);
    if (manque) return nonJoue(titre, manque);
    try {
      await corps();
    } catch (erreur) {
      notes.casse(titre, erreur);
      image(`echec-${titre.slice(0, 7).replace(/\W+/g, "-")}`);
      await direOuOnEnEst(poste, notes);
      await poste.quitter().catch(() => poste.tuer());
    }
  };

  await point("Point 7. Sans integrations.json : rien ne part, rien n'est rangé", [], async () => {
    poser("grist.json", configuration(g.adresse));
    rmSync(config("integrations.json"), { force: true });
    await lancer("7-sans-reglage");
    await reglages();
    voir("aucune case du PARC dans les réglages", await jamais("Le PARC (essai)", { avec: DES_REGLAGES, secondes: 2 }));
    await dormir(5000);
    voir("le serveur n'a reçu aucune connexion", g.vu.connexions === 0);
    voir("le trousseau n'a rien au nom de la source", !poste.clePresente());
    voir("aucune donnée gardée", !existsSync(garde));
    image("7-reglages-sans-case");
    await poste.quitter();
  });

  await point("Point 8. Sans session, en démo : la clé est refusée", [], async () => {
    poser("integrations.json", { parc: true });
    await lancer("8-demo");
    await reglages();
    await poste.saisir("chat", "Clé d’accès à Grist", cle);
    await poste.cliquer("chat", "Enregistrer la clé");
    voir("l'app dit que la session n'est pas ouverte, et que rien n'est gardé", await montre("Votre session n’est pas ouverte : la clé n’a pas été gardée."));
    voir("rien au trousseau, aucun fichier", plusRien());
    voir("le serveur n'a reçu aucune connexion", g.vu.connexions === 0);
    image("8-demo");
    await poste.quitter();
  });

  await point("Point 1. La clé, saisie dans les réglages", [], async () => {
    poser("integrations.json", { parc: false });
    await lancerConnecte("1-chaine", "essai");
    await reglages();
    temoin("avec integrations.json, la même lecture des réglages voit la case", await montre([DES_REGLAGES, "Le PARC (essai)"]));
    voir("case décochée : aucune connexion", g.vu.connexions === 0);
    await poste.cliquer("chat", CASE);
    voir("cochée, elle demande une clé", await montre("Aucune clé n’est enregistrée."));
    voir("elle dit à quel serveur la clé ira", await montre(new RegExp(`localhost(:${g.port})? seulement`)));
    await poste.saisir("chat", "Clé d’accès à Grist", cle);
    image("1-cle-saisie");
    voir("la clé ne se lit pas à l'écran", await jamais(cle, { avec: DES_REGLAGES, secondes: 1 }));
    // La configuration du poste change sous les réglages ouverts. Ce serveur n'existe pas.
    poser("grist.json", configuration("https://autre.invalid"));
    await poste.cliquer("chat", "Enregistrer la clé");
    voir("le serveur a changé : la clé est refusée, et l'app le dit", await montre("Le serveur a changé dans la configuration de ce poste"));
    voir("la page montre le nouveau serveur", await montre("autre.invalid seulement"));
    voir("rien au trousseau, aucun fichier", plusRien());
    poser("grist.json", configuration(g.adresse));
    // Le même refus dans l'autre sens, puis le bon serveur est sous les yeux.
    await poste.cliquer("chat", "Enregistrer la clé");
    if (!(await montre(/envoyée à localhost(:\d+)? seulement/))) throw new Error("la page ne montre pas le serveur revenu");
    await poste.cliquer("chat", "Enregistrer la clé");
    voir("la clé est dite enregistrée", await montre("Une clé est enregistrée."));
    temoin("le trousseau a maintenant l'élément que le point 7 n'y trouvait pas", poste.clePresente());
    voir("enregistrer la clé n'envoie rien", g.vu.connexions === 0);
    const dit = existsSync(trace) ? readFileSync(trace, "utf8") : "";
    voir("une trace dit qu'une clé est là, sans la clé, ni l'adresse, ni le compte", !!dit && ![cle, "localhost", "essai"].some((quoi) => dit.includes(quoi)));
    if (dit) voir(`seule la personne lit la trace (${poste.droits(trace).dit})`, poste.droits(trace).bon);
  });

  await point("Point 2. https : un certificat que la machine n'approuve pas", ["app"], async () => {
    const serveur = join(papiers.autorite, "..", "serveur.pem");
    notes.condition("la machine n'approuve pas ce certificat", !poste.approuve(serveur));
    await ouvrir();
    voir("la page dit que le serveur est injoignable", await montre(/Produits non relus.*le serveur est injoignable/));
    voir("l'app a bien frappé à la porte", g.vu.connexions > 0);
    voir("aucune demande n'est arrivée : la clé n'est pas partie", g.vu.demandes.length === 0);
    voir("le jeu inventé garde son bandeau", await montre("Données de démonstration"));
    image("2-certificat-refuse");
    poste.approuver(papiers.autorite);
    https = notes.condition("la machine approuve maintenant ce certificat", await attendre(() => poste.approuve(serveur), 20));
    if (!https) return poste.refus && observer(`ce qu'en dit la machine : ${poste.refus(serveur)}`);
    await actualiser();
    temoin("approuvé, la même page montre les produits", await montre("Parcours Deux"));
    const [demande] = g.vu.demandes;
    temoin("la même mesure voit maintenant la demande, et la bonne clé", g.vu.demandes.length === 1 && demande.cle === "bonne");
    voir("un GET, à l'adresse de la table, au nom d'Alpaga", demande?.methode === "GET" && demande.chemin === CHEMIN && demande.agent === "Alpaga");
  });

  await point("Point 1, suite. Les produits, leur date, « Actualiser », un échec", ["app", "https"], async () => {
    voir("les trois produits, et leur nombre", await montre(["Parcours Un", "Parcours Deux", "Parcours Trois", /3 produits/]));
    voir("d'où ils viennent, et leur date", await montre(/Table inventée · lu le \d{1,2}(er)? \S+ \d{4} à \d\d:\d\d/));
    voir("ni bandeau de démonstration, ni échec", await jamais(/Données de démonstration|Produits non relus/, { avec: "Parcours Un", secondes: 1 }));
    image("1-produits");
    g.etat.produits = SOIR;
    temoin("sans « Actualiser », le quatrième produit ne paraît pas", await jamais("Parcours Quatre", { avec: "Parcours Trois", secondes: 3 }));
    await actualiser();
    voir("« Actualiser » montre le quatrième", await montre(["Parcours Quatre", /4 produits/]));
    g.etat.panne = 503;
    await actualiser();
    voir("un échec se dit, avec son code", await montre(/Produits non relus.*erreur \(503\)/));
    voir("les produits et leur date restent", await montre(["Parcours Quatre", LU_LE]));
    image("1-echec");
    g.etat.panne = 0;
    await actualiser();
    voir("la lecture suivante efface l'échec", await cache("Produits non relus", { avec: LU_LE }));
    const journal = poste.journal();
    voir("le journal dit la durée et le nombre", /source de « parc » : 4 lignes lues en \d+ ms/.test(propre(journal)));
    voir("ni la clé ni l'adresse au journal", !journal.includes(cle) && !journal.includes(CHEMIN) && !journal.includes("docInvente"));
  });

  await point("Point 6. Les droits du fichier gardé, et ce qu'il contient", ["app", "https", "produits"], async () => {
    const droits = poste.droits(garde);
    voir(`seule la personne le lit (${droits.dit})`, droits.bon);
    const copie = poste.ouvrirATous(garde);
    const ouverts = poste.droits(copie);
    temoin(`une copie ouverte à tous est vue comme telle (${ouverts.dit})`, !ouverts.bon);
    rmSync(copie);
    voir("il porte les produits", readFileSync(garde, "utf8").includes("Parcours Quatre"));
    // L'app tourne : ce que Windows tient fermé est compté, et relu app fermée au point 4.
    const trouve = porteurs(poste.dossiers, cle);
    voir(`la clé n'est dans aucun fichier de l'app (${trouve.lus} lus, ${trouve.muets} fermés) ${trouve.trouves.join(", ")}`, trouve.trouves.length === 0 && trouve.lus > 0);
    writeFileSync(config("temoin.txt"), `x${cle}x`);
    temoin("la même recherche trouve une clé posée exprès", porteurs(poste.dossiers, cle).trouves.join() === "temoin.txt");
    rmSync(config("temoin.txt"));
  });

  await point("Point 3. Le proxy du système", ["app", "https"], async () => {
    voir("avant : aucune demande n'est passée par le proxy", relais.vu.tunnels.length === 0);
    const avant = g.vu.demandes.length;
    let retire = false;
    try {
      poste.poserProxy(relais.port);
      if (!notes.condition("le proxy est posé dans le système", await attendre(() => poste.proxyPose(), 15))) return;
      await actualiser();
      voir("les produits se relisent", await attendre(() => g.vu.demandes.length === avant + 1, 25));
      const [tunnel] = relais.vu.tunnels;
      voir(`la demande est passée par lui (${relais.vu.tunnels.length} tunnel, ${tunnel?.octets ?? 0} octets)`, relais.vu.tunnels.length === 1 && tunnel.octets > 0);
      voir("il ne voit ni la clé ni l'adresse complète, à l'entrée comme dans le tunnel", tunnel && ![tunnel.entete, tunnel.tunnel].some((vu) => vu.cle || vu.adresse));
      await enClair(relais.port, `${g.adresse.replace("https", "http")}${CHEMIN}`, cle);
      temoin("envoyées en clair, il reconnaît les deux", relais.vu.enClair.length === 1 && relais.vu.enClair[0].cle && relais.vu.enClair[0].adresse);
      relais.etat.ferme = true;
      await actualiser();
      temoin("s'il refuse, la lecture échoue et rien n'arrive au serveur : l'app ne le contourne pas", (await montre(/Produits non relus.*injoignable/)) && g.vu.demandes.length === avant + 1);
      relais.etat.ferme = false;
      if (poste.systeme === "windows") {
        // L'autre forme que Windows accepte. Le client réseau du chat est le même : ce n'est pas un
        // défaut de la source, seulement une chose à savoir.
        poste.poserProxy(relais.port, `https=127.0.0.1:${relais.port}`);
        const [t, d] = [relais.vu.tunnels.length, g.vu.demandes.length];
        await actualiser();
        await dormir(12_000);
        observer(`proxy réglé par protocole (« https=hôte:port ») : ${g.vu.demandes.length > d ? "la demande passe" : `la demande échoue, ${relais.vu.illisibles} connexion(s) que le proxy ne sait pas lire`} ; ${relais.vu.tunnels.length - t} tunnel(s)`);
      }
    } finally {
      relais.etat.ferme = false;
      retire = await sansProxy(poste, notes);
      notes.condition("le proxy est retiré", retire);
    }
    if (!retire) return;
    const passes = relais.vu.tunnels.length;
    await actualiser();
    temoin("sans proxy réglé, la demande ne passe plus par lui", (await cache("Produits non relus", { avec: LU_LE })) && relais.vu.tunnels.length === passes);
  });

  let eteint = false;
  const rallumer = async () => {
    if (eteint) await g.allumer();
    eteint = false;
  };
  await point("Point 4. L'app quittée, puis rouverte, serveur éteint", ["https", "produits"], async () => {
    await poste.quitter();
    const trouve = porteurs(poste.dossiers, cle);
    voir(`app fermée, la clé n'est dans aucun de ses fichiers (${trouve.lus} lus, ${trouve.muets} fermés)`, trouve.trouves.length === 0);
    await g.eteindre();
    eteint = true;
    const avant = g.vu.demandes.length;
    await guetter("la relance", async () => {
      await lancerConnecte("4-relance");
      await reglages();
      voir("la clé est toujours enregistrée", await montre("Une clé est enregistrée."));
      await ouvrir();
      voir("les derniers produits et leur date s'affichent, serveur éteint", await montre(/Parcours Quatre.*lu le \d|lu le \d.*Parcours Quatre/));
      voir("la page dit que le serveur est injoignable", await montre(/Produits non relus.*injoignable/));
      image("4-serveur-eteint");
      voir("ce sont bien les produits gardés : le serveur n'a rien reçu", g.vu.demandes.length === avant);
      await rallumer();
      await actualiser();
      voir("serveur rallumé, la demande part avec la même clé", (await attendre(() => g.vu.demandes.length === avant + 1, 25)) && g.vu.demandes.at(-1).cle === "bonne");
      voir("la page le montre", await cache("Produits non relus", { avec: LU_LE }));
    });
    if (!poste.provoquerUneDemande) observer("fenêtre du trousseau : sans objet ici, Windows n'en a pas pour une clé rangée par la même personne");
  });

  await point("Point 5. La clé est au compte qui l'a saisie", ["https", "produits"], async () => {
    // Le point 4 a pu casser serveur éteint : la relecture manquée serait mise sur le compte de la coque.
    await rallumer();
    if (!poste.vit()) await lancerConnecte("5-reprise");
    if (!voir("au départ, la clé, les produits et la trace sont là", tout())) throw new Error("rien à effacer : le point ne prouverait rien");
    voir("une vraie session du moteur est ouverte", tchap.vu.connexions > 0);
    tchap.expirer();
    voir("le serveur ferme la session : l'app le dit", await montre("Votre session a été fermée", 60));
    await dormir(5000);
    temoin("une session perdue garde tout", tout());
    await poste.quitter();
    // Au lancement d'un poste sans session, le moteur envoie le même état qu'à une déconnexion voulue.
    tchap.vider();
    // L'onglet épinglé revient au lancement, vide : sa page peut s'ouvrir avant la session.
    poser("onglets.json", { epingles: ["parc"] });
    const recues = g.vu.demandes.length;
    await lancerConnecte("5-perdue", "essai", async () => {
      await poste.cliquer("chat", ONGLET);
      await ouvrir();
      const fermee = /Produits non relus.*session n’est pas/;
      voir("sans session, la page ne montre aucun produit gardé", (await montre(fermee)) && (await jamais("Parcours Quatre", { avec: fermee, secondes: 1 })));
      image("5-page-sans-session");
      await dormir(6000);
      voir("et rien ne part au serveur", g.vu.demandes.length === recues);
      await poste.cliquer("chat", CHAT);
    });
    voir("la session ouverte, la page se relit sans aucun geste", await attendre(() => g.vu.demandes.length === recues + 1, 30));
    await poste.cliquer("chat", ONGLET);
    voir("et montre les produits", await montre("Parcours Quatre"));
    rmSync(config("onglets.json"), { force: true });
    temoin("ouvrir l'app sans session, puis se reconnecter au même compte, garde tout", tout());
    await reglages();
    voir("le même compte retrouve sa clé", await montre("Une clé est enregistrée."));
    tchap.expirer();
    if (!(await montre("Votre session a été fermée", 60))) throw new Error("la session ne se perd pas une seconde fois");
    tchap.vider();
    await entrer("voisin");
    voir("un autre compte se connecte : la clé, les produits et la trace sont effacés", await attendre(plusRien, 20));
    await reglages();
    voir("il lui est dit qu'aucune clé n'est enregistrée", await montre("Aucune clé n’est enregistrée."));
    image("5-autre-compte");
  });

  await point("Point 5, suite. L'effacement va jusqu'au bout", ["https"], async () => {
    if (!poste.vit()) {
      if (existsSync(garde)) throw new Error("le point d'avant n'est pas allé au bout");
      await lancerConnecte("5-suite");
    }
    await guetter("l'effacement", async () => {
      await ranger();
      await reglages();
      await poste.cliquer("chat", CASE);
      voir("décochée, la case dit qu'une clé reste", await montre("Une clé est encore gardée sur ce poste."));
      voir("et ne propose que de la supprimer", (await la("chat", "Supprimer la clé et les données lues")) && (await partie("chat", "Remplacer la clé", 2)) && (await partie("chat", "Enregistrer la clé", 2)));
      image("5-cle-qui-reste");
      if (poste.remplacerLaCle) {
        poste.remplacerLaCle();
        notes.condition("la clé au trousseau est celle d'un autre programme", poste.clePresente());
      }
      await poste.cliquer("chat", "Supprimer la clé et les données lues");
      temoin("l'app demande une confirmation, et rien n'est encore effacé", (await la("chat", "Garder la clé", { secondes: 10 })) && poste.clePresente() && existsSync(garde) && existsSync(trace));
      image("5-confirmation");
      await poste.cliquer("chat", "Confirmer la suppression");
      voir("supprimée des réglages : plus rien au trousseau ni sur le poste", await attendre(plusRien, 20));
      await poste.cliquer("chat", CASE);

      // L'app quittée entre la marque et l'effacement laisse exactement ces fichiers. Les poser à la
      // main vaut mieux que de tuer l'app au bon moment : elle efface en quelques millisecondes.
      await ranger();
      await poste.quitter();
      renameSync(trace, marque);
      temoin("avant la relance, la clé et les produits sont encore là", poste.clePresente() && existsSync(garde));
      await lancerConnecte("5-interrompu");
      voir("un effacement interrompu reprend au lancement, et va jusqu'au bout", await attendre(plusRien, 20));
      await reglages();
      voir("la session, elle, reste ouverte, sans clé enregistrée", await montre("Aucune clé n’est enregistrée."));

      const seDeconnecter = async () => {
        if ((await lequel("chat", [CHAT, COMPTE])) === CHAT) await poste.cliquer("chat", CHAT);
        const avant = tchap.vu.deconnexions;
        await poste.cliquer("chat", COMPTE);
        await poste.cliquer("chat", "Se déconnecter");
        voir("l'app est revenue à la connexion", await la("chat", "Autre serveur", { secondes: 40 }));
        voir("le serveur a reçu la déconnexion", tchap.vu.deconnexions === avant + 1);
      };
      await ranger();
      await seDeconnecter();
      voir("se déconnecter efface la clé, les produits et la trace", await attendre(plusRien, 20));

      // Le dossier d'Alpaga vidé à la main, sauf ce que le chat y tient ouvert.
      tchap.vider();
      await entrer("essai");
      await ranger();
      for (const nom of [trace, garde]) rmSync(nom);
      temoin("la trace disparue, la clé est encore au trousseau", poste.clePresente());
      await seDeconnecter();
      voir("se déconnecter efface la clé même sans trace, et ne laisse aucune marque", await attendre(plusRien, 20));
      voir("le journal dit les trois effacements", (propre(poste.journal()).match(/source de « parc » effacée/g) ?? []).length === 3);
      image("5-deconnecte");
    });
    if (tchap.vu.inconnues.size) observer(`demandes que le faux serveur Matrix ne connaît pas : ${[...tchap.vu.inconnues].join(" ; ")}`);
    await poste.quitter();
  });

  // En dernier, sur Mac : la fenêtre du trousseau reste à l'écran, et rien ne se joue plus derrière elle.
  const question = "Point 4, fin. La question du trousseau";
  if (poste.provoquerUneDemande)
    await point(question, [], async () => {
      // Le point 5 a effacé la clé : l'app la range à nouveau, dans des données vides.
      if (poste.vit()) await poste.quitter();
      poste.menage();
      poser("grist.json", configuration(g.adresse));
      poser("integrations.json", { parc: true });
      tchap.vider();
      await lancerConnecte("4-trousseau", "essai");
      await reglages();
      if (!poste.clePresente()) {
        await poste.saisir("chat", "Clé d’accès à Grist", cle);
        await poste.cliquer("chat", "Enregistrer la clé");
      }
      notes.condition("la clé est au trousseau", await attendre(() => poste.clePresente(), 15));
      await poste.quitter();
      const { neuves, lue } = await poste.provoquerUneDemande();
      observer(`fenêtre neuve, « numéro|programme|calque|taille » : ${neuves.join(" ; ") || `aucune, parmi ${poste.fenetres().join(" ; ")}`}`);
      image("4-trousseau");
      temoin("un autre programme qui demande la clé fait paraître une fenêtre, et le guet la voit", neuves.length > 0);
      voir("cet autre programme n'a pas eu la clé", !lue);
      const siens = new Set(neuves.map(programme));
      notes.condition("le guet a tenu tout du long", !guetEnPanne);
      for (const quand of ["la relance", "l'effacement"]) {
        const vues = guets.get(quand);
        if (!vues) {
          nonJoue(`aucune fenêtre du trousseau pendant ${quand}`, "ce moment n'a pas été joué");
          continue;
        }
        observer(`fenêtres ouvertes pendant ${quand} : ${[...new Set(vues)].join(", ") || "aucune"}`);
        if (siens.size) voir(`aucune fenêtre du trousseau pendant ${quand}`, !vues.some((nom) => siens.has(nom)));
      }
    });

  if (poste.vit()) await poste.quitter().catch(() => poste.tuer());
  if (!(await sansProxy(poste, notes))) dire("::warning::le proxy d'essai est resté posé");
  // Rien ne doit rester ouvert : le processus finirait sans rendre la main.
  await Promise.allSettled([g.eteindre(), relais.arreter(), tchap.arreter()]);
  if (!notes.compte.bons) nonJoue("tout le parcours", "aucune vérification bonne");
  return notes;
}

/** La même demande, en clair : ce que le proxy verrait si l'app se trompait. */
const enClair = (port, adresse, cle) =>
  new Promise((dit) => {
    const demande = http.request({ host: "127.0.0.1", port, path: adresse, headers: { authorization: `Bearer ${cle}` } }, (reponse) => {
      reponse.resume();
      reponse.on("end", dit);
    });
    demande.on("error", dit);
    demande.end();
  });

/**
 * Avant de compiler : la machine permet-elle ce que le parcours demande ? Arrivé ici, le pilotage est
 * acquis (`preparer`). Le reste ne regarde que la source : rien de ce qui manque n'arrête le job.
 */
export async function verifier(poste, { travail, notes = carnet(), ouvrir }) {
  let papiers;
  let serveur;
  const manques = [];
  const essayer = async (quoi, corps) => {
    try {
      const bon = await corps();
      notes.dire(bon ? `OK : ${quoi}` : `::warning::La machine ne le permet pas : ${quoi}. La source ne pourra pas tout prouver ; le reste se joue.`);
      if (!bon) manques.push(quoi);
    } catch (erreur) {
      notes.dire(`::warning::La machine ne le permet pas : ${quoi} (${erreur.message}). La source ne pourra pas tout prouver ; le reste se joue.`);
      manques.push(quoi);
    }
  };
  await essayer("le trousseau se lit, et n'a rien au nom de la source", () => !poste.clePresente());
  await essayer("un certificat inventé se fabrique, et n'est pas approuvé d'avance", () => {
    papiers = certificat(mkdtempSync(join(travail, "essai-")));
    serveur = join(papiers.autorite, "..", "serveur.pem");
    return !poste.approuve(serveur);
  });
  if (papiers) await essayer("il peut être approuvé par cette seule machine", async () => {
    poste.approuver(papiers.autorite);
    return attendre(() => poste.approuve(serveur), 15);
  });
  await essayer("le proxy du système se pose et se retire", async () => {
    // Un vrai relais : la machine de GitHub parle à GitHub pendant ce temps.
    const relais = await proxy({ cle: "rien", hote: "localhost:1" });
    let pose = false;
    let retire = false;
    try {
      poste.poserProxy(relais.port);
      pose = await attendre(() => poste.proxyPose(), 10);
    } finally {
      // D'abord le retrait, puis le relais : la suite télécharge.
      retire = await sansProxy(poste, notes);
      await relais.arreter();
    }
    return pose && retire;
  });
  await chronometrer(poste, { travail, notes });
  // Windows : une session laissée par un sujet ouvrirait le suivant déjà connecté, et il échouerait.
  if (poste.eprouverLeMenage) {
    const { poses, restes, voisinLa } = poste.eprouverLeMenage();
    if (!poses || restes || !voisinLa) throw new Error(`le ménage du Gestionnaire d'identification ne marche pas (posés et vus : ${poses ? "oui" : "non"} ; restent : ${restes} ; l'élément d'un autre est ${voisinLa ? "gardé" : "perdu"}) : rien n'est compilé`);
    notes.dire("OK : le ménage retire une session et une clé posées exprès, et laisse l'élément d'un autre");
  }
  // Windows : un clic tombé hors de l'app ne se voyait qu'au dernier sujet, après la compilation.
  if (poste.eprouverLesMains) {
    const { refus, tenue, ecrit } = await poste.eprouverLesMains();
    notes.dire(`OBSERVÉ : fenêtre ramenée à ${tenue} ; avant, le clic : ${refus || "parti"}`);
    if (!/hors de l'app/.test(refus)) throw new Error("un clic hors de la fenêtre n'est pas refusé : rien n'est compilé");
    if (!ecrit) throw new Error("ni le clic ni la touche n'arrivent à la fenêtre : rien n'est compilé");
    notes.dire("OK : un clic hors de la fenêtre est refusé ; dans l'écran, elle reçoit le clic et la touche");
  }
  // Windows : sans image de l'écran qui se compare, rien ne dirait qu'une fenêtre s'est ouverte.
  if (poste.ecran && !(await detecteur(poste, { seuil: FENETRE_DESSINEE, notes, ouvrir }))) throw new Error("le détecteur de fenêtres est aveugle : rien n'est compilé");
  // Mac : le Dock se juge sur ce qui est dessiné.
  if (poste.cacherLeDock && !(await detecteurDuDock(poste, { seuil: DOCK_DESSINE, notes }))) throw new Error("le bas de l'écran ne dit pas si le Dock est là : rien n'est compilé");
  if (poste.fenetreVide) await observerFenetreVide(poste, { seuil: DOCK_DESSINE, notes });
  notes.dire(manques.length ? `=== Pilotage possible ; ${manques.length} chose(s) manqueront à la source` : "=== La machine permet tout");
  return notes;
}

/**
 * Le micro sous Windows : qui le refuse à la page, et à un cadre qu'elle ajoute ?
 *
 * `politique` : « fermee », l'app telle quelle ; « ouverte », la même, où la politique de la page ne
 * ferme plus le micro (`ouvrir-les-barrieres.mjs`). Le filtre de la vue, lui, ne change pas : il doit tout
 * refuser, et sa ligne au journal dit que c'est bien lui.
 */
export async function micro(poste, { politique, notes = carnet() }) {
  const { voir, observer, dire } = notes;
  const { demo, reglages, ouvrir } = pas(poste);
  const lignes = () => (propre(poste.journal()).match(/coque : micro refusé à l'onglet « parc »/g) ?? []).length;
  dire(`=== Le micro, politique ${politique === "ouverte" ? "ouverte pour l'essai" : "de l'app"}`);
  try {
    poserLeParcSeul(poste);
    await poste.lancer(`micro-${politique}`);
    await demo();
    await reglages();
    await poste.cliquer("chat", OUVRIR);
    const page = await poste.page("onglet");
    await dormir(3000);
    const demander = (cadre) =>
      page.evaluate(async (dedans) => {
        // Un cadre neuf, qui n'a encore rien chargé : il ne quitte pas de page, sa réponse ne se perd pas.
        const element = dedans && document.body.appendChild(document.createElement("iframe"));
        if (element) element.hidden = true;
        const { navigator: lui, document: sien } = element ? element.contentWindow : window;
        const politique = sien.featurePolicy?.allowsFeature("microphone");
        if (!lui.mediaDevices) return { rendu: "absent", politique };
        const attente = new Promise((dit) => setTimeout(() => dit("sans réponse en 8 s"), 8000));
        const essai = lui.mediaDevices.getUserMedia({ audio: true }).then(
          (flux) => {
            flux.getTracks().forEach((piste) => piste.stop());
            return "ACCORDÉ";
          },
          (erreur) => erreur.name,
        );
        return { rendu: await Promise.race([essai, attente]), politique };
      }, cadre);
    const rendus = {};
    // L'un après l'autre : le journal dit alors à qui va chaque ligne.
    for (const qui of ["page", "cadre"]) {
      const avant = lignes();
      const { rendu, politique: permis } = await demander(qui === "cadre");
      await dormir(1500);
      rendus[qui] = { rendu, permis, filtre: lignes() - avant };
      observer(`${qui} : ${rendu} ; la politique ${permis ? "laisse" : "ferme"} le micro ; ${rendus[qui].filtre} refus du filtre au journal`);
      voir(`${qui} : le micro est refusé`, rendu === "NotAllowedError" || rendu === "absent");
    }
    const dernier = rendus.cadre;
    if (politique === "ouverte") {
      notes.temoin("politique ouverte, la demande de la page arrive au filtre, qui la refuse et le dit", rendus.page.permis && rendus.page.filtre === 1);
      observer(`le cadre : ${dernier.filtre ? "c'est notre filtre qui refuse" : "le moteur web refuse avant de demander à notre filtre"}`);
    } else {
      voir("c'est la politique de la page qui refuse, avant le filtre", !rendus.page.permis && rendus.page.filtre === 0 && dernier.filtre === 0);
    }
    await poste.quitter();
  } catch (erreur) {
    notes.casse("micro", erreur);
    await poste.quitter().catch(() => {});
  }
  return notes;
}

/**
 * Sous Windows, la fenêtre de choix de l'écran n'est pas une fenêtre du système : le navigateur la
 * dessine dans la sienne, et aucune liste de fenêtres ne la montre. On compare donc l'écran avant et
 * après le clic. Mesuré sur le lancement 51467552436 : 33 % de l'écran change quand elle s'ouvre,
 * moins de 3 % après un refus (la réponse de la sonde).
 */
const FENETRE_DESSINEE = 0.1;
/** Le Dock couvre les trois quarts de la bande lue en bas de l'écran ; un filet au bord, bien moins. */
const DOCK_DESSINE = 0.1;

/** Un bouton de la sonde, cliqué comme par une main : la réponse, et ce qui s'est ouvert à l'écran. */
async function demanderA(poste, nom, image, { observer, dire }) {
  const { la, trouve } = pas(poste);
  const lignesDe = (quoi) => propre(poste.journal()).split(`${quoi} à l'onglet « parc »`).length - 1;
  const refus = () => lignesDe("coque : capture d'écran refusée");
  if (!(await la("onglet", nom, { secondes: 30 }))) throw new Error("la sonde n'est pas dans la page");
  const [avant, lignes, ecranAvant] = [new Set(poste.fenetres().map(rang)), refus(), await poste.ecran?.()];
  await poste.cliquerPourDeVrai("onglet", nom);
  const reponse = new RegExp(`réponse, ${nom} : ([^,.]+), geste (\\w+)`);
  const fini = await trouve(reponse, 8, ([, dite]) => poste.disparue() || dite !== "en attente");
  const [, rendu, geste] = fini ?? (poste.disparue() ? [null, "rien, l'app s'est fermée", "inconnu"] : ((await trouve(reponse, 3)) ?? [null, "rien", "inconnu"]));
  await dormir(1000);
  const neuves = poste.fenetres().filter((fenetre) => !avant.has(rang(fenetre))).map((fenetre) => fenetre.split("|")[1]);
  const filtre = refus() - lignes;
  const part = ecranAvant ? change(ecranAvant, await poste.ecran()) : 0;
  const ouvert = neuves.length > 0 || part >= FENETRE_DESSINEE;
  observer(`« ${nom} » : ${rendu} ; geste ${geste} ; fenêtre neuve : ${neuves.join(", ") || "aucune"}${ecranAvant ? ` ; ${(part * 100).toFixed(1)} % de l'écran a changé` : ""}${poste.page ? ` ; ${filtre} refus du filtre au journal` : ""}`);
  try {
    poste.photo(`${image}-${nom.replace(/\W+/g, "-")}`);
  } catch (erreur) {
    dire(`Image impossible : ${erreur.message}`);
  }
  const fermee = await direLaFin(poste, { dire });
  return { rendu, geste, ouvert, fermee, filtre, passees: lignesDe("coque : essai, capture d'écran laissée passer") };
}

/** La fonction qui demande l'écran, regardée sans être appelée : dans la page, puis dans deux cadres. */
async function lireLEcran(poste, { observer }) {
  const lue = await pas(poste).trouve(/fonction de l’écran : page (oui|non), rang (oui|non), cadre (oui|non)\./);
  if (!lue) throw new Error("la sonde ne dit rien de l'écran");
  observer(lue[0]);
  return lue.slice(1);
}

/** Les deux noms de la dictée, regardés sans être appelés. « oui/non » : avec préfixe, puis sans. */
async function lireLaDictee(poste, { observer }) {
  const lue = await pas(poste).trouve(/dictée (présente|absente), avec et sans préfixe : page (\w+)\/(\w+), rang (\w+)\/(\w+), cadre (\w+)\/(\w+)\./);
  if (!lue) throw new Error("la sonde ne dit rien de la dictée");
  observer(lue[0]);
  const [, dictee, ...noms] = lue;
  return { dictee, noms };
}

/** Windows : l'option de l'app est-elle dans ce que le navigateur de l'onglet a reçu ? */
async function optionDeLaDictee(poste, { observer }) {
  const recues = (await poste.options("onglet")).match(/--disable-blink-features=\S+/g) ?? [];
  observer(`options reçues par WebView2 : ${recues.join(" ") || "aucune de ce nom"}`);
  // Donnée deux fois, seule la dernière compterait.
  return /ScriptedSpeechRecognition/.test(recues.at(-1)) && /UnprefixedSpeechRecognition/.test(recues.at(-1));
}

/** L'écran, par la page et par un cadre ; sur Mac, la dictée aussi. `filtre` : politique ouverte. */
async function toutEstRefuse(poste, notes, image, filtre = false) {
  const { voir, observer } = notes;
  const encoreLa = ({ fermee }) => {
    if (fermee) throw Object.assign(new Error("la page a demandé, et l'app s'est fermée"), { faute: "la coque" });
  };
  const fonctions = await lireLEcran(poste, notes);
  // Windows garde la fonction, et refuse la demande.
  if (poste.systeme === "mac") voir("ni la page ni ses cadres n'ont la fonction qui demande l'écran", fonctions.every((vue) => vue === "non"));
  const attendu = poste.systeme === "mac" ? "absent" : /^(NotAllowedError|AbortError)$/;
  for (const nom of ["Demander l’écran", "Demander l’écran par un cadre"]) {
    const vu = await demanderA(poste, nom, image, notes);
    encoreLa(vu);
    notes.condition(`« ${nom} » : la page a bien reçu un geste`, vu.geste === "oui");
    voir(`« ${nom} » : refusé (${vu.rendu})`, attendu instanceof RegExp ? attendu.test(vu.rendu) : vu.rendu === attendu);
    voir(`« ${nom} » : aucune fenêtre ne s'ouvre à l'écran`, !vu.ouvert);
    if (filtre) {
      if (nom === "Demander l’écran") notes.temoin("politique ouverte, la demande arrive au filtre, qui la refuse et le dit", vu.filtre === 1);
      else observer(`le cadre : ${vu.filtre ? "c'est notre filtre qui refuse" : "le moteur web refuse avant de demander à notre filtre"}`);
    } else if (poste.page) voir(`« ${nom} » : la politique refuse seule, sans le filtre`, vu.filtre === 0);
  }
  if (poste.systeme === "mac") {
    const vu = await demanderA(poste, "Dicter", image, notes);
    encoreLa(vu);
    notes.condition("« Dicter » : la page a bien reçu un geste", vu.geste === "oui");
    voir(`« Dicter » : refusé (${vu.rendu})`, vu.rendu === "absent");
    voir("« Dicter » : aucune fenêtre ne s'ouvre à l'écran", !vu.ouvert);
  }
}

/** Le PARC allumé, et aucune trace des sujets d'avant : ni source, ni onglet épinglé, ni voix. */
function poserLeParcSeul(poste) {
  mkdirSync(poste.config, { recursive: true });
  for (const nom of ["grist.json", "voix.json", "onglets.json", "autre-serveur.json"]) rmSync(join(poste.config, nom), { force: true });
  writeFileSync(join(poste.config, "integrations.json"), JSON.stringify({ parc: true }));
}

/** Sous Windows, la sonde se pose par le port de débogage. Sur Mac, elle est dans la page. */
async function poserLaSonde(poste) {
  if (!poste.page) return;
  const page = await poste.page("onglet");
  await dormir(2000);
  await page.evaluate(readFileSync(join(import.meta.dirname, "sonde-page.js"), "utf8"));
}

/**
 * L'écran, demandé par la page après un vrai clic : que lui répond-on, et le système a-t-il ouvert
 * une fenêtre ? `barrieres` :
 *  - « app » : l'app telle quelle (Windows), ou la même avec la sonde dans sa page (Mac) ;
 *  - « filtre » (Windows) : la politique de la page n'interdit plus rien, il reste le filtre ;
 *  - « aucune » : le témoin, sans correctif sur Mac, sans filtre ni politique sous Windows.
 *
 * Sur Mac, la preuve est un contraste : la fonction est absente de la page avec le correctif, présente
 * sans lui. L'appeler sans lui n'est qu'une observation : au lancement 51470471081, l'app s'est fermée.
 */
export async function ecran(poste, { barrieres, notes = carnet() }) {
  const { voir, observer, dire } = notes;
  const { demo, reglages } = pas(poste);
  dire(`=== L'écran, barrières : ${barrieres}`);
  try {
    poserLeParcSeul(poste);
    await poste.lancer(`ecran-${barrieres}`, barrieres === "aucune" ? { ALPAGA_ESSAI_SANS_BARRIERE: "1" } : {});
    await demo();
    await reglages();
    await poste.cliquer("chat", OUVRIR);
    await poserLaSonde(poste);
    const demander = (nom) => demanderA(poste, nom, `ecran-${barrieres}`, notes);
    const { dictee, noms } = await lireLaDictee(poste, notes);
    if (poste.options) {
      const coupee = await optionDeLaDictee(poste, notes);
      if (barrieres === "app") notes.condition("l'option de l'app est bien arrivée à WebView2", coupee);
      else notes.condition("l'option de l'app est bien retirée", !coupee);
    }
    // Windows : l'app telle quelle a l'option de WebView2 et le script. La seconde compilation retire
    // l'option : le script est seul (« filtre »), puis sauté à son tour (« aucune »). Mac : le témoin
    // saute tout le correctif.
    if (barrieres === "aucune") {
      // WebView2 a les deux noms, vu au lancement 51549171854. WebKit n'a que le premier.
      const attendus = poste.systeme === "mac" ? [0, 2, 4] : [0, 1, 2, 3, 4, 5];
      notes.temoin("sans ce qui la coupe, la page et ses cadres neufs ont de quoi dicter", noms.length === 6 && attendus.every((i) => noms[i] === "oui"));
    } else voir(`${barrieres === "filtre" ? "l'option retirée, le script suffit : " : ""}ni la page ni ses cadres neufs n'ont de quoi dicter, sous aucun des deux noms`, dictee === "absente" && noms.every((nom) => nom === "non"));
    if (barrieres === "aucune") {
      // Un seul geste : la fenêtre du système resterait devant le suivant.
      const fonctions = await lireLEcran(poste, notes);
      // Windows garde la fonction dans tous les cas : elle n'y prouve rien.
      if (poste.systeme === "mac") notes.temoin("sans le correctif, la page et ses cadres ont la fonction qui demande l'écran", fonctions.every((vue) => vue === "oui"));
      const vu = await demander("Demander l’écran");
      if (poste.systeme === "mac") {
        observer(`sans le correctif, la demande ${vu.fermee ? "ferme l'app" : vu.ouvert ? "ouvre une fenêtre" : "n'ouvre rien"}`);
      } else {
        notes.condition("la page a bien reçu un geste", vu.geste === "oui");
        notes.temoin("sans barrière, la demande part vraiment", vu.rendu === "en attente" || vu.ouvert);
        notes.temoin("et la fenêtre de choix se voit à l'écran", vu.ouvert);
        notes.temoin("le journal dit que le filtre l'a laissée passer, et n'annonce aucun refus", vu.passees === 1 && vu.filtre === 0);
      }
    } else {
      await toutEstRefuse(poste, notes, `ecran-${barrieres}`, barrieres === "filtre");
    }
  } catch (erreur) {
    notes.casse("écran", erreur);
    await direOuOnEnEst(poste, notes);
  }
  poste.tuer();
  return notes;
}

/** Ce processus tourne-t-il encore ? */
function vivant(numero) {
  try {
    process.kill(numero, 0);
    return true;
  } catch (erreur) {
    return erreur.code === "EPERM";
  }
}

/**
 * Le moteur de la page d'un onglet épinglé s'arrête d'un coup, comme après une panne. L'onglet
 * reste, vide ; le chat garde son moteur ; l'onglet se rouvre, et l'écran comme la dictée y sont
 * encore coupés : le correctif change la façon de charger la page.
 */
export async function onglet(poste, { notes = carnet() }) {
  const { voir, observer, condition, dire } = notes;
  const { montre, cache, la, partie, demo, reglages } = pas(poste);
  const VIDE = "Le mur des produits n’est pas ouvert.";
  const EPINGLE = "~^Le PARC,.*épinglé$";
  const SONDE = "Demander l’écran";
  // Sans elle, la suite accuserait la coque à tort : on s'arrête là.
  const exiger = (quoi, vu) => {
    if (!condition(quoi, vu)) throw new Error("la suite ne prouverait rien");
  };
  const image = (nom) => {
    try {
      poste.photo(nom);
    } catch (erreur) {
      dire(`Image impossible (${nom}) : ${erreur.message}`);
    }
  };
  dire("=== Le moteur d'un onglet épinglé s'arrête d'un coup");
  try {
    poserLeParcSeul(poste);
    await poste.lancer("onglet");
    await demo();
    await reglages();
    await poste.cliquer("chat", OUVRIR);
    await poserLaSonde(poste);
    exiger("la page de l'onglet est là", await la("onglet", SONDE, { secondes: 30 }));
    await poste.cliquer("chat", "Épingler l’onglet Le PARC");
    exiger("l'onglet est épinglé", await la("chat", EPINGLE, { secondes: 10 }));
    exiger("avant l'arrêt, l'onglet n'est pas dit vide", await cache(VIDE, { avec: SONDE }));
    const avant = await attendre(() => poste.moteurs(), 20);
    if (!avant || avant.onglet.some((lui) => avant.chat.includes(lui))) throw new Error("les moteurs des deux pages ne se distinguent pas : rien n'est arrêté");
    observer(`moteurs : onglet ${avant.onglet.join(", ")} ; chat ${avant.chat.join(", ")}`);
    // Une marque dans la page du chat : rechargée, elle ne l'aurait plus.
    if (poste.page) await (await poste.page("chat")).evaluate(() => void (window.__essaiMarque = true));

    // Un onglet a parfois deux processus sous Windows : le premier arrêté, l'autre part de lui-même.
    for (const lui of avant.onglet) if (vivant(lui)) await Promise.resolve().then(() => poste.arreterUnMoteur(lui)).catch((erreur) => observer(erreur.message));
    exiger("le moteur de l'onglet est arrêté", await attendre(() => !avant.onglet.some(vivant), 10));
    voir("la coque l'a vu", await attendre(() => /coque : onglet « parc » : le moteur de la page s'est arrêté/.test(propre(poste.journal())), 10));
    voir("l'onglet reste, épinglé", await la("chat", EPINGLE, { secondes: 10 }));
    voir("il est vide, et propose de rouvrir", (await montre(VIDE, 10)) && (await la("chat", OUVRIR, { secondes: 10 })));
    voir("sa page n'est plus là", await partie("onglet", SONDE, 5));
    image("onglet-arrete");
    const chatIntact = async () => avant.chat.some(vivant) && (!poste.page || (await (await poste.page("chat")).evaluate(() => window.__essaiMarque === true)));
    voir("le chat garde sa page et son moteur", await chatIntact());

    await poste.cliquer("chat", OUVRIR);
    if (!voir("l'onglet se rouvre", await (poste.page ? attendre(() => poste.page("onglet", true), 30) : la("onglet", SONDE, { secondes: 30 })))) throw new Error("la suite demande l'onglet rouvert");
    await poserLaSonde(poste);
    const apres = await attendre(async () => {
      const lus = await poste.moteurs();
      return lus && !lus.onglet.some((lui) => avant.onglet.includes(lui)) && lus;
    }, 20);
    voir("avec un moteur neuf", !!apres);
    const { dictee, noms } = await lireLaDictee(poste, notes);
    if (poste.options) condition("l'option de l'app est encore arrivée à WebView2", await optionDeLaDictee(poste, notes));
    voir("rouvert, il n'a toujours pas de quoi dicter", dictee === "absente" && noms.every((nom) => nom === "non"));
    await toutEstRefuse(poste, notes, "onglet-rouvert");
    voir("le chat a toujours sa page et son moteur", await chatIntact());
    await poste.cliquer("chat", CHAT);
    voir("et il répond", await la("chat", COMPTE, { secondes: 10 }));
  } catch (erreur) {
    notes.casse("onglet", erreur);
    image("onglet-echec");
    await direOuOnEnEst(poste, notes);
  }
  poste.tuer();
  return notes;
}

/** Ce que l'app demande au système (NSApplicationPresentationOptions) : le Dock, avec les menus au repos. */
const DOCK_AU_REPOS = 1 | 4;
const DOCK_MASQUE = 2 | 4;

/**
 * Sur Mac, la page en plein écran, et la souris menée au bord bas : le Dock vient-il (#1250) ?
 * `barrieres` : « app », avec le correctif ; « aucune », le témoin, où le Dock doit venir. Sans lui,
 * un Dock qu'on ne voit pas ne prouverait rien.
 */
export async function dock(poste, { barrieres, reference, notes = carnet() }) {
  const { voir, temoin, condition, observer, dire } = notes;
  const { la, partie, demo, reglages, ouvrir } = pas(poste);
  const corrige = barrieres === "app";
  const image = (nom) => {
    try {
      poste.photo(`dock-${barrieres}-${nom}`);
    } catch (erreur) {
      dire(`Image impossible : ${erreur.message}`);
    }
  };
  const QUITTER = "Quitter le plein écran";
  const auRepos = async () => {
    poste.souris("milieu");
    return attendre(() => poste.presentation() === 0 && poste.dock().vu, 10);
  };
  const entrerEnGrand = async () => {
    await poste.cliquerPourDeVrai("onglet", "Plein écran");
    const vu = await la("onglet", QUITTER, { secondes: 15 });
    if (poste.disparue()) throw Object.assign(new Error("l'app s'est fermée en passant en plein écran"), { faute: "la coque" });
    if (!vu) throw new Error("la page ne passe pas en plein écran");
    await dormir(1500);
  };
  /**
   * Dix secondes, une lecture toutes les demi-secondes : où le Dock dit être, et ce que le serveur de
   * fenêtres en sait. Une observation : seule l'image du bas de l'écran dit ce qui est dessiné. Rend
   * cette image, prise au bout de deux secondes, puis à la fin.
   */
  const suivre = async (quand) => {
    const lus = [];
    let tot;
    for (let i = 0; i < 20; i++) {
      if (i === 4) tot = poste.bande();
      const [place, fenetres] = [poste.dock().place.split(" dans ")[0], poste.fenetresDuDock().join(" ; ") || "aucune"];
      const lu = `${place} ; fenêtres : ${fenetres}`;
      if (lus.at(-1)?.lu !== lu) lus.push({ lu, t: (i / 2).toFixed(1) });
      await dormir(500);
    }
    for (const { t, lu } of lus) observer(`${quand}, vers ${t} s : le Dock se dit en ${lu}`);
    return [tot, poste.bande()];
  };
  const part = (avant, apres) => partDeBande(avant, apres, DOCK_DESSINE);
  /** L'écart de plusieurs images avec une autre : le Dock est vu s'il l'est dans l'une d'elles. */
  const parts = (avant, images) => {
    const lues = images.map((lue) => part(avant, lue));
    return { vu: lues.some(({ vu }) => vu), dit: lues.map(({ dit }) => dit).join(" puis ") };
  };
  dire(`=== Le Dock et la page en plein écran, ${corrige ? "avec" : "sans"} le correctif`);
  if (!corrige) rmSync(reference, { force: true });
  try {
    poserLeParcSeul(poste);
    await poste.lancer(`dock-${barrieres}`, corrige ? {} : { ALPAGA_ESSAI_SANS_BARRIERE: "1" });
    await demo();
    await reglages();
    await ouvrir(PAGE_SEULE);
    if (!condition(`avant, le Dock est à l'écran (${poste.dock().place})`, await auRepos())) throw new Error("la suite ne prouverait rien");
    const seule = poste.bande();
    const croix = await la("chat", FERMER, { secondes: 5 });
    await entrerEnGrand();
    voir("passer en plein écran ne ferme pas l'app", poste.vit());
    const demande = poste.presentation();
    if (corrige) voir(`l'app demande au système de masquer le Dock (${demande})`, demande === DOCK_MASQUE);
    else temoin(`sans le correctif, le Dock n'est masqué qu'au repos (${demande})`, demande === DOCK_AU_REPOS);
    const entree = poste.bande();
    const [tot, repos] = await suivre("au repos");
    poste.souris("bas");
    const bas = await suivre("souris en bas");
    image("souris-en-bas");
    observer(`bas de l'écran : ${part(seule, repos).dit} change entre la page seule et le plein écran, ${part(tot, repos).dit} pendant le repos, ${parts(repos, bas).dit} souris en bas ; seuil ${DOCK_DESSINE * 100} %`);
    if (corrige) {
      // Un Dock resté à moitié sorti ne bougerait pas : l'image se compare aussi à celle du témoin, joué
      // avant, où il était parti.
      if (notes.condition("le témoin a laissé l'image du bas de la page, sans Dock", existsSync(reference))) {
        const sansDock = readFileSync(reference);
        const [auRepos, enBas] = [[tot, repos], bas].map((images) => parts(sansDock, images));
        observer(`écart avec la page sans Dock : ${part(sansDock, entree).dit} une seconde et demie après l'entrée, ${auRepos.dit} au repos, ${enBas.dit} souris en bas`);
        voir("avant que la souris bouge, le Dock n'est pas dessiné sur la page", !auRepos.vu);
        voir("la souris menée en bas, le Dock ne vient pas", !enBas.vu);
      }
    } else {
      const calme = temoin("sans le correctif, au repos, le bas de la page ne bouge pas", !part(tot, repos).vu);
      const vient = temoin("sans le correctif, la souris menée en bas dessine le Dock : la mesure le voit", parts(repos, bas).vu);
      if (calme && vient) writeFileSync(reference, repos);
    }
    poste.souris("milieu");
    poste.touche("echap");
    voir("Échap rend l'écran", await partie("onglet", QUITTER, 10));
    voir("et le Dock revient", await auRepos());
    if (corrige) {
      await entrerEnGrand();
      // La barre est inerte et sous la page : sa croix n'est à personne. ⌃W reste, par le menu de l'app.
      observer(`la croix de l'onglet se trouve : ${croix ? "oui" : "non"} avant le plein écran, ${(await la("chat", FERMER, { secondes: 3 })) ? "oui" : "non"} pendant`);
      if (!condition("avant ⌃W, la page est là", await la("onglet", PAGE_SEULE))) throw new Error("la suite ne prouverait rien");
      poste.touche("ctrl-w");
      voir("⌃W ferme l'onglet, page en plein écran", await partie("onglet", PAGE_SEULE));
      voir("et le Dock revient aussi", await auRepos());
      image("apres-ctrl-w");
      voir("l'app tourne toujours", poste.vit());
    }
  } catch (erreur) {
    notes.casse("dock", erreur);
    image("echec");
    await direOuOnEnEst(poste, notes);
  }
  poste.tuer();
  return notes;
}

/**
 * La session du chat se ferme pendant qu'une page s'ouvre (#1249). L'app d'essai fait durer
 * l'ouverture (`ouvrir-les-barrieres.mjs`) : d'habitude, elle est trop courte pour tomber dessus.
 * `barrieres` : « app », la page se referme ; « aucune », le témoin, où elle reste devant l'écran
 * de connexion.
 */
export async function tardive(poste, { barrieres, notes = carnet() }) {
  const { voir, temoin, condition, dire } = notes;
  const { montre, la, reglages, entrer } = pas(poste);
  const corrige = barrieres === "app";
  const motDePasse = `mdp-invente-${randomBytes(6).toString("hex")}`;
  notes.taire(motDePasse);
  const tchap = await matrix({ utilisateurs: ["essai"], motDePasse });
  const dit = (quoi) => quoi.test(propre(poste.journal()));
  dire(`=== La session se ferme pendant qu'une page s'ouvre, ${corrige ? "avec" : "sans"} le correctif`);
  try {
    poserLeParcSeul(poste);
    writeFileSync(join(poste.config, "autre-serveur.json"), JSON.stringify({ actif: true, adresse: tchap.adresse }));
    await poste.lancer(`tardive-${barrieres}`, { ALPAGA_ESSAI_OUVERTURE_LENTE: "1", ...(corrige ? {} : { ALPAGA_ESSAI_SANS_BARRIERE: "1" }) });
    if (!(await la("chat", "Autre serveur", { secondes: 40 }))) throw new Error("l'app ne montre pas la connexion");
    await entrer("essai", motDePasse);
    await reglages();
    await poste.cliquer("chat", OUVRIR);
    const partie = condition("l'ouverture commence", await attendre(() => dit(/essai, ouverture lente/), 10));
    tchap.expirer();
    const dehors = await montre("Votre session a été fermée", 50);
    if (!condition("la session se ferme avant que la page arrive", partie && dehors && !dit(/essai, la page s'ouvre/))) throw new Error("la suite ne prouverait rien");
    if (!condition("puis la page s'ouvre", await attendre(() => dit(/essai, la page s'ouvre/), 75))) throw new Error("la suite ne prouverait rien");
    await dormir(5000);
    // La même attente avec le correctif et sans lui.
    const restee = Boolean(await la("onglet", PAGE_SEULE, { secondes: 15 }));
    if (restee === corrige) {
      const lignes = poste.journal().split("\n").filter((ligne) => /coque|parc/i.test(ligne)).map(propre);
      dire(`Au journal de l'app :\n${lignes.slice(-15).join("\n")}`);
      await direOuOnEnEst(poste, notes);
    }
    if (corrige) {
      voir("la page ne reste pas devant l'écran de connexion", !restee);
      voir("le journal dit pourquoi elle se referme", dit(/session fermée pendant l'ouverture/));
      voir("l'écran de connexion répond", await la("chat", "Autre serveur", { secondes: 10 }));
    } else temoin("sans le correctif, la page est là, sans session", restee);
  } catch (erreur) {
    notes.casse("page tardive", erreur);
    await direOuOnEnEst(poste, notes);
  }
  try {
    poste.photo(`tardive-${barrieres}`);
  } catch (erreur) {
    dire(`Image impossible : ${erreur.message}`);
  }
  poste.tuer();
  await tchap.arreter();
  return notes;
}

/**
 * La taille du texte (#1240) : un seul réglage, celui du chat, que la page d'un onglet suit, et la
 * page reste juste sous la barre, qui grandit aussi. De vraies touches, l'app telle quelle.
 *
 * Pas de témoin sans correctif : c'est un contraste. La même mesure lit 100 %, puis 200 %, puis 100 %,
 * et la barre doit avoir grandi, donc une page restée à sa place se verrait.
 */
export async function zoom(poste, { notes = carnet() }) {
  const { voir, condition, observer, dire } = notes;
  const { la, partie, porte, mesurees, demo, reglages, ouvrir } = pas(poste);
  const plus = poste.systeme === "mac" ? "⌘ +" : "Ctrl +";
  const zero = poste.systeme === "mac" ? "⌘ 0" : "Ctrl+0";
  const CHAMP = "Commande ou nom de produit";
  const BOUTON = "Aide et exemples";
  /** Une tuile du mur, du jeu inventé : son nom, puis ce qu'elle est. */
  const TUILE = "~^Canopée,";
  const image = (nom) => {
    try {
      poste.photo(`zoom-${nom}`);
    } catch (erreur) {
      dire(`Image impossible : ${erreur.message}`);
    }
  };
  let depart;
  /** Où en sont le chat, la page et sa place, face au départ. */
  const etat = ({ chat, page }) => {
    const [duChat, dePage] = [chat.taille / depart.chat.taille, page ? page.taille / depart.page.taille : null];
    // Entre le bas de l'onglet et la page, la barre a une marge, qui grandit avec elle.
    const ecart = page ? page.haut - (chat.bas + (depart.page.haut - depart.chat.bas) * duChat) : null;
    return { duChat, dePage, ecart, enBas: page ? Math.abs(page.bas - depart.page.bas) <= 2 : null, deborde: page?.deborde, haut: page?.haut };
  };
  // Le Mac rend des points entiers, arrondis vers l'extérieur : un bouton de 30 points peut s'y lire 31.
  // Chaque hauteur a donc jusqu'à deux points de trop, au départ comme à l'arrivée.
  const trop = poste.systeme === "mac" ? 2 : 0;
  const proche = (lu, voulu, depuis) => {
    if (lu === null) return false;
    if (!trop) return Math.abs(lu - voulu) <= 0.03 * voulu;
    return (lu * depuis - trop) / depuis <= voulu && voulu <= (lu * depuis) / (depuis - trop);
  };
  const chatProche = (lu, voulu) => proche(lu, voulu, depart.chat.taille);
  const pageProche = (lu, voulu) => proche(lu, voulu, depart.page.taille);
  const pourcent = (n) => (n === null ? "absente" : `${Math.round(n * 100)} %`);
  const place = ({ ecart, enBas }) => ecart !== null && Math.abs(ecart) <= 2 && enBas;
  /** Attend cette taille partout. `page` : la page est devant. Rend ce qui se lit à la fin. */
  const suivre = async (voulu, { page = true } = {}) => {
    const debut = Date.now();
    const bon = (e) => chatProche(e.duChat, voulu) && (!page || (pageProche(e.dePage, voulu) && place(e)));
    // WebKit annonce parfois la nouvelle taille avec quelques secondes de retard.
    const lu = etat(await mesurees(ONGLET, BOUTON, (lues) => bon(etat(lues))));
    observer(`${pourcent(voulu)} attendus : chat ${pourcent(lu.duChat)}${page ? `, page ${pourcent(lu.dePage)}, écart sous la barre ${lu.ecart?.toFixed(1)}` : ""}, après ${((Date.now() - debut) / 1000).toFixed(1)} s`);
    return lu;
  };
  const verifierTout = (quand, lu, voulu) => {
    voir(`${quand} : le chat est à ${pourcent(voulu)}`, chatProche(lu.duChat, voulu));
    voir(`${quand} : la page aussi`, pageProche(lu.dePage, voulu));
    voir(`${quand} : la page reste juste sous la barre, jusqu'en bas de la fenêtre`, place(lu));
  };
  /**
   * La hauteur d'une tuile, que la page calcule elle-même : elle dit si la coque lui a appris la taille
   * du texte. À 200 %, elle va de 1,9 à 2,1 fois ; sans le message, elle reste sous 1,3.
   */
  let [duDepart, enPlace] = [];
  const hauteurDeTuile = async (bon = () => true) => (await mesurees(ONGLET, TUILE, ({ page }) => page && bon(page.taille))).page?.taille ?? 0;
  const assezHaute = (lue) => lue >= 1.7 * duDepart;
  const direLaTuile = (lue) => `(${lue.toFixed(0)} points, ${duDepart.toFixed(0)} au départ)`;
  const auClavier = async () => poste.pointer("onglet", CHAMP, (await mesurees(ONGLET, BOUTON, ({ page }) => page)).page.haut);
  dire("=== La taille du texte, d'un onglet et du chat");
  try {
    poserLeParcSeul(poste);
    await poste.lancer("zoom");
    await demo();
    // Sans quoi le bas de la page peut être sous le Dock ou la barre des tâches. Un clic qui y tomberait
    // est refusé, et le dit.
    try {
      observer(`fenêtre ramenée dans l'écran : ${poste.tenir()}`);
    } catch (erreur) {
      observer(`fenêtre laissée à sa place : ${erreur.message}`);
    }
    await reglages();
    await ouvrir(PAGE_SEULE);
    await dormir(2000);
    depart = await mesurees(ONGLET, BOUTON, ({ page }) => page);
    const marge = depart.page.haut - depart.chat.bas;
    if (!condition(`au départ, la page est juste sous la barre (${marge.toFixed(1)} points sous l'onglet)`, marge >= 0 && marge <= depart.chat.taille / 2)) throw new Error("la suite ne prouverait rien");
    duDepart = await hauteurDeTuile();
    if (!condition(`une tuile du mur se mesure (${duDepart.toFixed(0)} points)`, duDepart >= 20)) throw new Error("la suite ne prouverait rien");
    await auClavier();
    poste.touche("x");
    if (!condition("le clavier est dans la page de l'onglet : une lettre s'y écrit", await porte(CHAMP, "x"))) throw new Error("la suite ne prouverait rien");

    poste.touche("agrandir");
    verifierTout(`${plus} dans l'onglet`, await suivre(1.1), 1.1);
    // 125, 150, 175, 200 % : les crans du menu du Mac et de WebView2.
    let double;
    for (const cran of [1.25, 1.5, 1.75, 2]) {
      poste.touche("agrandir");
      double = await suivre(cran);
    }
    condition(`la barre a grandi (la page commence à ${double.haut?.toFixed(0)}, au lieu de ${depart.page.haut.toFixed(0)})`, double.haut > depart.page.haut * 1.8);
    verifierTout("quatre fois encore", double, 2);
    enPlace = await hauteurDeTuile(assezHaute);
    voir(`quatre fois encore : le mur grandit avec le texte ${direLaTuile(enPlace)}`, assezHaute(enPlace));
    voir("ces touches n'écrivent rien dans la page", await porte(CHAMP, "x"));
    voir("à 200 %, la page ne déborde pas en largeur", double.deborde === false);
    for (const [nom, genre] of [["Plein écran"], [BOUTON], ["Valider"], [CHAMP, "champ"]]) voir(`à 200 %, « ${nom} » est là`, await la("onglet", nom, { genre }));
    image("200");

    await poste.cliquer("chat", FERMER);
    if (!(await partie("onglet", BOUTON))) throw new Error("l'onglet ne se ferme pas");
    await reglages();
    await ouvrir(PAGE_SEULE);
    verifierTout("une page qui s'ouvre à 200 %", await suivre(2), 2);
    const pareille = (lue) => Math.abs(lue - enPlace) <= 2;
    const neuve = await hauteurDeTuile(pareille);
    voir(`une page qui s'ouvre à 200 % : son mur est celui d'une page agrandie en place ${direLaTuile(neuve)}`, assezHaute(neuve) && pareille(neuve));

    await poste.pointer("chat", CHAT);
    poste.touche("reel");
    voir(`${zero} dans le chat, qu'un onglet avait réglé : il revient à 100 %`, chatProche((await suivre(1, { page: false })).duChat, 1));
    poste.touche("agrandir");
    voir(`${plus} dans le chat : 110 %`, chatProche((await suivre(1.1, { page: false })).duChat, 1.1));
    await poste.pointer("chat", ONGLET);
    verifierTout("de retour dans l'onglet", await suivre(1.1), 1.1);
    await auClavier();
    poste.touche("reel");
    verifierTout(`${zero} dans l'onglet`, await suivre(1), 1);

    // Une page large règle son texte sur sa largeur (#1256). À 50 %, celle-ci se croit deux fois plus
    // large : le défaut d'une grande fenêtre se voit alors sur n'importe quel écran.
    let moitie;
    for (const cran of [0.9, 0.8, 0.75, 0.67, 0.5]) {
      poste.touche("reduire");
      moitie = await suivre(cran);
    }
    // WebKit n'écrit rien sous 9 points : le texte de la page, à 15, s'arrête à 60 % sur Mac.
    voir("à 50 %, le texte de la page a diminué de moitié, ou jusqu'au plus petit que le système écrit", pageProche(moitie.dePage, 0.5) || (poste.systeme === "mac" && pageProche(moitie.dePage, 0.6)));
    image("50");
    poste.touche("reel");
    verifierTout("de 50 à 100 %", await suivre(1), 1);
    image("retour");
    voir("l'app tourne toujours", poste.vit());
  } catch (erreur) {
    notes.casse("zoom", erreur);
    image("echec");
    await direOuOnEnEst(poste, notes);
  }
  poste.tuer();
  return notes;
}

/** Le temps que met une page lente à finir de charger. La page, elle, n'attend que trois secondes. */
const LENTEUR = 12_000;

/**
 * Windows : la coque coupe le micro en rechargeant la page, qui doit dire pourquoi. Micro inventé,
 * moteur factice (`ouvrir-les-barrieres.mjs`). Chaque tour a son app, et part de données vides : elle
 * est tuée à la fin, et la troisième ouverture mal finie de suite montrerait l'écran de secours.
 *  - la page revient lentement : c'est le cas qui ratait ;
 *  - le même, sans que la page demande la raison : le témoin, l'ancien comportement ;
 *  - la page revient normalement.
 */
export async function voix(poste, { notes = carnet() }) {
  const { voir, observer, condition, dire } = notes;
  const { la, demo, reglages } = pas(poste);
  const PARC = "~^Le PARC($|,)";
  const OUVERT = "Micro ouvert, couper";
  const sonde = readFileSync(join(import.meta.dirname, "sonde-voix.js"), "utf8").trim();
  for (const { nom, titre, lent, muette } of [
    { nom: "lente", titre: "la page revient lentement", lent: LENTEUR, muette: false },
    { nom: "muette", titre: "la page revient lentement et ne demande rien (témoin)", lent: LENTEUR, muette: true },
    { nom: "normale", titre: "la page revient normalement", lent: 0, muette: false },
  ]) {
    dire(`=== Le micro coupé par la coque : ${titre}`);
    try {
      poste.menage();
      poserLeParcSeul(poste);
      // Le moteur factice ne le lit pas ; l'app vérifie seulement qu'il est là.
      const modele = join(poste.config, "modele-factice");
      mkdirSync(modele, { recursive: true });
      writeFileSync(join(modele, "model.bin"), "factice");
      writeFileSync(join(poste.config, "voix.json"), JSON.stringify({ modele }));
      await poste.lancer(`voix-${nom}`, { ALPAGA_ESSAI_VOIX: "1" });
      await demo();
      await reglages();
      await poste.cliquer("chat", OUVRIR);
      const page = await poste.page("onglet");
      await page.addInitScript({ content: `${sonde}(${lent}, ${muette});` });
      await poste.cliquerPourDeVrai("onglet", "Parler");
      if (!(await la("onglet", OUVERT, { secondes: 20 }))) throw new Error(`le micro inventé ne s'ouvre pas ; la page dit « ${propre(await page.evaluate(() => document.getElementById("etat").textContent))} »`);

      const coupe = Date.now();
      await poste.cliquer("chat", CHAT);
      const retour = () => page.evaluate(() => window.__essaiRetour?.());
      const raison = await attendre(() => /coque : l'onglet « parc » n'écoute plus \((.+?)\)/.exec(propre(poste.journal()))?.[1], 10);
      voir("la coque coupe le micro quand le chat passe devant", !!raison);
      const attendue = `Micro coupé : ${raison}.`;
      const dite = await attendre(async () => (await retour())?.textes.find(({ texte }) => texte.includes(attendue)), LENTEUR / 1000 + 15);
      if (lent && !muette && dite) {
        // Une coupure d'avant, arrivée tard, ne doit pas fermer une écoute rouverte entre-temps.
        await poste.cliquer("chat", PARC);
        await poste.cliquerPourDeVrai("onglet", "Parler");
        const rouvert = await la("onglet", OUVERT, { secondes: 6 });
        condition("le micro se rouvre avant la fin du chargement", rouvert && !(await retour()).charge);
      }
      const vu = await attendre(async () => {
        const lu = await retour();
        return lu?.charge && lu;
      }, LENTEUR / 1000 + 15);
      if (!vu) throw new Error("la page n'a pas fini de charger");
      await dormir(2500);
      const { textes } = await retour();
      const apres = (t) => `${((t - coupe) / 1000).toFixed(1)} s`;
      observer(`depuis la coupure : page revenue à ${apres(vu.debut)}, raison ${dite ? `dite à ${apres(dite.t)}` : "jamais dite"}, chargement fini à ${apres(vu.charge)}`);
      observer(`la page a dit : ${textes.map(({ t, texte }) => `« ${texte} » à ${apres(t)}`).join(", ") || "rien"}`);
      if (lent) condition("le chargement a bien traîné", vu.charge - vu.debut >= LENTEUR * 0.8);
      const sansRaison = textes.some(({ texte }) => /Micro coupé\.|Alpaga a rechargé la page/.test(texte));
      if (muette) {
        notes.temoin("sans la demande de la page, la raison n'arrive qu'après la fin du chargement", !!dite && dite.t >= vu.charge);
        notes.temoin("et la page a d'abord dit qu'elle ne la savait pas", sansRaison);
      } else {
        voir(`la page dit pourquoi : « ${attendue} »`, !!raison && !!dite);
        voir("jamais « Micro coupé » sans la vraie raison", !sansRaison);
        if (lent) {
          voir("elle le dit sans attendre la fin du chargement", !!dite && dite.t < vu.charge);
          voir("le micro rouvert entre-temps le reste", await la("onglet", OUVERT, { secondes: 5 }));
        } else voir("la raison reste affichée", textes.at(-1)?.texte === attendue);
      }
    } catch (erreur) {
      notes.casse(`voix, ${titre}`, erreur);
      await direOuOnEnEst(poste, notes);
    }
    try {
      poste.photo(`voix-${nom}`);
    } catch (erreur) {
      dire(`Image impossible : ${erreur.message}`);
    }
    poste.tuer();
    await dormir(1500);
  }
  return notes;
}

/** Du journal de l'app, seules les lignes de la coque et d'un arrêt brutal sortent, sans rien de secret. */
export function publier(travail, sortie, notes) {
  const lignes = [];
  for (const nom of readdirSync(travail).filter((nom) => /^brut-.*\.log$/.test(nom))) {
    const brut = join(travail, nom);
    lignes.push(`--- ${nom.slice(5, -4)}`, ...readFileSync(brut, "utf8").split("\n").filter((ligne, i, toutes) => /coque : |panicked|Terminating app due to/.test(ligne) || /panicked/.test(toutes[i - 1] ?? "")));
    rmSync(brut);
  }
  const tout = notes.secrets.reduce((reste, secret) => reste.replaceAll(secret, "<inventé>"), lignes.join("\n"));
  writeFileSync(join(sortie, `journal-${Date.now()}.log`), tout);
}

if (process.argv[1] === import.meta.filename) {
  seulementSurGitHub();
  // Ces variables passeraient avant le proxy du système, que le parcours veut éprouver.
  for (const nom of Object.keys(process.env)) if (/^(https?|all|no)_proxy$/i.test(nom)) delete process.env[nom];
  // Playwright ne sert qu'à Windows : le Mac ne le charge pas.
  const creer = process.platform === "darwin" ? (await import("./poste-mac.mjs")).posteMac : (await import("./poste-windows.mjs")).posteWindows;
  const [geste, ...reste] = process.argv.slice(2);
  const usage = { nettoyer: 0, verifier: 1, jouer: 3, micro: 4, ecran: 4, onglet: 3, dock: 4, tardive: 4, zoom: 3, voix: 3 };
  if (reste.length !== usage[geste]) {
    console.error("usage : parcours.mjs nettoyer | verifier <travail> | jouer <app> <sortie> <travail> | micro <app> <sortie> <travail> <fermee|ouverte> | ecran <app> <sortie> <travail> <app|filtre|aucune> | onglet <app> <sortie> <travail> | dock <app> <sortie> <travail> <app|aucune> | tardive <app> <sortie> <travail> <app|aucune> | zoom <app> <sortie> <travail> | voix <app> <sortie> <travail>");
    process.exit(2);
  }
  const sansApp = geste === "verifier" || geste === "nettoyer";
  const [app, sortie, travail] = (sansApp ? [process.execPath, geste === "verifier" ? "resultat" : tmpdir(), reste[0] ?? tmpdir()] : reste).map((chemin) => resolve(chemin));
  mkdirSync(sortie, { recursive: true });
  mkdirSync(travail, { recursive: true });
  if (process.platform === "darwin") console.log(execFileSync("sw_vers", { encoding: "utf8" }).trim(), process.arch);
  // Un micro inventé : la machine n'en a pas, et sans lui la demande échouerait avant tout refus.
  const poste = creer({ app, sortie, travail, enPlus: geste === "micro" || geste === "voix" ? "--use-fake-device-for-media-stream" : "" });
  if (geste === "nettoyer") {
    // Un avertissement, pas un échec : l'écran et l'onglet n'ont pas besoin du réseau.
    if (!(await sansProxy(poste, { dire: console.log }))) console.log("::warning::Le proxy d'essai est resté posé : un téléchargement raté ensuite viendrait de là, pas de la coque.");
    process.exit(0);
  }
  try {
    if (!sansApp) poste.menage();
  } catch (erreur) {
    console.log(`::error::ÉCHEC, l'essai : ${erreur.message}`);
    process.exit(1);
  }
  await poste.preparer();
  const notes = carnet();
  const direLesDurees = surveiller(poste);
  const gestes = {
    verifier: () => verifier(poste, { travail, notes }),
    jouer: () => jouer(poste, { travail, notes }),
    micro: () => micro(poste, { politique: reste[3], notes }),
    ecran: () => ecran(poste, { barrieres: reste[3], notes }),
    onglet: () => onglet(poste, { notes }),
    // Le témoin passe d'abord : il laisse au suivant l'image de la page sans Dock.
    dock: () => dock(poste, { barrieres: reste[3], reference: join(dirname(travail), "dock-absent.bmp"), notes }),
    tardive: () => tardive(poste, { barrieres: reste[3], notes }),
    zoom: () => zoom(poste, { notes }),
    voix: () => voix(poste, { notes }),
  };
  // Même après une erreur que personne n'attendait, le journal de l'app sort : c'est lui qui l'explique.
  await Promise.resolve().then(gestes[geste]).catch((erreur) => notes.casse(geste, erreur));
  if (geste === "verifier") process.exit(notes.compte.echecs.length ? 1 : 0);
  publier(travail, sortie, notes);
  direLesDurees(notes);
  process.exit(notes.bilan());
}
