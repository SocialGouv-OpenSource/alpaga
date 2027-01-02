// @vitest-environment jsdom
//
// « Envoyer plus tard » (#1776) : la fenêtre, la zone de saisie qui se vide une fois le message
// rangé, et la liste des messages programmés. Données fictives uniquement.

import { act, type ReactNode } from "react";
import { createRoot, type Root } from "react-dom/client";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { mondayAtNine, tomorrowAtNine } from "../lib/format";
import {
  askLogout,
  askSendLater,
  canSendLater,
  editScheduled,
  enterDemo,
  getState,
  openPanel,
  reminderWhen,
  send,
  setDraft,
  setState,
  tlKey,
} from "../lib/store";
import type { BackendEvents, Scheduled, ScheduledFate } from "../lib/types";
import { Composer } from "./Composer";
import { Modals } from "./Dialogs";
import { RightPanel } from "./RightPanel";

const faux = vi.hoisted(() => {
  // jsdom ne l’a pas ; le thème la lit dès son chargement.
  window.matchMedia = ((query: string) => ({ matches: false, media: query, addEventListener: () => {} })) as unknown as typeof window.matchMedia;
  return { refus: "", renvois: [] as unknown[][], liste: null as Scheduled[] | null, ajoutes: [] as unknown[], envoyes: [] as string[], poignees: null as unknown };
});

vi.mock("../lib/demo", async (original) => {
  const demo = await original<typeof import("../lib/demo")>();
  return {
    ...demo,
    createDemoBackend: () => {
      const backend = demo.createDemoBackend();
      const { scheduledAdd, sendMessage, scheduledRemove, scheduledSendNow: envoyer, on } = backend;
      backend.on = (handlers) => {
        faux.poignees = handlers;
        return on(handlers);
      };
      backend.scheduledAdd = async (message) => {
        if (faux.refus) throw new Error(faux.refus);
        faux.ajoutes.push(message);
        return scheduledAdd(message);
      };
      backend.scheduledRemove = async (key) => {
        if (faux.refus) throw new Error(faux.refus);
        return scheduledRemove(key);
      };
      const { scheduledList } = backend;
      backend.scheduledList = async () => faux.liste ?? scheduledList();
      backend.scheduledSendNow = async (...args) => {
        faux.renvois.push(args);
        if (faux.refus) throw new Error(faux.refus);
        return envoyer.apply(backend, args);
      };
      const { sendEmote } = backend;
      backend.sendEmote = async (...args) => {
        if (faux.refus) throw new Error(faux.refus);
        return sendEmote(...args);
      };
      backend.sendMessage = async (...args) => {
        if (faux.refus) throw new Error(faux.refus);
        faux.envoyes.push(args[2]);
        return sendMessage(...args);
      };
      return backend;
    },
  };
});

const SALON = "general";
const ZONE = tlKey(SALON, null);
let container: HTMLDivElement;
let root: Root;

const attendre = (ms: number) => act(() => vi.advanceTimersByTimeAsync(ms));
const afficher = (vue: ReactNode) => act(async () => root.render(vue));
const bouton = (nom: string) => [...container.querySelectorAll("button")].find((b) => b.textContent === nom);
const cliquer = async (nom: string) => {
  await act(async () => bouton(nom)!.click());
  await attendre(1_000);
};
const ecrire = (texte: string) => act(async () => setDraft(ZONE, texte));

beforeEach(async () => {
  (globalThis as { IS_REACT_ACT_ENVIRONMENT?: boolean }).IS_REACT_ACT_ENVIRONMENT = true;
  Element.prototype.scrollIntoView ??= () => {};
  // jsdom n’a pas `CSS.escape`.
  vi.stubGlobal("CSS", { escape: (texte: string) => texte });
  // Vendredi 1er janvier 2027.
  vi.useFakeTimers({ now: new Date(2027, 0, 1, 15, 0) });
  Object.assign(faux, { refus: "", renvois: [], liste: null, ajoutes: [], envoyes: [] });
  container = document.createElement("div");
  document.body.append(container);
  root = createRoot(container);
  await act(async () => {
    const demo = enterDemo();
    await vi.advanceTimersByTimeAsync(2_000);
    await demo;
    setDraft(ZONE, "");
  });
});

afterEach(async () => {
  await act(async () => root.unmount());
  container.remove();
  vi.unstubAllGlobals();
  vi.useRealTimers();
});

it("le message se range pour lundi, avec ses mentions, et la zone de saisie se vide", async () => {
  await ecrire("Bonjour @Marie Lefèvre, on en parle ?");
  await act(async () => setState({ mentionRefs: { [ZONE]: [{ label: "@Marie Lefèvre", userId: "@ml:demo" }] } }));
  await act(async () => askSendLater(SALON, null));
  await afficher(<Modals />);
  expect(container.textContent).toContain("Alpaga doit être ouvert et l’ordinateur allumé");
  await cliquer("Lundi à 9 h");
  expect(faux.ajoutes).toHaveLength(1);
  expect(faux.ajoutes[0]).toMatchObject({
    roomId: SALON,
    text: "Bonjour @Marie Lefèvre, on en parle ?",
    mentions: { userIds: ["@ml:demo"] },
    at: mondayAtNine(),
  });
  expect(getState()).toMatchObject({ modal: null, toast: "Message programmé le 4 janvier à 09:00." });
  expect(getState().drafts[ZONE] ?? "").toBe("");
  expect(faux.envoyes).toEqual([]);
});

it("refusé, le texte reste dans la zone de saisie", async () => {
  faux.refus = "Cette heure est déjà passée.";
  await ecrire("Bonjour");
  await act(async () => askSendLater(SALON, null));
  await afficher(<Modals />);
  await cliquer("Demain à 9 h");
  expect(getState().drafts[ZONE]).toBe("Bonjour");
  expect(getState()).toMatchObject({ modal: "send-later", scheduled: [] });
  expect(getState().toast).toContain("Cette heure est déjà passée.");
});

it("ni un texte vide ni une commande ne se programment", async () => {
  const possible = async (texte: string) => {
    await ecrire(texte);
    return canSendLater(getState(), ZONE);
  };
  expect(await possible("  ")).toBe(false);
  expect(await possible("/leave")).toBe(false);
  expect(await possible("/inconnue")).toBe(false);
  expect(await possible("//leave")).toBe(true);
  expect(await possible("Bonjour")).toBe(true);
});

it("l’heure dit l’année quand ce n’est pas celle en cours (#1987)", () => {
  const quand = (...date: [number, number, number]) => reminderWhen(new Date(...date, 10, 30).getTime());
  expect(quand(2027, 0, 1)).toBe("à 10:30");
  expect(quand(2027, 11, 31)).toBe("le 31 décembre à 10:30");
  expect(quand(2096, 0, 2)).toBe("le 2 janvier 2096 à 10:30");
  // Un rappel manqué l’an dernier.
  expect(quand(2026, 11, 30)).toBe("le 30 décembre 2026 à 10:30");
  // Demain reste demain, même l’an prochain.
  const [saintSylvestre, jourDeLAn] = [new Date(2027, 11, 31, 9), new Date(2028, 0, 1, 10, 30)];
  expect(reminderWhen(jourDeLAn.getTime(), saintSylvestre.getTime())).toBe("demain à 10:30");
});

const programme = (fate: ScheduledFate, reason: string | null = null): Scheduled => ({
  key: "p1",
  roomId: SALON,
  roomName: "#général",
  threadRoot: null,
  text: "Compte rendu",
  html: null,
  markdown: "Compte rendu",
  mentions: null,
  reply: null,
  at: tomorrowAtNine(),
  fate,
  reason,
  roomConfirmed: false,
  asksRoom: false,
});

it("la liste dit pourquoi un message n’est pas parti", async () => {
  await act(async () => openPanel("scheduled"));
  await afficher(<RightPanel />);
  const etat = async (m: Scheduled) => {
    await act(async () => (faux.poignees as BackendEvents).scheduledMessages([m]));
    return container.querySelector(".scheduled-fate")!;
  };
  expect((await etat(programme("waiting"))).textContent).toBe("Envoi demain à 09:00.");
  const manque = await etat(programme("missed"));
  expect(manque.textContent).toContain("Alpaga était fermé ou sans réseau à l’heure prévue");
  expect(manque.classList.contains("late")).toBe(true);
  expect((await etat(programme("refused", "salon introuvable"))).textContent).toContain("salon introuvable");
  expect((await etat(programme("doubtful"))).textContent).toContain("Vérifiez dans la conversation");
  for (const fate of ["sending", "retrying"] as const) {
    expect((await etat(programme(fate))).textContent).toBe("Envoi en cours…");
    expect(bouton("Modifier")!.disabled).toBe(true);
  }
});

it("le nom de chaque bouton dit de quel message il s’agit (#1983)", async () => {
  const autres: Partial<Scheduled>[] = [
    { key: "p2", at: mondayAtNine() },
    { key: "p3", threadRoot: "$fil" },
    // Un canal quitté depuis : le nom gardé avec le message.
    { key: "p4", roomId: "quitte", roomName: "#archives" },
    // Même canal, même heure que p1.
    { key: "p5", text: "Ordre du jour" },
  ];
  const tous = [programme("waiting"), ...autres.map((autre) => ({ ...programme("waiting"), ...autre }))];
  await act(async () => (faux.poignees as BackendEvents).scheduledMessages(tous));
  await act(async () => openPanel("scheduled"));
  await afficher(<RightPanel />);
  const boutons = [...container.querySelectorAll(".scheduled button")];
  const noms = boutons.map((b) => b.getAttribute("aria-label")!);
  expect(noms).toHaveLength(15);
  expect(new Set(noms).size).toBe(15);
  // Commande vocale : le nom commence par le texte affiché.
  for (const b of boutons) expect(b.getAttribute("aria-label")!.startsWith(`${b.textContent} `)).toBe(true);
  expect(noms.filter((nom) => nom.startsWith("Supprimer"))).toEqual([
    "Supprimer le message pour #général, demain à 09:00 : Compte rendu",
    "Supprimer le message pour #général, le 4 janvier à 09:00",
    "Supprimer le message pour #général, dans un fil, demain à 09:00",
    "Supprimer le message pour #archives, demain à 09:00",
    "Supprimer le message pour #général, demain à 09:00 : Ordre du jour",
  ]);
});

const montrer = async (m: Scheduled) => {
  await act(async () => (faux.poignees as BackendEvents).scheduledMessages([m]));
  await act(async () => openPanel("scheduled"));
  await afficher(
    <>
      <RightPanel />
      <Modals />
    </>,
  );
};

it("« Supprimer » est annoncé une fois fait ; refusé, l’erreur seule (#1984)", async () => {
  const supprimer = async () => {
    await act(async () => setState({ spoken: null, toast: null }));
    await act(async () => bouton("Supprimer")!.click());
    await attendre(200);
  };
  await montrer(programme("waiting"));
  faux.refus = "Message non supprimé.";
  await supprimer();
  expect(getState()).toMatchObject({ spoken: null, toast: faux.refus });
  expect(getState().scheduled).toHaveLength(1);

  faux.refus = "";
  await supprimer();
  expect(getState()).toMatchObject({ spoken: "Message programmé supprimé.", toast: null });
  expect(getState().scheduled).toEqual([]);
});

it("« Envoyer maintenant » qui échoue le dit dans la page", async () => {
  await montrer(programme("missed"));
  faux.refus = "Message non envoyé : le serveur ne répond pas.";
  faux.liste = [programme("missed")];
  await cliquer("Envoyer maintenant");
  expect(faux.renvois).toEqual([["p1", false, false]]);
  expect(getState().toast).toBe(faux.refus);
  expect(getState().scheduled).toHaveLength(1);
});

it("peut-être déjà envoyé, le renvoyer se confirme", async () => {
  await montrer(programme("doubtful"));
  await cliquer("Envoyer maintenant");
  expect(container.querySelector("[role=alertdialog]")!.textContent).toMatch(/peut-être déjà parti.*deux fois.*Compte rendu/);
  await cliquer("Annuler");
  expect(faux.renvois).toEqual([]);
  await cliquer("Envoyer maintenant");
  await cliquer("Renvoyer");
  expect(faux.renvois).toEqual([["p1", true, false]]);
  expect(getState().modal).toBe(null);
});

it("« @room » à confirmer : la page le demande quand le moteur le dit, et seulement alors", async () => {
  const tous = { ...programme("missed"), mentions: { plain: "@room", userIds: [], room: true } };
  // Sans le droit de prévenir le canal, ou ce droit pas encore lu : le moteur envoie, rien à demander.
  await montrer(tous);
  await cliquer("Envoyer maintenant");
  expect(getState().modal).toBe(null);
  expect(faux.renvois).toEqual([["p1", false, false]]);

  // Le moteur demande : la question, à la place de l’échec.
  await act(async () => (faux.poignees as BackendEvents).scheduledMessages([tous]));
  Object.assign(faux, { refus: "à confirmer", liste: [{ ...tous, asksRoom: true }] });
  await cliquer("Envoyer maintenant");
  expect(getState()).toMatchObject({ modal: "notify-room" });
  expect(getState().toast).not.toBe("à confirmer");
  faux.refus = "";
  await cliquer("Envoyer");
  expect(faux.renvois[faux.renvois.length - 1]).toEqual(["p1", false, true]);

  // Douteux, et « @room » à confirmer : les deux questions, chacune avec sa réponse.
  await act(async () => (faux.poignees as BackendEvents).scheduledMessages([{ ...tous, fate: "doubtful", asksRoom: true }]));
  await cliquer("Envoyer maintenant");
  await cliquer("Renvoyer");
  expect(getState().modal).toBe("notify-room");
  expect(faux.renvois).toHaveLength(3);
  await cliquer("Envoyer");
  expect(faux.renvois[faux.renvois.length - 1]).toEqual(["p1", true, true]);
});

it("« Modifier » le reprend avant ce qui est déjà écrit ; « Envoyer maintenant » l’envoie une fois", async () => {
  await ecrire("Compte rendu");
  await act(async () => askSendLater(SALON, null));
  await afficher(<Modals />);
  await cliquer("Demain à 9 h");
  await ecrire("Autre chose");
  await act(async () => openPanel("scheduled"));
  await afficher(<RightPanel />);
  await cliquer("Modifier");
  expect(getState().drafts[ZONE]).toMatch(/^Compte rendu\s+Autre chose$/);
  expect(getState().scheduled).toEqual([]);

  await act(async () => askSendLater(SALON, null));
  await afficher(<Modals />);
  await cliquer("Demain à 9 h");
  if (getState().rhs?.kind !== "scheduled") await act(async () => openPanel("scheduled"));
  await afficher(<RightPanel />);
  await cliquer("Envoyer maintenant");
  expect(faux.envoyes).toHaveLength(1);
  expect(getState().scheduled).toEqual([]);
});

describe("« Modifier » un message peut-être déjà parti (#1962)", () => {
  const RAPPEL = /peut-être déjà parti.*Vérifiez dans la conversation/;
  const saisie = () => container.querySelector(".composer")!.textContent;
  const modifier = async (fate: ScheduledFate) => {
    await act(async () => (faux.poignees as BackendEvents).scheduledMessages([programme(fate)]));
    await act(async () => openPanel("scheduled"));
    await afficher(
      <>
        <RightPanel />
        <Composer draftKey={ZONE} roomId={SALON} label="Message" placeholder="" onSend={(texte) => void send(SALON, null, texte)} />
      </>,
    );
    faux.liste = [];
    await cliquer("Modifier");
    expect(getState().drafts[ZONE]).toBe("Compte rendu");
  };

  it("la zone de saisie le rappelle et l’annonce, même retouchée, jusqu’au texte effacé", async () => {
    await modifier("doubtful");
    expect(saisie()).toMatch(RAPPEL);
    expect(getState().spoken).toMatch(RAPPEL);
    await ecrire("Compte rendu corrigé");
    expect(saisie()).toMatch(RAPPEL);
    await ecrire("");
    expect(saisie()).not.toMatch(RAPPEL);
    await ecrire("Autre chose");
    expect(saisie()).not.toMatch(RAPPEL);
  });

  it("refusé, il revient avec son rappel ; envoyé, le rappel part", async () => {
    await modifier("doubtful");
    const envoyer = async () => {
      await act(async () => void send(SALON, null, getState().drafts[ZONE]));
      await attendre(1_000);
    };
    faux.refus = "le serveur ne répond pas";
    await envoyer();
    expect(getState().drafts[ZONE]).toBe("Compte rendu");
    expect(saisie()).toMatch(RAPPEL);
    faux.refus = "";
    await envoyer();
    expect(faux.envoyes).toEqual(["Compte rendu"]);
    expect(saisie()).not.toMatch(RAPPEL);
  });

  it("changé en « /me » et refusé, il revient aussi avec son rappel", async () => {
    await modifier("doubtful");
    await ecrire("/me relit le compte rendu");
    faux.refus = "le serveur ne répond pas";
    await act(async () => void send(SALON, null, getState().drafts[ZONE]));
    await attendre(1_000);
    expect(getState().toast).toContain(faux.refus);
    expect(getState().drafts[ZONE]).toBe("/me relit le compte rendu");
    expect(saisie()).toMatch(RAPPEL);
  });

  it("le moteur l’a essayé pendant l’ouverture du canal : le rappel vient quand même", async () => {
    await act(async () => (faux.poignees as BackendEvents).scheduledMessages([programme("doubtful")]));
    await act(async () => void editScheduled(programme("waiting")));
    await attendre(1_000);
    expect(getState().maybeSent).toEqual({ [ZONE]: true });
  });

  it.each(["waiting", "missed", "refused"] as const)("pas de rappel pour un message « %s »", async (fate) => {
    await modifier(fate);
    expect(saisie()).not.toMatch(RAPPEL);
    expect(getState().maybeSent).toEqual({});
  });
});

it("déjà parti, il ne revient pas dans la zone de saisie", async () => {
  await act(async () => (faux.poignees as BackendEvents).scheduledMessages([programme("waiting")]));
  await act(async () => openPanel("scheduled"));
  await afficher(<RightPanel />);
  faux.refus = "Ce message est déjà parti.";
  await cliquer("Modifier");
  expect(getState().drafts[ZONE] ?? "").toBe("");
  expect(getState().toast).toBe("Ce message est déjà parti.");
});

it("« @room » dans un grand canal : la question se pose en programmant, et « Annuler » garde le texte", async () => {
  await afficher(<Modals />);
  await ecrire("@room point à 10 h");
  const programmer = async () => {
    await act(async () => askSendLater(SALON, null));
    await cliquer("Lundi à 9 h");
  };
  await programmer();
  expect(getState().modal).toBe("notify-room");
  expect(container.textContent).toMatch(/Prévenir les \S+ membres de/);
  expect(container.textContent).toMatch(/ce message enverra une notification à tout le canal le 4 janvier/);
  await cliquer("Annuler");
  expect(faux.ajoutes).toEqual([]);
  expect(getState().drafts[ZONE]).toBe("@room point à 10 h");

  // Refusé après la confirmation : la fenêtre de l’heure revient, pour réessayer.
  await programmer();
  faux.refus = "Cette heure est déjà passée.";
  await cliquer("Programmer");
  expect(getState().modal).toBe("send-later");
  expect(getState().drafts[ZONE]).toBe("@room point à 10 h");

  faux.refus = "";
  await cliquer("Lundi à 9 h");
  await cliquer("Programmer");
  expect(faux.ajoutes).toMatchObject([{ roomId: SALON, markdown: "@room point à 10 h", mentions: { room: true }, at: mondayAtNine(), roomConfirmed: true }]);
  expect(faux.envoyes).toEqual([]);
  expect(getState()).toMatchObject({ modal: null, roomNotice: null });
  expect(getState().drafts[ZONE] ?? "").toBe("");
});

it("se déconnecter demande d’abord s’il reste un message programmé (#1912)", async () => {
  await montrer(programme("waiting"));
  await ecrire("Brouillon");
  await act(async () => askLogout());
  const question = () => container.querySelector("[role=alertdialog]")?.textContent ?? "";
  expect(question()).toMatch(/1 message programmé ne partira pas\. La déconnexion l’efface de cet appareil, avec 1 brouillon\./);

  await cliquer("Annuler");
  expect(getState()).toMatchObject({ modal: null, session: { kind: "ready" } });

  // Son panneau est déjà ouvert : il le reste.
  await act(async () => askLogout());
  await cliquer("Voir le message");
  expect(getState()).toMatchObject({ modal: null, rhs: { kind: "scheduled" }, session: { kind: "ready" } });

  // Il part pendant que la question est ouverte.
  await act(async () => askLogout());
  await act(async () => setState({ scheduled: [] }));
  expect(question()).toContain("Vos messages programmés sont partis.");
  expect(bouton("Voir le message")).toBeUndefined();
  await cliquer("Quitter la démo");
  expect(getState().session.kind).toBe("loggedOut");
});

it("la question ne dit pas perdu un message peut-être déjà parti (#1912)", async () => {
  const question = async (...fates: ScheduledFate[]) => {
    await act(async () => setState({ scheduled: fates.map((fate, i) => ({ ...programme(fate), key: `p${i}` })) }));
    return container.querySelector("[role=alertdialog] p")?.textContent ?? "";
  };
  await montrer(programme("doubtful"));
  await act(async () => askLogout());
  for (const fate of ["doubtful", "sending", "retrying"] as const)
    expect(await question(fate), fate).toBe(
      "1 message programmé est peut-être déjà parti : vérifiez dans la conversation avant de le renvoyer. La déconnexion l’efface de cet appareil.",
    );
  for (const fate of ["waiting", "missed", "refused"] as const)
    expect(await question(fate), fate).toBe("1 message programmé ne partira pas. La déconnexion l’efface de cet appareil.");
  expect(await question("waiting", "doubtful", "missed", "sending")).toBe(
    "2 messages programmés ne partiront pas. 2 autres sont peut-être déjà partis : vérifiez dans la conversation avant de les renvoyer. La déconnexion les efface de cet appareil.",
  );
});

it("sans message programmé, se déconnecter ne demande rien, même avec un brouillon (#1912)", async () => {
  await ecrire("Brouillon");
  await act(async () => askLogout());
  expect(getState()).toMatchObject({ modal: null, session: { kind: "loggedOut" } });
});
