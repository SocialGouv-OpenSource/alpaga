// Fenêtre très étroite ou zoomée (#160) : sous 600 px de large, c'est-à-dire la
// plus petite fenêtre (960 × 600) agrandie à 200 %, la colonne des canaux devient
// un tiroir. Le bouton ☰, en haut du contenu, l'ouvre par-dessus le canal. Le
// tiroir se referme dès qu'on va quelque part, avec Échap, ou d'un clic à côté.

import { useEffect, useRef, useSyncExternalStore } from "react";
import { IS_MOBILE } from "../mobile/platform";
import { useStore } from "./store";

const query = typeof matchMedia !== "undefined" ? matchMedia("(max-width: 600px)") : null;

let open = false;
/** Comment le tiroir s'est refermé : en allant quelque part, ou sans rien choisir. */
let closedBy: "choice" | "dismiss" = "dismiss";
const listeners = new Set<() => void>();

function set(next: boolean) {
  if (next === open) return;
  open = next;
  listeners.forEach((listener) => listener());
}

function subscribe(listener: () => void) {
  listeners.add(listener);
  return () => {
    listeners.delete(listener);
  };
}

// La fenêtre s'élargit : la colonne reprend sa place, il n'y a plus de tiroir.
query?.addEventListener("change", (e) => {
  if (!e.matches) set(false);
});

/** Fenêtre assez étroite pour que la colonne des canaux soit un tiroir (bureau seulement). */
export const isNarrow = () => !IS_MOBILE && !!query?.matches;
export const drawerOpen = () => open;
export const drawerClosedBy = () => closedBy;
export const useDrawer = () => useSyncExternalStore(subscribe, drawerOpen);

export function openDrawer() {
  if (isNarrow()) set(true);
}

/** `choice` : on est allé quelque part (canal, fils, panneau) ; `dismiss` : Échap, clic à côté, ☰. */
export function closeDrawer(by: "choice" | "dismiss" = "dismiss") {
  if (!open) return;
  closedBy = by;
  set(false);
}

/**
 * Aller ailleurs referme le tiroir : un canal, les fils de discussion ou un
 * panneau de droite, choisis dans le tiroir ou dans une fenêtre ouverte depuis
 * lui (« Aller à… », « Parcourir les canaux », « Nouveau canal »). Changer
 * d'équipe dans la barre des équipes le laisse ouvert : il montre alors les
 * canaux de l'autre équipe.
 */
export function useDrawerRules() {
  const place = useStore((s) => `${s.view}|${s.channelId ?? ""}|${s.rhs?.kind ?? ""}`);
  const teamId = useStore((s) => s.teamId);
  const modal = useStore((s) => s.modal);
  const before = useRef({ place, teamId, modal });
  useEffect(() => {
    const prev = before.current;
    before.current = { place, teamId, modal };
    if (place === prev.place) return;
    if (teamId !== prev.teamId && !prev.modal) return;
    closeDrawer("choice");
  }, [place, teamId, modal]);
}

/**
 * Clic dans la colonne : une rangée choisie (canal, fils, panneau, même déjà
 * ouvert) referme le tiroir dans le même rendu que ce qu'elle ouvre. Le canal ou
 * le panneau, qui ne sont plus inertes, prennent alors le focus d'eux-mêmes.
 */
export function closeOnRowChoice(e: { target: EventTarget | null }) {
  if (open && e.target instanceof Element && e.target.closest(".srow")) closeDrawer("choice");
}
