// Fichiers joints de la zone de saisie (#146) : ce qui se décide sans le moteur.

/** JSON en ASCII seul, pour un en-tête HTTP : tout autre caractère s’écrit \uXXXX. */
export const asciiJson = (value: unknown): string =>
  JSON.stringify(value).replace(/[\u007f-￿]/g, (c) => `\\u${c.charCodeAt(0).toString(16).padStart(4, "0")}`);

/** « 20 Mio », « 32,4 Mio » : la limite du serveur, et ce qui la dépasse. */
export function formatMib(bytes: number): string {
  const mib = bytes / 1024 / 1024;
  const shown = mib >= 100 ? Math.round(mib) : Math.round(mib * 10) / 10;
  return `${String(shown).replace(".", ",")} Mio`;
}

/** Plafond appliqué tant que le serveur n’a pas donné sa limite : sans lui, un
 * fichier de plusieurs Go serait lu en entier avant que le moteur ne le refuse. */
export const FALLBACK_UPLOAD_LIMIT = 100 * 1024 * 1024;

/** Images dont la page montre un aperçu et lit les dimensions. */
export const PREVIEWABLE = new Set(["image/png", "image/jpeg", "image/gif", "image/webp"]);

/** Nom d’un fichier joint : une image collée n’en a pas toujours. */
export const fileName = (file: File): string => file.name || "image.png";
