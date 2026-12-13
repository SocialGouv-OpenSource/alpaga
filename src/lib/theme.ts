import { getCurrentWindow } from "@tauri-apps/api/window";
import { isTauri } from "./links";

/** Thème choisi : celui du système, ou clair ou sombre quel que soit le système. */
export type ThemeChoice = "system" | "light" | "dark";

const KEY = "causerie.theme";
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

/** Les styles lisent l’attribut data-theme de <html> : « light » ou « dark ». */
function apply() {
  const dark = choice === "dark" || (choice === "system" && prefersDark.matches);
  document.documentElement.dataset.theme = dark ? "dark" : "light";
}

/**
 * La fenêtre suit le même thème : barre de titre de Windows, menus et boîtes
 * de dialogue du système. Sur Mac, le réglage vaut pour toute l’application.
 */
function applyToWindow() {
  if (!isTauri()) return;
  getCurrentWindow()
    .setTheme(choice === "system" ? null : choice)
    .catch(() => {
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
