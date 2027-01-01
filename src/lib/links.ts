import { invoke } from "@tauri-apps/api/core";
import { trimEndOf } from "./format";

export const isTauri = () => typeof window !== "undefined" && "__TAURI_INTERNALS__" in window;

/** Le site public d’Alpaga : la dernière version s’y télécharge. */
export const SITE = "https://socialgouv-opensource.github.io/alpaga-website/";

/** Tchap dans le navigateur. */
export const TCHAP_WEB = "https://tchap.gouv.fr/";

/** Ouvre un lien dans le navigateur (ou la messagerie) du système, jamais dans l'application. */
export function openExternal(url: string) {
  if (!/^(?:https?:\/\/|mailto:)/i.test(url)) return;
  // Par le moteur (`navigation.rs`), qui sait ouvrir le navigateur depuis une AppImage (#501).
  if (isTauri()) void invoke("open_link", { url }).catch(() => {});
  else window.open(url, "_blank", "noopener,noreferrer");
}

/**
 * Le premier lien web d’un texte, sans la ponctuation qui le suit : celui de l’aperçu (#16).
 * Une adresse derrière un autre texte, « [cliquez ici](https://…) », n’en est pas un : elle peut
 * venir d’un collage (#1775), et lire sa page userait un lien à usage unique.
 */
export function firstLink(text: string): string | null {
  for (const { 0: found, index } of text.matchAll(/https?:\/\/[^\s<>"]+/gi))
    if (!/\]\(<?$/.test(text.slice(Math.max(0, index - 3), index))) return trimEndOf(found.split("](")[0], /[.,;:!?)\]}»”’'"]/);
  return null;
}

function parse(href: string): URL | null {
  try {
    return new URL(href);
  } catch {
    return null;
  }
}

/** Adresse e-mail d'un lien `mailto:`, sans ses paramètres (objet, copie…). */
function mailAddress(url: URL): string {
  try {
    return decodeURIComponent(url.pathname).toLowerCase();
  } catch {
    return url.pathname.toLowerCase();
  }
}

/**
 * Où mène un lien : le site d'une adresse web, l'adresse e-mail d'un lien `mailto:`.
 * Un site écrit avec d'autres lettres que l'alphabet latin s'affiche sous sa forme
 * technique (xn--…) : un « а » cyrillique (U+0430) ne se fait pas passer pour un « a ».
 */
export function linkDestination(href: string): string | null {
  const url = parse(href);
  if (!url) return null;
  if (url.protocol === "mailto:") return mailAddress(url) || null;
  return /^https?:$/.test(url.protocol) && url.hostname ? url.hostname : null;
}

const site = (host: string) => host.replace(/^www\./, "");

/**
 * Le texte d'un lien montre-t-il déjà où il mène ? Oui s'il se lit comme une adresse
 * du même site (ou la même adresse e-mail). Non pour un texte qui dit autre chose
 * (« le compte rendu »), une autre adresse, un site écrit hors de l'alphabet latin, ou
 * une adresse qui cache le vrai site derrière un identifiant (https://impots.gouv.fr@…).
 */
export function textShowsDestination(text: string, href: string): boolean {
  const url = parse(href);
  const shown = text.trim();
  if (!url || !shown || /\s/.test(shown)) return false;
  if (url.protocol === "mailto:") return shown.replace(/^mailto:/i, "").toLowerCase() === mailAddress(url);
  if (!/^https?:$/.test(url.protocol) || url.username || url.password) return false;
  if (url.hostname.split(".").some((label) => label.startsWith("xn--"))) return false;
  const seen = parse(/^https?:\/\//i.test(shown) ? shown : `https://${shown}`);
  if (!seen || seen.username || seen.password || !seen.hostname.includes(".")) return false;
  return site(seen.hostname) === site(url.hostname);
}
