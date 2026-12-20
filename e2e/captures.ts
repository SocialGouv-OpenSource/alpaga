// Réglages communs aux captures de référence (#119).
//
// Les références sont faites dans la CI, sur l'image Linux des jobs « Interface et Chromium »
// et « WebKit » de checks.yml (ubuntu-24.04, épinglée : #418) : ailleurs, même sur un autre
// Linux ou sur un Mac, les polices se rendent autrement et toutes les captures différeraient.
// Hors de la CI Linux, elles sont donc sautées. Le moteur WebKit de Linux n'est pas celui de
// l'app Mac et de l'iPhone (WKWebView) : le job macOS et la recette couvrent les vrais moteurs.
// L'horloge de la page est celle de Playwright. Elle part de midi et s'arrête aussitôt
// à midi 10 s, avant même le chargement de la page : « il y a 2 h » reste juste, et
// l'heure ne dépend pas de la durée du chargement, qui dépasse 10 s sur un Mac lent.
// Les minuteries de la page et de la démo (la liste des fils arrive 700 ms après
// l'avoir demandée) ne partent donc que quand l'essai fait passer le temps. Il le fait
// passer largement, par petits pas : la démo a toujours tout fini avant la capture,
// quelle que soit la vitesse de la machine. Les animations sont
// arrêtées et le curseur de saisie caché, comme le fait toHaveScreenshot par défaut.
//
// Le chemin d'une capture ne garde que le projet et son nom (`playwright.config.ts`) :
// un nom ne sert qu'une fois par projet.
//
// Après un changement voulu de l'aspect, avec DESIGN : sur la PR, le job Linux échoue,
// refait les captures changées et les joint au lancement (artefact « captures-linux-
// chromium » ou « captures-linux-webkit », gardé 7 jours). Les télécharger (`gh run download <lancement> -n captures-linux-chromium (ou -webkit)`), les
// regarder (git diff, ou l'aperçu du dépôt), puis committer celles qui sont voulues.
import type { Page } from "@playwright/test";
import { expect, test } from "./outils";

/** Midi, après le dernier message de la démo (11 h 32). */
const MIDI = new Date("2026-12-14T12:00:00+01:00");
/**
 * L'horloge s'arrête là dès son installation, puis chaque `attendreLaDemo` l'avance de
 * 5 s : les durées affichées (« il y a 40 min ») ne changent pas tant qu'elle reste dans
 * la minute.
 */
const ARRET = new Date(MIDI.getTime() + 10_000);

export const THEMES = [
  { theme: "light", nom: "clair" },
  { theme: "dark", nom: "sombre" },
] as const;

/** À appeler en tête d'un fichier de captures. */
export function reglerCaptures() {
  test.skip(
    process.platform !== "linux" || !process.env.CI,
    "Références faites sur l'image Linux de la CI : ailleurs, les polices se rendent autrement.",
  );
  test.use({ timezoneId: "Europe/Paris" });
}

/**
 * Fait passer 5 s par pas de 200 ms : tout ce que la démo a prévu arrive (la liste
 * des fils, sa mise à jour 2 s plus tard…), et entre deux pas la page finit son
 * travail (rendus, promesses), qui peut prévoir la suite.
 */
export async function attendreLaDemo(page: Page) {
  for (let pas = 0; pas < 25; pas++) await page.clock.runFor(200);
}

/** Ouvre la démo à midi, dans le thème donné, réglé comme sur le système. */
export async function ouvrirPourCapture(page: Page, depart: string, theme: "light" | "dark") {
  await page.clock.install({ time: MIDI });
  // Avant le chargement : après, sur un Mac lent, l'horloge aurait déjà passé l'arrêt
  // (« Cannot fast-forward to the past »). Playwright garde l'arrêt pour la page ouverte
  // ensuite, et attendreLaDemo fait partir les minuteries du chargement.
  await page.clock.pauseAt(ARRET);
  await page.emulateMedia({ colorScheme: theme });
  await page.goto(depart);
  await attendreLaDemo(page);
  await expect(page.getByRole("log", { name: "Messages qui arrivent" })).toBeAttached();
}
