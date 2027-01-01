// Outils communs des essais dans les navigateurs (Playwright), en mode démo :
// dans un navigateur, Alpaga s'ouvre directement sur la démo, données fictives.
//
// Rôles et noms accessibles viennent du calcul de Playwright (WAI-ARIA, accname),
// le même dans les deux moteurs. Ce que les moteurs changent vraiment : ce qui
// prend le focus, l'ordre de Tab, ce qui est caché ou visible, les styles du focus.

import { expect, test as base, type Locator, type Page } from "@playwright/test";

export interface Options {
  /** Adresse de départ : `/?mac` montre la barre du haut de l'app Mac. */
  depart: string;
}

interface Clavier {
  /**
   * Touche du contrôle suivant. Dans WebKit sur Mac, Tab seul n'atteint que les
   * champs de texte, comme dans l'app quand le réglage « Navigation au clavier »
   * du système est coupé ; Option+Tab atteint tout, comme quand il est activé.
   */
  suivant: string;
  /** Touche du contrôle précédent. */
  precedent: string;
}

export const test = base.extend<Options & Clavier>({
  // Tout `tap` attend d'abord l'écran immobile (#796), dès la première page de chaque essai,
  // et dit ensuite s'il a duré assez pour que l'app y voie un appui long (#889).
  page: async ({ page }, use) => {
    // Sur le contexte : une fenêtre ouverte par la page est muette aussi (#1633). Ses scripts
    // passent avant ceux de la page.
    await page.context().addInitScript(rendreMuet);
    await page.addInitScript(noterLesTouchers);
    tapImmobile(page);
    await use(page);
  },
  depart: ["/", { option: true }],
  suivant: async ({ browserName }, use) => {
    await use(browserName === "webkit" && process.platform === "darwin" ? "Alt+Tab" : "Tab");
  },
  precedent: async ({ suivant }, use) => {
    await use(`Shift+${suivant}`);
  },
});

export { expect };

/**
 * Écart connu, en attente de sa correction (`ticket`) : à appeler au début de
 * l'essai, qui est alors sauté, sauf avec ESSAIS_EN_ATTENTE=1 pour voir qu'il
 * échoue encore, ou qu'il passe enfin.
 */
export function enAttente(ticket: string) {
  test.fixme(!process.env.ESSAIS_EN_ATTENTE, `en attente de ${ticket}`);
}

/**
 * Ouvre la démo et attend qu'elle soit prête. Sur le bureau, le focus est alors dans la zone
 * de saisie, et la conversation du canal ouvert est affichée : un essai qui comptait ses
 * messages aussitôt en trouvait parfois zéro dans WebKit (#786, #855). Au téléphone, la démo
 * s'ouvre sur la liste des canaux (`.m-app`), sans conversation.
 */
export async function ouvrirDemo(page: Page, depart: string) {
  await page.goto(depart);
  await expect(page.getByRole("log", { name: "Messages qui arrivent" })).toBeAttached();
  await expect(page.locator(".m-app, main .msg[data-id]").first()).toBeVisible();
  // La police web (Inter) chargée avant toute mesure de mise en page (#1559) : avant elle, le
  // repli (system-ui) a d'autres métriques, et un texte se mesure un peu plus large ou plus haut.
  await page.evaluate(async () => {
    await document.fonts.ready;
  });
}

/** Joint des fichiers par le champ du trombone. `base64` : leur contenu, si l'essai les affiche. */
export const joindre = (champ: Locator, fichiers: { nom: string; type: string; base64?: string }[]) =>
  champ.evaluate((el, fichiers) => {
    const transfert = new DataTransfer();
    for (const { nom, type, base64 } of fichiers) {
      const octets = Uint8Array.from(atob(base64 ?? "QWxwYWdh"), (c) => c.charCodeAt(0));
      transfert.items.add(new File([octets], nom, { type }));
    }
    (el as HTMLInputElement).files = transfert.files;
    el.dispatchEvent(new Event("change", { bubbles: true }));
  }, fichiers);

/** Un vrai fichier WAV de silence, en base64 : 8 kHz, 8 bits, de `secondes`. */
export function silence(secondes: number): string {
  const frequence = 8000;
  const echantillons = Math.round(frequence * secondes);
  const octets = new Uint8Array(44 + echantillons).fill(128, 44);
  const vue = new DataView(octets.buffer);
  const texte = (debut: number, mot: string) => [...mot].forEach((c, i) => vue.setUint8(debut + i, c.charCodeAt(0)));
  texte(0, "RIFF");
  vue.setUint32(4, 36 + echantillons, true);
  texte(8, "WAVEfmt ");
  vue.setUint32(16, 16, true);
  vue.setUint16(20, 1, true);
  vue.setUint16(22, 1, true);
  vue.setUint32(24, frequence, true);
  vue.setUint32(28, frequence, true);
  vue.setUint16(32, 1, true);
  vue.setUint16(34, 8, true);
  texte(36, "data");
  vue.setUint32(40, echantillons, true);
  return btoa(Array.from(octets, (o) => String.fromCharCode(o)).join(""));
}

/**
 * Le texte de `element` est coupé : par des points de suspension, un cadre trop court, ou le bord
 * de l'écran (#1485). Un texte plus haut qu'une zone qui défile, ou hors de sa vue, ne l'est pas :
 * il s'y parcourt (#1639). C'est alors cette zone qui doit tenir dans les cadres suivants.
 */
export const coupe = (element: Locator) =>
  element.evaluate((el) => {
    const texte = document.createRange();
    texte.selectNodeContents(el);
    const t = texte.getBoundingClientRect();
    let { top: haut, bottom: bas } = t;
    if (t.left < -1 || t.right > innerWidth + 1) return true;
    for (let e: Element | null = el; e && e !== document.body; e = e.parentElement) {
      const cadre = e.getBoundingClientRect();
      const { overflowX, overflowY } = getComputedStyle(e);
      if (overflowX !== "visible" && (t.left < cadre.left - 1 || t.right > cadre.right + 1)) return true;
      if (/hidden|clip/.test(overflowY) && (haut < cadre.top - 1 || bas > cadre.bottom + 1)) return true;
      if (/auto|scroll/.test(overflowY)) ({ top: haut, bottom: bas } = cadre);
    }
    return false;
  });

/**
 * Retient, à partir de maintenant, chaque texte que prend `zone`, ou chaque élément de la zone
 * désigné par `selecteur` (CSS). À poser avant le geste, pour un état qui ne dure qu'une ou deux
 * secondes : une annonce vidée puis redite, « Copié », un message signalé. Un `expect` qui le
 * cherche après coup le manque si la machine se fige entre le geste et sa première lecture. La
 * page, elle, le note au moment où il passe : `await expect.poll(vus).toContain("Copié")`.
 * La zone doit rester la même du geste à la lecture.
 */
export async function guetter(zone: Locator, selecteur?: string): Promise<() => Promise<string[]>> {
  const notes = await zone.evaluateHandle((el, selecteur) => {
    const textes: string[] = [];
    new MutationObserver(() => {
      for (const e of selecteur ? el.querySelectorAll(selecteur) : [el]) {
        const texte = e.textContent ?? "";
        if (texte !== textes.at(-1)) textes.push(texte);
      }
    }).observe(el, { subtree: true, childList: true, characterData: true, attributeFilter: ["class"] });
    return textes;
  }, selecteur);
  return () => notes.jsonValue();
}

/**
 * Attend la fin des animations de la page : l'écran d'un canal qui glisse, une feuille qui
 * monte. Avant un geste posé à une place mesurée : sous charge, une animation tarde à
 * partir, Playwright croit sa cible arrêtée à sa place de départ, et le geste tombe à côté
 * une fois l'écran arrivé (#727). Les animations sans fin (attente) ne comptent pas.
 */
export async function immobile(page: Page) {
  await page.evaluate(() =>
    Promise.all(
      document
        .getAnimations()
        .filter((a) => a.effect?.getComputedTiming().endTime !== Infinity)
        .map((a) => a.finished.catch(() => undefined)),
    ),
  );
}

/**
 * Attend la grille entière du sélecteur d'emoji, tout le temps que l'essai a encore, comme
 * `emoji-chargement.spec.ts` (#481). À la première ouverture, la liste se charge, puis la grille
 * se remplit une catégorie à la fois (#1106) : ce délai dépend de la machine, et n'est pas ce que
 * ces essais vérifient. Le champ de recherche désigne l'emoji actif une fois la grille complète.
 */
export async function listeEmoji(selecteur: Locator) {
  const recherche = selecteur.getByRole("combobox", { name: "Rechercher un emoji" });
  await expect(recherche).toHaveAttribute("aria-activedescendant", /./, { timeout: test.info().timeout });
  await expect(selecteur.getByRole("listbox", { name: "Emoji" })).toBeVisible();
}

let tapAttend = false;
/**
 * Fait attendre à chaque `locator.tap()` la fin des animations de la page (#796). Dans
 * WebKit, sous charge, Playwright croit arrêtée une rangée d'une feuille qui monte encore :
 * le doigt la touche, mais le clic, émis quelques millisecondes après, est visé de nouveau
 * et tombe sur la rangée du dessous, ou entre deux rangées. Un seul endroit plutôt qu'un
 * `immobile` avant chaque appui : `Locator` n'a qu'un prototype, retouché une fois par
 * processus d'essai. Les gestes à une place mesurée (`page.mouse`, `page.touchscreen`)
 * n'y passent pas : `immobile` et `appuiLong` sont là pour eux.
 * Après le tap, `tapBref` vérifie qu'il est resté un tap (#889).
 */
function tapImmobile(page: Page) {
  if (tapAttend) return;
  tapAttend = true;
  const locator = Object.getPrototypeOf(page.locator("html")) as Locator;
  const tap = locator.tap;
  locator.tap = async function (this: Locator, ...options: Parameters<Locator["tap"]>) {
    // Page qui se recharge ou se ferme : `tap` attend ou dit lui-même ce qui ne va pas.
    await immobile(this.page()).catch(() => undefined);
    await tap.apply(this, options);
    await tapBref(this.page());
  };
}

/** Durée à partir de laquelle l'app prend un toucher pour un appui long (`useLongPress`). */
const APPUI_LONG = 450;

/**
 * Dans la page : retient la durée du dernier toucher, entre l'heure du doigt posé et celle
 * du doigt levé. Ces heures sont celles du navigateur, pas celles où la page les traite.
 */
function noterLesTouchers() {
  const w = window as unknown as { __toucher?: { pose: number; duree: number | null } };
  document.addEventListener(
    "pointerdown",
    (e) => {
      if (e.pointerType === "touch") w.__toucher = { pose: e.timeStamp, duree: null };
    },
    true,
  );
  document.addEventListener(
    "pointerup",
    (e) => {
      if (e.pointerType === "touch" && w.__toucher) w.__toucher.duree = e.timeStamp - w.__toucher.pose;
    },
    true,
  );
}

/**
 * Dans la page, avant tout script : rend l'essai muet, partout et à chaque passage
 * (#1617). WebKit joue le son même sans fenêtre, et un relevé répété d'un message
 * vocal rejouait sans fin une note de 440 Hz dans les haut-parleurs du poste.
 *
 * - Sons et vidéos à volume de sortie nul, même en lecture automatique (qui ne
 *   passe pas par `play()`) et hors de la page (`new Audio()`). `muted` n'est pas
 *   touché (des essais le lisent), et `.volume` garde la valeur voulue (d'autres
 *   la lisent) : seul le volume réel, celui qui sort, est forcé à zéro.
 * - Web Audio : ce qui est relié à la sortie (`AudioDestinationNode`) passe par un
 *   gain nul ; un oscillateur relié à un flux (faux micro) garde son signal. Débrancher
 *   de la sortie débranche de ce gain.
 * - Synthèse vocale du navigateur : rien n'est lu, mais le début et la fin arrivent.
 *   `cancel()` n'arrête pas cette fausse lecture, qui finit aussitôt.
 *
 * `e2e/coque/outils.ts` la reprend telle quelle : fonction autonome, sans
 * référence extérieure, car `addInitScript` la sérialise. `sans-son.spec.ts` la garde.
 */
export function rendreMuet() {
  // Une seule fois par fenêtre : posée deux fois, elle prendrait sa propre sourdine pour le volume réel.
  const fenetre = window as unknown as { __muette?: true };
  if (fenetre.__muette) return;
  fenetre.__muette = true;

  // Web Audio : un gain nul devant les haut-parleurs. Le dernier gain posé est
  // exposé (`__gainVersSortie`) pour que l'essai de la garde le vérifie sans jouer.
  const noeud = window.AudioNode;
  const sortie = window.AudioDestinationNode;
  if (noeud && sortie) {
    const connecter = noeud.prototype.connect;
    const versNoeud = connecter as (this: AudioNode, cible: AudioNode, sortie?: number, entree?: number) => AudioNode;
    // Le gain nul de chaque nœud relié à la sortie, pour l'en débrancher.
    const gains = new WeakMap<AudioNode, GainNode>();
    noeud.prototype.connect = function (this: AudioNode, ...args: [AudioNode | AudioParam, number?, number?]) {
      const cible = args[0];
      if (cible instanceof sortie) {
        let gain = gains.get(this);
        if (!gain) {
          gain = cible.context.createGain();
          gain.gain.value = 0;
          versNoeud.call(gain, cible);
          gains.set(this, gain);
        }
        versNoeud.call(this, gain, args[1] ?? 0);
        (window as unknown as { __gainVersSortie?: GainNode }).__gainVersSortie = gain;
        return cible;
      }
      return (connecter as (...a: [AudioNode | AudioParam, number?, number?]) => AudioNode).apply(this, args);
    } as typeof connecter;
    // Jamais relié à la sortie : le navigateur refuse, comme il le ferait sans la sourdine.
    const debrancher = noeud.prototype.disconnect as (this: AudioNode, ...args: unknown[]) => void;
    noeud.prototype.disconnect = function (this: AudioNode, ...args: unknown[]) {
      const gain = args[0] instanceof sortie ? gains.get(this) : undefined;
      return debrancher.apply(this, gain ? [gain, ...args.slice(1)] : args);
    } as typeof noeud.prototype.disconnect;
  }

  // Synthèse vocale : ni élément de la page ni Web Audio, elle sort par le système.
  if (window.SpeechSynthesis) {
    window.SpeechSynthesis.prototype.speak = function (utterance: SpeechSynthesisUtterance) {
      setTimeout(() => {
        for (const type of ["start", "end"]) utterance.dispatchEvent(new SpeechSynthesisEvent(type, { utterance }));
      });
    };
  }

  // <audio>/<video> et new Audio() : volume de sortie nul, `muted` et `.volume` intacts.
  const media = HTMLMediaElement.prototype;
  const desc = Object.getOwnPropertyDescriptor(media, "volume");
  if (desc?.get && desc.set) {
    const lire = desc.get;
    const ecrire = desc.set;
    const voulu = new WeakMap<HTMLMediaElement, number>();
    Object.defineProperty(media, "volume", {
      configurable: true,
      enumerable: desc.enumerable,
      get(this: HTMLMediaElement) {
        return voulu.has(this) ? (voulu.get(this) as number) : 1;
      },
      set(this: HTMLMediaElement, v: number) {
        voulu.set(this, v);
        ecrire.call(this, 0);
      },
    });
    // Le volume réel (natif), pour l'essai de la garde.
    Object.defineProperty(window, "__volumeReel", { configurable: true, value: (el: HTMLMediaElement) => lire.call(el) });
    // Tout élément qui charge un son part à zéro, même en lecture automatique : son
    // `loadstart` arrive avant le son, et un écouteur en capture sur la fenêtre
    // l'attrape pour les éléments de la page.
    window.addEventListener(
      "loadstart",
      (e) => {
        if (e.target instanceof HTMLMediaElement) ecrire.call(e.target, 0);
      },
      true,
    );
    // `new Audio()` n'est pas dans la page : son `loadstart` n'y remonte pas.
    const Son = window.Audio;
    if (Son) {
      const SonMuet = function (...args: ConstructorParameters<typeof Audio>) {
        const el = new Son(...args);
        ecrire.call(el, 0);
        el.addEventListener("loadstart", () => ecrire.call(el, 0), true);
        return el;
      } as unknown as typeof Audio;
      SonMuet.prototype = Son.prototype;
      window.Audio = SonMuet;
    }
    // Un élément créé par createElement("audio"), jamais mis dans la page, puis lu par
    // play() : son loadstart n'atteint pas la fenêtre et le constructeur Audio ne le voit
    // pas. On met le volume réel à zéro juste avant de lire. Une surcouche d'essai
    // (son-notifications) s'ajoute par-dessus et appelle celle-ci : l'ordre tient, car
    // rendreMuet est posée en premier.
    const jouer = media.play;
    media.play = function (this: HTMLMediaElement) {
      ecrire.call(this, 0);
      return jouer.call(this);
    };
  }
}

/**
 * Échoue, en disant pourquoi, quand le dernier toucher a duré assez pour un appui long
 * (#889). Un `tap` de Playwright, c'est un doigt posé puis levé, en deux ordres donnés
 * au navigateur. Sur une machine saturée, le navigateur exécute le second en retard : vu
 * de la page, le doigt est vraiment resté, et l'app ouvre la feuille de l'appui long au
 * lieu de suivre le tap. L'essai échouait alors plus loin, sur une feuille inattendue,
 * comme si l'app avait un défaut. Ni l'app ni l'essai ne sont en cause : il faut une
 * machine moins chargée (moins de `--workers`), pas un délai de plus ni une relance.
 */
export async function tapBref(page: Page) {
  const duree = await page
    .evaluate(() => (window as unknown as { __toucher?: { duree: number | null } }).__toucher?.duree ?? null)
    .catch(() => null);
  if (duree !== null && duree >= APPUI_LONG) {
    throw new Error(
      `Le tap a duré ${Math.round(duree)} ms, vu de la page : à partir de ${APPUI_LONG} ms, l'app y voit un appui long. ` +
        "La machine est trop chargée pour tenir un tap bref. Ce n'est pas un défaut de l'app : " +
        "relancez les essais avec moins de processus (--workers), sans allonger de délai.",
    );
  }
}

/**
 * Appui long, comme au doigt : la souris de Playwright se pose sur `cible`, une fois
 * l'écran immobile (#727) et la cible bien sous elle (#446), et reste enfoncée. À
 * l'appelant d'attendre la feuille, puis de lever le doigt par `page.mouse.up()`.
 */
export async function appuiLong(page: Page, cible: Locator, position?: { x: number; y: number }) {
  await immobile(page);
  await cible.hover({ position });
  await page.mouse.down();
}

/**
 * Remet le focus avant le premier élément de la page : le premier contrôle, puis
 * `precedent`, qui sort de la page. La touche suivante repart du début, comme
 * pour une personne qui arrive en haut de la fenêtre.
 */
export async function depuisLeDebut(page: Page, precedent: string) {
  await page.evaluate(() => {
    const premier = [
      ...document.querySelectorAll<HTMLElement>(
        "a[href], button:not([disabled]), input:not([disabled]), select:not([disabled]), textarea:not([disabled]), [tabindex]",
      ),
    ].find((e) => e.tabIndex >= 0 && e.getClientRects().length > 0);
    premier?.focus();
  });
  await page.keyboard.press(precedent);
  await expect.poll(() => page.evaluate(() => document.activeElement === document.body)).toBe(true);
}

// Rôles qui doivent porter un nom (RGAA 1.1, 11.1, 11.9 ; WAI-ARIA). Les menus
// ont leur propre essai : ARIA ne l'exige pas, mais ceux d'Alpaga en ont un.
const NOMMES = [
  "button",
  "link",
  "textbox",
  "searchbox",
  "combobox",
  "listbox",
  "checkbox",
  "radio",
  "switch",
  "slider",
  "spinbutton",
  "menuitem",
  "menuitemradio",
  "menuitemcheckbox",
  "tab",
  "option",
  "img",
  "dialog",
  "alertdialog",
] as const;

/** Contrôles, images et fenêtres sans nom accessible dans `zone`, décrits par leur HTML. */
export async function sansNom(zone: Page | Locator): Promise<string[]> {
  const trouves: string[] = [];
  for (const role of NOMMES) {
    for (const el of await zone.getByRole(role, { name: /^\s*$/ }).all()) {
      trouves.push(`${role} : ${await el.evaluate((e) => e.outerHTML.slice(0, 160))}`);
    }
  }
  return trouves;
}

/** Ce qu'on retient d'un arrêt du focus. */
export interface Arret {
  /** Zone de l'écran : « Canaux », « messages », « saisie »… */
  zone: string;
  /** Balise et nom lisible, pour les messages d'erreur. */
  quoi: string;
  /** L'élément se voit à l'écran une fois le focus posé dessus. */
  visible: boolean;
}

// Zones du bureau, de la plus précise à la plus large.
const ZONES: [string, string][] = [
  ["évitement", ".skip-links"],
  ["barre du haut", ".topbar"],
  ["Équipes", 'nav[aria-label="Équipes"]'],
  ["Canaux", 'nav[aria-label="Canaux"]'],
  ["en-tête", "main header"],
  ["saisie", "main .composer-wrap"],
  ["messages", "main"],
  ["panneau", "aside"],
  ["fenêtre", '[aria-modal="true"]'],
];

/** Temps laissé au navigateur pour amener à l'écran l'élément qui vient de recevoir le focus (ms). */
const PATIENCE_DEFILEMENT = 2000;

interface Releve {
  __arrets: HTMLElement[];
  __styles: string[];
  /** Aspect d'un élément et du cadre qui signale son focus (zone de saisie). */
  __aspect: (el: Element) => string;
  /** L'élément se voit-il dans la fenêtre ? */
  __visible: (el: Element) => boolean;
}

/**
 * Parcourt la page avec `touche` depuis l'élément qui a le focus (ou le début),
 * jusqu'à sortir de la page ou revenir sur un élément déjà atteint. Les éléments
 * atteints et leur aspect restent dans la page, pour `focusSansIndication`.
 */
export async function parcours(page: Page, touche: string, max = 250): Promise<{ arrets: Arret[]; boucle: boolean }> {
  await page.evaluate(() => {
    const w = window as unknown as Releve;
    w.__arrets = [];
    w.__styles = [];
    const un = (e: Element | null) => {
      if (!e) return "";
      const s = getComputedStyle(e);
      return [s.outlineStyle, s.outlineWidth, s.outlineColor, s.boxShadow, s.borderColor, s.backgroundColor, s.color, s.textDecorationLine].join("|");
    };
    w.__aspect = (el) => `${un(el)}||${un(el.closest(".composer"))}`;
    w.__visible = (el) => {
      const r = el.getBoundingClientRect();
      let opacite = 1;
      for (let e: Element | null = el; e; e = e.parentElement) opacite *= Number(getComputedStyle(e).opacity);
      return (
        r.width > 0 &&
        r.height > 0 &&
        r.bottom > 0 &&
        r.right > 0 &&
        r.top < innerHeight &&
        r.left < innerWidth &&
        opacite > 0.1 &&
        getComputedStyle(el).visibility === "visible"
      );
    };
  });
  const arrets: Arret[] = [];
  for (let i = 0; i < max; i++) {
    await page.keyboard.press(touche);
    const arret = await page.evaluate((zones) => {
      const w = window as unknown as Releve;
      const el = document.activeElement;
      if (!(el instanceof HTMLElement) || el === document.body) return null;
      if (w.__arrets.includes(el)) return "boucle";
      w.__arrets.push(el);
      w.__styles.push(w.__aspect(el));
      const visible = w.__visible(el);
      const zone = zones.find(([, sel]) => el.closest(sel))?.[0] ?? "ailleurs";
      const nom = el.getAttribute("aria-label") || (el.textContent ?? "").trim().slice(0, 40);
      return { zone, quoi: `${el.tagName.toLowerCase()} « ${nom} »`, visible };
    }, ZONES);
    if (arret === null) return { arrets, boucle: false };
    if (arret === "boucle") return { arrets, boucle: true };
    // WebKit amène à l'écran l'élément qui reçoit le focus un instant après le lui avoir donné :
    // dans une longue liste, un arrêt mesuré avant ce défilement est relu jusqu'à se voir.
    for (const fin = Date.now() + PATIENCE_DEFILEMENT; !arret.visible && Date.now() < fin; ) {
      arret.visible = await page.evaluate(() => {
        const el = document.activeElement;
        return !!el && (window as unknown as Releve).__visible(el);
      });
    }
    arrets.push(arret);
  }
  return { arrets, boucle: true };
}

/**
 * Arrêts du dernier `parcours` dont l'aspect ne change pas avec le focus (RGAA
 * 10.7) : contour, ombre, bord, fond, couleur ou soulignement, sur l'élément ou
 * sur le cadre de la zone de saisie.
 */
export async function focusSansIndication(page: Page): Promise<string[]> {
  return page.evaluate(() => {
    const w = window as unknown as Releve;
    (document.activeElement as HTMLElement | null)?.blur();
    return w.__arrets
      .filter((el, i) => el.isConnected && w.__aspect(el) === w.__styles[i])
      .map((el) => `${el.tagName.toLowerCase()} « ${el.getAttribute("aria-label") || (el.textContent ?? "").trim().slice(0, 40)} »`);
  });
}

/** Zones traversées, dans l'ordre, sans répéter une zone qui continue. */
export function zonesTraversees(arrets: Arret[]): string[] {
  return arrets.map((a) => a.zone).filter((z, i, all) => i === 0 || all[i - 1] !== z);
}

/** Donne le focus à `el` au clavier, pour que `:focus-visible` s'applique comme pour une personne. */
export async function focusAuClavier(page: Page, el: Locator, suivant: string, precedent: string) {
  await el.focus();
  await page.keyboard.press(precedent);
  await page.keyboard.press(suivant);
  await expect(el).toBeFocused();
}

/** Le focus est dans `zone`. */
export async function focusDans(zone: Locator): Promise<boolean> {
  return zone.evaluate((z) => z.contains(document.activeElement));
}

/** Description de l'élément qui a le focus, pour les messages d'erreur. */
export async function quiALeFocus(page: Page): Promise<string> {
  return page.evaluate(() => {
    const el = document.activeElement;
    if (!el || el === document.body) return "personne";
    return `${el.tagName.toLowerCase()} « ${el.getAttribute("aria-label") || (el.textContent ?? "").trim().slice(0, 40)} »`;
  });
}

/**
 * Listes mal formées (RGAA 9.3, WAI-ARIA) : un élément de liste hors d'une liste, une
 * liste vide, ou une liste qui contient autre chose que des éléments. Toute la page.
 */
export async function listesMalFormees(page: Page): Promise<string[]> {
  return page.evaluate(() => {
    const decrire = (e: Element) => {
      const classe = (e.getAttribute("class") ?? "").split(" ")[0];
      return `${e.tagName.toLowerCase()}${classe ? `.${classe}` : ""} « ${(e.textContent ?? "").trim().slice(0, 30)} »`;
    };
    const estListe = (e: Element | null) =>
      !!e && (e.getAttribute("role") === "list" || (!e.hasAttribute("role") && /^(UL|OL)$/.test(e.tagName)));
    const estElement = (e: Element) =>
      e.getAttribute("role") === "listitem" || (!e.hasAttribute("role") && e.tagName === "LI");
    const fautes: string[] = [];
    for (const item of document.querySelectorAll('[role="listitem"], li:not([role])')) {
      if (!estListe(item.parentElement)) fautes.push(`élément hors d'une liste : ${decrire(item)}`);
    }
    for (const liste of document.querySelectorAll('[role="list"], ul:not([role]), ol:not([role])')) {
      const enfants = [...liste.children].filter((e) => !/^(SCRIPT|TEMPLATE)$/.test(e.tagName));
      if (!enfants.length) fautes.push(`liste vide : ${decrire(liste)}`);
      for (const e of enfants) if (!estElement(e)) fautes.push(`dans une liste, autre chose qu'un élément : ${decrire(e)}`);
    }
    return fautes;
  });
}

/**
 * Textes de `selecteur` sous le contraste demandé (RGAA 3.2) : 4,5:1, ou 3:1 pour un
 * grand texte (24 px, ou 18,66 px en gras). Le fond est celui des ancêtres, superposés
 * avec leur transparence ; l'opacité des ancêtres n'est pas comptée. Les emojis, en
 * couleur par eux-mêmes, ne comptent pas (#315).
 */
export async function contrastesFaibles(page: Page, selecteur: string): Promise<string[]> {
  return page.evaluate((selecteur) => {
    const toile = document.createElement("canvas").getContext("2d", { willReadFrequently: true });
    if (!toile) return ["pas de canvas pour lire les couleurs"];
    const rgba = (couleur: string) => {
      toile.clearRect(0, 0, 1, 1);
      toile.fillStyle = "rgba(0, 0, 0, 0)";
      toile.fillStyle = couleur;
      toile.fillRect(0, 0, 1, 1);
      const [r, g, b, a] = toile.getImageData(0, 0, 1, 1).data;
      return [r, g, b, a / 255];
    };
    const luminance = ([r, g, b]: number[]) => {
      const f = (v: number) => ((v /= 255) <= 0.03928 ? v / 12.92 : ((v + 0.055) / 1.055) ** 2.4);
      return 0.2126 * f(r) + 0.7152 * f(g) + 0.0722 * f(b);
    };
    const fond = (el: Element) => {
      const chaine: Element[] = [];
      for (let e: Element | null = el; e; e = e.parentElement) chaine.unshift(e);
      let acc = [255, 255, 255];
      for (const e of chaine) {
        const c = rgba(getComputedStyle(e).backgroundColor);
        acc = acc.map((v, i) => c[i] * c[3] + v * (1 - c[3]));
      }
      return acc;
    };
    const faibles: string[] = [];
    for (const zone of document.querySelectorAll(selecteur)) {
      for (const el of [zone, ...zone.querySelectorAll("*")]) {
        const texte = [...el.childNodes]
          .filter((n) => n.nodeType === Node.TEXT_NODE)
          .map((n) => n.textContent)
          .join("")
          .replace(/[\p{Extended_Pictographic}️‍]/gu, "")
          .trim();
        const boite = el.getBoundingClientRect();
        const style = getComputedStyle(el);
        if (!texte || boite.width === 0 || boite.height === 0 || style.visibility !== "visible") continue;
        const derriere = fond(el);
        const [r, g, b, a] = rgba(style.color);
        const devant = [r, g, b].map((v, i) => v * a + derriere[i] * (1 - a));
        const [l1, l2] = [luminance(devant), luminance(derriere)];
        const rapport = (Math.max(l1, l2) + 0.05) / (Math.min(l1, l2) + 0.05);
        const taille = parseFloat(style.fontSize);
        const grand = taille >= 24 || (taille >= 18.66 && Number(style.fontWeight) >= 700);
        if (rapport < (grand ? 3 : 4.5)) faibles.push(`« ${texte.slice(0, 30)} » : ${rapport.toFixed(2)}:1`);
      }
    }
    return faibles;
  }, selecteur);
}

/** Contrôles de `zone` plus petits que `cote` × `cote` px, pour les cibles tactiles. */
export async function ciblesPetites(zone: Locator, cote: number): Promise<string[]> {
  const boites = await zone.getByRole("button").evaluateAll((boutons) =>
    boutons.map((b) => {
      const r = b.getBoundingClientRect();
      return { nom: b.getAttribute("aria-label") ?? (b.textContent ?? "").trim(), l: r.width, h: r.height };
    }),
  );
  return boites.filter((b) => b.l < cote || b.h < cote).map((b) => `${b.nom} : ${Math.round(b.l)} × ${Math.round(b.h)}`);
}
