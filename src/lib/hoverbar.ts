// Barre d'actions d'un message, sur le bureau : elle apparaît au survol et au focus du
// message, et recouvre la fin de sa première ligne. Échap la masque sans bouger le
// pointeur ni le focus (RGAA 10.13). Elle revient quand le pointeur quitte le message
// ou que le focus bouge.

import { useEffect } from "react";

/** Attribut posé sur le message dont la barre est masquée (voir `.msg[data-acts-off]`). */
const OFF = "data-acts-off";

function hide(msg: HTMLElement) {
  msg.setAttribute(OFF, "");
  const show = () => {
    msg.removeAttribute(OFF);
    for (const type of ["mouseleave", "focusin", "focusout"]) msg.removeEventListener(type, show);
  };
  for (const type of ["mouseleave", "focusin", "focusout"]) msg.addEventListener(type, show);
}

function onKey(e: KeyboardEvent) {
  // Un menu, la liste des mentions ou une modification ont déjà pris Échap.
  if (e.key !== "Escape" || e.defaultPrevented) return;
  const active = document.activeElement;
  // Comme les styles : au survol, au focus du message au clavier, ou d'un de ses contrôles.
  const shown = [
    ...document.querySelectorAll<HTMLElement>(".msg:hover, .msg:focus-visible, .msg:focus-within:not(:focus)"),
  ].filter((msg) => {
    const bar = msg.querySelector(":scope > .acts");
    // Une barre qui a le focus reste visible : on ne cache pas ce qui a le focus.
    return bar && !bar.contains(active) && !msg.hasAttribute(OFF) && !msg.matches(".menu-open, .editing");
  });
  if (shown.length === 0) return;
  for (const msg of shown) hide(msg);
  // Échap ne fait rien d'autre quand le focus est dans le message, comme pour un menu, ou
  // quand le message est dans le panneau de droite : fermer le fil ferait disparaître le
  // texte qu'on voulait lire. Au survol d'un message du canal, il ferme aussi le fil ou
  // le tiroir, comme avant.
  if (shown.some((msg) => msg.contains(active) || msg.closest(".rhs"))) e.preventDefault();
}

/**
 * Échap masque la barre d'actions affichée (bureau). Écoute sur `document` : après les
 * champs et les menus, qui prennent Échap pour eux, et avant le raccourci global de App
 * (sur `window`), qui ferme le fil ou le tiroir.
 */
export function useHoverBarEscape() {
  useEffect(() => {
    document.addEventListener("keydown", onKey);
    return () => document.removeEventListener("keydown", onKey);
  }, []);
}
