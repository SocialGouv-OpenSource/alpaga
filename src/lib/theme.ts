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

/** Les styles lisent l’attribut data-theme de <html> : « light » ou « dark ». */
function apply() {
  const dark = choice === "dark" || (choice === "system" && prefersDark.matches);
  document.documentElement.dataset.theme = dark ? "dark" : "light";
  // Android : icônes des barres du système foncées sur le thème clair, claires sur le sombre.
  androidBridge()?.systemBars?.(dark);
}

/**
 * La fenêtre suit le même thème : barre de titre de Windows, menus et boîtes
 * de dialogue du système. Sur Mac, le réglage vaut pour toute l’application.
 * Sur iPhone : barre d’état, clavier et menus du système.
 */
function applyToWindow() {
  if (!isTauri()) return;
  const theme = choice === "system" ? null : choice;
  // iPhone : tao ne règle pas le thème, Alpaga s’en charge (appearance.rs).
  const applied = IS_MOBILE && !IS_ANDROID ? invoke("set_window_theme", { theme }) : getCurrentWindow().setTheme(theme);
  applied.catch(() => {
    // Le contenu suit déjà le thème choisi : seuls les éléments du système gardent le leur.
  });
}

export const themeChoice = () => choice;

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
