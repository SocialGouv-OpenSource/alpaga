import { describe, expect, it } from "vitest";
import {
  CHAT,
  type EtatCoque,
  ONGLET_CHAT,
  SANS_ONGLET,
  aUneVue,
  annonceEpingle,
  annonceFermeture,
  apresActivation,
  apresEpingle,
  apresFermeture,
  apresFin,
  apresOuverture,
  barreVisible,
  chatRecouvert,
  detailSansAlerte,
  geste,
  nomDeLOnglet,
  nomDuChat,
  nomEpingler,
  nomFermer,
  ongletActif,
  ongletDuRang,
  pastille,
  titreDeFenetre,
  voisin,
} from "./onglets";
import { STUDIO_EN_COURS, SCENARIOS, depart, notes, scenarioDe, studioVide } from "./simulation";

const avec = (actif: string, ...autres: EtatCoque["onglets"]): EtatCoque => ({ onglets: [ONGLET_CHAT, ...autres], actif });
const ids = (etat: EtatCoque) => etat.onglets.map((o) => o.id);

describe("barre d'onglets : ce qu'elle montre", () => {
  it("n'existe que s'il y a un autre onglet que le chat", () => {
    expect(barreVisible(SANS_ONGLET)).toBe(false);
    expect(barreVisible({ onglets: [ONGLET_CHAT], actif: CHAT })).toBe(false);
    expect(barreVisible(avec(CHAT, studioVide()))).toBe(true);
    expect(barreVisible(avec("studio", STUDIO_EN_COURS))).toBe(true);
  });

  it("le chat n'est recouvert que par un autre onglet devant, vide ou non", () => {
    expect(chatRecouvert(SANS_ONGLET)).toBe(false);
    expect(chatRecouvert(avec(CHAT, STUDIO_EN_COURS))).toBe(false);
    expect(chatRecouvert(avec("studio", STUDIO_EN_COURS))).toBe(true);
    expect(chatRecouvert(avec("studio", studioVide()))).toBe(true);
    // Un onglet devant qui n'existe pas : c'est le chat.
    expect(ongletActif(avec("disparu", STUDIO_EN_COURS)).id).toBe(CHAT);
    expect(chatRecouvert(avec("disparu", STUDIO_EN_COURS))).toBe(false);
  });

  it("un onglet vide n'a pas de vue du moteur, le chat non plus", () => {
    expect(aUneVue(STUDIO_EN_COURS)).toBe(true);
    expect(aUneVue(studioVide())).toBe(false);
    expect(aUneVue(ONGLET_CHAT)).toBe(false);
  });

  it("le chat est le premier onglet, sans fermeture ni épingle", () => {
    for (const scenario of SCENARIOS) {
      const etat = depart(scenario);
      expect(etat.onglets[0]).toEqual(ONGLET_CHAT);
      expect(ids(etat).filter((id) => id === CHAT)).toHaveLength(1);
      expect(new Set(ids(etat)).size).toBe(etat.onglets.length);
    }
    expect(ONGLET_CHAT.fermable || ONGLET_CHAT.epinglable).toBe(false);
  });

  it("le titre de la fenêtre suit l'onglet devant", () => {
    expect(titreDeFenetre("Studio")).toBe("Studio – Alpaga");
  });
});

describe("barre d'onglets : les noms dits", () => {
  it("le chat dit ses non-lus et sa marque d'attention en mots", () => {
    expect(nomDuChat(0)).toBe("Chat");
    expect(nomDuChat(1)).toBe("Chat, 1 conversation non lue");
    expect(nomDuChat(7)).toBe("Chat, 7 conversations non lues");
    expect(nomDuChat(0, true)).toBe("Chat, une demande vous attend");
    expect(nomDuChat(3, true)).toBe("Chat, 3 conversations non lues, une demande vous attend");
  });

  it("un onglet dit son titre entier, son état, sa pastille et son épingle", () => {
    expect(nomDeLOnglet(STUDIO_EN_COURS)).toBe("Studio, en cours, micro ouvert");
    expect(nomDeLOnglet(studioVide())).toBe("Studio, épinglé");
    const long = notes(1, "Notes de la réunion d’équipe du lundi", { pastille: 3, epingle: true });
    expect(nomDeLOnglet(long)).toBe("Notes de la réunion d’équipe du lundi, 3 nouveautés, épinglé");
    expect(nomDeLOnglet(notes(2, "Mémo", { pastille: 1 }))).toBe("Mémo, 1 nouveauté");
  });

  it("une alerte se dit une fois, même si le détail la porte déjà", () => {
    const alerte = "une piste muette";
    expect(nomDeLOnglet({ ...STUDIO_EN_COURS, alerte })).toBe("Studio, en cours, micro ouvert, une piste muette");
    const detail = "en cours, micro ouvert, une piste muette";
    expect(nomDeLOnglet({ ...STUDIO_EN_COURS, alerte, detail })).toBe(`Studio, ${detail}`);
  });

  it("l'alerte a sa place dans l'onglet : le détail ne la répète pas", () => {
    const alerte = "une piste muette";
    const detail = "en cours, micro ouvert, une piste muette";
    expect(detailSansAlerte({ ...STUDIO_EN_COURS, alerte, detail })).toBe("en cours, micro ouvert");
    expect(detailSansAlerte({ ...STUDIO_EN_COURS, alerte, detail: alerte })).toBeNull();
    expect(detailSansAlerte(STUDIO_EN_COURS)).toBe("en cours, micro ouvert");
    expect(detailSansAlerte({ ...STUDIO_EN_COURS, alerte, detail: null })).toBeNull();
  });

  it("fermer dit ce que cela entraîne, avant et après", () => {
    expect(nomFermer(STUDIO_EN_COURS)).toBe("Fermer l’onglet Studio et arrêter");
    expect(nomFermer(studioVide())).toBe("Fermer l’onglet Studio");
    expect(annonceFermeture(STUDIO_EN_COURS)).toBe("Onglet Studio fermé, enregistrement arrêté.");
    expect(annonceFermeture(studioVide())).toBe("Onglet Studio fermé.");
  });

  it("épingler se nomme par son geste, l'état pressé dit le reste", () => {
    expect(nomEpingler(STUDIO_EN_COURS)).toBe("Épingler l’onglet Studio");
    expect(annonceEpingle(STUDIO_EN_COURS, true)).toContain("Onglet Studio épinglé");
    expect(annonceEpingle(STUDIO_EN_COURS, false)).toBe("Onglet Studio désépinglé.");
  });

  it("la pastille montre le compte, plafonné", () => {
    expect(pastille(0)).toBeNull();
    expect(pastille(-1)).toBeNull();
    expect(pastille(7)).toBe("7");
    expect(pastille(99)).toBe("99");
    expect(pastille(100)).toBe("99+");
  });
});

describe("barre d'onglets : le clavier", () => {
  it("les flèches tournent entre les onglets, Début et Fin vont aux bouts", () => {
    expect(voisin(0, "ArrowRight", 2)).toBe(1);
    expect(voisin(1, "ArrowRight", 2)).toBe(0);
    expect(voisin(0, "ArrowLeft", 2)).toBe(1);
    expect(voisin(1, "Home", 3)).toBe(0);
    expect(voisin(0, "End", 3)).toBe(2);
    expect(voisin(11, "ArrowRight", 12)).toBe(0);
  });

  it("les autres touches ne sont pas pour la barre", () => {
    expect(voisin(0, "Tab", 2)).toBeNull();
    expect(voisin(0, "Enter", 2)).toBeNull();
    expect(voisin(0, "ArrowDown", 2)).toBeNull();
    expect(voisin(0, "ArrowRight", 0)).toBeNull();
  });

  it("⌘1 à ⌘9 désignent les onglets dans l'ordre de la barre, le chat d'abord", () => {
    const etat = depart("cinq");
    expect(ongletDuRang(etat, 1)?.id).toBe(CHAT);
    expect(ongletDuRang(etat, 2)?.id).toBe("studio");
    expect(ongletDuRang(etat, 5)?.id).toBe("notes-3");
    expect(ongletDuRang(etat, 6)).toBeNull();
    expect(ongletDuRang(etat, 0)).toBeNull();
  });
});

describe("barre d'onglets : ce qui change", () => {
  const cinq = depart("cinq");

  it("activer ne change que l'onglet devant, et seulement pour un onglet qui existe", () => {
    expect(apresActivation(cinq, "notes-2").actif).toBe("notes-2");
    expect(ids(apresActivation(cinq, "notes-2"))).toEqual(ids(cinq));
    expect(apresActivation(cinq, "disparu")).toBe(cinq);
  });

  it("fermer l'onglet devant met son voisin de gauche devant", () => {
    const etat = apresActivation(cinq, "notes-2");
    const suite = apresFermeture(etat, "notes-2");
    expect(ids(suite)).toEqual([CHAT, "studio", "notes-1", "notes-3"]);
    expect(suite.actif).toBe("notes-1");
    // Le premier après le chat : le chat, en dernier recours.
    expect(apresFermeture(cinq, "studio").actif).toBe(CHAT);
  });

  it("fermer un autre onglet laisse l'onglet devant, et l'ordre des autres", () => {
    const suite = apresFermeture(cinq, "notes-1");
    expect(suite.actif).toBe("studio");
    expect(ids(suite)).toEqual([CHAT, "studio", "notes-2", "notes-3"]);
  });

  it("fermer un onglet épinglé le ferme aussi ; le dernier emporte la barre", () => {
    const seul = avec("studio", studioVide());
    expect(seul.onglets[1].epingle).toBe(true);
    expect(apresFermeture(seul, "studio")).toBe(SANS_ONGLET);
    expect(barreVisible(apresFermeture(seul, "studio"))).toBe(false);
  });

  it("le chat ne se ferme pas, ni un onglet absent", () => {
    expect(apresFermeture(cinq, CHAT)).toBe(cinq);
    expect(apresFermeture(cinq, "disparu")).toBe(cinq);
  });

  it("épingler ne touche que cet onglet, s'il est épinglable", () => {
    const suite = apresEpingle(cinq, "notes-3", true);
    expect(suite.onglets.find((o) => o.id === "notes-3")?.epingle).toBe(true);
    expect(suite.actif).toBe(cinq.actif);
    expect(apresEpingle(suite, "notes-3", false).onglets.find((o) => o.id === "notes-3")?.epingle).toBe(false);
    expect(apresEpingle(cinq, CHAT, true).onglets[0].epingle).toBe(false);
  });

  it("arrêter dans la page d'un onglet épinglé le ramène à l'état vide, à sa place", () => {
    const vide = { phrase: "Aucune séance en cours.", actions: [] };
    const epingle = avec("studio", { ...STUDIO_EN_COURS, epingle: true }, notes(1, "Mémo"));
    const suite = apresFin(epingle, "studio", vide);
    expect(ids(suite)).toEqual([CHAT, "studio", "notes-1"]);
    expect(suite.actif).toBe("studio");
    const onglet = suite.onglets[1];
    expect(onglet).toMatchObject({ etat: "vide", detail: null, fermeture: null, alerte: null, epingle: true, vide });
    expect(aUneVue(onglet)).toBe(false);
    expect(nomFermer(onglet)).toBe("Fermer l’onglet Studio");
  });

  it("arrêter dans la page d'un onglet non épinglé le ferme", () => {
    const suite = apresFin(avec("studio", STUDIO_EN_COURS), "studio", null);
    expect(suite).toBe(SANS_ONGLET);
  });

  it("un seul exemplaire : ouvrir ce qui est déjà ouvert est refusé", () => {
    expect(apresOuverture(avec(CHAT, STUDIO_EN_COURS), STUDIO_EN_COURS)).toBeNull();
  });

  it("ouvrir la page d'un onglet vide le garde à sa place, épinglé, et le met devant", () => {
    const etat = avec(CHAT, studioVide(), notes(1, "Mémo"));
    const suite = apresOuverture(etat, STUDIO_EN_COURS);
    expect(suite && ids(suite)).toEqual([CHAT, "studio", "notes-1"]);
    expect(suite?.actif).toBe("studio");
    expect(suite?.onglets[1]).toMatchObject({ etat: "occupe", epingle: true });
  });

  it("le premier onglet ouvert fait naître la barre, avec le chat en tête", () => {
    const suite = apresOuverture(SANS_ONGLET, STUDIO_EN_COURS);
    expect(suite && ids(suite)).toEqual([CHAT, "studio"]);
    expect(suite?.actif).toBe("studio");
  });
});

describe("simulation", () => {
  it("le scénario se lit dans l'adresse", () => {
    expect(scenarioDe("")).toBeNull();
    expect(scenarioDe("?mac")).toBeNull();
    expect(scenarioDe("?onglets")).toBe("studio");
    expect(scenarioDe("?mac&onglets=douze")).toBe("douze");
    expect(scenarioDe("?onglets=inconnu")).toBe("studio");
  });

  it("douze onglets, un onglet épinglé vide, deux actions proposées", () => {
    expect(depart("douze").onglets).toHaveLength(12);
    expect(depart("cinq").onglets).toHaveLength(5);
    expect(depart("epingle").onglets[1]).toMatchObject({ etat: "vide", epingle: true });
    expect(depart("epingle").onglets[1].vide?.actions).toEqual([]);
    expect(depart("seances").onglets[1].vide?.actions).toHaveLength(2);
  });
});

describe("touches des onglets sous Windows", () => {
  const touche = (key: string, code: string, plus = {}) =>
    ({ key, code, ctrlKey: true, shiftKey: false, altKey: false, metaKey: false, ...plus });
  const etat = avec("studio", STUDIO_EN_COURS, notes(2, "Notes"));
  const dernier = etat.onglets[2].id;

  it("Ctrl+Tab et Ctrl+Maj+Tab tournent", () => {
    expect(geste(touche("Tab", "Tab"), etat)).toEqual({ activer: dernier });
    expect(geste(touche("Tab", "Tab", { shiftKey: true }), etat)).toEqual({ activer: CHAT });
    expect(geste(touche("Tab", "Tab"), { ...etat, actif: dernier })).toEqual({ activer: CHAT });
  });

  it("Ctrl+1 à Ctrl+9 vont à un onglet, aussi sur un clavier français", () => {
    expect(geste(touche("1", "Digit1"), etat)).toEqual({ activer: CHAT });
    expect(geste(touche("é", "Digit2"), etat)).toEqual({ activer: "studio" });
    expect(geste(touche("9", "Digit9"), etat)).toBe("rien");
  });

  it("Ctrl+W ferme l'onglet devant, jamais le chat", () => {
    expect(geste(touche("w", "KeyW"), etat)).toEqual({ fermer: "studio" });
    expect(geste(touche("w", "KeyW"), { ...etat, actif: CHAT })).toBe("rien");
  });

  it("laisse au chat ses touches, et toutes sans autre onglet", () => {
    for (const [key, code] of [["k", "KeyK"], ["f", "KeyF"], ["b", "KeyB"], [",", "Comma"], ["/", "Slash"], ["q", "KeyQ"], ["0", "Digit0"]])
      expect(geste(touche(key, code), etat)).toBeNull();
    expect(geste(touche("1", "Digit1", { altKey: true }), etat)).toBeNull();
    expect(geste(touche("W", "KeyW", { shiftKey: true }), etat)).toBeNull();
    expect(geste(touche("Tab", "Tab", { ctrlKey: false }), etat)).toBeNull();
    expect(geste(touche("Tab", "Tab"), SANS_ONGLET)).toBeNull();
  });
});
