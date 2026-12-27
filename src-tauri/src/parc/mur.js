// Le PARC : le mur, la liste d'un département, la fiche d'un produit. Trois niveaux, le même
// geste pour remonter (Échap). La page ne joint que ses propres fichiers ; elle peut seulement
// demander au moteur de relire les produits, s'il a où les lire.

import { Ecoute } from "./ecoute.js";
import { creerProches, merite } from "./oreille.js";
import { AUDIENCES, PHASES, creerCommandes, departementsDe } from "./commandes.js";
import { creerRelecture } from "./relecture.js";

const $ = (id) => document.getElementById(id);
const [mur, voile, panneau, champ, guide, scene, cible] = ["mur", "voile", "panneau", "commande", "guide", "scene", "cible"].map($);
const guideMicro = $("guide-micro");
const immobile = matchMedia("(prefers-reduced-motion: reduce)");
/** Un écran que l'on touche, sans souris. */
const tactile = matchMedia("(pointer: coarse)");
/** Un écran que l'on touche, souris ou non : pour la taille des cibles, et rien d'autre (`parc.css`). */
const touchable = matchMedia("(any-pointer: coarse)");
const PAR_PAGE = 12;
/** Couleurs prévues pour les départements (`parc.css`). Au-delà, elles se répètent : le nom reste écrit. */
const TONS = 8;

let produits = [];
let departements = [];
/** La page a tout l'écran : la coque l'a accordé (`alpaga-plein-ecran`). */
let plein = false;
let interpreter = (_texte, _options) => ({ action: "inconnu" });
let tuiles = [];
/** La dernière tuile atteinte : le seul arrêt de tabulation du mur, d'où les flèches repartent. */
let arret = null;
/** La liste ouverte, le produit ouvert, la page de la liste. */
let groupe = null;
let choisi = -1;
let page = 0;
/** D'où l'on est parti, dans le mur ou autour : là où le focus revient. */
let depart = null;

function el(balise, classe = "", texte) {
  const noeud = document.createElement(balise);
  if (classe) noeud.className = classe;
  if (texte !== undefined) noeud.textContent = texte;
  return noeud;
}
function bouton(classe, texte, faire, nom) {
  const noeud = el("button", classe, texte);
  noeud.type = "button";
  if (nom) {
    noeud.setAttribute("aria-label", nom);
    noeud.title = nom;
  }
  noeud.onclick = faire;
  return noeud;
}
const pluriel = (n) => `${n} produit${n > 1 ? "s" : ""}`;
const ton = (departement) => departements.indexOf(departement) % TONS;
const decrire = (p) => `${p.nom}, département ${p.departement}, ${PHASES[p.phase]}`;

const VOYELLE = "[aeiouyàâäéèêëîïôöùûüœæ]";
const CONSONNE = "(?![aeiouyàâäéèêëîïôöùûüœæ])\\p{L}";
/**
 * Où un mot long peut se couper, trois lettres au moins de chaque côté : avant une syllabe
 * (« écu|reuils », « champi|gnon »), ou entre deux consonnes qui ne vont pas ensemble
 * (« champignon|nière »). La forme se lit sur les trois lettres d'avant, la barre et les quatre
 * d'après. Pas d'assertion arrière : un Mac d'avant macOS 13.3 ne lirait pas le fichier.
 */
const SYLLABE = new RegExp(
  `^(?:\\p{L}{2}${VOYELLE}\\|(?:gn|${CONSONNE}[rlh]?)${VOYELLE}\\p{L}` +
    `|\\p{L}${VOYELLE}(?!g\\|n|[bcdfgkptv]\\|[rl])${CONSONNE}\\|(?!h)${CONSONNE}${VOYELLE}\\p{L})`,
  "iu",
);
function couper(mot) {
  const lettres = [...mot];
  const coupe = (i) => i > 2 && SYLLABE.test(`${lettres.slice(i - 3, i).join("")}|${lettres.slice(i, i + 4).join("")}`);
  return lettres.map((lettre, i) => (coupe(i) ? "\u00ad" : "") + lettre).join("");
}
/**
 * Un nom à écrire dans une tuile, avec ses traits d'union possibles. Le navigateur n'en trouve
 * pas dans les sigles ni les capitales. Ce qui n'a pas de syllabe, un code par exemple, en
 * reçoit de dix en dix. Le nom dit, lui, reste entier.
 */
const cesures = (nom) =>
  nom.replace(/\p{L}{9,}/gu, couper).replace(/[^\s\u00ad-]{15,}/gu, (bloc) => bloc.replace(/.{10}(?=.{3})/gu, "$&\u00ad"));

/**
 * La largeur du plus long morceau qui ne se coupe pas, en tailles de texte, avec la vraie police.
 * Mesuré à la plus petite taille du mur : une police y est souvent plus large, en proportion.
 */
function mesurer() {
  const regle = el("div", "mesure");
  const ajouter = (nom, classe) => {
    for (const bout of nom.match(/[^\s-]+[\s-]?|[\s-]/gu))
      bout.split("\u00ad").forEach((morceau, i, tous) => regle.append(el("span", classe, morceau.trim() + (i < tous.length - 1 ? "\u2010" : ""))));
  };
  produits.forEach((p) => ajouter(cesures(p.nom), "nom"));
  departements.forEach((d) => ajouter(cesures(d), "departement"));
  scene.append(regle);
  // Le trait d'union est celui du navigateur, plus large que le tiret dans certaines polices.
  const large = (classe) => Math.max(0, ...[...regle.getElementsByClassName(classe)].map((bout) => bout.getBoundingClientRect().width)) / PETIT;
  // Le département a son nombre de produits à côté de lui.
  const vu = Math.max(large("nom"), large("departement") + 0.4 + 0.65 * String(produits.length).length);
  regle.remove();
  return vu;
}

/** Un refus répété attend de s'annoncer de nouveau (`repondre`). */
let redire;
/** La phrase d'état : un lecteur d'écran l'annonce. */
function dire(texte, genre = "") {
  clearTimeout(redire);
  [$("etape").textContent, $("etat").textContent, $("phrase").dataset.genre] = ["", texte, genre];
  dite = texte;
  direDansLAide();
}
/**
 * L'aide ouverte rend inerte tout le reste, l'état compris : un lecteur d'écran n'en dirait rien.
 * Elle a donc le sien, qui reste vide tant qu'elle est fermée.
 */
function direDansLAide() {
  $("guide-etat").textContent = guide.open ? $("etat").textContent : "";
}
/**
 * Se lit à la même place, sans s'annoncer : une étape de l'écoute, sinon chaque bruit parlerait ; et
 * ce que le focus vient d'annoncer.
 */
function afficher(texte, genre = "") {
  dire("", genre);
  $("etape").textContent = texte;
}
/**
 * Répond à un ordre qui n'a rien donné. Un lecteur d'écran n'annonce que ce qui change (NVDA, #1241) :
 * la même réponse, deux fois de suite, quitte l'état un instant. Elle reste écrite à sa place.
 */
function repondre(texte, genre) {
  if ($("etat").textContent !== texte) return dire(texte, genre);
  afficher(texte, genre);
  redire = setTimeout(dire, 150, texte, genre);
}
/** Ce que `dire` a dit en dernier, sans ce qui a été entendu. */
let dite = "";
const repos = () => dire(tactile.matches ? "Touchez un produit ou un département  ·  balayez pour passer au suivant" : `Choisissez un produit ou un département, ou écrivez une commande  ·  Échap ${plein ? "quitte le plein écran" : "remonte d’un niveau"}`);

/** Pendant que la page retrouve sa place, rien ne bouge : c'est la même page qui continue. */
let sansBouger = false;

function animer(noeud, images, duree, delai = 0) {
  if (immobile.matches || sansBouger) return null;
  return noeud.animate(images, { duration: duree, delay: delai, easing: "cubic-bezier(.2,.8,.26,1)", fill: "backwards" });
}

// ------------------------------------------------------------------ le mur

function arreterSur(tuile) {
  if (arret) arret.tabIndex = -1;
  arret = tuile ?? null;
  if (arret) arret.tabIndex = 0;
}
// Au clavier, au doigt ou par un lecteur d'écran : c'est le focus qui dit où l'on en est.
mur.addEventListener("focusin", (e) => tuiles.includes(e.target) && arreterSur(e.target));

function batirLeMur() {
  mur.replaceChildren();
  $("departements").replaceChildren();
  tuiles = [];
  departements.forEach((departement) => {
    const siens = produits.map((_, i) => i).filter((i) => produits[i].departement === departement);
    // La couleur ne dit jamais seule le département : son nom ouvre son groupe de tuiles.
    const rang = el("div", "groupe");
    rang.setAttribute("role", "group");
    rang.setAttribute("aria-label", `${departement}, ${pluriel(siens.length)}`);
    const repere = el("div", "repere");
    repere.setAttribute("aria-hidden", "true");
    repere.append(el("span", "", cesures(departement)), el("b", "", siens.length));
    rang.dataset.ton = ton(departement);
    rang.append(repere);
    for (const i of siens) {
      const tuile = bouton("tuile", undefined, () => ouvrir(i), decrire(produits[i]));
      tuile.tabIndex = -1;
      tuile.append(el("span", "", cesures(produits[i].nom)));
      tuiles[i] = tuile;
      rang.append(tuile);
    }
    mur.append(rang);

    const filtre = bouton("etiquette", departement, () => ouvrirDepartement(departement), `${departement}, ${pluriel(siens.length)}`);
    filtre.dataset.ton = ton(departement);
    filtre.dataset.departement = departement;
    filtre.setAttribute("aria-pressed", "false");
    filtre.append(el("b", "", siens.length));
    $("departements").append(filtre);
  });
  arreterSur(tuiles[0]);
  morceau = mesurer();
  disposer();
}

/** Taille d'une tuile, en tailles de texte : deux lignes de treize lettres environ. */
const [LARGE, HAUTE] = [7.6, 2.75];
const [PETIT, GRAND] = [14, 48];
/** Le plus long morceau de nom, en tailles de texte (`mesurer`), et le bord de sa tuile en pixels. */
let morceau = 0;
const BORD = 9;
/** La taille du texte de la page, 1 pour 100 % : la coque la dit (`alpaga-taille-du-texte`). */
let zoom = 1;

/**
 * La place qu'aurait le mur à 100 % : la page y serait plus grande, l'en-tête et le pied
 * tiendraient chacun sur une ligne. Plutôt trop grande : le texte ne doit pas rétrécir.
 */
function placeSansZoom() {
  const [largeur, hauteur] = [innerWidth * zoom, innerHeight * zoom];
  // La mise en page étroite (`parc.css`).
  if (largeur <= 820) return [0.96 * largeur, Math.max(0.62 * hauteur, 280)];
  const corps = getComputedStyle(document.body);
  const lire = (nom) => Number.parseFloat(corps[nom]);
  const bandeau = $("demonstration").hidden ? 0 : 2.1 * lire("fontSize") + lire("rowGap");
  const tete = Math.max(...[...document.querySelectorAll(".marque,#accueil,#plein,#aide")].map((quoi) => quoi.offsetHeight));
  const pied = $("formulaire").offsetHeight + 1.85 * lire("fontSize");
  const autour = lire("paddingTop") + lire("paddingBottom") + 2 * lire("rowGap");
  return [0.96 * largeur, hauteur - bandeau - tete - pied - autour];
}

/**
 * Le texte du mur suit la fenêtre : le plus grand où tout tient, et jamais moins de 14 px.
 * Si tout ne tient pas à 14 px, le mur défile ; il ne rétrécit plus. Agrandi, il garde la taille
 * qu'il aurait à 100 % : il grandit donc d'autant, et défile. Les colonnes sont assez larges pour
 * que rien ne se coupe sans trait d'union.
 */
function disposer(encore = true) {
  const cases = produits.length + departements.length;
  const style = getComputedStyle(mur);
  const ecart = Number.parseFloat(style.columnGap);
  const dedans = mur.clientWidth;
  const [largeur, hauteur] = [dedans - 2 * Number.parseFloat(style.paddingLeft), mur.clientHeight - 2 * Number.parseFloat(style.paddingTop)];
  if (!cases || largeur <= 0) return;
  const colonnes = (taille, large = largeur) => Math.max(1, Math.floor((large + ecart) / (Math.max(LARGE * taille, morceau * taille + BORD) + ecart)));
  // En plein écran, ou sur un écran que l'on touche : 44 px de haut au moins (`parc.css`).
  const haute = (taille) => Math.max(HAUTE * taille, plein || touchable.matches ? 44 : 0);
  const [large, place] = zoom === 1 ? [largeur, hauteur] : placeSansZoom();
  const tient = (taille) => Math.ceil(cases / colonnes(taille, large)) * (haute(taille) + ecart) - ecart <= place;
  let taille = GRAND;
  while (taille > PETIT && !tient(taille)) taille -= 0.5;
  // Agrandi, une seule colonne, et un mot plus long qu'elle : là seulement, le texte cède.
  while (zoom !== 1 && taille > PETIT && morceau * taille + BORD > largeur) taille -= 0.5;
  mur.style.fontSize = `${taille}px`;
  mur.style.setProperty("--colonnes", Math.min(colonnes(taille), cases));
  // Sous Windows, une barre de défilement qui paraît prend sa place sur les tuiles.
  if (encore === true && mur.clientWidth !== dedans) return disposer(false);
  // Atteinte, une tuile grandit de 5 %, et de 5 px au plus par bord : la marge du mur est faite pour.
  const { offsetWidth, offsetHeight } = tuiles[0] ?? mur;
  mur.style.setProperty("--grossir", 1 + Math.min(0.05, 10 / Math.max(offsetWidth, offsetHeight)));
}
/** Taille de la scène quand le panneau a été décalé : à une autre taille, il reprend sa place. */
let tailleDuDecalage = "";
const tailleDeLaScene = () => `${scene.clientWidth} ${scene.clientHeight}`;
new ResizeObserver(() => {
  if (tailleDeLaScene() !== tailleDuDecalage) poserLeBas(null);
  disposer();
}).observe(scene);
touchable.addEventListener("change", () => disposer());

/** Dernier pas vers le haut ou le bas : la tuile atteinte, et la colonne que l'on suit. */
let colonneSuivie = { tuile: null, x: 0 };

/** De tuile en tuile, avec les flèches : à côté, ou la plus proche au-dessus ou au-dessous. */
function voisine(tuile, touche) {
  const liste = tuiles;
  const ici = liste.indexOf(tuile);
  if (touche === "ArrowRight") return liste[(ici + 1) % liste.length];
  if (touche === "ArrowLeft") return liste[(ici - 1 + liste.length) % liste.length];
  const sens = touche === "ArrowDown" ? 1 : -1;
  const a = tuile.getBoundingClientRect();
  const x = colonneSuivie.tuile === tuile ? colonneSuivie.x : a.left + a.width / 2;
  let choix = null;
  let moindre = Infinity;
  for (const autre of liste) {
    const b = autre.getBoundingClientRect();
    const dy = (b.top - a.top) * sens;
    if (dy < a.height / 2) continue;
    const ecart = dy * 4 + Math.abs(b.left + b.width / 2 - x);
    if (ecart < moindre) [moindre, choix] = [ecart, autre];
  }
  colonneSuivie = { tuile: choix ?? tuile, x };
  return colonneSuivie.tuile;
}

// -------------------------------------------------------------- le panneau

const ids = () => groupe?.ids ?? produits.map((_, i) => i);

function pagination(place, total, nom) {
  if (total < 2) return;
  const rang = el("div", "pages");
  const vers = (texte, sens) => {
    const noeud = bouton("", texte, () => bouger(sens));
    noeud.dataset.sens = sens;
    return noeud;
  };
  rang.append(vers("‹  Précédent", -1), el("span", "", `${nom} ${place + 1} sur ${total}`), vers("Suivant  ›", 1));
  panneau.append(rang);
}

// Le panneau se refait à chaque pas : ce qui rend le pareil d'un de ses boutons, s'il y est encore.
const optionDe = (i) => panneau.querySelector(`[data-produit="${i}"]`);
const versOu = (sens) => panneau.querySelector(`[data-sens="${sens}"]`);

function remplirLePanneau() {
  panneau.replaceChildren();
  panneau.classList.toggle("fiche", choisi >= 0);
  const fermer = bouton("carre fermer", "×", remonter, "Remonter d’un niveau (Échap)");
  const entete = el("div", "rang");
  const titre = el("h2", "");
  titre.id = "panneau-titre";
  panneau.setAttribute("aria-labelledby", titre.id);
  panneau.removeAttribute("aria-describedby");
  if (choisi >= 0) {
    const p = produits[choisi];
    panneau.dataset.ton = ton(p.departement);
    titre.textContent = p.nom;
    // Des paragraphes : côte à côte dans des `span`, NVDA lit « ForêtFiche produit ».
    entete.append(el("p", "etiquette", p.departement), el("p", "discret", "Fiche produit"), fermer);
    const faits = el("dl", "faits");
    faits.id = "panneau-faits";
    for (const [nom, valeur] of [
      ["Département", p.departement],
      ["Cycle de vie", PHASES[p.phase]],
      ["Utilisateurs par an", AUDIENCES[p.audience]],
    ]) {
      const fait = el("div");
      fait.append(el("dt", "", nom), el("dd", "", valeur));
      faits.append(fait);
    }
    // La fiche se lit en entier quand elle reçoit le focus : son nom, puis ses faits.
    panneau.setAttribute("aria-describedby", faits.id);
    panneau.append(entete, titre, faits);
    pagination(ids().indexOf(choisi), ids().length, "Produit");
    return;
  }
  delete panneau.dataset.ton;
  titre.textContent = groupe.titre;
  entete.append(titre, el("span", "discret", pluriel(groupe.ids.length)), fermer);
  const visibles = groupe.ids.slice(page * PAR_PAGE, (page + 1) * PAR_PAGE);
  const liste = el("ol", `resultats${visibles.length <= 2 ? " paire" : ""}`);
  visibles.forEach((i, n) => {
    const p = produits[i];
    const option = bouton("option", undefined, () => ouvrir(i), `${n + 1}. ${decrire(p)}`);
    option.dataset.ton = ton(p.departement);
    option.dataset.produit = i;
    const etiquette = el("span", "etiquette numero", p.departement);
    etiquette.dataset.numero = n + 1;
    option.append(etiquette, el("strong", "", cesures(p.nom)), el("small", "", PHASES[p.phase]));
    const ligne = el("li");
    ligne.append(option);
    liste.append(ligne);
  });
  panneau.append(entete, liste);
  pagination(page, Math.ceil(groupe.ids.length / PAR_PAGE), "Page");
}

/**
 * Montre le niveau courant. `source` : la tuile d'où part, ou revient, l'agrandissement.
 * `viser` : ce qui prend le focus dans le panneau refait, au lieu du panneau lui-même.
 * `hauteur` : son défilement à garder ; sinon, il repart du haut.
 * Rend vrai si le focus vient d'entrer sur le panneau lui-même : un lecteur d'écran en dit alors le
 * nom et les faits. S'il y était déjà, il ne dit rien.
 */
function montrer(source = -1, { viser, hauteur } = {}) {
  const ouvert = choisi >= 0 || groupe !== null;
  const etaitOuvert = !voile.hidden && !voile.inert;
  const dansLeChamp = document.activeElement === champ;
  const etaitFiche = panneau.classList.contains("fiche");
  // Une fiche en remplace une autre, ou une page de liste : le panneau est déjà là.
  const enPlace = ouvert && etaitOuvert && etaitFiche === choisi >= 0;
  let entre = false;
  for (const noeud of [voile, panneau, cible]) noeud.getAnimations().forEach((a) => a.cancel());
  laisserLesAppuis();
  cible.hidden = true;
  const gardes = new Set(choisi >= 0 ? [choisi] : ids());
  tuiles.forEach((tuile, i) => {
    tuile.classList.toggle("choisie", i === choisi);
    tuile.classList.toggle("estompee", !gardes.has(i));
  });
  for (const filtre of $("departements").children)
    filtre.setAttribute("aria-pressed", String(groupe?.departement === filtre.dataset.departement));
  // Sur un écran que l'on touche, revenir au champ rouvrirait le clavier par-dessus le mur.
  const ici = document.activeElement;
  if (ouvert && ici !== document.body && !panneau.contains(ici) && !(dansLeChamp && tactile.matches)) depart = ici;
  // « Précédent » et « Suivant » se pressent plusieurs fois : le focus y reste.
  const { sens } = ici.dataset;
  if (enPlace && sens) viser ??= () => versOu(sens);
  mur.inert = ouvert;
  voile.inert = !ouvert;
  if (ouvert) {
    voile.hidden = false;
    const bas = enPlace ? panneau.getBoundingClientRect().bottom : null;
    remplirLePanneau();
    panneau.scrollTop = hauteur ?? 0;
    poserLeBas(bas);
    // Une commande écrite laisse le focus au champ, pour la suivante : l'état la dit.
    if (!dansLeChamp && !guide.open) {
      const vise = viser?.();
      entre = !vise && document.activeElement !== panneau;
      (vise ?? panneau).focus({ preventScroll: true });
      if (hauteur === undefined) vise?.scrollIntoView({ block: "nearest" });
    }
  } else {
    if (etaitOuvert && !dansLeChamp && !guide.open) (depart?.isConnected ? depart : (tuiles[source] ?? arret))?.focus();
    depart = null;
    if (!etaitOuvert) {
      voile.hidden = true;
      return entre;
    }
  }
  if (enPlace) animer(panneau, [{ opacity: 0.4 }, { opacity: 1 }], 200);
  else agrandir(tuiles[source], !ouvert);
  return entre;
}

/**
 * Garde le bas du panneau, donc ses boutons « Précédent » et « Suivant », là où il était : le
 * contenu change de hauteur, et le doigt appuie plusieurs fois au même endroit.
 */
function poserLeBas(bas) {
  panneau.style.translate = "";
  if (bas === null) return;
  const [p, v] = [panneau, voile].map((noeud) => noeud.getBoundingClientRect());
  tailleDuDecalage = tailleDeLaScene();
  panneau.style.translate = `0 ${Math.max(bas - p.bottom, v.top - p.top)}px`;
}

/**
 * Entre le mur, une liste et une fiche, tout change de place : un second appui trop rapide
 * tomberait sur autre chose. Il ne touche rien, avec ou sans animation.
 */
let attente;
function retenirLesAppuis(duree) {
  scene.classList.add("bouge");
  attente = setTimeout(laisserLesAppuis, duree);
}
function laisserLesAppuis() {
  clearTimeout(attente);
  scene.classList.remove("bouge");
}

function agrandir(tuile, fermeture) {
  let origine = "scale(.94)";
  if (tuile && !immobile.matches) {
    const [p, r, s] = [panneau, tuile, scene].map((noeud) => noeud.getBoundingClientRect());
    const [dx, dy] = [r.left + r.width / 2 - p.left - p.width / 2, r.top + r.height / 2 - p.top - p.height / 2];
    origine = `translate(${dx}px,${dy}px) scale(${Math.min(r.width / p.width, r.height / p.height)})`;
    Object.assign(cible.style, {
      left: `${r.left - s.left - 3}px`,
      top: `${r.top - s.top - 3}px`,
      width: `${r.width + 6}px`,
      height: `${r.height + 6}px`,
    });
    cible.hidden = false;
    const images = [{ opacity: 0, transform: "scale(1.6)" }, { opacity: 1, transform: "none", offset: 0.45 }, { opacity: 0 }];
    animer(cible, images, 420, fermeture ? 140 : 0).onfinish = () => (cible.hidden = true);
  }
  const route = [
    { opacity: 0, transform: origine },
    { opacity: 1, transform: "none" },
  ];
  retenirLesAppuis(tuile && !fermeture ? 500 : 300);
  if (fermeture) {
    const fin = animer(panneau, route.reverse(), 240);
    animer(voile, [{ opacity: 1 }, { opacity: 0 }], 240);
    if (fin) fin.onfinish = () => (voile.hidden = voile.inert);
    else voile.hidden = true;
  } else {
    animer(panneau, route, tuile ? 380 : 200, tuile ? 120 : 0);
    animer(voile, [{ opacity: 0 }, { opacity: 1 }], 200, tuile ? 120 : 0);
  }
}

// --------------------------------------------------------------- les gestes

function ouvrir(i) {
  if (!produits[i]) return;
  choisi = i;
  if (groupe) page = Math.floor(groupe.ids.indexOf(i) / PAR_PAGE);
  // Annoncée une fois : par le focus, s'il vient d'y entrer ; sinon par l'état.
  const annoncer = montrer(i) ? afficher : dire;
  annoncer(`Fiche ouverte\u00a0: ${decrire(produits[i])}, utilisateurs par an\u00a0: ${AUDIENCES[produits[i].audience]}`);
}
function ouvrirGroupe(suite) {
  choisi = -1;
  groupe = suite;
  page = 0;
  montrer();
  dire(`${suite.titre}\u00a0: ${pluriel(suite.ids.length)}. Choisissez une tuile, ou écrivez son numéro.`);
}
function ouvrirDepartement(departement) {
  const siens = produits.map((_, i) => i).filter((i) => produits[i].departement === departement);
  ouvrirGroupe({ ids: siens, titre: departement, departement });
}
function allerAuMur() {
  const source = choisi;
  choisi = -1;
  groupe = null;
  page = 0;
  montrer(source);
  repos();
}
function remonter() {
  if (choisi >= 0 && groupe && groupe.ids.length > 1) {
    const quitte = choisi;
    choisi = -1;
    montrer(-1, { viser: () => optionDe(quitte) });
    dire(`${groupe.titre}\u00a0: ${pluriel(groupe.ids.length)}.`);
  } else allerAuMur();
}
function bouger(sens) {
  if (choisi >= 0) {
    const liste = ids();
    ouvrir(liste[(liste.indexOf(choisi) + sens + liste.length) % liste.length]);
  } else if (groupe) {
    const total = Math.ceil(groupe.ids.length / PAR_PAGE);
    if (total < 2) return;
    page = (page + sens + total) % total;
    montrer();
    dire(`${groupe.titre}\u00a0: page ${page + 1} sur ${total}`);
  } else if (departements.length) ouvrirDepartement(sens > 0 ? departements[0] : departements.at(-1));
}

const INCONNUE = "Aucun résultat. Essayez un nom de produit, un département, ou «\u00a0retour au mur\u00a0».";
/** Le même refus, dicté : sans un mot de ce qui a été entendu. Ce n'était peut-être pas pour la page. */
const PAS_COMPRIS = "Je n’ai pas compris l’ordre.";

/** Fait ce que dit un texte, écrit ou dicté. Rend vrai si l'ordre a eu un effet. */
function lancer(texte, options) {
  const suite = interpreter(texte, options);
  switch (suite.action) {
    case "mur":
      champ.value = "";
      allerAuMur();
      return true;
    case "retour":
      remonter();
      return true;
    case "bouger":
      bouger(suite.sens);
      return true;
    case "silence":
      // Sans micro ici, c'est une commande comme une autre, inconnue.
      if (!ecoute) return echouer(INCONNUE);
      if (ecoute.etat === "ferme") repondre("Le micro est déjà coupé.");
      else ecoute.basculer();
      return true;
    case "choisir": {
      const i = groupe && choisi < 0 && suite.n >= 1 && suite.n <= PAR_PAGE ? groupe.ids[page * PAR_PAGE + suite.n - 1] : undefined;
      if (i === undefined) return echouer("Choisissez un numéro affiché, ou un nom de produit.");
      ouvrir(i);
      return true;
    }
    case "groupe":
      if (!suite.ids.length) return echouer(`${suite.titre}\u00a0: aucun produit.`);
      if (suite.ids.length === 1 && !suite.confirmer) {
        groupe = null;
        ouvrir(suite.ids[0]);
      } else ouvrirGroupe(suite);
      return true;
    case "vide":
      return echouer("Précisez le nom du produit après la commande.");
    default:
      return echouer(options?.dicte ? PAS_COMPRIS : INCONNUE);
  }
}

function echouer(texte) {
  repondre(texte, "erreur");
  return false;
}

// ----------------------------------------------------------------- la voix

let ecoute = null;
/** Le dernier ordre dicté qui a eu un effet : ce qu'il demandait, l'écran et la phrase qu'il a laissés. */
let obei = null;
const ecran = () => [choisi, groupe, page];
let proches = (_texte) => [];
/** Le rang de chaque produit dans la liste du moteur, qui n'est pas rangée par département. */
let rangs = [];

/** Le bouton du micro, s'il y a de quoi écouter. Son signe reste visible à tous les niveaux. */
function preparerLaVoix() {
  const micro = $("micro");
  const continuer = $("continuer");
  // Les mêmes dans l'aide, pour le clavier. S'ils s'en vont avec le focus, il va au bouton d'avant :
  // celui d'après est un exemple, qu'un second appui lancerait.
  const [couperIci, continuerIci] = guideMicro.children;
  micro.hidden = $("aide-voix").hidden = $("salle").hidden = $("guide-etat").hidden = false;
  ecoute = new Ecoute({
    dire,
    afficher,
    // Le bouton ne prend pas le focus en venant ; s'il l'a quand il s'en va, le micro le reçoit.
    prevenir(oui) {
      const laDessus = document.activeElement === continuer;
      continuer.hidden = !oui;
      if (laDessus && !oui) micro.focus({ preventScroll: true });
      if (!oui && document.activeElement === continuerIci) couperIci.focus();
      continuerIci.hidden = !oui;
    },
    montrer(etat, niveau, attente) {
      const change = micro.dataset.etat !== etat;
      micro.dataset.etat = etat;
      micro.toggleAttribute("data-attente", attente);
      micro.querySelector("span").textContent = { ferme: "Parler", ouverture: "Ouverture…", ouvert: "Micro ouvert, couper" }[etat];
      micro.style.setProperty("--niveau", niveau);
      if (etat !== "ouvert" && guideMicro.contains(document.activeElement)) guide.querySelector(".fermer").focus();
      guideMicro.hidden = etat !== "ouvert";
      if (change) degager();
    },
    comprendre(texte, { seconde, redite }) {
      const suite = interpreter(texte, { dicte: true });
      // Un nom rare, mal écrit : le moteur relit la phrase avec les noms qui lui ressemblent.
      const incertain = suite.action === "inconnu" || suite.confirmer;
      const relus = incertain && !seconde && merite(texte) ? proches(texte).map(rangDuMoteur).filter((rang) => rang >= 0) : [];
      if (relus.length) return relus;
      // Une conversation autour du micro ne doit pas effacer ce qui est affiché.
      if (suite.action === "inconnu" && !merite(texte)) return null;
      const demande = JSON.stringify([suite.action, suite.sens, suite.n, suite.ids]);
      // Le même ordre, répété en attendant : l'écran le montre déjà, il ne se rouvre pas. Deux
      // « suivant » dits de suite restent deux ordres, sauf si la page a dit qu'elle vérifiait.
      const repete = redite && obei?.demande === demande && obei.ecran.every((quoi, i) => quoi === ecran()[i]);
      if (repete && (obei.seconde || !["bouger", "retour"].includes(suite.action))) {
        if ($("phrase").dataset.genre === "attente") dire(obei.phrase);
        return true;
      }
      const reussi = lancer(texte, { dicte: true });
      // Toute la salle le lit : seul un ordre compris en entier s'écrit. Un nom à confirmer, ou
      // rien de compris : jamais les mots entendus.
      // Là où l'ordre a écrit sa réponse, annoncée ou non.
      if (reussi && !suite.confirmer) {
        ($("etat").textContent ? $("etat") : $("etape")).prepend(`Entendu «\u00a0${texte}\u00a0». `);
        direDansLAide();
      }
      if (reussi) obei = { demande, seconde, ecran: ecran(), phrase: $("phrase").textContent };
      return reussi;
    },
    libre() {
      const [detail, coupee] = [retenus, ecoute?.etat === "ferme"];
      retenus = null;
      if (detail) recevoirLesProduits(detail, coupee);
      // Une conversation, lue sans rien donner : plus rien n'attend, la page ne le dit plus.
      if (!coupee && $("phrase").dataset.genre === "attente") ecoute.etape("À l’écoute.");
    },
  });
  micro.onclick = () => ecoute.basculer();
  continuer.onclick = () => ecoute.continuer();
  couperIci.onclick = micro.onclick;
  continuerIci.onclick = continuer.onclick;
  // L'aide est modale : tout ce qui est derrière elle est inerte, et ces deux boutons se voient.
  // Un appui sur l'un d'eux arrive à l'aide, qui le leur passe.
  guide.addEventListener("click", (e) => {
    if (e.target !== guide || ecoute.etat !== "ouvert" || sous(guide, e)) return;
    [micro, continuer].find((bouton) => !bouton.hidden && sous(bouton, e))?.click();
  });
  new ResizeObserver(degager).observe(document.querySelector("footer"));
  addEventListener("resize", degager);
  // Sur un écran étroit, la page défile, même derrière l'aide.
  addEventListener("scroll", degager, { passive: true });
}
const sous = (noeud, { clientX, clientY }) => {
  const { left, right, top, bottom } = noeud.getBoundingClientRect();
  return clientX >= left && clientX <= right && clientY >= top && clientY <= bottom;
};
/** Micro ouvert, l'aide et son voile laissent voir le pied de la page (`parc.css`). */
function degager() {
  const haut = document.querySelector("footer").getBoundingClientRect().top;
  const pied = guide.open && ecoute?.etat === "ouvert" ? Math.max(0, innerHeight - haut) : 0;
  guide.style.setProperty("--pied", `${pied}px`);
}

// ---------------------------------------------------------- le plein écran

/** Demande tout l'écran à la coque, ou le rend. C'est elle qui décide, et qui le dit ensuite. */
function demanderLePleinEcran(oui) {
  try {
    window.ipc.postMessage(JSON.stringify({ genre: "coque", rang: 0, contenu: oui ? "plein-ecran" : "fin-plein-ecran" }));
  } catch {
    dire("Le plein écran n’est pas disponible ici.", "erreur");
  }
}
function poserLePleinEcran(oui) {
  plein = oui;
  document.documentElement.toggleAttribute("data-plein", plein);
  $("plein").querySelector("span").textContent = plein ? "Quitter le plein écran" : "Plein écran";
}
window.addEventListener("alpaga-plein-ecran", (e) => {
  if ((e.detail === true) === plein) return;
  poserLePleinEcran(!plein);
  disposer();
  if (choisi < 0 && !groupe) repos();
});
/**
 * Pour les tailles de texte (`parc.css`) : le centième de la largeur et de la hauteur que la page
 * aurait à 100 %, et `--large`, celui de sa largeur du moment. Ce dernier devrait valoir `1vw`, mais
 * WebKit ne réduit pas `1vw` dans une taille de texte quand la page est agrandie : le signe du
 * micro sortirait de l'écran.
 */
function suivreLaLargeur() {
  const { style } = document.documentElement;
  const mesures = { "--centieme": innerWidth * zoom, "--haut": innerHeight * zoom, "--large": innerWidth };
  for (const [nom, mesure] of Object.entries(mesures)) {
    if (zoom === 1) style.removeProperty(nom);
    else style.setProperty(nom, `${mesure / 100}px`);
  }
  disposer();
}
// La page change de largeur avant ou après ce message : elle se remesure les deux fois.
window.addEventListener("alpaga-taille-du-texte", ({ detail }) => {
  if (!(Number.isFinite(detail) && detail > 0)) return;
  zoom = Math.abs(detail - 1) < 0.001 ? 1 : detail;
  suivreLaLargeur();
});
addEventListener("resize", () => zoom !== 1 && suivreLaLargeur());
$("plein").onclick = () => demanderLePleinEcran(!plein);
// Un écran touché de tous côtés : ni menu, ni agrandissement de la page par pincement.
for (const geste of ["gesturestart", "gesturechange", "contextmenu"])
  window.addEventListener(geste, (e) => e.target !== champ && e.preventDefault());

// ------------------------------------------------------------ les commandes

$("accueil").onclick = allerAuMur;
$("aide").onclick = () => {
  // Ce qui s'est dit la fois d'avant ne se redit pas.
  $("guide-etat").textContent = "";
  guide.showModal();
  degager();
};
guide.querySelector(".fermer").onclick = () => guide.close();
// Ni `submit`, ni bouton d'envoi : sous Windows, la page n'a pas le droit d'envoyer un formulaire
// (`sandbox`, `coque/reseau.rs`), et le moteur ne prévient même pas la page.
function valider() {
  lancer(champ.value);
  champ.focus();
  champ.select();
}
$("valider").onclick = valider;
voile.onclick = (e) => {
  if (e.target === voile) remonter();
};

/** Le chiffre de cette touche, de 1 à 9. Sur un clavier français, la rangée du haut le donne sans Maj. */
const chiffre = (e) => (/^[1-9]$/.test(e.key) ? e.key : e.shiftKey ? undefined : e.code.match(/^Digit([1-9])$/)?.[1]);

window.addEventListener("keydown", (e) => {
  // 229 : WebKit dit ainsi la touche qui finit une composition.
  if (guide.open || e.metaKey || e.altKey || e.ctrlKey || e.isComposing || e.keyCode === 229) return;
  if (e.key === "Escape") {
    e.preventDefault();
    if (choisi >= 0 || groupe) remonter();
    else if (document.activeElement === champ) arret?.focus();
    else if (plein) demanderLePleinEcran(false);
    return;
  }
  if (e.target === champ) {
    if (e.key !== "Enter") return;
    e.preventDefault();
    if (!e.repeat) valider();
    return;
  }
  if (e.key.startsWith("Arrow") && e.target.classList?.contains("tuile")) {
    e.preventDefault();
    voisine(e.target, e.key).focus();
  } else if (e.key === "ArrowRight" || e.key === "ArrowLeft") {
    e.preventDefault();
    bouger(e.key === "ArrowRight" ? 1 : -1);
  } else if (groupe && choisi < 0 && panneau.contains(e.target)) {
    // Une touche seule n'agit que là où elle a un sens (RGAA 12.10) : la liste a le focus.
    const n = chiffre(e);
    if (n) lancer(n);
  }
});

// Balayage au doigt, au stylet ou à la souris. Un balayage n'est pas un toucher : le clic qui
// le suit est retenu.
let geste = null;
let retenu = 0;
// Un doigt qui se repose commence un autre geste : son clic compte.
window.addEventListener("pointerdown", () => (retenu = 0), true);
scene.addEventListener("pointerdown", (e) => {
  if (e.isPrimary) geste = { x: e.clientX, y: e.clientY, id: e.pointerId };
});
window.addEventListener("pointercancel", () => (geste = null));
// Un doigt qui glisse de côté ne fait rien défiler, mais Chromium garde son élan : l'appui suivant ne
// servirait qu'à l'arrêter, et son clic se perdrait. De haut en bas, le défilement reste au moteur.
scene.addEventListener(
  "touchmove",
  (e) => {
    if (!geste || !e.cancelable || e.touches.length > 1) return;
    const [{ clientX, clientY }] = e.touches;
    if (Math.abs(clientX - geste.x) > Math.abs(clientY - geste.y)) e.preventDefault();
  },
  { passive: false },
);
window.addEventListener("pointerup", (e) => {
  if (geste?.id !== e.pointerId) return;
  const [dx, dy] = [e.clientX - geste.x, e.clientY - geste.y];
  geste = null;
  if (Math.abs(dx) > 60 && Math.abs(dx) > 1.65 * Math.abs(dy)) {
    retenu = performance.now() + 350;
    bouger(dx < 0 ? 1 : -1);
  }
});
scene.addEventListener(
  "click",
  (e) => {
    if (!e.detail || performance.now() >= retenu) return;
    e.stopPropagation();
    e.preventDefault();
  },
  true,
);

// Balayage à deux doigts du pavé tactile : des coups de molette horizontaux. Un seul pas par
// geste : l'élan qui suit ne compte pas, tant que la molette ne s'est pas tue. Le silence se juge à
// l'heure des coups : ceux qui attendent une page occupée ne sont pas un nouveau geste.
let elan = 0;
let fait = false;
let dernierCoup = 0;
scene.addEventListener(
  "wheel",
  (e) => {
    // ctrlKey : un pincement du pavé tactile, qui agrandirait la page.
    if (e.ctrlKey) return e.preventDefault();
    if (Math.abs(e.deltaX) <= Math.abs(e.deltaY)) return;
    e.preventDefault();
    if (e.timeStamp - dernierCoup > 160) [elan, fait] = [0, false];
    dernierCoup = e.timeStamp;
    elan += e.deltaX;
    if (fait || Math.abs(elan) < 60) return;
    fait = true;
    bouger(elan > 0 ? 1 : -1);
  },
  { passive: false },
);

// ------------------------------------------------ garder sa place

/** Un produit, de quoi le retrouver dans une liste refaite : son rang, son nom, son département, et s'il est seul à porter ce nom. */
function signaler(i) {
  const p = produits[i];
  return p ? [i, p.nom, p.departement, produits.filter((q) => q.nom === p.nom).length === 1] : null;
}
/** Le même nom dans le même département ; à défaut, le seul à porter ce nom, qui a changé de département. */
function reconnaitre(signe) {
  if (!signe) return -1;
  const [rang, nom, departement, seul] = signe;
  const exact = (p) => p?.nom === nom && p.departement === departement;
  if (exact(produits[rang])) return rang;
  const siens = produits.filter((p) => p.nom === nom);
  return produits.findIndex(seul && siens.length === 1 ? (p) => p === siens[0] : exact);
}
/** La liste ouverte, de quoi la refaire ; puis elle, avec les produits du moment. */
const signalerLaListe = () => groupe && { titre: groupe.titre, departement: groupe.departement, produits: groupe.ids.map(signaler) };
function refaireLaListe(liste) {
  if (!liste) return null;
  const { produits: siens, ...reste } = liste;
  const ids = reste.departement ? produits.map((_, i) => i).filter((i) => produits[i].departement === reste.departement) : siens.map(reconnaitre).filter((i) => i >= 0);
  return ids.length && (choisi < 0 || ids.includes(choisi)) ? { ...reste, ids } : null;
}

/** De quoi retrouver un élément dans la page refaite. */
function reperer(noeud) {
  if (!noeud || noeud === document.body) return null;
  // « Continuer l'écoute » ne survit pas à la page : le micro tient sa place.
  if (noeud.id) return { id: noeud.id === "continuer" ? "micro" : noeud.id };
  if (tuiles.includes(noeud)) return { tuile: signaler(tuiles.indexOf(noeud)) };
  if (noeud.dataset.departement) return { departement: noeud.dataset.departement };
  // Dans le panneau : le produit d'une liste, « Précédent » ou « Suivant », le bouton qui remonte.
  if (noeud.dataset.produit) return { option: signaler(Number(noeud.dataset.produit)) };
  if (noeud.dataset.sens) return { sens: noeud.dataset.sens };
  if (panneau.contains(noeud) && noeud.classList.contains("fermer")) return { fermer: true };
  // La page refaite n'écoute plus : ces boutons n'y sont plus, le premier de l'aide tient leur place.
  if (guideMicro.contains(noeud)) return { rang: 0 };
  const rang = [...guide.querySelectorAll("button")].indexOf(noeud);
  return rang >= 0 ? { rang } : null;
}
function retrouver(repere) {
  if (!repere) return null;
  if (repere.id) return $(repere.id);
  if (repere.tuile) return tuiles[reconnaitre(repere.tuile)] ?? null;
  if (repere.departement) return [...$("departements").children].find((filtre) => filtre.dataset.departement === repere.departement) ?? null;
  if (repere.option) return optionDe(reconnaitre(repere.option));
  if (repere.sens) return versOu(repere.sens);
  if (repere.fermer) return panneau.querySelector(".fermer");
  return guide.querySelectorAll("button")[repere.rang] ?? null;
}

// --------------------------------------------------- la page qui se recharge

// Sous Windows, couper le micro recharge la page : c'est ce qui garantit qu'il est fermé. Elle
// retrouve alors ce qu'elle montrait, sans que rien ne bouge. `sessionStorage` ne vaut que pour
// cette vue et disparaît avec elle. Rien de ce qui a été entendu n'y entre.
const PLACE = "parc-place";
/** Pourquoi la coque a coupé le micro, si elle l'a dit avant que la page ne soit prête. */
let coupure = null;
window.addEventListener("alpaga-voix", ({ detail }) => {
  if (!ecoute && detail.etat === "coupe") coupure = detail.raison;
});

window.addEventListener("pagehide", () => {
  if (!document.documentElement.dataset.pret) return;
  const place = {
    fiche: signaler(choisi),
    groupe: signalerLaListe(),
    page,
    plein,
    commande: [champ.value, champ.selectionStart, champ.selectionEnd],
    focus: reperer(document.activeElement),
    depart: reperer(depart),
    arret: reperer(arret),
    defile: [mur.scrollTop, panneau.scrollTop, document.documentElement.scrollTop],
    decale: panneau.style.translate,
    aide: guide.open,
    // Elle écoutait encore : la coque dira pourquoi elle a coupé. Sinon, la page a fermé
    // d'elle-même, et sa phrase reste.
    ecoutait: !!ecoute && (ecoute.etat !== "ferme" || ecoute.reprise === true),
    // Dictée, la commande laisse « Entendu… » devant sa phrase : seule la phrase est gardée.
    adieu: ecoute?.adieu?.[0] === dite ? ecoute.adieu : null,
  };
  try {
    sessionStorage.setItem(PLACE, JSON.stringify(place));
  } catch {
    // Sans mémoire, la page reviendra au mur.
  }
});

/** Ce que la page montrait avant de se recharger ; `null` à la première ouverture. */
function relireLaPlace() {
  try {
    const place = JSON.parse(sessionStorage.getItem(PLACE));
    return place && typeof place === "object" ? place : null;
  } catch {
    return null;
  }
}
/** Elle ne sert qu'une fois. */
function oublierLaPlace() {
  try {
    sessionStorage.removeItem(PLACE);
  } catch {
    // Rien n'y était.
  }
}

/** Remet la page où elle était. Un produit ou une liste qui n'existent plus : le mur. */
function reprendre(place) {
  sansBouger = true;
  document.documentElement.toggleAttribute("data-sans-bouger", true);
  try {
    const [texte, debut, fin] = place.commande;
    champ.value = texte;
    choisi = reconnaitre(place.fiche);
    groupe = refaireLaListe(place.groupe);
    page = groupe ? Math.max(0, Math.min(place.page, Math.ceil(groupe.ids.length / PAR_PAGE) - 1)) : 0;
    // Tab ramène à la même tuile.
    arreterSur(retrouver(place.arret) ?? tuiles[0]);
    if (choisi >= 0 || groupe) montrer();
    // Une page plus courte garde ses boutons où était la main (`poserLeBas`).
    tailleDuDecalage = tailleDeLaScene();
    panneau.style.translate = place.decale ?? "";
    depart = retrouver(place.depart);
    if (place.aide) {
      // Refermée, l'aide rend le focus à qui l'avait quand elle s'est ouverte.
      $("aide").focus({ preventScroll: true });
      guide.showModal();
    }
    retrouver(place.focus)?.focus({ preventScroll: true });
    if (document.activeElement === champ) champ.setSelectionRange(debut, fin);
    [mur.scrollTop, panneau.scrollTop, document.documentElement.scrollTop] = place.defile;
  } catch {
    // Une place illisible : on n'en garde rien.
    [choisi, groupe, page, depart] = [-1, null, 0, null];
    montrer();
  }
  sansBouger = false;
  // Les styles sont posés avant de rendre leurs transitions aux boutons.
  void mur.offsetWidth;
  document.documentElement.removeAttribute("data-sans-bouger");
}

// ------------------------------------------------------------- l'ouverture

function exemples() {
  const premier = produits[0].nom;
  const autre = produits[Math.floor(produits.length / 2)].nom;
  const phrases = [`Zoome sur ${premier}`, autre, departements.at(-1), "En cadrage", "Plus d’un million d’utilisateurs", "Fiche suivante", "Dézoome", "Retour au mur"];
  $("exemples").replaceChildren(
    ...phrases.map((phrase) =>
      bouton("", phrase, () => {
        guide.close();
        lancer(phrase);
      }),
    ),
  );
}

const jour = new Intl.DateTimeFormat("fr-FR", { dateStyle: "long", timeStyle: "short" });

/** D'où viennent les produits, et de quand ; s'ils sont inventés, ou non relus, la page dit pourquoi. */
function direLaSource({ source, date, demonstration, lecture }) {
  const laissees = lecture?.ignorees;
  $("source").textContent = [
    source,
    date,
    lecture?.quand && `lu le ${jour.format(lecture.quand)}`,
    laissees && `${laissees} ligne${laissees > 1 ? "s" : ""} non reprise${laissees > 1 ? "s" : ""}`,
  ]
    .filter(Boolean)
    .join(" · ");
  $("demonstration").hidden = !demonstration;
  $("raison").textContent = demonstration ? `\u00a0: ${demonstration}.` : "";
  direLEchec(lecture?.erreur);
}
function direLEchec(raison) {
  $("echec").hidden = !raison;
  $("echec").querySelector("span").textContent = raison ? `\u00a0: ${raison}.` : "";
}

/** Pose ces produits dans la page. */
function installer(donnees) {
  departements = departementsDe(donnees.produits);
  // Par département, dans l'ordre du fichier.
  produits = departements.flatMap((d) => donnees.produits.filter((p) => p.departement === d));
  interpreter = creerCommandes(produits);
  document.title = donnees.titre;
  $("titre").textContent = donnees.titre;
  $("entete").textContent = donnees.entete;
  rangs = produits.map((p) => donnees.produits.indexOf(p));
  proches = creerProches(produits);
  const [nombre, mot] = pluriel(produits.length).split(" ");
  $("total").textContent = nombre;
  $("accueil").querySelector("span").textContent = mot;
  $("accueil").setAttribute("aria-label", `${nombre} ${mot}, revenir au mur`);
  $("accueil").title = "Revenir au mur";
  batirLeMur();
  exemples();
}

/** Ce que montre la page, pour ne la refaire que si les produits ont changé. */
const empreinte = ({ titre, entete, produits: liste }) => JSON.stringify([titre, entete, liste]);
let montres = "";

/**
 * Demande au moteur de relire les produits : ce seul mot, lui seul sait où et avec quelle clé.
 * `demandee` : la personne l'a voulu, et entend le résultat. Sinon, seul le premier échec se dit :
 * les suivants restent écrits dans le bandeau.
 * `muette` : la page revient de se recharger, et dit pourquoi le micro s'est coupé. L'échec reste
 * écrit dans son bandeau, sans prendre la place de cette phrase.
 */
let relecture = null;
/** La lecture restée sans réponse : comptée comme un échec, mais sa réponse peut encore venir. */
let perdue = null;
/** Le moteur se tait dans quelques cas : une lecture abandonnée, un trousseau qui attend quelqu'un. */
const SANS_REPONSE = 60_000;
function actualiser(demandee, muette = false) {
  if (relecture) return;
  relecture = { demandee, muette, delai: setTimeout(perdre, SANS_REPONSE) };
  perdue = null;
  rythme.partie(demandee);
  $("actualiser").setAttribute("aria-disabled", "true");
  $("actualiser").textContent = "Lecture…";
  if (demandee) dire("Lecture des produits…");
  window.ipc.postMessage(JSON.stringify({ genre: "actualiser", rang: 0, contenu: "" }));
}
$("actualiser").onclick = () => actualiser(true);

/** La lecture est finie, ou perdue : on peut en demander une autre. */
function rendreLaMain() {
  clearTimeout(relecture?.delai);
  relecture = null;
  $("actualiser").removeAttribute("aria-disabled");
  $("actualiser").textContent = "Actualiser";
}
function perdre() {
  const raison = "la réponse n’est pas venue";
  perdue = relecture;
  rendreLaMain();
  direLEchec(raison);
  const premier = rythme.finie(false);
  if (!perdue.muette && (premier || perdue.demandee)) dire(`Produits non relus\u00a0: ${raison}.`, "erreur");
}

const rythme = creerRelecture(() => actualiser(false));
/** Son onglet est-il devant ? Hors champ, la page reste « visible » pour WebKit : la coque le lui dit. */
let devant = false;
const regarder = () => rythme.regarder(devant && document.visibilityState === "visible");
window.addEventListener("alpaga-devant", ({ detail }) => {
  devant = detail === true;
  regarder();
});
document.addEventListener("visibilitychange", regarder);

/**
 * Remplace les produits. La personne garde sa place, si elle existe encore : fiche, liste, tuile, focus.
 * Rend le nom du produit dont la fiche a dû se fermer.
 */
function remplacer(donnees) {
  const ouvert = choisi >= 0 || groupe !== null;
  const nom = produits[choisi]?.nom;
  const [fiche, liste] = [signaler(choisi), signalerLaListe()];
  // Les tuiles et les départements sont refaits : chacun se retrouve par ce qu'il montre.
  const focus = document.activeElement;
  const horsDuPanneau = focus !== document.body && !voile.contains(focus);
  const vise = reperer(focus);
  const [parti, arrete] = [depart, arret].map(reperer);
  const defile = panneau.scrollTop;
  const hauteur = mur.scrollTop;
  installer(donnees);
  mur.scrollTop = hauteur;
  // Tab ramène à la même tuile, même si son rang a changé.
  arreterSur(retrouver(arrete) ?? tuiles[0]);
  choisi = reconnaitre(fiche);
  depart = retrouver(parti);
  groupe = refaireLaListe(liste);
  page = groupe ? Math.min(page, Math.ceil(groupe.ids.length / PAR_PAGE) - 1) : 0;
  if (ouvert) {
    // Le produit atteint dans la liste a pu passer à une autre page : elle le suit.
    const place = choisi < 0 && groupe && vise?.option ? groupe.ids.indexOf(reconnaitre(vise.option)) : -1;
    const laMeme = place < 0 || Math.floor(place / PAR_PAGE) === page;
    if (!laMeme) page = Math.floor(place / PAR_PAGE);
    // Une fiche fermée faute de produit laisse sa place à la liste : on y arrive par le haut.
    if (fiche && choisi < 0) montrer();
    else montrer(-1, { viser: () => (horsDuPanneau ? null : retrouver(vise)), hauteur: laMeme ? defile : undefined });
  }
  // `montrer` a pu prendre le focus : il revient où il était, ou au mur, là où Tab y entre.
  if (horsDuPanneau) (retrouver(vise) ?? arret).focus({ preventScroll: true });
  return fiche && choisi < 0 ? nom : null;
}

/**
 * Ce que le moteur a lu pendant qu'une phrase dictée attend son texte. L'ordre vise ce que la
 * personne voit : les produits se remplacent juste après.
 */
let retenus = null;
/** Le rang d'un produit dans la liste du moteur, qui a déjà la nouvelle ; -1 s'il n'y est plus. */
function rangDuMoteur(i) {
  const { nom, departement } = produits[i];
  return retenus ? retenus.produits.findIndex((p) => p.nom === nom && p.departement === departement) : rangs[i];
}
window.addEventListener("alpaga-source", ({ detail }) => {
  // La réponse est là, même si une phrase la fait attendre : elle n'est plus à compter perdue.
  clearTimeout(relecture?.delai);
  if (ecoute?.attendues.size) retenus = detail;
  else recevoirLesProduits(detail);
});

/**
 * Ce que le moteur a lu, ou pourquoi il n'a rien lu : les produits d'avant sont alors toujours là.
 * `coupee` : le micro vient de se couper, et la page dit pourquoi. L'échec reste dans le bandeau.
 */
function recevoirLesProduits(detail, coupee = false) {
  // En retard, une réussite compte ; un échec l'est déjà, et s'est déjà dit.
  const tardive = perdue !== null;
  const { demandee, muette } = relecture ?? perdue ?? {};
  perdue = null;
  rendreLaMain();
  $("actualiser").hidden = !detail.lecture;
  direLaSource(detail);
  let partie = null;
  if (empreinte(detail) !== montres) {
    montres = empreinte(detail);
    partie = remplacer(detail);
  }
  const erreur = detail.lecture?.erreur;
  const compte = detail.lecture && !(tardive && erreur);
  const premier = compte && rythme.finie(!erreur);
  // Même en retard : la personne vient de refuser la demande du système, elle ne revient pas seule.
  if (detail.lecture?.suspendue) rythme.suspendre();
  if (erreur) compte && !muette && !coupee && (premier || demandee) && dire(`Produits non relus\u00a0: ${erreur}.`, "erreur");
  else if (partie) dire(`Produits à jour\u00a0: ${partie} n’y figure plus, sa fiche est fermée.`);
  else if (demandee) dire(`Produits à jour\u00a0: ${pluriel(produits.length)}.`);
}

async function demarrer() {
  const reponse = await fetch("parc.json");
  if (!reponse.ok) throw new Error(`parc.json : ${reponse.status}`);
  const donnees = await reponse.json();
  const place = relireLaPlace();
  // Avant de bâtir le mur : ses tuiles se mesurent selon la place que le bandeau lui laisse.
  if (place) poserLePleinEcran(place.plein === true);
  direLaSource(donnees);
  installer(donnees);
  montres = empreinte(donnees);
  if (donnees.voix) preparerLaVoix();
  if (place) reprendre(place);
  // Une seule phrase, dite une fois : pourquoi le micro s'est coupé, ou l'état habituel.
  if (ecoute && place?.ecoutait) ecoute.reprendre(coupure);
  else if (place?.adieu) dire(...place.adieu);
  else repos();
  oublierLaPlace();
  document.documentElement.dataset.pret = "oui";
  // Les derniers produits lus sont là ; on demande ceux du moment.
  if (donnees.lecture) {
    $("actualiser").hidden = false;
    actualiser(false, place !== null);
  }
}
// La page tourne : la phrase qui dit le contraire s'en va avant d'avoir paru.
$("panne").remove();
const prete = demarrer();
prete.catch(() => dire("Les produits n’ont pas pu être lus. Fermez l’onglet, puis ouvrez-le de nouveau.", "erreur"));
// Le poste ouvre cette page au lancement, sans personne pour cliquer : la coque propose l'écran.
// Sans mur à montrer, la page reste dans la fenêtre.
window.addEventListener("alpaga-au-lancement", () => void prete.then(() => demanderLePleinEcran(true), () => {}));
