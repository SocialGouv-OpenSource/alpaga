import { openUrl } from "@tauri-apps/plugin-opener";

export const isTauri = () => typeof window !== "undefined" && "__TAURI_INTERNALS__" in window;

/** Ouvre un lien dans le navigateur (ou la messagerie) du système, jamais dans l'application. */
export function openExternal(url: string) {
  if (!/^(?:https?:\/\/|mailto:)/i.test(url)) return;
  if (isTauri()) void openUrl(url);
  else window.open(url, "_blank", "noopener,noreferrer");
}
