// Le déroulé de la clé gardée par le poste, sans compte, en mode démo. Séparé du poste : il se joue
// aussi contre une fausse app, avant tout lancement.
//
// La clé est inventée à chaque lancement, et n'est jamais écrite dans le journal. Le serveur porte un
// nom en « .invalid », réservé pour ne jamais exister : la clé ne part nulle part.

import { randomBytes } from "node:crypto";
import { attendre, porteurs, propre } from "./commun.mjs";
import { lectures } from "./lectures.mjs";

export const HOTE = "grist-essai.invalid";
export const CHAMP = "Clé d’accès à Grist";
const PHRASE = "Cette clé sera gardée par ce poste, sans compte";
const GARDEE = "Une clé est enregistrée.";
const AUCUNE = "Aucune clé n’est enregistrée.";
const COMPTE = "~^Mon compte";
const CHAT = "~^Chat($|[ :,])";
const ONGLET = "~^Le PARC";

/** Une table inventée, dans la forme que lit `parc/grist.rs`. */
export const grist = {
  serveur: `https://${HOTE}`,
  document: "documentInvente",
  table: "Produits",
  sans_compte: true,
  colonnes: { nom: "Nom", departement: "Departement", phase: "Phase", audience: "Audience" },
  phases: { "En service": 0 },
  audiences: { "Non renseigné": 6 },
  titre: "Produits inventés",
};

export async function jouerLaCle(poste, { voir, dire }) {
  const cle = `essai${randomBytes(20).toString("hex")}`;
  const taire = (texte) => String(texte).replaceAll(cle, "[la clé]");
  const { la, montre, enCeMoment } = lectures(poste);
  const journaux = [];
  const journal = () => propre(poste.journal());
  const lecturesTentees = () => [...journal().matchAll(/source de « parc » : (?:rien de lu en \d+ ms \((\w+)\)|(\d+) lignes)/g)].map(([, echec, lignes]) => echec ?? `${lignes} lignes`);
  const texteDeLOnglet = async () => propre(await (await poste.page("onglet")).evaluate(() => document.body.innerText));

  /** Tout ce que porte une page : son texte, ses attributs, ses champs, ce qu'elle garde. */
  const contenu = async (vue) =>
    (await poste.page(vue)).evaluate(() => {
      const garde = (quoi) => {
        try {
          return JSON.stringify(window[quoi]);
        } catch {
          return "";
        }
      };
      const champs = [...document.querySelectorAll("input, textarea")].map((champ) => champ.value);
      return [document.documentElement.outerHTML, ...champs, garde("localStorage"), garde("sessionStorage")].join("\n");
    });
  /** `temoin` : ce qui doit s'y trouver. Sans lui, une page illisible passerait pour une page sans clé. */
  const sansLaCle = async (vue, nom, temoin, interdits = [cle]) => {
    const lu = propre(await contenu(vue));
    return voir(`attente 4 : la clé n'est pas dans ${nom}`, lu.includes(temoin) && !interdits.some((quoi) => lu.includes(quoi)));
  };

  async function ouvrirLesReglages() {
    await poste.cliquer("chat", "Mode démo");
    if (!(await la("chat", COMPTE, { secondes: 30 }))) throw new Error("la démo ne s'affiche pas");
    await poste.cliquer("chat", COMPTE);
    await poste.cliquer("chat", "Apparence");
    if (!(await montre("Regrouper les non-lus en tête"))) throw new Error("les réglages ne s'affichent pas");
  }
  /** La page de l'onglet dit que le serveur est injoignable, et le moteur l'a tenté. */
  async function lectureTentee(attente) {
    const dit = await attendre(async () => /le serveur est injoignable/.test(await texteDeLOnglet()), 40);
    voir(`${attente} : la page dit que le serveur est injoignable`, dit);
    dire(`la page : « ${(await texteDeLOnglet()).slice(0, 160)} »`);
    const tentees = await attendre(() => lecturesTentees().length && lecturesTentees(), 5);
    dire(`lectures, au journal : ${tentees?.join(", ") ?? "aucune"}`);
    // « NoKey » dirait que la clé est perdue, « Unsure » ou « NotAlone » qu'elle ne sert pas.
    voir(`${attente} : la lecture est partie avec la clé, vers un serveur qui n'existe pas`, !!tentees && tentees.every((quoi) => quoi === "Unreachable"));
  }
  /** Attente 6. Une lecture qui échoue compte comme un échec, sans arrêter la suite. */
  function auPoste(quand) {
    let dit = "pas de réponse";
    try {
      dit = poste.cleAuPoste();
    } catch {}
    dire(`l'entrée du trousseau dit la clé au poste : ${["oui", "non"].includes(dit) ? dit : "pas de réponse"}`);
    voir(`attente 6 : ${quand}, l'entrée du trousseau dit la clé au poste`, dit === "oui");
  }
  const eprouvee = () => {
    try {
      return poste.lectureEprouvee();
    } catch {
      return false;
    }
  };
  async function fermer() {
    await poste.quitter();
    journaux.push(poste.journal());
  }

  try {
    // 1. Sans compte, en mode démo : le champ s'affiche, la clé s'enregistre.
    voir("avant : aucune clé au trousseau de Windows", !poste.clePresente());
    voir("avant : la lecture de l'entrée distingue une clé du poste d'une clé de compte", eprouvee());
    await poste.lancer("cle-1", { NO_COLOR: "1" });
    await ouvrirLesReglages();
    voir("attente 1 : les réglages disent que le poste gardera la clé, sans compte", await montre([PHRASE, AUCUNE]));
    voir("attente 1 : le champ de la clé est là, et nomme le serveur", (await la("chat", CHAMP, { genre: "champ" })) && (await montre(HOTE, 5)));
    await poste.saisir("chat", CHAMP, cle);
    await poste.cliquer("chat", "Enregistrer la clé");
    const gardee = await montre(GARDEE);
    voir("attente 1 : la clé s'enregistre", gardee);
    if (!gardee) throw new Error("sans clé enregistrée, la suite ne dirait rien");
    voir("attente 1 : elle est au trousseau de Windows", poste.clePresente());
    auPoste("une fois saisie");
    await sansLaCle("chat", "les réglages, une fois enregistrée", GARDEE);
    await poste.cliquer("chat", "~(?i)^ouvrir le parc$");
    await lectureTentee("avant la fermeture");
    // La page ne connaît pas non plus l'adresse (`docs/securite.md`).
    await sansLaCle("onglet", "la page de l'onglet, ni l'adresse du serveur", "injoignable", [cle, HOTE]);
    await poste.cliquer("chat", "~^Épingler l’onglet");
    if (!(await la("chat", "~^Le PARC.*épinglé", { secondes: 10 }))) throw new Error("l'onglet ne s'épingle pas");
    await fermer();
    voir("l'app se ferme", true);

    // Pendant que la clé est gardée et l'app fermée : est-elle écrite dans un fichier de l'app ?
    const temoin = porteurs(poste.dossiers, HOTE);
    const fichiers = porteurs(poste.dossiers, cle);
    dire(`fichiers de l'app : ${fichiers.lus} lus, ${fichiers.muets} illisibles ; le nom du serveur est dans ${temoin.trouves.join(", ") || "aucun"}`);
    voir("attente 4 : la clé n'est dans aucun fichier lu de l'app", temoin.trouves.includes("grist.json") && fichiers.trouves.length === 0);

    // 2 et 5. Rouverte : l'onglet s'ouvre depuis l'écran de connexion, la clé sert encore.
    await poste.lancer("cle-2", { NO_COLOR: "1" });
    voir("attente 2 : la clé est toujours au trousseau", poste.clePresente());
    auPoste("après réouverture");
    voir("attente 5 : l'app rouvre sur l'écran de connexion, sans démo", (await la("chat", "Mode démo")) && !(await poste.voit("chat", COMPTE)));
    await poste.cliquer("chat", ONGLET);
    await poste.cliquer("chat", "~(?i)^ouvrir le parc$");
    voir("attente 5 : l'onglet s'ouvre depuis l'écran de connexion", await la("onglet", "~^Plein écran$", { secondes: 40 }));
    await lectureTentee("attente 2");
    await sansLaCle("onglet", "la page rouverte, ni l'adresse du serveur", "injoignable", [cle, HOTE]);

    // 3. Supprimer.
    await poste.cliquer("chat", CHAT);
    // Lu une fois le chat revenu devant : derrière un onglet, il est inerte, et rien ne s'y verrait.
    voir("attente 5 : derrière l'onglet, c'était toujours l'écran de connexion", await la("chat", "Mode démo"));
    await ouvrirLesReglages();
    voir("attente 2 : les réglages retrouvent la clé", await montre(GARDEE));
    await sansLaCle("chat", "les réglages rouverts", GARDEE);
    await poste.cliquer("chat", "Supprimer la clé et les données lues");
    voir("attente 3 : une question est posée, et la clé est encore là", (await la("chat", "Confirmer la suppression")) && poste.clePresente());
    await poste.cliquer("chat", "Confirmer la suppression");
    voir("attente 3 : les réglages disent qu'il n'y a plus de clé", await montre(AUCUNE));
    voir("attente 3 : la clé n'est plus au trousseau de Windows", await attendre(() => !poste.clePresente(), 10));
    await fermer();
  } catch (erreur) {
    voir(taire(erreur.message), false);
    dire(taire(`à l'écran : ${(await enCeMoment().catch(() => "illisible")).slice(0, 1200)}`));
    journaux.push(poste.journal());
  }
  poste.tuer();
  const tout = journaux.join("\n");
  voir("attente 4 : la clé n'est pas dans le journal", /clé de « parc » changée/.test(propre(tout)) && !tout.includes(cle));
  console.log("--- journal de l'app, coque et source");
  console.log(taire(tout).split("\n").filter((ligne) => /coque : |panicked|ERROR/.test(ligne)).map((ligne) => ligne.trim()).join("\n"));
}
