import { invoke } from "@tauri-apps/api/core";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { IS_ANDROID, IS_MOBILE } from "../mobile/platform";
import { isTauri } from "./links";

/** Thème choisi : celui du système, ou clair ou sombre quel que soit le système. */
export type ThemeChoice = "system" | "light" | "dark";

const KEY = "alpaga.theme";
const prefersDark = window.matchMedia("(prefers-color-scheme: dark)");
let choice: ThemeChoice = saved();

function saved(): ThemeChoice {
  try {
    const value = localStorage.getItem(KEY);
    return value === "light" || value === "dark" ? value : "system";
  } catch {
    return "system";
  }
}

/** Android : pont avec MainActivity. */
const androidBridge = () => (window as { AlpagaAndroid?: { systemBars?(dark: boolean): void } }).AlpagaAndroid;

/** Téléphone : la visionneuse, noire quel que soit le thème, est ouverte (#336). */
let darkScreen = false;

/** Les styles lisent l’attribut data-theme de <html> : « light » ou « dark ». */
function apply() {
  // iPhone : sous la visionneuse, la fenêtre passe en sombre, et la page le prend pour un
  // changement du système. Son thème attend la fermeture, que le système signale aussi.
  if (darkScreen && !IS_ANDROID) return;
  const dark = choice === "dark" || (choice === "system" && prefersDark.matches);
  document.documentElement.dataset.theme = dark ? "dark" : "light";
  // Android : icônes des barres du système foncées sur le thème clair, claires sur le
  // sombre et sur le noir de la visionneuse.
  androidBridge()?.systemBars?.(dark || darkScreen);
}

/**
 * La fenêtre suit le même thème : barre de titre de Windows, menus et boîtes
 * de dialogue du système. Sur Mac, le réglage vaut pour toute l’application.
 * Sur iPhone : barre d’état, clavier et menus du système.
 */
function applyToWindow() {
  if (!isTauri()) return;
  const theme = choice === "system" ? null : choice;
  // iPhone : tao ne règle pas le thème, Alpaga s’en charge (appearance.rs). Sur le noir de
  // la visionneuse, la fenêtre passe en sombre : l’heure et les icônes s’écrivent en clair.
  const applied =
    IS_MOBILE && !IS_ANDROID
      ? invoke("set_window_theme", { theme: darkScreen ? "dark" : theme })
      : getCurrentWindow().setTheme(theme);
  applied.catch(() => {
    // Le contenu suit déjà le thème choisi : seuls les éléments du système gardent le leur.
  });
}

export const themeChoice = () => choice;

/**
 * Téléphone : la visionneuse s’ouvre ou se ferme (#336). Tant qu’elle reste ouverte,
 * l’heure et les icônes des barres du système passent en clair sur son noir ; elles
 * reprennent ensuite les couleurs du thème.
 */
export function setDarkScreen(open: boolean) {
  if (!IS_MOBILE || darkScreen === open) return;
  darkScreen = open;
  if (IS_ANDROID) apply();
  else applyToWindow();
}

/** Enregistré sur cet ordinateur et appliqué aussitôt. */
export function setThemeChoice(next: ThemeChoice) {
  choice = next;
  try {
    if (next === "system") localStorage.removeItem(KEY);
    else localStorage.setItem(KEY, next);
  } catch {
    // Stockage local indisponible : le choix vaut jusqu’à la fermeture.
  }
  apply();
  applyToWindow();
}

/** Au démarrage, avant le premier affichage ; suit ensuite les changements du système. */
export function initTheme() {
  apply();
  prefersDark.addEventListener("change", apply);
  if (choice !== "system") applyToWindow();
}
