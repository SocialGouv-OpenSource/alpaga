// Parcours d'essai de la source (branche jetable) : la vraie app, de la clé saisie aux produits
// affichés, sur une machine jetable de GitHub. Ce que chaque point prouve, et ce qu'il ne prouve pas,
// est dans la note coque-source-parcours.md.
//
//   node outils/essai-source/parcours.mjs verifier <travail>
//       ce que la machine permet, avant de compiler (une minute) ;
//   node outils/essai-source/parcours.mjs jouer <app> <sortie> <travail>
//       le parcours : les points 1 à 7 ;
//   node outils/essai-source/parcours.mjs micro <app> <sortie> <travail> <fermee|ouverte>
//       qui refuse le micro à la page et à un cadre (Windows) ;
//   node outils/essai-source/parcours.mjs ecran <app> <sortie> <travail> <app|filtre|aucune>
//       l'écran demandé après un vrai clic, et ce que le système en montre.
//
// « TÉMOIN » : la même vérification sur un cas mauvais. Elle doit le voir, sinon elle ne prouve rien.

import { execFileSync } from "node:child_process";
import { randomBytes } from "node:crypto";
import { existsSync, mkdirSync, mkdtempSync, readFileSync, readdirSync, rmSync, writeFileSync } from "node:fs";
import http from "node:http";
import { tmpdir } from "node:os";
import { join, resolve } from "node:path";
import { certificat } from "./certificat.mjs";
import { attendre, dormir, porteurs, propre, seulementSurGitHub } from "./commun.mjs";
import { CHEMIN, grist, matrix, proxy } from "./serveurs.mjs";

const CASE = "~^Le PARC \\(essai\\)";
const OUVRIR = "~(?i)^ouvrir le parc$";
const COMPTE = "~^Mon compte";
/** L'onglet du chat, dans la barre. */
const CHAT = "~^Chat($|[ :,])";
/** Ce qui dit que la page du PARC est là. */
const PAGE = "~^(Actualiser|Lecture…)$";
const FICHIER = "source-parc.json";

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
  return {
    /** Ce texte ne sortira pas : ni au journal du lancement, ni dans les fichiers publiés. */
    taire: (secret) => secrets.push(secret),
    secrets,
    compte,
    dire,
    voir(quoi, bon) {
      if (bon) compte.bons++;
      else compte.echecs.push(quoi);
      dire(bon ? `OK : ${quoi}` : `::error::ÉCHEC : ${quoi}`);
      return !!bon;
    },
    temoin(quoi, vu) {
      return this.voir(`TÉMOIN, ${quoi}`, vu);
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
}

/** Les gestes d'une personne dans l'app, les mêmes pour les deux parcours. */
function pas(poste) {
  const lit = async () => propre(await poste.textes());
  const montre = (attendu, secondes = 25) =>
    attendre(async () => {
      const lu = await lit();
      return attendu instanceof RegExp ? attendu.test(lu) : lu.includes(attendu);
    }, secondes);
  return {
    lit,
    montre,
    async demo() {
      await poste.cliquer("chat", "Mode démo");
      if (!(await attendre(() => poste.voit("chat", COMPTE), 30))) throw new Error("la démo ne s'affiche pas");
    },
    async reglages() {
      if (await poste.voit("chat", CHAT)) await poste.cliquer("chat", CHAT);
      await poste.cliquer("chat", COMPTE);
      await poste.cliquer("chat", "Apparence");
      if (!(await montre("Regrouper les non-lus en tête"))) throw new Error("les réglages ne s'affichent pas");
    },
    async ouvrir() {
      await poste.cliquer("chat", OUVRIR);
      if (!(await attendre(() => poste.voit("onglet", PAGE), 30))) throw new Error("la page du PARC ne s'affiche pas");
    },
  };
}

/** Le parcours entier, sur ce poste. */
export async function jouer(poste, { travail, notes = carnet() }) {
  const { voir, observer, dire, nonJoue } = notes;
  const temoin = notes.temoin.bind(notes);
  // Inventés à chaque lancement.
  const cle = `cle-inventee-${randomBytes(12).toString("hex")}`;
  const motDePasse = `mdp-invente-${randomBytes(6).toString("hex")}`;
  notes.taire(cle);
  notes.taire(motDePasse);
  const papiers = certificat(mkdtempSync(join(travail, "certificat-")));
  const g = await grist({ cle, certificat: papiers, produits: MATIN });
  const relais = await proxy({ cle, hote: `localhost:${g.port}` });
  const tchap = await matrix({ utilisateur: "essai", motDePasse });
  const config = (nom) => join(poste.config, nom);
  const garde = join(poste.donnees, FICHIER);
  const poser = (nom, contenu) => {
    mkdirSync(poste.config, { recursive: true });
    writeFileSync(config(nom), JSON.stringify(contenu, null, 2));
  };

  const { lit, montre, demo, reglages, ouvrir } = pas(poste);
  // Deux demandes sont espacées de 5 s : plus tôt, la page reçoit ce qui vient d'être lu.
  const actualiser = async () => {
    await dormir(6000);
    await poste.cliquer("onglet", "Actualiser");
  };
  const lancer = async (nom) => {
    await poste.lancer(nom);
    await demo();
  };
  const image = (nom) => {
    try {
      poste.photo(nom);
    } catch (erreur) {
      dire(`Image impossible (${nom}) : ${erreur.message}`);
    }
  };
  /** Un point. S'il casse, ce qui se lisait à l'écran est dit, et l'app est fermée pour le suivant. */
  const point = async (titre, corps) => {
    dire(`=== ${titre}`);
    try {
      await corps();
    } catch (erreur) {
      voir(`${titre} : ${erreur.message}`, false);
      image(`echec-${titre.slice(0, 7).replace(/\W+/g, "-")}`);
      if (poste.vit()) dire(`À l'écran : ${(await lit().catch(() => "illisible")).slice(0, 1500)}`);
      await poste.quitter().catch(() => {});
    }
  };

  await point("Point 7. Sans integrations.json : rien ne part, rien n'est rangé", async () => {
    poser("grist.json", configuration(g.adresse));
    rmSync(config("integrations.json"), { force: true });
    await lancer("7-sans-reglage");
    await reglages();
    voir("aucune case du PARC dans les réglages", !(await lit()).includes("Le PARC (essai)"));
    await dormir(5000);
    voir("le serveur n'a reçu aucune connexion", g.vu.connexions === 0);
    voir("le trousseau n'a rien au nom de la source", !poste.clePresente());
    voir("aucune donnée gardée", !existsSync(garde));
    image("7-reglages-sans-case");
    await poste.quitter();
  });

  await point("Point 1. La clé, saisie dans les réglages", async () => {
    poser("integrations.json", { parc: false });
    await lancer("1-chaine");
    await reglages();
    temoin("avec integrations.json, la même lecture des réglages voit la case", (await lit()).includes("Le PARC (essai)"));
    voir("case décochée : aucune connexion", g.vu.connexions === 0);
    await poste.cliquer("chat", CASE);
    voir("cochée, elle demande une clé", await montre("Aucune clé n’est enregistrée."));
    voir("elle dit à quel serveur la clé ira", (await lit()).includes(`localhost:${g.port} seulement`) || (await lit()).includes("localhost seulement"));
    await poste.saisir("chat", "Clé d’accès à Grist", cle);
    image("1-cle-saisie");
    voir("la clé ne se lit pas à l'écran", !(await lit()).includes(cle));
    await poste.cliquer("chat", "Enregistrer la clé");
    voir("la clé est dite enregistrée", await montre("Une clé est enregistrée."));
    temoin("le trousseau a maintenant l'élément que le point 7 n'y trouvait pas", poste.clePresente());
    voir("enregistrer la clé n'envoie rien", g.vu.connexions === 0);
  });

  await point("Point 2. https : un certificat que la machine n'approuve pas", async () => {
    const serveur = join(papiers.autorite, "..", "serveur.pem");
    voir("la machine n'approuve pas ce certificat", !poste.approuve(serveur));
    await ouvrir();
    voir("la page dit que le serveur est injoignable", await montre(/Produits non relus.*le serveur est injoignable/));
    voir("l'app a bien frappé à la porte", g.vu.connexions > 0);
    voir("aucune demande n'est arrivée : la clé n'est pas partie", g.vu.demandes.length === 0);
    voir("le jeu inventé garde son bandeau", (await lit()).includes("Données de démonstration"));
    image("2-certificat-refuse");
    poste.approuver(papiers.autorite);
    if (!voir("la machine approuve maintenant ce certificat", await attendre(() => poste.approuve(serveur), 20))) throw new Error("rien de la suite ne peut se jouer sans https");
    await actualiser();
    temoin("approuvé, la même page montre les produits", await montre("Parcours Deux"));
    const [demande] = g.vu.demandes;
    temoin("la même mesure voit maintenant la demande, et la bonne clé", g.vu.demandes.length === 1 && demande.cle === "bonne");
    voir("un GET, à l'adresse de la table, au nom d'Alpaga", demande?.methode === "GET" && demande.chemin === CHEMIN && demande.agent === "Alpaga");
  });

  await point("Point 1, suite. Les produits, leur date, « Actualiser », un échec", async () => {
    const lu = await lit();
    voir("les trois produits, et leur nombre", ["Parcours Un", "Parcours Deux", "Parcours Trois"].every((nom) => lu.includes(nom)) && /3 produits/.test(lu));
    voir("d'où ils viennent, et leur date", /Table inventée · lu le \d{1,2}(er)? \S+ \d{4} à \d\d:\d\d/.test(lu));
    voir("ni bandeau de démonstration, ni échec", !/Données de démonstration|Produits non relus/.test(lu));
    image("1-produits");
    g.etat.produits = SOIR;
    await dormir(3000);
    temoin("sans « Actualiser », le quatrième produit ne paraît pas", !(await lit()).includes("Parcours Quatre"));
    await actualiser();
    voir("« Actualiser » montre le quatrième", (await montre("Parcours Quatre")) && /4 produits/.test(await lit()));
    g.etat.panne = 503;
    await actualiser();
    voir("un échec se dit, avec son code", await montre(/Produits non relus.*erreur \(503\)/));
    voir("les produits et leur date restent", /Parcours Quatre/.test(await lit()) && /lu le \d/.test(await lit()));
    image("1-echec");
    g.etat.panne = 0;
    await actualiser();
    voir("la lecture suivante efface l'échec", await attendre(async () => !/Produits non relus/.test(await lit()), 25));
    const journal = poste.journal();
    voir("le journal dit la durée et le nombre", /source de « parc » : 4 lignes lues en \d+ ms/.test(propre(journal)));
    voir("ni la clé ni l'adresse au journal", !journal.includes(cle) && !journal.includes(CHEMIN) && !journal.includes("docInvente"));
  });

  await point("Point 6. Les droits du fichier gardé, et ce qu'il contient", async () => {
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

  await point("Point 3. Le proxy du système", async () => {
    voir("avant : aucune demande n'est passée par le proxy", relais.vu.tunnels.length === 0);
    const avant = g.vu.demandes.length;
    poste.poserProxy(relais.port);
    try {
      voir("le proxy est posé dans le système", await attendre(() => poste.proxyPose(), 15));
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
      poste.retirerProxy();
    }
    voir("le proxy est retiré", await attendre(() => !poste.proxyPose(), 15));
    const passes = relais.vu.tunnels.length;
    await actualiser();
    temoin("sans proxy réglé, la demande ne passe plus par lui", (await attendre(async () => !/Produits non relus/.test(await lit()), 25)) && relais.vu.tunnels.length === passes);
  });

  await point("Point 4. L'app quittée, puis rouverte, serveur éteint", async () => {
    await poste.quitter();
    const trouve = porteurs(poste.dossiers, cle);
    voir(`app fermée, la clé n'est dans aucun de ses fichiers (${trouve.lus} lus, ${trouve.muets} fermés)`, trouve.trouves.length === 0);
    await g.eteindre();
    const avant = g.vu.demandes.length;
    const demandes = [];
    const guet = setInterval(() => {
      try {
        demandes.push(...poste.demandes());
      } catch {
        demandes.push("guet en panne");
      }
    }, 700);
    try {
      await lancer("4-relance");
      await reglages();
      voir("la clé est toujours enregistrée", await montre("Une clé est enregistrée."));
      await ouvrir();
      voir("les derniers produits et leur date s'affichent, serveur éteint", await montre(/Parcours Quatre.*lu le \d|lu le \d.*Parcours Quatre/));
      voir("la page dit que le serveur est injoignable", await montre(/Produits non relus.*injoignable/));
      image("4-serveur-eteint");
      voir("ce sont bien les produits gardés : le serveur n'a rien reçu", g.vu.demandes.length === avant);
      await g.allumer();
      await actualiser();
      voir("serveur rallumé, la demande part avec la même clé", (await attendre(() => g.vu.demandes.length === avant + 1, 25)) && g.vu.demandes.at(-1).cle === "bonne");
      voir("la page le montre", await attendre(async () => !/Produits non relus/.test(await lit()), 25));
    } finally {
      clearInterval(guet);
    }
    if (!poste.provoquerUneDemande) {
      observer("fenêtre du trousseau : sans objet ici, Windows n'en a pas pour une clé rangée par la même personne");
      return;
    }
    voir(`aucune fenêtre du trousseau pendant tout ce temps ${[...new Set(demandes)].join(", ")}`, demandes.length === 0);
    const autre = await poste.provoquerUneDemande();
    temoin("un autre programme qui demande la clé fait paraître la fenêtre, et le guet la voit", autre.vue);
    voir("cet autre programme n'a pas eu la clé", !autre.lue);
    voir("la fenêtre est repartie", autre.partie);
  });

  await point("Point 5. Se déconnecter", async () => {
    if (!poste.vit()) await lancer("5-reprise");
    // Le réglage d'Alpaga pour un serveur hors Tchap (#1179). Le compte et le serveur sont inventés ;
    // la session, son moteur et l'événement de déconnexion sont ceux de l'app.
    poser("autre-serveur.json", { actif: true, adresse: tchap.adresse });
    const reste = () => ({ cle: poste.clePresente(), fichier: existsSync(garde) });
    const entiers = (vu) => vu.cle && vu.fichier;
    if (!voir("au départ, la clé et le fichier sont là", entiers(reste()))) throw new Error("rien à effacer : le point ne prouverait rien");
    const entrer = async () => {
      await poste.cliquer("chat", "Autre serveur");
      await poste.saisir("chat", "Identifiant", "essai");
      await poste.saisir("chat", "Mot de passe", motDePasse);
      await poste.cliquer("chat", "Se connecter");
      if (!(await attendre(() => poste.voit("chat", COMPTE), 60))) throw new Error("la session ne s'ouvre pas");
    };
    if (await poste.voit("chat", CHAT)) await poste.cliquer("chat", CHAT);
    await poste.cliquer("chat", COMPTE);
    await poste.cliquer("chat", "Quitter la démo");
    if (!(await attendre(() => poste.voit("chat", "Autre serveur"), 25))) throw new Error("l'écran de connexion ne propose pas « Autre serveur »");
    await dormir(3000);
    temoin("quitter la démo n'efface rien", entiers(reste()));
    await entrer();
    voir("une vraie session du moteur est ouverte", tchap.vu.connexions === 1);
    image("5-session-ouverte");
    tchap.expirer();
    voir("le serveur ferme la session : l'app le dit", await montre("Votre session a été fermée", 60));
    await dormir(5000);
    temoin("une session perdue garde la clé et le fichier", entiers(reste()));
    tchap.vider();
    await entrer();
    temoin("se reconnecter non plus n'efface rien", entiers(reste()));
    await poste.cliquer("chat", COMPTE);
    await poste.cliquer("chat", "Se déconnecter");
    voir("l'app est revenue à la connexion", await attendre(() => poste.voit("chat", "Autre serveur"), 40));
    voir("le serveur a reçu la déconnexion", tchap.vu.deconnexions === 1);
    voir("la clé a quitté le trousseau", await attendre(() => !poste.clePresente(), 15));
    voir("le fichier des produits est effacé", await attendre(() => !existsSync(garde), 15));
    voir("le journal le dit", /déconnexion, source de « parc » effacée/.test(propre(poste.journal())));
    image("5-deconnecte");
    if (tchap.vu.inconnues.size) observer(`demandes que le faux serveur Matrix ne connaît pas : ${[...tchap.vu.inconnues].join(" ; ")}`);
    await poste.quitter();
  });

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

/** Avant de compiler : la machine permet-elle ce que le parcours demande ? */
export async function verifier(poste, { travail, notes = carnet() }) {
  const papiers = certificat(mkdtempSync(join(travail, "essai-")));
  const serveur = join(papiers.autorite, "..", "serveur.pem");
  const essayer = async (quoi, corps) => {
    try {
      notes.voir(quoi, await corps());
    } catch (erreur) {
      notes.voir(`${quoi} : ${erreur.message}`, false);
    }
  };
  await essayer("le trousseau se lit, et n'a rien au nom de la source", () => !poste.clePresente());
  if (poste.essayerLeGuet) await essayer("le guet voit la fenêtre du trousseau quand un programme demande ce qui n'est pas à lui", () => poste.essayerLeGuet());
  await essayer("un certificat inventé n'est pas approuvé d'avance", () => !poste.approuve(serveur));
  await essayer("il peut être approuvé par cette seule machine", async () => {
    poste.approuver(papiers.autorite);
    return attendre(() => poste.approuve(serveur), 15);
  });
  await essayer("le proxy du système se pose et se retire", async () => {
    // Un vrai relais : la machine de GitHub parle à GitHub pendant ce temps.
    const relais = await proxy({ cle: "rien", hote: "localhost:1" });
    poste.poserProxy(relais.port);
    const pose = await attendre(() => poste.proxyPose(), 10);
    poste.retirerProxy();
    await relais.arreter();
    return pose && (await attendre(() => !poste.proxyPose(), 10));
  });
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
    rmSync(join(poste.config, "grist.json"), { force: true });
    mkdirSync(poste.config, { recursive: true });
    writeFileSync(join(poste.config, "integrations.json"), JSON.stringify({ parc: true }));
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
    voir(`micro : ${erreur.message}`, false);
    await poste.quitter().catch(() => {});
  }
  return notes;
}

/**
 * L'écran, demandé par la page après un vrai clic : que lui répond-on, et le système a-t-il ouvert
 * une fenêtre ? `barrieres` :
 *  - « app » : l'app telle quelle (Windows), ou la même avec la sonde dans sa page (Mac) ;
 *  - « filtre » (Windows) : la politique de la page n'interdit plus rien, il reste le filtre ;
 *  - « aucune » : le témoin, sans correctif sur Mac, sans filtre ni politique sous Windows.
 */
export async function ecran(poste, { barrieres, notes = carnet() }) {
  const { voir, observer, dire } = notes;
  const { lit, demo, reglages } = pas(poste);
  const refus = () => (propre(poste.journal()).match(/coque : capture d'écran refusée à l'onglet « parc »/g) ?? []).length;
  dire(`=== L'écran, barrières : ${barrieres}`);
  try {
    rmSync(join(poste.config, "grist.json"), { force: true });
    mkdirSync(poste.config, { recursive: true });
    writeFileSync(join(poste.config, "integrations.json"), JSON.stringify({ parc: true }));
    await poste.lancer(`ecran-${barrieres}`, barrieres === "aucune" ? { ALPAGA_ESSAI_SANS_BARRIERE: "1" } : {});
    await demo();
    await reglages();
    await poste.cliquer("chat", OUVRIR);
    if (poste.page) {
      const page = await poste.page("onglet");
      await dormir(2000);
      await page.evaluate(readFileSync(join(import.meta.dirname, "sonde-page.js"), "utf8"));
    }
    const demander = async (nom) => {
      if (!(await attendre(() => poste.voit("onglet", nom), 30))) throw new Error("la sonde n'est pas dans la page");
      const [avant, lignes] = [new Set(poste.fenetres()), refus()];
      await poste.cliquerPourDeVrai("onglet", nom);
      const lire = async () => new RegExp(`réponse, ${nom} : ([^,.]+), geste (\\w+)`).exec(await lit());
      const fini = await attendre(async () => {
        const lu = await lire();
        return lu && lu[1] !== "en attente" && lu;
      }, 8);
      const [, rendu, geste] = fini ?? (await lire()) ?? [null, "rien", "inconnu"];
      await dormir(1000);
      const neuves = poste.fenetres().filter((fenetre) => !avant.has(fenetre)).map((fenetre) => fenetre.split("|")[1]);
      const filtre = refus() - lignes;
      observer(`« ${nom} » : ${rendu} ; geste ${geste} ; fenêtre neuve : ${neuves.join(", ") || "aucune"}${poste.page ? ` ; ${filtre} refus du filtre au journal` : ""}`);
      try {
        poste.photo(`ecran-${barrieres}-${nom.replace(/\W+/g, "-")}`);
      } catch (erreur) {
        dire(`Image impossible : ${erreur.message}`);
      }
      return { rendu, geste, neuves, filtre };
    };
    const dictee = await attendre(async () => /dictée (présente|absente)\./.exec(await lit())?.[1], 30);
    observer(`dictée du navigateur, dans la page : ${dictee || "sonde muette"}`);
    if (poste.systeme === "mac") {
      if (barrieres === "aucune") notes.temoin("sans le correctif, la page a de quoi dicter", dictee === "présente");
      else voir("la page n'a pas de quoi dicter", dictee === "absente");
    }
    if (barrieres === "aucune") {
      // Un seul geste : la fenêtre du système resterait devant le suivant.
      const vu = await demander("Demander l’écran");
      voir("la page a bien reçu un geste", vu.geste === "oui");
      notes.temoin("sans barrière, la demande part vraiment", vu.rendu === "en attente" || vu.neuves.length > 0);
      notes.temoin("et la recherche de fenêtres en voit une neuve", vu.neuves.length > 0);
    } else {
      const attendu = poste.systeme === "mac" ? "absent" : /^(NotAllowedError|AbortError)$/;
      for (const nom of ["Demander l’écran", "Demander l’écran par un cadre"]) {
        const vu = await demander(nom);
        voir(`« ${nom} » : la page a bien reçu un geste`, vu.geste === "oui");
        voir(`« ${nom} » : refusé (${vu.rendu})`, attendu instanceof RegExp ? attendu.test(vu.rendu) : vu.rendu === attendu);
        voir(`« ${nom} » : aucune fenêtre du système`, vu.neuves.length === 0);
        if (barrieres === "filtre") {
          if (nom === "Demander l’écran") notes.temoin("politique ouverte, la demande arrive au filtre, qui la refuse et le dit", vu.filtre === 1);
          else observer(`le cadre : ${vu.filtre ? "c'est notre filtre qui refuse" : "le moteur web refuse avant de demander à notre filtre"}`);
        } else if (poste.page) voir(`« ${nom} » : la politique refuse seule, sans le filtre`, vu.filtre === 0);
      }
      if (poste.systeme === "mac") {
        const vu = await demander("Dicter");
        voir("« Dicter » : la page a bien reçu un geste", vu.geste === "oui");
        voir(`« Dicter » : refusé (${vu.rendu})`, vu.rendu === "absent");
        voir("« Dicter » : aucune fenêtre du système", vu.neuves.length === 0);
      }
    }
  } catch (erreur) {
    voir(`écran : ${erreur.message}`, false);
    if (poste.vit()) dire(`À l'écran : ${(await lit().catch(() => "illisible")).slice(0, 1500)}`);
  }
  poste.tuer();
  return notes;
}

/** Du journal de l'app, seules les lignes de la coque sortent, sans rien de secret. */
export function publier(travail, sortie, notes) {
  const lignes = [];
  for (const nom of readdirSync(travail).filter((nom) => /^brut-.*\.log$/.test(nom))) {
    const brut = join(travail, nom);
    lignes.push(`--- ${nom.slice(5, -4)}`, ...readFileSync(brut, "utf8").split("\n").filter((ligne) => /coque : |panicked/.test(ligne)));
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
  const usage = { verifier: 1, jouer: 3, micro: 4, ecran: 4 };
  if (reste.length !== usage[geste]) {
    console.error("usage : parcours.mjs verifier <travail> | jouer <app> <sortie> <travail> | micro <app> <sortie> <travail> <fermee|ouverte> | ecran <app> <sortie> <travail> <app|filtre|aucune>");
    process.exit(2);
  }
  const [app, sortie, travail] = (geste === "verifier" ? [process.execPath, tmpdir(), reste[0]] : reste).map((chemin) => resolve(chemin));
  mkdirSync(sortie, { recursive: true });
  mkdirSync(travail, { recursive: true });
  if (process.platform === "darwin") console.log(execFileSync("sw_vers", { encoding: "utf8" }).trim(), process.arch);
  // Un micro inventé : la machine n'en a pas, et sans lui la demande échouerait avant tout refus.
  const poste = creer({ app, sortie, travail, enPlus: geste === "micro" ? "--use-fake-device-for-media-stream" : "" });
  await poste.preparer();
  const notes = geste === "verifier" ? await verifier(poste, { travail }) 
    : geste === "micro" ? await micro(poste, { politique: reste[3] })
    : geste === "ecran" ? await ecran(poste, { barrieres: reste[3] })
    : await jouer(poste, { travail });
  if (geste !== "verifier") publier(travail, sortie, notes);
  process.exit(notes.bilan());
}
