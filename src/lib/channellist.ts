// Liste des canaux au clavier, sur le bureau (#1920, RGAA 12.8) : un seul arrêt de Tab pour
// toutes ses rangées, comme la liste des messages (messagelist.ts). C'est le canal ouvert, ou la
// rangée où l'on s'est arrêté. ↑ et ↓ passent d'une rangée à l'autre, titres de section compris ;
// Début et Fin vont aux deux bouts. Tab va ensuite aux boutons de la rangée (« Options de … »,
// « Nouveau canal »), puis sort de la liste ; ceux des autres rangées sont hors de l'ordre de Tab.
//
// Une rangée se reconnaît à `data-stop`, sur son premier bouton. Les `tabindex` sont tenus ici,
// dans le DOM, et suivent les canaux qui arrivent, partent ou changent de section. React n'en fixe
// aucun. Une rangée qui change de place ou disparaît avec le focus le rend : à elle-même là où
// elle est maintenant, sinon à celle qui a pris sa place.

import { useEffect, type KeyboardEvent, type RefObject } from "react";
import { focusIsLost } from "./focus";

const STOP = "[data-stop]";
const ROW = '.section-head, [role="listitem"]';

const stopsOf = (root: HTMLElement) => [...root.querySelectorAll<HTMLElement>(STOP)];

/** Les autres boutons de la rangée de `stop`, sans ceux d'un menu ouvert. */
const othersOf = (stop: HTMLElement) =>
  [...(stop.closest(ROW)?.querySelectorAll<HTMLElement>("button") ?? [])].filter(
    (el) => el !== stop && !el.closest('[role="menu"]'),
  );

const stopOf = (el: Element | null) => el?.closest(ROW)?.querySelector<HTMLElement>(STOP) ?? null;

/** Tient l'ordre de Tab de la liste `ref`, et son focus quand une rangée bouge. */
export function useChannelList(ref: RefObject<HTMLElement | null>) {
  useEffect(() => {
    const root = ref.current;
    if (!root) return;
    /** La rangée où l'on s'est arrêté ; `undefined` : celle du canal ouvert. */
    let chosen: string | undefined;
    let page: string | undefined;
    /** Ce qui a le focus dans la liste : sa rangée, le rang de celle-ci, et lequel de ses boutons. */
    let held: { el: HTMLElement; stop: string; at: number; button: number } | null = null;

    const arrange = () => {
      const stops = stopsOf(root);
      const open = stops.find((el) => el.getAttribute("aria-current") === "page");
      if (open?.dataset.stop !== page) {
        page = open?.dataset.stop;
        // Un autre canal s'est ouvert, d'ailleurs : c'est par lui qu'on reviendra dans la liste.
        if (!root.contains(document.activeElement)) chosen = undefined;
      }
      const on = stops.find((el) => el.dataset.stop === chosen) ?? open ?? stops[0];
      for (const stop of stops) {
        for (const el of [stop, ...othersOf(stop)]) {
          if (stop === on) el.removeAttribute("tabindex");
          else el.tabIndex = -1;
        }
      }
    };

    const rescue = (changes: MutationRecord[]) => {
      const lost = held;
      if (!lost || !focusIsLost()) return;
      if (!changes.some((c) => [...c.removedNodes].some((node) => node.contains(lost.el)))) return;
      const stops = stopsOf(root);
      const same = stops.find((el) => el.dataset.stop === lost.stop);
      const button = same && lost.button >= 0 ? othersOf(same)[lost.button] : undefined;
      (button ?? same ?? stops[Math.min(lost.at, stops.length - 1)])?.focus();
    };

    const onFocusIn = (e: FocusEvent) => {
      const el = e.target as HTMLElement;
      const stop = stopOf(el);
      const key = stop?.dataset.stop;
      if (!stop || !key) return;
      // Le menu d'une section rend lui-même le focus à son bouton.
      held = el.closest('[role="menu"]')
        ? null
        : { el, stop: key, at: stopsOf(root).indexOf(stop), button: othersOf(stop).indexOf(el) };
      if (chosen === key) return;
      chosen = key;
      arrange();
    };
    const onFocusOut = (e: FocusEvent) => {
      if (e.relatedTarget) held = null;
      // Sans suite : un clic dans le vide, ou la rangée retirée, que l'observateur voit d'abord.
      else setTimeout(() => held?.el === e.target && document.activeElement !== e.target && (held = null));
    };

    arrange();
    const observer = new MutationObserver((changes) => {
      rescue(changes);
      arrange();
    });
    observer.observe(root, { childList: true, subtree: true, attributes: true, attributeFilter: ["aria-current"] });
    root.addEventListener("focusin", onFocusIn);
    root.addEventListener("focusout", onFocusOut);
    return () => {
      observer.disconnect();
      root.removeEventListener("focusin", onFocusIn);
      root.removeEventListener("focusout", onFocusOut);
    };
  }, [ref]);
}

/** Touches de la liste, à poser sur elle (`onKeyDown`). Un menu ouvert garde les siennes. */
export function onChannelListKey(e: KeyboardEvent<HTMLElement>) {
  if (e.defaultPrevented || e.altKey || e.ctrlKey || e.metaKey || e.shiftKey) return;
  const target = e.target as HTMLElement;
  if (target.closest('[role="menu"]')) return;
  const stops = stopsOf(e.currentTarget);
  const at = stops.indexOf(stopOf(target) as HTMLElement);
  if (at < 0) return;
  const to = { ArrowUp: at - 1, ArrowDown: at + 1, Home: 0, End: stops.length - 1 }[e.key];
  if (to === undefined) return;
  e.preventDefault();
  stops[to]?.focus();
}
