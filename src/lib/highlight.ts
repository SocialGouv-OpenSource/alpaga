// Coloration syntaxique des blocs de code (#969), comme dans Mattermost.
//
// Le cœur de highlight.js, avec une liste fixe de langages courants : pas de détection
// automatique. Un bloc sans langage annoncé, ou d'un langage hors liste, reste tel quel.
// Ce module est chargé à part, au premier bloc qui annonce un langage (`markdown.tsx`).
//
// Sa sortie n'est jamais injectée dans la page : elle est relue ici, et seuls le texte et
// les classes `hljs-…` en sortent, que `markdown.tsx` rend en éléments React. Un message
// ne peut donc rien y glisser, quoi que le coloriseur rende.

import hljs from "highlight.js/lib/core";
import bash from "highlight.js/lib/languages/bash";
import c from "highlight.js/lib/languages/c";
import cpp from "highlight.js/lib/languages/cpp";
import csharp from "highlight.js/lib/languages/csharp";
import css from "highlight.js/lib/languages/css";
import diff from "highlight.js/lib/languages/diff";
import go from "highlight.js/lib/languages/go";
import ini from "highlight.js/lib/languages/ini";
import java from "highlight.js/lib/languages/java";
import javascript from "highlight.js/lib/languages/javascript";
import json from "highlight.js/lib/languages/json";
import kotlin from "highlight.js/lib/languages/kotlin";
import markdown from "highlight.js/lib/languages/markdown";
import php from "highlight.js/lib/languages/php";
import python from "highlight.js/lib/languages/python";
import ruby from "highlight.js/lib/languages/ruby";
import rust from "highlight.js/lib/languages/rust";
import sql from "highlight.js/lib/languages/sql";
import swift from "highlight.js/lib/languages/swift";
import typescript from "highlight.js/lib/languages/typescript";
import xml from "highlight.js/lib/languages/xml";
import yaml from "highlight.js/lib/languages/yaml";

// Chaque langage vient avec ses autres noms : js, ts, py, sh, html, yml, toml…
const LANGUAGES = {
  bash, c, cpp, csharp, css, diff, go, ini, java, javascript, json, kotlin,
  markdown, php, python, ruby, rust, sql, swift, typescript, xml, yaml,
};
for (const [name, definition] of Object.entries(LANGUAGES)) hljs.registerLanguage(name, definition);

/** Un morceau de code et sa nature (`hljs-keyword`, `hljs-string`…), ou `null` pour du texte simple. */
export interface CodeToken {
  text: string;
  kind: string | null;
}

/**
 * Au-delà, le bloc reste tel quel. La coloration tourne dans le fil de la page, et son temps
 * croît comme le carré de la longueur pour certains codes (un seul caractère répété) : jusqu'à
 * 2,4 s pour 20 000 caractères, mesuré sous Node. À 2 000, le pire mesuré est de 44 ms.
 */
export const HIGHLIGHT_MAX_CHARS = 2_000;

const KIND = /^hljs-[a-z0-9_-]+$/;

/** Ce bloc peut-il être coloré ? Sinon, inutile de le mettre dans la file. */
const eligible = (code: string, lang: string) =>
  code.length <= HIGHLIGHT_MAX_CHARS && !!hljs.getLanguage(lang.toLowerCase());

/** Le texte de `node`, morceau par morceau, avec la classe `hljs-…` la plus proche. */
function collect(node: Node, kind: string | null, out: CodeToken[]) {
  for (const child of node.childNodes) {
    if (child.nodeType === Node.TEXT_NODE) {
      const text = child.textContent ?? "";
      const last = out[out.length - 1];
      if (last && last.kind === kind) last.text += text;
      else if (text) out.push({ text, kind });
    } else if (child instanceof Element) {
      const own = child.tagName === "SPAN" ? [...child.classList].find((name) => KIND.test(name)) : undefined;
      collect(child, own ?? kind, out);
    }
  }
}

/**
 * Le code découpé en morceaux colorables, ou `null` quand il reste tel quel : langage
 * inconnu, code trop long, ou une sortie qui ne redonne pas le code à l'identique.
 */
export function highlight(code: string, lang: string): CodeToken[] | null {
  const language = lang.toLowerCase();
  if (!eligible(code, lang)) return null;
  let html: string;
  try {
    html = hljs.highlight(code, { language, ignoreIllegals: true }).value;
  } catch {
    return null;
  }
  // Dans un <template> : rien n'y est chargé ni exécuté, et les blancs du code y sont gardés.
  const template = document.createElement("template");
  template.innerHTML = html;
  const tokens: CodeToken[] = [];
  collect(template.content, null, tokens);
  // Garde-fou : le code affiché est celui du message, au caractère près.
  return tokens.map((token) => token.text).join("") === code ? tokens : null;
}

// Un bloc à la fois, et la main rendue à la page entre deux : un message, ou un canal, plein
// de blocs de code ne fige pas Alpaga, chaque bloc coûtant au plus quelques dizaines de ms.
const waiting: Array<() => void> = [];
let draining = false;

function drain() {
  const next = waiting.shift();
  if (!next) {
    draining = false;
    return;
  }
  // Une erreur dans un bloc n'arrête pas la file : les suivants sont colorés quand même.
  try {
    next();
  } finally {
    setTimeout(drain, 0);
  }
}

/**
 * Colore `code` à son tour dans la file, puis appelle `done`. Un bloc qui ne peut pas être
 * coloré répond tout de suite, sans attendre. Rend de quoi annuler : un bloc qui a quitté
 * l'écran n'est pas coloré.
 */
export function highlightLater(code: string, lang: string, done: (tokens: CodeToken[] | null) => void): () => void {
  if (!eligible(code, lang)) {
    done(null);
    return () => {};
  }
  let cancelled = false;
  waiting.push(() => {
    if (!cancelled) done(highlight(code, lang));
  });
  if (!draining) {
    draining = true;
    setTimeout(drain, 0);
  }
  return () => {
    cancelled = true;
  };
}
