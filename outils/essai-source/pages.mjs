// Parcours d'essai de la source (branche jetable) : lire les pages de l'app et s'en servir, par le
// port de débogage de leur navigateur. `page(vue)` rend la page du chat ou celle de l'onglet.

import { attendre, motif } from "./commun.mjs";

export function gestes(page) {
  // Ce qui est inerte n'est à personne : ni clic, ni touche, ni lecteur d'écran.
  const vif = (p, trouve) => trouve.and(p.locator(":not([inert], [inert] *)"));
  const commandes = (p, nom) => {
    const options = { name: motif(nom), exact: true };
    return vif(p, ["menuitem", "tab", "checkbox"].reduce((tous, role) => tous.or(p.getByRole(role, options)), p.getByRole("button", options))).first();
  };
  const lieu = (p, nom, genre) => (genre === "champ" ? vif(p, p.getByLabel(motif(nom), { exact: true })).and(p.locator("input, textarea")).first() : commandes(p, nom));
  const voit = async (vue, nom, genre = "commande") => (await lieu(await page(vue), nom, genre).count()) > 0;
  return {
    voit,
    async textes() {
      const lus = [];
      for (const vue of ["chat", "onglet"]) {
        const p = await page(vue, true);
        if (p) lus.push(await p.evaluate(() => document.body.innerText));
      }
      return lus.join("\n");
    },
    async cliquer(vue, nom) {
      if (!(await attendre(() => voit(vue, nom), 25))) throw new Error(`rien à presser qui s'appelle « ${nom} »`);
      await commandes(await page(vue), nom).click({ timeout: 10_000 });
    },
    /** Ce que porte ce champ de la page de l'onglet. */
    ecrit: async (nom) => lieu(await page("onglet"), nom, "champ").inputValue(),
    /**
     * Les tailles et les places, en points de l'écran : l'onglet dans la barre, un bouton de sa page, et
     * la page elle-même, si elle est ouverte. Sa place se déduit des hauteurs : elle va jusqu'en bas.
     */
    async mesures(onglet, bouton) {
      const lire = (p, nom) =>
        commandes(p, nom).evaluate((element) => {
          const { bottom, height } = element.getBoundingClientRect();
          const { scrollWidth, clientWidth } = document.documentElement;
          return { taille: height * devicePixelRatio, bas: bottom * devicePixelRatio, haute: innerHeight * devicePixelRatio, deborde: scrollWidth > clientWidth };
        });
      const chat = await lire(await page("chat"), onglet);
      const sienne = await page("onglet", true);
      const lue = sienne && (await lire(sienne, bouton));
      return { chat: { taille: chat.taille, bas: chat.bas }, page: lue && { taille: lue.taille, haut: chat.haute - lue.haute, bas: 0, deborde: lue.deborde } };
    },
    /** Le milieu de cet élément, en points de l'écran, depuis le coin de sa page. */
    async milieu(vue, nom) {
      const p = await page(vue);
      const [x, y] = await commandes(p, nom).or(lieu(p, nom, "champ")).first().evaluate((element) => {
        const { x, y, width, height } = element.getBoundingClientRect();
        return [(x + width / 2) * devicePixelRatio, (y + height / 2) * devicePixelRatio];
      });
      return { x, y };
    },
    async saisir(vue, nom, texte) {
      if (!(await attendre(() => voit(vue, nom, "champ"), 25))) throw new Error(`aucun champ « ${nom} »`);
      const champ = lieu(await page(vue), nom, "champ");
      await champ.click({ timeout: 10_000 });
      await champ.pressSequentially(texte, { delay: 10 });
    },
  };
}
