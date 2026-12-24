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
    async saisir(vue, nom, texte) {
      if (!(await attendre(() => voit(vue, nom, "champ"), 25))) throw new Error(`aucun champ « ${nom} »`);
      const champ = lieu(await page(vue), nom, "champ");
      await champ.click({ timeout: 10_000 });
      await champ.pressSequentially(texte, { delay: 10 });
    },
  };
}
