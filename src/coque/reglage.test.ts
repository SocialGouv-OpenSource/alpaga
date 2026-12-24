import { describe, expect, it } from "vitest";
import { type CaseReglage, creerReglage } from "./reglage";

const une = (cle: string, actif = false): CaseReglage => ({ cle, titre: cle, description: "", actif });

/** Un moteur simulé : il garde les cases, et peut refuser. */
function moteur(depart: CaseReglage[], refuse = false) {
  let garde = depart;
  return {
    lire: () => (refuse ? Promise.reject(new Error("refusé")) : Promise.resolve(garde)),
    regler(cle: string, actif: boolean) {
      if (refuse) return Promise.reject(new Error("refusé"));
      garde = garde.map((c) => (c.cle === cle ? { ...c, actif } : c));
      return Promise.resolve();
    },
    garder(cle: string, secret: string) {
      if (refuse) return Promise.reject(new Error("refusé"));
      const etat = secret ? ("garde" as const) : ("absent" as const);
      garde = garde.map((c) => (c.cle === cle && c.secret ? { ...c, secret: { ...c.secret, etat } } : c));
      return Promise.resolve();
    },
  };
}

describe("réglage des intégrations", () => {
  it("n'a aucune case, et tout est éteint, tant que le moteur n'a rien dit", () => {
    const reglage = creerReglage(moteur([une("studio", true)]));
    expect(reglage.cases()).toEqual([]);
    expect(reglage.allume() || reglage.actif("studio")).toBe(false);
  });

  it("montre les cases que le moteur donne, dans leur ordre", async () => {
    const reglage = creerReglage(moteur([une("studio"), une("notes")]));
    await reglage.lire();
    expect(reglage.cases().map((c) => c.cle)).toEqual(["studio", "notes"]);
    expect(reglage.allume()).toBe(false);
  });

  it("allumer une intégration n'allume pas les autres, et ceux qui suivent sont prévenus", async () => {
    const reglage = creerReglage(moteur([une("studio"), une("notes")]));
    await reglage.lire();
    let vus = 0;
    const arreter = reglage.suivre(() => vus++);
    await reglage.regler("notes", true);
    expect([reglage.actif("studio"), reglage.actif("notes"), reglage.allume()]).toEqual([false, true, true]);
    await reglage.regler("notes", false);
    expect(reglage.allume()).toBe(false);
    expect(vus).toBe(2);
    arreter();
    await reglage.regler("studio", true);
    expect(vus).toBe(2);
    // Une clé que ce poste ne voit pas reste éteinte.
    expect(reglage.actif("absente")).toBe(false);
  });

  it("un secret est confié au moteur ; la page n'en connaît que l'état", async () => {
    const secret = { libelle: "Clé", pour: "marees.exemple.fr", etat: "absent" as const };
    const reglage = creerReglage(moteur([{ ...une("notes", true), secret }]));
    await reglage.lire(true);
    await reglage.garder("notes", "cle-fictive", "marees.exemple.fr");
    expect(reglage.cases()[0].secret?.etat).toBe("garde");
    expect(JSON.stringify(reglage.cases())).not.toContain("cle-fictive");
    await reglage.garder("notes", "", "marees.exemple.fr");
    expect(reglage.cases()[0].secret?.etat).toBe("absent");
  });

  it("un échec à moitié fait : l'état est relu, et l'erreur rendue", async () => {
    const secret = (etat: "garde" | "absent") => ({ libelle: "Clé", pour: "marees.exemple.fr", etat });
    let etat: "garde" | "absent" = "garde";
    let muet = false;
    const reglage = creerReglage({
      lire: () => (muet ? Promise.reject(new Error("muet")) : Promise.resolve([{ ...une("notes", true), secret: secret(etat) }])),
      regler: () => Promise.resolve(),
      garder: () => ((etat = "absent"), Promise.reject(new Error("pas les données"))),
    });
    await reglage.lire(true);
    await expect(reglage.garder("notes", "", "marees.exemple.fr")).rejects.toThrow("pas les données");
    expect(reglage.cases()[0].secret?.etat).toBe("absent");
    // Sans réponse à la relecture non plus : c'est la première erreur qui se dit, et rien ne se vide.
    muet = true;
    await expect(reglage.garder("notes", "", "marees.exemple.fr")).rejects.toThrow("pas les données");
    expect(reglage.cases()).toHaveLength(1);
  });

  it("le secret n'est demandé que par les réglages, pas au lancement", async () => {
    const demandes: boolean[] = [];
    const simule = moteur([une("notes")]);
    const reglage = creerReglage({ ...simule, lire: (secrets) => (demandes.push(secrets), simule.lire()) });
    await reglage.lire();
    await reglage.lire(true);
    await reglage.regler("notes", true);
    expect(demandes).toEqual([false, true, true]);
  });

  it("reste éteint si le moteur ne répond pas ou refuse", async () => {
    const reglage = creerReglage(moteur([une("studio", true)], true));
    await reglage.lire();
    expect(reglage.cases()).toEqual([]);
    await expect(reglage.regler("studio", true)).rejects.toThrow("refusé");
    expect(reglage.allume()).toBe(false);
  });
});
