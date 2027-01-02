// @vitest-environment jsdom
// « Autre serveur » à l’écran de connexion (#1179) : un agent ne le voit jamais, et le mot de passe
// ne reste nulle part.

import { act } from "react";
import { createRoot, type Root } from "react-dom/client";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { Backend, SessionState } from "../lib/types";

const engine = vi.hoisted(() => ({
  /** Ce que le fichier du poste permet. */
  allowed: null as { adresse: string } | null,
  /** La commande échoue, comme dans une app plus ancienne. */
  broken: false,
  sent: [] as string[][],
  /** Les adresses ouvertes dans le navigateur, et comment la connexion finit. */
  browsed: [] as string[],
  ending: null as null | (() => void),
  /** Les serveurs Tchap demandés. */
  logins: [] as string[],
}));

vi.mock("../lib/links", async (original) => ({
  ...(await original<typeof import("../lib/links")>()),
  isTauri: () => true,
}));
vi.mock("../lib/tauri", () => ({
  createTauriBackend: (): Backend =>
    new Proxy(
      {
        mode: "tauri",
        otherServer: async () => {
          if (engine.broken) throw new Error("commande inconnue");
          return engine.allowed;
        },
        login: async (server: string) => void engine.logins.push(server),
        loginPassword: async (...args: string[]) => {
          engine.sent.push(args);
          throw "Identifiant ou mot de passe refusé par le serveur.";
        },
        loginBrowser: (address: string) => {
          engine.browsed.push(address);
          return new Promise<void>((_, reject) => {
            engine.ending = () => reject("Connexion annulée.");
          });
        },
      } as Record<string, unknown>,
      { get: (target, name: string) => (name in target ? target[name] : async () => undefined) },
    ) as unknown as Backend,
}));

const { LoginScreen, RecoveryScreen } = await import("./Welcome");
const { getState, setState } = await import("../lib/store");
const { DEFAULT_SERVER, TCHAP_SERVERS } = await import("../lib/servers");

const PASSWORD = "mot-de-passe-fictif";
let root: Root;
const text = () => document.body.textContent ?? "";
const button = (name: string) => [...document.querySelectorAll("button")].find((b) => b.textContent === name);
const field = (id: string) => document.getElementById(id) as HTMLInputElement;
const fill = (id: string, value: string) =>
  act(async () => {
    Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, "value")!.set!.call(field(id), value);
    field(id).dispatchEvent(new Event("input", { bubbles: true }));
  });

async function show() {
  document.body.innerHTML = "<div></div>";
  root = createRoot(document.body.firstElementChild!);
  await act(async () => root.render(<LoginScreen />));
}

describe("serveur Tchap retenu (#1336)", () => {
  beforeEach(() => {
    engine.allowed = null;
    engine.logins = [];
  });
  afterEach(async () => {
    await act(async () => root.unmount());
    localStorage.clear();
  });
  const connect = () => act(async () => button("Se connecter")!.click());

  it("la liste reprend le dernier serveur choisi, et la connexion y part", async () => {
    localStorage.setItem("alpaga.server", TCHAP_SERVERS[3].url);
    await show();
    expect(field("server").value).toBe(TCHAP_SERVERS[3].url);
    await connect();
    expect(engine.logins).toEqual([TCHAP_SERVERS[3].url]);
  });

  it("un serveur absent de la liste ne sert pas : la connexion part vers celui qui est affiché", async () => {
    localStorage.setItem("alpaga.server", "https://ancien.exemple.fr");
    await show();
    expect(field("server").value).toBe(DEFAULT_SERVER);
    await connect();
    expect(engine.logins).toEqual([DEFAULT_SERVER]);
    expect(localStorage.getItem("alpaga.server")).toBe(DEFAULT_SERVER);
  });
});

describe("autre serveur (#1179)", () => {
  beforeEach(() => {
    (globalThis as Record<string, unknown>).IS_REACT_ACT_ENVIRONMENT = true;
    Object.assign(engine, { allowed: null, broken: false, sent: [], browsed: [], ending: null });
    localStorage.clear();
  });
  afterEach(() => act(async () => root.unmount()));

  it("un agent ne voit que les serveurs Tchap", async () => {
    for (const broken of [false, true]) {
      engine.broken = broken;
      await show();
      expect(text()).toContain("Votre serveur Tchap");
      expect(text()).not.toContain("Autre serveur");
      expect(document.querySelector("input")).toBeNull();
      await act(async () => root.unmount());
    }
    await show();
  });

  it("permis par le poste : l’adresse proposée, puis le refus, sans garder le mot de passe", async () => {
    engine.allowed = { adresse: "https://matrix.exemple.test" };
    await show();
    await act(async () => button("Autre serveur")!.click());
    expect(field("other-server").value).toBe("https://matrix.exemple.test");
    expect(field("other-password").type).toBe("password");
    expect(button("Se connecter")!.disabled).toBe(true);
    await fill("other-user", "camille");
    await fill("other-password", PASSWORD);
    await act(async () => button("Se connecter")!.click());

    expect(engine.sent).toEqual([["https://matrix.exemple.test", "camille", PASSWORD]]);
    expect(document.querySelector('[role="alert"]')!.textContent).toContain("refusé par le serveur");
    expect(field("other-user").value).toBe("camille");
    expect(field("other-password").value).toBe("");
    expect(document.activeElement).toBe(field("other-password"));
    expect(JSON.stringify({ ...localStorage })).not.toContain(PASSWORD);
    expect(JSON.stringify(getState().session)).not.toContain(PASSWORD);

    await act(async () => button("Retour")!.click());
    expect(text()).toContain("Votre serveur Tchap");
  });

  it("par le navigateur (#1856) : l’adresse suffit, et un échec y ramène", async () => {
    engine.allowed = { adresse: "" };
    await show();
    await act(async () => button("Autre serveur")!.click());
    const browse = () => button("Se connecter par le navigateur")!;
    expect(browse().disabled).toBe(true);
    await fill("other-server", "https://matrix.exemple.test");
    await fill("other-password", PASSWORD);
    await act(async () => browse().click());
    expect(engine.browsed).toEqual(["https://matrix.exemple.test"]);
    expect(engine.sent).toEqual([]);
    expect(field("other-password").value).toBe("");
    expect(browse().disabled).toBe(true);

    // La page s’ouvre : l’écran d’attente remplace celui-ci, puis la personne annule.
    await act(async () => root.render(<p>En attente du navigateur…</p>));
    await act(async () => root.render(<LoginScreen error="Connexion annulée." />));
    await act(async () => engine.ending!());
    expect(field("other-server").value).toBe("https://matrix.exemple.test");
    expect(document.querySelector('[role="alert"]')!.textContent).toContain("Connexion annulée.");

    // De retour chez Tchap, ni cette erreur ni cette adresse ne restent.
    await act(async () => button("Retour")!.click());
    expect(text()).toContain("Votre serveur Tchap");
    expect(text()).not.toContain("Connexion annulée.");
    await act(async () => root.unmount());
    await show();
    expect(text()).toContain("Votre serveur Tchap");
  });

  it("par le navigateur, un refus avant la page se lit sur place", async () => {
    engine.allowed = { adresse: "https://matrix.exemple.test" };
    await show();
    await act(async () => button("Autre serveur")!.click());
    await act(async () => button("Se connecter par le navigateur")!.click());
    await act(async () => engine.ending!());
    expect(document.querySelector('[role="alert"]')!.textContent).toContain("Connexion annulée.");
    expect(button("Se connecter par le navigateur")!.disabled).toBe(false);
    expect(document.activeElement).toBe(field("other-server"));
    await act(async () => button("Retour")!.click());
  });
});

describe("vérification de la session (#1726)", () => {
  const ouvrir = async (otherServer: boolean) => {
    const session: SessionState = { kind: "needsRecovery", userId: "@a:exemple.test", otherServer };
    setState({ session, verification: null });
    document.body.innerHTML = "<div></div>";
    root = createRoot(document.body.firstElementChild!);
    await act(async () => root.render(<RecoveryScreen />));
  };
  /** Sans les espaces insécables, que `typographie.test.ts` garde. */
  const lu = () => text().replace(/\u00a0/g, " ");
  /** L’écran, puis l’attente de l’autre appareil, puis la saisie de la clé. */
  const textes = async () => {
    const accueil = lu();
    await act(async () => setState({ verification: { stage: "requested" } }));
    const attente = lu();
    await act(async () => setState({ verification: null }));
    await act(async () => button("Saisir ma clé de récupération")!.click());
    return { accueil, attente, cle: lu() };
  };
  afterEach(async () => {
    await act(async () => root.unmount());
    setState({ session: { kind: "loggedOut" }, verification: null });
  });

  it("hors de Tchap, aucun écran ne parle de Tchap", async () => {
    await ouvrir(true);
    const { accueil, attente, cle } = await textes();
    expect(accueil).toContain("une autre session de votre compte, par exemple Element");
    expect(attente).toContain("une autre session de votre compte, par exemple Element");
    expect(cle).toContain("Elle commence par « Es »");
    for (const ecran of [accueil, attente, cle]) expect(ecran).not.toContain("Tchap");
  });

  it("sur Tchap, les textes ne changent pas", async () => {
    await ouvrir(false);
    const { accueil, attente, cle } = await textes();
    expect(accueil).toContain("depuis un appareil où Tchap est déjà ouvert (votre téléphone, par exemple)");
    expect(attente).toContain("Ouvrez Tchap sur votre téléphone ou sur un autre ordinateur");
    expect(attente).toContain("Laissez Tchap ouvert sur l’autre appareil quelques secondes, puis renvoyez la demande.");
    expect(cle).toContain("Tchap vous l’a fait enregistrer quand vous avez activé la sauvegarde de vos messages. Elle commence par");
  });
});
