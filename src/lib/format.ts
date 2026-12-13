const PALETTE = ["#7A4FD6", "#1F7A5C", "#B4501F", "#2B5CD6", "#A3326B", "#3D6B8C", "#6B5B1F", "#0E7490"];

/** Couleur stable dérivée d'un identifiant. */
export function colorFor(id: string): string {
  let hash = 0;
  for (const char of id) hash = (hash * 31 + char.charCodeAt(0)) | 0;
  return PALETTE[Math.abs(hash) % PALETTE.length];
}

const SMALL_WORDS = new Set(["de", "du", "des", "la", "le", "les", "l", "d", "et", "à", "au", "aux", "en", "pour"]);

export function initials(name: string): string {
  const all = name
    .replace(/^[#@!]/, "")
    .split(/[\s._'’:-]+/)
    // Un mot sans lettre ni chiffre (tiret long, « & »…) ne donne pas d’initiale.
    .filter((w) => /[\p{L}\p{N}]/u.test(w));
  const significant = all.filter((w) => !SMALL_WORDS.has(w.toLowerCase()));
  const words = significant.length ? significant : all;
  if (words.length === 0) return "?";
  const letters = words.length === 1 ? words[0].slice(0, 2) : words[0][0] + words[1][0];
  return letters.toUpperCase();
}

const timeFormat = new Intl.DateTimeFormat("fr-FR", { hour: "2-digit", minute: "2-digit" });

export const formatTime = (ts: number) => timeFormat.format(ts);

const startOfDay = (d: Date) => new Date(d.getFullYear(), d.getMonth(), d.getDate()).getTime();

export function formatDay(ts: number): string {
  const date = new Date(ts);
  const today = new Date();
  const days = Math.round((startOfDay(today) - startOfDay(date)) / 86_400_000);
  if (days === 0) return "Aujourd’hui";
  if (days === 1) return "Hier";
  return new Intl.DateTimeFormat("fr-FR", {
    weekday: "long",
    day: "numeric",
    month: "long",
    year: date.getFullYear() === today.getFullYear() ? undefined : "numeric",
  }).format(date);
}

export function formatRelative(ts: number): string {
  const seconds = Math.max(0, (Date.now() - ts) / 1000);
  if (seconds < 60) return "à l’instant";
  if (seconds < 3600) return `il y a ${Math.floor(seconds / 60)} min`;
  if (seconds < 86_400) return `il y a ${Math.floor(seconds / 3600)} h`;
  return `le ${new Intl.DateTimeFormat("fr-FR", { day: "numeric", month: "short" }).format(ts)}`;
}

export const plural = (n: number, one: string, many: string) => `${n} ${n > 1 ? many : one}`;

/** « Julie, Karim et Sophie ». */
export function frenchList(items: string[]): string {
  if (items.length < 2) return items.join("");
  return `${items.slice(0, -1).join(", ")} et ${items[items.length - 1]}`;
}

export const sameDay = (a: number, b: number) => startOfDay(new Date(a)) === startOfDay(new Date(b));

/** Retire l'ancienne citation de réponse (« > <@x> … ») en tête de message. */
export function stripReplyFallback(body: string): string {
  if (!body.startsWith("> <")) return body;
  const lines = body.split("\n");
  let i = 0;
  while (i < lines.length && lines[i].startsWith(">")) i++;
  while (i < lines.length && lines[i] === "") i++;
  return lines.slice(i).join("\n");
}

export function errorText(error: unknown): string {
  if (typeof error === "string") return error;
  if (error instanceof Error) return error.message;
  return "Erreur inattendue.";
}

/** Minuscules sans accents, pour les recherches. */
export const fold = (text: string) =>
  text
    .normalize("NFD")
    .replace(/[\u0300-\u036f]/g, "")
    .toLowerCase();

/** Texte brut pour les aperçus (cartes, résultats) : sans balises Markdown. */
export function plainPreview(body: string): string {
  return stripReplyFallback(body)
    .replace(/```[a-z]*\n?/gi, "")
    .replace(/\*\*([^*]+)\*\*/g, "$1")
    .replace(/`([^`]+)`/g, "$1")
    .replace(/^\s*[-*•]\s+/gm, "• ")
    .replace(/\n{2,}/g, "\n")
    .trim();
}

/** Rappel d’un message (modification, suppression) : aperçu où « [texte](adresse) » devient « texte ». */
export function quotePreview(body: string): string {
  return plainPreview(body).replace(/\[([^\]]+)\]\([^)\s]+\)/g, "$1");
}
