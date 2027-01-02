// Champs de recherche qui commandent une liste : « Aller à… », « Transférer » et le sélecteur
// d’emoji. Le focus reste dans le champ, les flèches choisissent un résultat.
//
// Ailleurs que sous Windows, le champ désigne ce résultat (`aria-activedescendant`), et le lecteur
// d’écran le lit. Sous Windows, le résultat désigné devient l’élément actif à la place du champ :
// le Narrateur reprend alors les touches pour lui, et la suite du mot est perdue (#1744). Le champ
// y est donc un simple champ de texte, comme celui de « Mentions », où la saisie marche, et le
// résultat choisi est dit par la région d’annonce de l’app.

import { useEffect, useRef, type AriaAttributes, type AriaRole, type FocusEvent } from "react";
import { announce } from "../lib/store";

/** Sous Windows, le résultat choisi est dit par une annonce, et non désigné par le champ. */
export const SAYS_CHOICE = typeof navigator !== "undefined" && /^Win/.test(navigator.platform);

/** Attente avant de dire le résultat : une frappe rapide ou une flèche tenue n’en dit qu’un. */
const SAY_AFTER_MS = 300;

/** Le texte d’un résultat, sans ce qui est caché au lecteur d’écran ; une virgule entre ses parties. */
function spokenText(option: Element): string {
  const label = option.getAttribute("aria-label");
  if (label) return label;
  const parts = [""];
  const read = (node: Node) => {
    if (node instanceof Text) parts[parts.length - 1] += node.data;
    if (!(node instanceof Element) || node.getAttribute("aria-hidden") === "true") return;
    const apart = getComputedStyle(node).display !== "inline";
    if (apart) parts.push("");
    node.childNodes.forEach(read);
    if (apart) parts.push("");
  };
  option.childNodes.forEach(read);
  return parts
    .map((part) => part.trim())
    .filter(Boolean)
    .join(", ");
}

interface ListField {
  /** Identifiant de la liste. */
  list: string;
  /** Identifiant du résultat choisi, quand il est temps de le dire. */
  chosen: string | undefined;
  /** Son rang, à partir de 0, et le nombre de résultats. */
  index: number;
  count: number;
}

/** Les attributs du champ ; sous Windows, dit aussi le résultat choisi quand il change. */
export function useListField({ list, chosen, index, count }: ListField): AriaAttributes & { role?: AriaRole } {
  const said = useRef("");
  // À chaque rendu : au même rang, une lettre de plus peut amener un autre résultat.
  useEffect(() => {
    if (!SAYS_CHOICE) return;
    if (!chosen) {
      said.current = "";
      return;
    }
    const timer = window.setTimeout(() => {
      const option = document.getElementById(chosen);
      if (!option) return;
      const text = `${spokenText(option)}, ${index + 1} sur ${count}`;
      if (text === said.current) return;
      said.current = text;
      // Le lecteur d’écran a porté le focus sur le résultat : il le lit déjà.
      if (!option.contains(document.activeElement)) announce(text);
    }, SAY_AFTER_MS);
    return () => window.clearTimeout(timer);
  });
  if (SAYS_CHOICE) return { "aria-description": "Flèches pour choisir, Entrée pour valider." };
  return {
    role: "combobox",
    "aria-autocomplete": "list",
    "aria-expanded": true,
    "aria-controls": list,
    "aria-activedescendant": chosen,
  };
}

/**
 * Le choix suit le focus qu’un lecteur d’écran porte sur un résultat : en mode balayage, le
 * Narrateur y va lui-même avec ses flèches, et le choix d’Alpaga restait sur un autre (#1744).
 */
export const followFocus = (choose: (index: number) => void) => (e: FocusEvent<HTMLElement>) => {
  const index = e.target.closest("[data-index]")?.getAttribute("data-index");
  if (index) choose(Number(index));
};
