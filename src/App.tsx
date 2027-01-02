import { useEffect } from "react";
import { Announcer } from "./components/Announcer";
import { LinkStatus } from "./components/LinkStatus";
import { Modals } from "./components/Dialogs";
import { DrawerToggle, Main } from "./components/Main";
import { Sidebar, stepChannel, TeamRail } from "./components/Navigation";
import { AppProtection, Protection } from "./components/Protection";
import { panelKey, RightPanel } from "./components/RightPanel";
import { RescueScreen } from "./components/Rescue";
import { LoadingScreen, LoginScreen, RecoveryDialog, RecoveryScreen, SyncingScreen, WaitingBrowser } from "./components/Welcome";
import { pageTitle, sessionScreen } from "./lib/a11y";
import { closeDrawer, drawerOpen, useDrawer, useDrawerRules } from "./lib/drawer";
import { focusChannelList, focusComposer, pickFilesForComposer } from "./lib/focus";
import { stepHistory, useChannelHistory } from "./lib/history";
import { useHoverBarEscape } from "./lib/hoverbar";
import type { SessionState } from "./lib/types";
import { stepZone } from "./lib/zones";
import {
  closeModal,
  digestAsksBeforeLeaving,
  closeRhs,
  getState,
  mainLabel,
  markCurrentRead,
  openMentions,
  openModal,
  noteShortcut,
  quitApp,
  railTeams,
  selectTeam,
  start,
  startUpdateChecks,
  toggleRhs,
  useStore,
} from "./lib/store";

/** Mac : ⌘Q passe par le menu de l’app ; Ctrl+Q n’y quitte rien. */
const IS_MAC = typeof navigator !== "undefined" && /Mac/.test(navigator.platform || navigator.userAgent);

function useShortcuts() {
  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      // Ctrl+Q quitte Alpaga sous Windows et Linux, comme ⌘Q sur Mac par le menu (#557).
      if (e.ctrlKey && !e.metaKey && !e.altKey && !e.shiftKey && e.key.toLowerCase() === "q" && !IS_MAC) {
        e.preventDefault();
        quitApp();
        return;
      }
      const s = getState();
      if (s.session.kind !== "ready") return;
      // La liste des raccourcis (#651) : ⌘/ (Ctrl+/ ailleurs), comme dans Mattermost.
      if ((IS_MAC ? e.metaKey : e.ctrlKey) && !e.altKey && e.key === "/") {
        e.preventDefault();
        noteShortcut();
        if (digestAsksBeforeLeaving()) return;
        if (s.modal === "shortcuts") closeModal();
        else openModal("shortcuts");
        return;
      }
      // Windows et Linux : « Réglages » à Ctrl+, comme ⌘, dans le menu du Mac (#636).
      if (e.ctrlKey && !e.metaKey && !e.altKey && e.key === "," && !IS_MAC) {
        e.preventDefault();
        if (digestAsksBeforeLeaving()) return;
        openModal("appearance");
        return;
      }
      // Canal précédent ou suivant (#648) : ⌥↑ / ⌥↓ (Alt ailleurs), ⌥⇧ pour les non-lus. Pas
      // dans un champ qui a du texte : ⌥↑ y déplace le curseur, sur Mac.
      if (e.altKey && !e.metaKey && !e.ctrlKey && (e.key === "ArrowUp" || e.key === "ArrowDown") && !s.modal) {
        const field = e.target instanceof HTMLTextAreaElement || e.target instanceof HTMLInputElement ? e.target : null;
        if (!field || !field.value) {
          e.preventDefault();
          stepChannel(e.key === "ArrowDown" ? 1 : -1, e.shiftKey);
          return;
        }
      }
      // Zone suivante ou précédente (#1921) : F6 et Maj F6, comme dans les apps de Windows.
      if (e.key === "F6" && !e.altKey && !e.ctrlKey && !e.metaKey) {
        if (stepZone(e.shiftKey ? -1 : 1)) e.preventDefault();
        return;
      }
      // Raccourcis de Mattermost (#740), hors des fenêtres : ⌘. ferme ou rouvre le panneau de
      // droite, ⌘⇧L revient à la zone de saisie, ⌘[ et ⌘] (Alt ← et Alt → ailleurs) vont au
      // canal précédent ou suivant. Ctrl à la place de ⌘ sous Windows et Linux.
      const mod = IS_MAC ? e.metaKey && !e.ctrlKey : e.ctrlKey && !e.metaKey;
      if (!s.modal && mod && !e.altKey && !e.shiftKey && e.key === ".") {
        e.preventDefault();
        toggleRhs();
        return;
      }
      if (!s.modal && mod && e.shiftKey && !e.altKey && e.key.toLowerCase() === "l") {
        e.preventDefault();
        focusComposer();
        return;
      }
      // ⌘1 à ⌘9 (Ctrl ailleurs) : l’équipe de ce rang ; ⌘U : joindre un fichier (#2008). La touche
      // et non le caractère : sur un clavier français, les chiffres demandent Maj. Jamais avec
      // Alt : Ctrl Alt y est AltGr, qui écrit « # » ou « { ».
      // « Vérifier cette session » est une fenêtre aussi, et `s.modal` ne la connaît pas.
      if (mod && !e.altKey && !e.shiftKey && !document.querySelector('[aria-modal="true"]')) {
        // Sauf un signe de la taille du texte (`zoom-clavier.js`), qui garde sa touche : sur un
        // clavier français de PC, celle du 6 écrit « - ».
        const rank = /^[-+=]$/.test(e.key) ? undefined : /^Digit([1-9])$/.exec(e.code)?.[1];
        if (rank) {
          e.preventDefault();
          const team = railTeams(s.teams, s.channels)[Number(rank) - 1];
          if (team) selectTeam(team.id);
          return;
        }
        if (e.key.toLowerCase() === "u") {
          e.preventDefault();
          if (!e.repeat) pickFilesForComposer();
          return;
        }
      }
      const back = IS_MAC
        ? mod && !e.altKey && !e.shiftKey && (e.key === "[" || e.code === "BracketLeft")
        : e.altKey && !e.ctrlKey && !e.metaKey && !e.shiftKey && e.key === "ArrowLeft";
      const forward = IS_MAC
        ? mod && !e.altKey && !e.shiftKey && (e.key === "]" || e.code === "BracketRight")
        : e.altKey && !e.ctrlKey && !e.metaKey && !e.shiftKey && e.key === "ArrowRight";
      if (!s.modal && (back || forward)) {
        e.preventDefault();
        stepHistory(back ? -1 : 1);
        return;
      }
      if ((e.metaKey || e.ctrlKey) && !e.altKey && e.key.toLowerCase() === "k") {
        e.preventDefault();
        noteShortcut();
        if (digestAsksBeforeLeaving()) return;
        if (s.modal === "switcher") closeModal();
        else openModal("switcher");
      } else if (e.metaKey !== e.ctrlKey && !e.altKey && e.key.toLowerCase() === "f") {
        // Le même champ, la recherche portant sur le canal ouvert (#178). Les deux touches
        // ensemble, ⌃⌘F, sont le plein écran du Mac (#1219).
        e.preventDefault();
        noteShortcut();
        if (digestAsksBeforeLeaving()) return;
        if (s.modal === "switcher") closeModal();
        else openModal("switcher", s.view === "channel" ? s.channelId : null);
      } else if ((e.metaKey || e.ctrlKey) && e.shiftKey && !e.altKey && e.key.toLowerCase() === "m") {
        // Mentions récentes (#629) : ⌘⇧M sur Mac, Ctrl+Maj+M ailleurs, comme Mattermost.
        e.preventDefault();
        openMentions();
      } else if (e.key === "Escape" && !e.defaultPrevented) {
        if (s.modal) closeModal();
        else if (drawerOpen()) closeDrawer();
        else if (s.rhs) closeRhs();
      }
    };
    window.addEventListener("keydown", onKey);
    window.addEventListener("focus", markCurrentRead);
    return () => {
      window.removeEventListener("keydown", onKey);
      window.removeEventListener("focus", markCurrentRead);
    };
  }, []);
}

function Toast() {
  const toast = useStore((s) => s.toast);
  const spoken = useStore((s) => s.spoken);
  // La région reste en place : un lecteur d’écran ne lit que ce qui s’y ajoute.
  return (
    <div className="live-region" role="status">
      {toast && <div className="toast">{toast}</div>}
      {/* Dit sans être montré : un réglage enregistré que l’écran affiche déjà (#500). */}
      {spoken && <div className="sr-only">{spoken}</div>}
    </div>
  );
}

/** Titre de la fenêtre : l’écran affiché, « #général – Alpaga » (RGAA 8.6). */
function usePageTitle() {
  const screen = useStore((s) => (s.session.kind === "ready" ? mainLabel(s) : sessionScreen(s.session.kind)));
  useEffect(() => {
    document.title = pageTitle(screen);
  }, [screen]);
}

/** Les équipes et les canaux ; en panne, la conversation reste (#1694). */
function ChannelsZone() {
  return (
    <Protection
      subject="La liste des canaux"
      focus={focusChannelList}
      frame={(content) => (
        <nav className="side" id="canaux" aria-label="Canaux">
          {content}
        </nav>
      )}
    >
      <TeamRail />
      <Sidebar />
    </Protection>
  );
}

/** Le milieu de la fenêtre. Ouvrir un autre canal remet la zone. */
function MainZone() {
  const view = useStore((s) => s.view);
  const channelId = useStore((s) => s.channelId);
  const drawer = useDrawer();
  return (
    <Protection
      subject={view === "channel" ? "Cette conversation" : "Cette vue"}
      level={1}
      watch={`${view}:${channelId}`}
      focus={focusComposer}
      frame={(content) => (
        <main className="main" inert={drawer}>
          <DrawerToggle />
          {content}
        </main>
      )}
    >
      <Main />
    </Protection>
  );
}

/** Le panneau de droite : en ouvrir un autre remet la zone, et il peut se fermer. */
function PanelZone() {
  const watch = useStore((s) => panelKey(s.rhs));
  const drawer = useDrawer();
  return (
    <Protection
      subject="Ce panneau"
      watch={watch}
      close={{ label: "Fermer le panneau", run: closeRhs }}
      frame={(content) => (
        <aside className="rhs" aria-label="Panneau en erreur" inert={drawer}>
          {content}
        </aside>
      )}
    >
      <RightPanel />
    </Protection>
  );
}

export default function App() {
  const session = useStore((s) => s.session);
  useShortcuts();
  useChannelHistory();
  useHoverBarEscape();
  useDrawerRules();
  usePageTitle();
  useEffect(() => {
    // Mise à jour de l’app (#10) : au lancement, puis toutes les 6 heures. Pas pendant
    // l’essai de démarrage d’une version (#816), qui ne touche pas au réseau.
    void start().then((probing) => probing || startUpdateChecks());
  }, []);

  // Sous les effets ci-dessus : « Réessayer » ne relance pas le démarrage.
  return (
    <AppProtection watch={session.kind}>
      <Screen session={session} />
    </AppProtection>
  );
}

/** L’écran de la session : l’ouverture, la connexion, puis les conversations. */
function Screen({ session }: { session: SessionState }) {
  const drawer = useDrawer();
  switch (session.kind) {
    case "loading":
      return <LoadingScreen />;
    case "loggedOut":
      return <LoginScreen error={session.error} notice={session.notice} />;
    case "loggingIn":
      return <WaitingBrowser homeserver={session.homeserver} url={session.url} />;
    case "syncing":
      return <SyncingScreen />;
    case "rescue":
      return <RescueScreen />;
    case "needsRecovery":
      return <RecoveryScreen error={session.error} />;
    case "ready":
      return (
        <div className={drawer ? "app drawer-open" : "app"}>
          <ChannelsZone />
          {/* Fenêtre très étroite : un clic à côté du tiroir le referme. */}
          {drawer && <div className="side-scrim" onClick={() => closeDrawer()} />}
          <MainZone />
          <PanelZone />
          <Modals />
          <RecoveryDialog />
          <Toast />
          <Announcer />
          <LinkStatus />
        </div>
      );
  }
}
