// État propre à l’interface mobile : onglet affiché et feuille d’actions.
// Le canal ouvert, le fil et les fenêtres restent dans le magasin commun (store.ts).

import { useSyncExternalStore } from "react";
import type { AttachSource } from "./attach";

export type Tab = "home" | "threads" | "mentions" | "search" | "account";

/** Feuille d’actions qui monte du bas de l’écran. */
export type Sheet =
  | { kind: "message"; roomId: string; threadRoot: string | null; messageId: string }
  /** Qui a réagi avec `key` (#300), à l’appui long sur la réaction. */
  | { kind: "reactions"; roomId: string; threadRoot: string | null; messageId: string; key: string }
  | { kind: "channel"; roomId: string; fromList?: boolean }
  /** Signets du canal ouvert (#2044) : ses liens épinglés. */
  | { kind: "bookmarks"; roomId: string }
  | { kind: "team"; teamId: string }
  /** Lien d’un message : où il mène, avant de l’ouvrir (#245). `text` : son texte affiché. */
  | { kind: "link"; href: string; text: string }
  /** Fiche d’une personne (#531) : l’auteur d’un message, touché à son nom ou à son avatar. */
  | { kind: "person"; userId: string; name: string; avatar: string | null }
  /** Android : ce qu’on joint, au trombone (#336). `pick` ouvre le sélecteur du système. */
  | { kind: "attach"; pick: (source: AttachSource) => void };

interface MobileState {
  tab: Tab;
  sheet: Sheet | null;
  /** Tiroir des équipes ouvert (#269) : la barre des équipes est cachée par défaut. */
  teams: boolean;
}

/** Comme au premier lancement : la liste des canaux, rien par-dessus. */
const START: MobileState = { tab: "home", sheet: null, teams: false };
let state = START;
const listeners = new Set<() => void>();

function set(patch: Partial<MobileState>) {
  state = { ...state, ...patch };
  listeners.forEach((listener) => listener());
}

export const getNav = () => state;

export function useNav<T>(selector: (s: MobileState) => T): T {
  return useSyncExternalStore(
    (listener) => {
      listeners.add(listener);
      return () => listeners.delete(listener);
    },
    () => selector(state),
  );
}

/** Session fermée : la suivante s’ouvre sur la liste des canaux, pas sur l’onglet quitté (#999). */
export const resetNav = () => set(START);
export const setTab = (tab: Tab) => set({ tab });
export const openSheet = (sheet: Sheet) => set({ sheet });
export const openTeams = () => set({ teams: true });
export const closeTeams = () => set({ teams: false });
export function closeSheet() {
  set({ sheet: null });
  // Le message ou le canal surligné pendant l’appui long redevient normal.
  document.querySelectorAll(".pressed").forEach((el) => el.classList.remove("pressed"));
}
