// Les erreurs de la page, confiées au moteur (#1694) : leur type et leur place dans le code, rien
// d’autre. Leur message n’en sort jamais : il peut contenir le texte d’un message affiché. Le moteur
// n’en garde que si l’agent a accepté les rapports d’erreur (`rapports.rs`, #1690).

import { reportPageError } from "./tauri";

export type PageErrorOrigin = "error" | "rejection" | "render";

/** Ce que le moteur accepte (`PageError`, `rapports.rs`) ; un champ de plus lui fait tout refuser. */
export interface PageErrorReport {
  origin: PageErrorOrigin;
  name: string;
  file?: string;
  line?: number;
  column?: number;
}

/** Une page donne à ses erreurs le nom qu’elle veut : hors de ceux du langage, il n’est pas transmis. */
const NAMES = ["Error", "TypeError", "RangeError", "ReferenceError", "SyntaxError", "URIError", "EvalError", "AggregateError"];

/** Un fichier de l’app et sa place, à la fin d’une ligne de la pile : « …/assets/main-Dk3f.js:10:42 ». */
const PLACE = /\/assets\/([\w.-]+\.js):(\d+):(\d+)\)?$/m;

/** La pile sans son en-tête : Chromium y recopie le message, WebKit non. */
function frames(error: Error): string {
  const stack = typeof error.stack === "string" ? error.stack : "";
  const message = String(error.message);
  const head = stack.indexOf(message);
  // Les lignes de Chromium commencent par « at » ; celles de WebKit portent un « @ ».
  return message && head >= 0 && /^\s+at /m.test(stack) ? stack.slice(head + message.length) : stack;
}

/**
 * Ce qui part au moteur ; rien pour un refus attendu. Ceux du moteur (pas de réseau, droit manquant)
 * sont des phrases, pas des erreurs, et ceux du navigateur (micro refusé, lecture interrompue) des
 * `DOMException`.
 */
export function pageErrorReport(origin: PageErrorOrigin, error: unknown, source = ""): PageErrorReport | null {
  if (!(error instanceof Error) || error instanceof DOMException) return null;
  const name = NAMES.includes(error.name) ? error.name : "Other";
  // Un fichier que le navigateur n’a pas pu lire n’a pas de pile : l’événement dit lequel.
  const place = PLACE.exec(frames(error)) ?? PLACE.exec(source);
  if (!place) return { origin, name };
  return { origin, name, file: place[1], line: Number(place[2]), column: Number(place[3]) };
}

/** Une erreur qui revient à chaque affichage ne sollicite pas le moteur à chaque fois. */
const PAUSE = 10_000;
const sent = new Map<string, number>();

function send(origin: PageErrorOrigin, error: unknown, source?: string) {
  const report = pageErrorReport(origin, error, source);
  if (!report) return;
  const key = JSON.stringify(report);
  const now = Date.now();
  if (now - (sent.get(key) ?? -Infinity) < PAUSE) return;
  sent.set(key, now);
  // Un échec d’ici serait à son tour une promesse refusée : il s’arrête là.
  void reportPageError(report).catch(() => {});
}

/** À appeler une fois, avant le premier affichage. */
export function watchPageErrors() {
  window.addEventListener("error", (e) => send("error", e.error, `${e.filename}:${e.lineno}:${e.colno}`));
  window.addEventListener("unhandledrejection", (e) => send("rejection", e.reason));
}

/**
 * Pour `createRoot` : une erreur d’affichage arrêtée par une protection (`Protection.tsx`,
 * `markdown.tsx`). Celle que rien n’arrête passe par l’événement `error`.
 */
export function onCaughtError(error: unknown) {
  // Ce que React fait de lui-même quand on ne lui donne rien.
  console.error(error);
  send("render", error);
}
