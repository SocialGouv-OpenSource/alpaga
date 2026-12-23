// Partager vers Alpaga depuis une autre app (#962), en mode démo. Le pont d'Android est
// simulé dans la page : ce qu'il décrit, et les octets qu'il rend. La copie elle-même
// (IncomingShares.kt) et la feuille de partage du téléphone se vérifient à la recette.
import type { Page } from "@playwright/test";
import { expect, ouvrirDemo, test } from "../outils";

interface Fichier {
  name: string;
  type: string;
  /** Contenu, ou « image » pour une vraie image dessinée dans la page. */
  contenu?: string;
  size?: number;
  refused?: string;
}
interface Partage {
  id: string;
  text?: string;
  files?: Fichier[];
  skipped?: number;
  /** Reçu il y a tant de minutes. */
  age?: number;
  replaced?: boolean;
  /** La copie a disparu : le pont ne rend plus rien. */
  perdu?: boolean;
}
interface Pont {
  attend: Partage | null;
  /** Ce qu'Android dit une seule fois, avant le partage qui attend. */
  perte?: "failed" | "interrupted";
  effaces: string[];
}

/** Pose le pont avant le chargement de la page, avec le partage qui attend déjà, s'il y en a un. */
const pont = (page: Page, partage: Partage | null) =>
  page.addInitScript((partage) => {
    const w = window as unknown as { pont: Pont; AlpagaAndroid: unknown };
    w.pont = { attend: partage, effaces: [] };
    const octets = (f: Fichier) => new TextEncoder().encode(f.contenu ?? "");
    w.AlpagaAndroid = {
      insets: () => JSON.stringify({ top: 0, right: 0, bottom: 0, left: 0, ime: false }),
      pendingShare: () => {
        const perte = w.pont.perte;
        delete w.pont.perte;
        if (perte) return JSON.stringify({ [perte]: true });
        const p = w.pont.attend;
        if (!p) return "";
        const files = (p.files ?? []).map((f) => ({ ...f, size: f.size ?? octets(f).length }));
        return JSON.stringify({ text: "", ...p, files, at: Date.now() - (p.age ?? 0) * 60_000, limit: 20 * 1024 * 1024 });
      },
      // Des morceaux de trois octets : la page doit les remettre bout à bout.
      readShare: (id: string, index: number, offset: number) => {
        const p = w.pont.attend;
        const f = p?.id === id && !p.perdu ? p.files?.[index] : undefined;
        return f ? btoa(String.fromCharCode(...octets(f).slice(offset, offset + 3))) : null;
      },
      dropShare: (id: string) => {
        w.pont.effaces.push(id);
        if (w.pont.attend?.id === id) w.pont.attend = null;
      },
    };
  }, partage);

/** Un partage arrive pendant qu'Alpaga est ouvert. */
const partager = (page: Page, partage: Partage) =>
  page.evaluate((partage) => {
    (window as unknown as { pont: Pont }).pont.attend = partage;
    dispatchEvent(new Event("alpaga-partage"));
  }, partage);

const effaces = (page: Page) => page.evaluate(() => (window as unknown as { pont: Pont }).pont.effaces);
const fenetre = (page: Page) => page.getByRole("dialog", { name: "Partager dans un canal" });
const choisir = (page: Page, nom: string) => fenetre(page).getByRole("option", { name: new RegExp(`^${nom}`) }).tap();
const general = (page: Page) => page.getByRole("region", { name: "#général" });

const NOTE: Fichier = { name: "../compte rendu.txt", type: "text/plain", contenu: "Bonjour à tous, voici le compte rendu." };

test("fichier et lien : le canal choisi, tout attend dans la zone de saisie, à la suite du brouillon ; rien ne part seul (#962)", async ({
  page,
  depart,
}) => {
  await pont(page, null);
  await ouvrirDemo(page, depart);
  await page.getByRole("button", { name: "général", exact: true }).tap();
  const canal = general(page);
  const saisie = canal.getByRole("textbox");
  await saisie.fill("Déjà écrit");
  const avant = await canal.locator(".msg[data-id]").count();

  await partager(page, { id: "a", text: "https://exemple.gouv.fr/page", files: [NOTE] });
  await expect(fenetre(page)).toBeVisible();
  // Le nom a perdu son chemin.
  await expect(fenetre(page).getByRole("list", { name: "Fichiers partagés" })).toContainText(/^compte rendu\.txt/);
  await expect(fenetre(page)).toContainText("https://exemple.gouv.fr/page");
  await expect(fenetre(page)).toContainText("Rien ne part tout de suite");
  expect(await effaces(page)).toEqual([]);
  await choisir(page, "#général");

  await expect(fenetre(page)).toHaveCount(0);
  await expect(canal.getByRole("list", { name: "Fichiers joints" })).toContainText("compte rendu.txt");
  await expect(saisie).toHaveValue("Déjà écrit\nhttps://exemple.gouv.fr/page");
  expect(await effaces(page)).toEqual(["a"]);
  await expect(canal.locator(".msg[data-id]")).toHaveCount(avant);

  // Le geste de l'agent : le fichier part, avec ses octets, puis le texte.
  await canal.getByRole("button", { name: "Envoyer" }).tap();
  await expect(canal.locator(".msg[data-id]")).toHaveCount(avant + 2);
  await expect(canal.locator(".msg[data-id]").nth(-2)).toContainText("compte rendu.txt");
  await expect(canal.locator(".msg[data-id]").last()).toContainText("exemple.gouv.fr/page");
});

test("fermer sans choisir abandonne le partage, et le dit ; le retour du système fait de même (#962)", async ({ page, depart }) => {
  await pont(page, { id: "a", files: [NOTE] });
  await ouvrirDemo(page, depart);
  await fenetre(page).getByRole("button", { name: "Fermer" }).tap();
  await expect(fenetre(page)).toHaveCount(0);
  await expect(page.getByText("Partage abandonné : rien n’a été envoyé.")).toBeVisible();
  expect(await effaces(page)).toEqual(["a"]);

  await partager(page, { id: "b", text: "Une phrase" });
  await expect(fenetre(page)).toContainText("Une phrase");
  await page.goBack();
  await expect(fenetre(page)).toHaveCount(0);
  await expect.poll(() => effaces(page)).toEqual(["a", "b"]);
});

test("reçu avant la connexion, le partage attend et se voit ; il est proposé une fois connecté (#962)", async ({ page, depart }) => {
  await pont(page, null);
  await ouvrirDemo(page, depart);
  await page.getByRole("button", { name: /^Compte/ }).tap();
  await page.getByRole("button", { name: "Quitter la démo" }).tap();
  await expect(page.getByRole("heading", { level: 1 })).toBeVisible();

  await partager(page, { id: "a", files: [NOTE] });
  await expect(page.getByText(/compte rendu\.txt\s*attend votre connexion\./)).toBeVisible();
  await partager(page, { id: "b", files: [NOTE, NOTE] });
  await expect(page.getByText(/2 fichiers\s*attendent votre connexion\./)).toBeVisible();
  await expect(fenetre(page)).toHaveCount(0);
  expect(await effaces(page)).toEqual([]);

  // Sur un petit écran non plus, il ne couvre pas la connexion : « Se connecter » défile au-dessus.
  await page.setViewportSize({ width: 320, height: 480 });
  const connecter = page.getByRole("button", { name: "Se connecter" });
  await connecter.scrollIntoViewIfNeeded();
  const bas = (await connecter.boundingBox())!;
  const bandeau = (await page.locator(".m-incoming-wait").boundingBox())!;
  expect(bas.y + bas.height).toBeLessThanOrEqual(bandeau.y);

  await page.getByRole("button", { name: /démo/ }).tap();
  await expect(fenetre(page)).toContainText("compte rendu.txt");
  await expect(page.getByText("votre connexion")).toHaveCount(0);
});

test("fichiers refusés, rien d'utilisable, partage trop ancien : l'agent sait pourquoi (#962)", async ({ page, depart }) => {
  await pont(page, { id: "vieux", files: [NOTE], age: 61 });
  await ouvrirDemo(page, depart);
  await expect(page.getByText("Un partage reçu il y a plus d’une heure a été effacé.")).toBeVisible();
  await expect(fenetre(page)).toHaveCount(0);
  expect(await effaces(page)).toEqual(["vieux"]);

  const film: Fichier = { name: "film.mp4", type: "video/mp4", size: 99_000_000, refused: "taille" };
  await partager(page, { id: "a", files: [film] });
  await expect(fenetre(page)).toContainText("trop volumineux, 20 Mio au plus");
  await expect(fenetre(page).getByRole("listbox")).toHaveCount(0);
  await expect(fenetre(page)).toContainText("Il n’y a rien à placer dans un canal.");

  // Un second partage remplace le premier : le fichier refusé reste dehors, l'autre est joint.
  await partager(page, { id: "b", files: [film, NOTE], skipped: 3, replaced: true });
  await expect(fenetre(page)).toContainText("3 autres fichiers laissés de côté");
  await expect(page.getByText("Ce partage remplace le précédent")).toBeVisible();
  await choisir(page, "#général");
  const joints = general(page).getByRole("list", { name: "Fichiers joints" });
  await expect(joints.getByRole("listitem")).toHaveCount(1);
  await expect(joints).toContainText("compte rendu.txt");
});

test("copie disparue : l'erreur s'affiche, rien n'est joint à moitié (#962)", async ({ page, depart }) => {
  await pont(page, { id: "a", text: "Avec un mot", files: [NOTE], perdu: true });
  await ouvrirDemo(page, depart);
  await choisir(page, "#général");
  await expect(fenetre(page)).toContainText("Impossible de lire compte rendu.txt. Partagez à nouveau depuis l’autre app.");
  await expect(general(page)).toHaveCount(0);
  expect(await effaces(page)).toEqual([]);
});

test("partage interrompu ou raté : l'agent le sait, et un partage plus ancien est encore proposé (#962)", async ({ page, depart }) => {
  await pont(page, null);
  await ouvrirDemo(page, depart);
  const perdre = (perte: "failed" | "interrupted", attend: Partage | null) =>
    page.evaluate(
      ([perte, attend]) => {
        Object.assign((window as unknown as { pont: Pont }).pont, { perte, attend });
        dispatchEvent(new Event("alpaga-partage"));
      },
      [perte, attend] as const,
    );

  await perdre("interrupted", null);
  await expect(page.getByText("Un partage a été interrompu avant la fin. Partagez-le à nouveau.")).toBeVisible();
  await expect(fenetre(page)).toHaveCount(0);

  await perdre("failed", { id: "ancien", files: [NOTE] });
  await expect(page.getByText(/Le partage n’a pas pu être reçu/)).toBeVisible();
  await expect(fenetre(page)).toContainText("compte rendu.txt");
});
