// Alpaga sur téléphone : onglets en bas, canal et fil en pleine page par-dessus.
// Même moteur et même magasin que le bureau ; les fenêtres (inviter, paramètres,
// compte…) sont celles du bureau, affichées en plein écran.

import { useEffect, useRef, type ReactNode } from "react";
import { Announcer } from "../components/Announcer";
import { Modals } from "../components/Dialogs";
import { IconAt, IconSearch, IconThreads, IconUser } from "../components/icons";
import { AppProtection, Protection } from "../components/Protection";
import { panelKey, panelTitle, RightPanel } from "../components/RightPanel";
import { useThreads } from "../components/useThreads";
import { RescueScreen } from "../components/Rescue";
import { LoginScreen, RecoveryDialog, RecoveryScreen, WaitingBrowser } from "../components/Welcome";
import { pageTitle, sessionScreen } from "../lib/a11y";
import { plural } from "../lib/format";
import { DOWN_WAITING, type SyncDown } from "../lib/panne";
import { parsePermalink } from "../lib/permalinks";
import type { SessionState } from "../lib/types";
import {
  channelById,
  boot,
  cancelVerification,
  channelTitle,
  closeChannel,
  closeDirectDraft,
  closeModal,
  closeRhs,
  getState,
  markCurrentRead,
  setAutoOpen,
  setState,
  teamsWithUnreadThreads,
  unreadThreadCount,
  useStore,
  type State,
} from "../lib/store";
import { AccountTab, MentionsTab, SearchTab, ThreadsTab } from "./Tabs";
import { setLayers, watchBack } from "./backStack";
import { ChannelScreen } from "./ChannelScreen";
import { DirectScreen } from "./DirectScreen";
import { Home, TeamDrawer } from "./Home";
import { IconChats } from "./icons";
import { useIncomingShare } from "./incoming";
import { IncomingShareDialog, IncomingShareWaiting } from "./IncomingShare";
import { closeSheet, closeTeams, getNav, openSheet, resetNav, setTab, useNav, type Tab } from "./nav";
import { ActionSheet, findMessage } from "./Sheets";
import { swipeBack } from "./swipeBack";
import { swipeToReply } from "./swipeReply";
import icone from "./mascotte/icone.webp";
import "./mobile.css";

/** Android : marges du système et clavier, donnés par MainActivity (pixels CSS). */
interface AndroidInsets {
  top: number;
  right: number;
  bottom: number;
  left: number;
  ime: boolean;
}
const androidBridge = (window as { AlpagaAndroid?: { insets(): string } }).AlpagaAndroid;

/**
 * Hauteur visible : le clavier réduit la zone utile. Sur iOS, la page ne se
 * redimensionne pas d’elle-même ; on suit `visualViewport`. Sur Android, la
 * page s’affiche sous les barres du système : l’activité donne leurs marges et
 * raccourcit la page quand le clavier s’ouvre.
 */
function useViewportHeight() {
  useEffect(() => {
    const vv = window.visualViewport;
    if (!vv) return;
    const root = document.documentElement;
    // Hauteur sans clavier, relevée quand aucun champ n’a le focus : selon la
    // version d’iOS, la page entière rétrécit avec le clavier, pas seulement
    // la zone visible.
    let full = window.innerHeight;
    const update = () => {
      const active = document.activeElement;
      const editing = active instanceof HTMLElement && (active.isContentEditable || /^(INPUT|TEXTAREA|SELECT)$/.test(active.tagName));
      if (!editing) full = window.innerHeight;
      let ime = false;
      if (androidBridge) {
        const insets = JSON.parse(androidBridge.insets()) as AndroidInsets;
        root.style.setProperty("--sat", `${insets.top}px`);
        root.style.setProperty("--sar", `${insets.right}px`);
        root.style.setProperty("--sab", `${insets.bottom}px`);
        root.style.setProperty("--sal", `${insets.left}px`);
        ime = insets.ime;
      }
      root.style.setProperty("--app-h", `${vv.height}px`);
      // Clavier ouvert : la barre d’onglets et la marge de la barre d’accueil s’effacent.
      root.classList.toggle("keyboard", ime || (editing && full - vv.height > 120));
      if (vv.offsetTop) window.scrollTo(0, 0);
    };
    // Pendant l’animation du clavier, iOS peut omettre le dernier « resize » :
    // un nouveau relevé peu après la prise de focus rattrape la hauteur finale.
    const timers: number[] = [];
    const settle = () => {
      timers.forEach(clearTimeout);
      timers.length = 0;
      for (const delay of [150, 400, 800]) timers.push(window.setTimeout(update, delay));
    };
    update();
    vv.addEventListener("resize", update);
    vv.addEventListener("scroll", update);
    window.addEventListener("alpaga-insets", update);
    document.addEventListener("focusin", settle);
    document.addEventListener("focusout", update);
    return () => {
      timers.forEach(clearTimeout);
      vv.removeEventListener("resize", update);
      vv.removeEventListener("scroll", update);
      window.removeEventListener("alpaga-insets", update);
      document.removeEventListener("focusin", settle);
      document.removeEventListener("focusout", update);
    };
  }, []);
}

/** Retour au premier plan : le canal affiché est lu. */
function useResumeRead() {
  useEffect(() => {
    const onVisible = () => document.visibilityState === "visible" && markCurrentRead();
    document.addEventListener("visibilitychange", onVisible);
    window.addEventListener("focus", markCurrentRead);
    return () => {
      document.removeEventListener("visibilitychange", onVisible);
      window.removeEventListener("focus", markCurrentRead);
    };
  }, []);
}

/** La personne d’une conversation à commencer, quand son écran est ouvert (#2025). */
const startingWith = (s: State) => (s.view === "direct" ? s.directDraft : null);

/** Couches ouvertes, de la plus profonde à celle du dessus. */
function useDepth(): number {
  const tab = useNav((n) => n.tab);
  const sheet = useNav((n) => n.sheet);
  const teams = useNav((n) => n.teams);
  const channelOpen = useStore((s) => s.channelId !== null);
  const starting = useStore((s) => startingWith(s) !== null);
  const layer = useStore((s) => isLayer(s.rhs));
  const modal = useStore((s) => s.modal !== null || s.showRecovery || s.verificationReceived);
  return [tab !== "home", channelOpen, starting, layer, modal, sheet !== null, teams].filter(Boolean).length;
}

/** Ferme la couche du dessus (bouton Retour d’Android, geste retour). */
function closeTop() {
  const s = getState();
  if (getNav().sheet) closeSheet();
  else if (getNav().teams) closeTeams();
  else if (s.verificationReceived) cancelVerification();
  else if (s.showRecovery) setState({ showRecovery: false });
  else if (s.modal) closeModal();
  else if (isLayer(s.rhs)) closeRhs();
  else if (startingWith(s)) closeDirectDraft();
  else if (s.channelId) closeChannel();
  else if (getNav().tab !== "home") setTab("home");
}

/** Autour des écrans empilés : le geste de retour de l’iPhone (#1447). */
const backFromEdge = (el: HTMLElement | null) => swipeBack(el, closeTop);

/**
 * Appui long : sur un message, ses actions (réagir, répondre, copier,
 * enregistrer) ; sur une de ses réactions, qui a réagi (#300) ; sur un canal de
 * la liste, les siennes (membres, rangement…) ; sur un lien, où il mène (#245).
 */
function useLongPress() {
  useEffect(() => {
    let timer: number | undefined;
    let start: { x: number; y: number } | null = null;
    // Le doigt levé après un appui long ne doit pas, en plus, ouvrir le canal.
    let swallowClick = false;

    const cancel = () => {
      window.clearTimeout(timer);
      timer = undefined;
      start = null;
    };
    const press = (target: HTMLElement): (() => void) | null => {
      const row = target.closest<HTMLElement>("[data-sheet-room]");
      if (row?.dataset.sheetRoom) {
        const roomId = row.dataset.sheetRoom;
        return () => {
          row.classList.add("pressed");
          openSheet({ kind: "channel", roomId, fromList: true });
        };
      }
      // Lien du texte d’un message : sa feuille montre où il mène, sans l’ouvrir (#245).
      // Les pastilles (personnes, canaux Tchap) s’ouvrent dans Alpaga : pas de feuille.
      const link = target.closest<HTMLAnchorElement>(".msg[data-id] .md a[href]:not(.pill)");
      const href = link?.getAttribute("href") ?? "";
      if (link && /^(?:https?:|mailto:)/i.test(href) && !parsePermalink(href)) {
        return () => openSheet({ kind: "link", href, text: link.textContent ?? "" });
      }
      const msg = target.closest<HTMLElement>(".msg[data-id]");
      const layer = msg?.closest<HTMLElement>("[data-room]");
      // Sur une réaction : qui a réagi (#300). Le doigt levé ne la retire ni ne l’ajoute.
      const chip = target.closest<HTMLElement>(".reaction[data-reaction]");
      if (chip?.dataset.reaction && msg?.dataset.id && layer?.dataset.room) {
        const sheet = {
          kind: "reactions" as const,
          roomId: layer.dataset.room,
          threadRoot: layer.dataset.thread || null,
          messageId: msg.dataset.id,
          key: chip.dataset.reaction,
        };
        return () => openSheet(sheet);
      }
      // Le nom et l’avatar de l’auteur sont des boutons (fiche, #531) : l’appui long y garde les actions du message.
      if (!msg || target.closest("button:not([data-person-card]), a, input, textarea, .spoiler")) return null;
      if (!layer?.dataset.room || !msg.dataset.id) return null;
      const sheet = {
        kind: "message" as const,
        roomId: layer.dataset.room,
        threadRoot: layer.dataset.thread || null,
        messageId: msg.dataset.id,
      };
      // Un message supprimé n’a plus d’actions, comme au bureau (#995).
      if (findMessage(sheet.roomId, sheet.threadRoot, sheet.messageId)?.m.kind === "redacted") return null;
      return () => {
        msg.classList.add("pressed");
        openSheet(sheet);
      };
    };
    const down = (e: PointerEvent) => {
      if (e.pointerType === "mouse" && e.button !== 0) return;
      const action = press(e.target as HTMLElement);
      if (!action) return;
      start = { x: e.clientX, y: e.clientY };
      timer = window.setTimeout(() => {
        timer = undefined;
        swallowClick = true;
        navigator.vibrate?.(10);
        action();
      }, 450);
    };
    const move = (e: PointerEvent) => {
      if (start && Math.hypot(e.clientX - start.x, e.clientY - start.y) > 10) cancel();
    };
    const click = (e: MouseEvent) => {
      if (!swallowClick) return;
      swallowClick = false;
      e.preventDefault();
      e.stopPropagation();
    };
    const up = () => {
      cancel();
      // Pas de clic après un appui long sur un élément sans clic : on oublie.
      window.setTimeout(() => (swallowClick = false), 400);
    };
    // Android ouvre un menu contextuel sur appui long : la feuille le remplace.
    const menu = (e: Event) => {
      if ((e.target as HTMLElement).closest?.(".msg[data-id], [data-sheet-room]")) e.preventDefault();
    };
    document.addEventListener("pointerdown", down);
    document.addEventListener("pointermove", move);
    document.addEventListener("pointerup", up);
    document.addEventListener("pointercancel", cancel);
    document.addEventListener("click", click, true);
    document.addEventListener("contextmenu", menu);
    return () => {
      cancel();
      document.removeEventListener("pointerdown", down);
      document.removeEventListener("pointermove", move);
      document.removeEventListener("pointerup", up);
      document.removeEventListener("pointercancel", cancel);
      document.removeEventListener("click", click, true);
      document.removeEventListener("contextmenu", menu);
    };
  }, []);
}

/** Fil, membres, enregistrés : pleine page par-dessus le reste. Recherche et mentions sont des onglets. */
function isLayer(rhs: ReturnType<typeof getState>["rhs"]) {
  return rhs !== null && rhs.kind !== "search";
}

function Toast() {
  const toast = useStore((s) => s.toast);
  const spoken = useStore((s) => s.spoken);
  // La région reste en place : un lecteur d’écran ne lit que ce qui s’y ajoute.
  return (
    <div className="live-region" role="status">
      {toast && <div className="toast">{toast}</div>}
      {/* Dit sans être montré, comme au bureau (#997) : canaux marqués lus, rappel programmé… */}
      {spoken && <div className="sr-only">{spoken}</div>}
    </div>
  );
}

function TabBar({ covered }: { covered: boolean }) {
  const tab = useNav((n) => n.tab);
  const channels = useStore((s) => s.channels);
  const unverified = useStore((s) => s.mode === "tauri" && s.session.kind === "ready" && !s.session.verified);
  // Une invitation à une équipe (#1080) attend dans cet onglet, comme celle à un canal.
  const teamInvites = useStore((s) => s.teamInvites.length);
  const unreadChats = channels.filter((c) => (c.unread || c.invited) && !c.lowPriority).length + teamInvites;
  const mentions = channels.reduce((n, c) => n + c.mentions, 0);
  const freshThreads = useThreads(unreadThreadCount);
  // Un de « Mes fils » attend dans une autre équipe : l’onglet « Fils » ne le montre pas, et c’est
  // d’ici qu’on ouvre le tiroir des équipes (#1643).
  const elsewhere = useThreads(teamsWithUnreadThreads);
  const waiting = unreadChats > 0 || elsewhere.size > 0;
  // `spoken` : ce que disent la pastille ou le point, pour les lecteurs d’écran.
  const items: { id: Tab; label: string; icon: ReactNode; badge?: number; dot?: boolean; spoken?: string }[] = [
    {
      id: "home",
      label: "Canaux",
      icon: <IconChats />,
      dot: waiting,
      spoken: waiting ? "messages non lus" : undefined,
    },
    {
      id: "threads",
      label: "Fils",
      icon: <IconThreads size={22} />,
      badge: freshThreads,
      spoken: freshThreads ? plural(freshThreads, "fil non lu", "fils non lus") : undefined,
    },
    {
      id: "mentions",
      label: "Mentions",
      icon: <IconAt size={22} />,
      badge: mentions,
      spoken: mentions ? plural(mentions, "non lue", "non lues") : undefined,
    },
    { id: "search", label: "Rechercher", icon: <IconSearch size={22} /> },
    {
      id: "account",
      label: "Compte",
      icon: <IconUser size={22} />,
      spoken: unverified ? "session non vérifiée" : undefined,
    },
  ];
  return (
    <nav className="m-tabbar" aria-label="Sections" inert={covered}>
      {items.map((item) => (
        <button
          key={item.id}
          type="button"
          className="m-tab"
          aria-current={tab === item.id ? "page" : undefined}
          aria-label={item.spoken ? `${item.label}, ${item.spoken}` : undefined}
          onClick={() => setTab(item.id)}
        >
          <span className="m-tab-icon">
            {item.icon}
            {item.badge ? <span className="m-tab-badge">{item.badge > 99 ? "99+" : item.badge}</span> : null}
            {!item.badge && item.dot ? <span className="m-tab-dot" /> : null}
          </span>
          <span className="m-tab-label">{item.label}</span>
        </button>
      ))}
    </nav>
  );
}

/** L’onglet ouvert ; en panne, les autres restent, et y passer le remet (#1694). */
function TabPage() {
  const tab = useNav((n) => n.tab);
  return (
    <Protection subject="Cet écran" level={1} watch={tab}>
      <OpenTab tab={tab} />
    </Protection>
  );
}

function OpenTab({ tab }: { tab: Tab }) {
  switch (tab) {
    case "home":
      return <Home />;
    case "threads":
      return <ThreadsTab />;
    case "mentions":
      return <MentionsTab />;
    case "search":
      return <SearchTab />;
    case "account":
      return <AccountTab />;
  }
}

function RhsLayer() {
  const rhs = useStore((s) => s.rhs);
  if (!isLayer(rhs) || !rhs) return null;
  const room = rhs.kind === "thread" ? rhs.roomId : "";
  const thread = rhs.kind === "thread" ? rhs.rootId : "";
  return (
    <div ref={swipeToReply} className="m-layer m-rhs" data-room={room || undefined} data-thread={thread}>
      <Protection subject="Cet écran" level={1} watch={panelKey(rhs)} close={{ label: "Revenir", run: closeRhs }}>
        <RightPanel />
      </Protection>
    </div>
  );
}

const TAB_TITLES: Record<Tab, string> = {
  home: "Canaux",
  threads: "Fils de discussion",
  mentions: "Mentions",
  search: "Recherche",
  account: "Compte",
};

/** L'écran du dessus, celui dont le titre est lisible : couche, canal ouvert, sinon onglet. */
function topScreen(s: State, tab: Tab): string | undefined {
  if (s.session.kind !== "ready") return sessionScreen(s.session.kind);
  if (s.rhs && isLayer(s.rhs)) return panelTitle(s.rhs);
  const person = startingWith(s);
  if (person) return person.name;
  const channel = channelById(s, s.channelId);
  return channel ? channelTitle(channel) : TAB_TITLES[tab];
}

/** Titre de la fenêtre : l'écran du dessus, « #général – Alpaga » (RGAA 8.6). */
function usePageTitle() {
  const tab = useNav((n) => n.tab);
  const screen = useStore((s) => topScreen(s, tab));
  useEffect(() => {
    document.title = pageTitle(screen);
  }, [screen]);
}

/**
 * Les onglets n’ont plus de bandeau en haut (#270) : un filet sépare leur titre de la
 * liste dès qu’elle défile, comme sur iOS et Android. Ce qui défile porte `data-scrolled` ;
 * la liste d’un autre onglet arrive sans.
 */
function useScrolledMark() {
  const ref = useRef<HTMLDivElement>(null);
  useEffect(() => {
    const page = ref.current;
    if (!page) return;
    const onScroll = (e: Event) => {
      if (e.target instanceof HTMLElement) e.target.toggleAttribute("data-scrolled", e.target.scrollTop > 0);
    };
    page.addEventListener("scroll", onScroll, { capture: true, passive: true });
    return () => page.removeEventListener("scroll", onScroll, { capture: true });
  }, []);
  return ref;
}

function Shell() {
  const channel = useStore((s) => channelById(s, s.channelId));
  const person = useStore(startingWith);
  const layer = useStore((s) => isLayer(s.rhs));
  const depth = useDepth();
  const page = useScrolledMark();
  // Bouton Retour d’Android : une entrée de l’historique par couche ouverte (backStack.ts).
  useEffect(() => setLayers(depth), [depth]);
  useLongPress();
  // Un écran recouvert par un autre devient inerte : le lecteur d’écran ne lit
  // que celui du dessus (et ses titres), et Tab ne va plus dans ce qu’on ne voit pas.
  const covered = channel !== undefined || person !== null || layer;
  return (
    <div className="m-app">
      {/* Un seul main, autour des écrans empilés (RGAA 9.2) : celui du dessus est le seul
          lisible, les autres sont inertes. Les onglets, dessous, restent hors du main. */}
      <main ref={backFromEdge} className="m-main">
        <div className="m-page" ref={page} inert={covered}>
          <TabPage />
        </div>
        {channel && (
          <Protection
            key={channel.id}
            subject="Cette conversation"
            level={1}
            close={{ label: "Retour aux canaux", run: closeChannel }}
            frame={(content) => (
              <section className="m-layer m-channel" aria-label="Conversation en erreur" inert={person !== null || layer}>
                {content}
              </section>
            )}
          >
            <ChannelScreen c={channel} covered={person !== null || layer} />
          </Protection>
        )}
        {person && (
          <Protection
            key={person.userId}
            subject="Cette conversation"
            level={1}
            close={{ label: "Retour", run: closeDirectDraft }}
            frame={(content) => (
              <section className="m-layer m-channel" aria-label="Conversation en erreur" inert={layer}>
                {content}
              </section>
            )}
          >
            <DirectScreen person={person} covered={layer} />
          </Protection>
        )}
        <RhsLayer />
      </main>
      <TabBar covered={covered} />
      <Modals />
      <IncomingShareDialog />
      <RecoveryDialog />
      <TeamDrawer />
      <ActionSheet />
      <Toast />
      <Announcer />
    </div>
  );
}

/**
 * Ouverture et synchronisation : l’icône d’Alpaga au centre, à la place et à la
 * taille de celle de l’écran de lancement (iOS et Android), qui s’efface sans saut.
 */
function SplashScreen({ text, down = false }: { text: string; down?: SyncDown | false }) {
  return (
    <div className="m-splash" role="status">
      <img className="m-splash-icon" src={icone} width={120} height={120} alt="" draggable={false} />
      <div className="m-splash-wait">
        <div className="spinner" />
        <span>{text}</span>
        {down && <span>{DOWN_WAITING[down]}</span>}
      </div>
    </div>
  );
}

/** La synchronisation avant l’ouverture, et la panne du serveur si elle dure (#1544). */
function SyncingSplash() {
  const down = useStore((s) => s.syncDown);
  return <SplashScreen text="Synchronisation de vos salons…" down={down} />;
}

export default function MobileApp() {
  const session = useStore((s) => s.session);
  usePageTitle();
  useViewportHeight();
  useResumeRead();
  useIncomingShare();
  useEffect(() => watchBack(closeTop), []);
  useEffect(() => {
    setAutoOpen(false);
    void boot();
  }, []);
  // Déconnexion, ou session fermée ailleurs : la navigation repart de zéro, et les entrées de ses
  // couches quittent l’historique avec elles (#999).
  const loggedOut = session.kind === "loggedOut";
  useEffect(() => {
    if (!loggedOut) return;
    resetNav();
    setLayers(0);
  }, [loggedOut]);

  // Sous les effets ci-dessus : « Réessayer » ne relance pas le démarrage.
  return (
    <AppProtection watch={session.kind}>
      {session.kind === "ready" ? (
        <Shell />
      ) : (
        <div className="m-session">
          <SessionScreen session={session} />
          {/* Partage reçu avant la connexion (#962) : il attend, sous chacun de ses écrans. */}
          <IncomingShareWaiting />
          <Toast />
        </div>
      )}
    </AppProtection>
  );
}

/** L’écran d’une session pas encore ouverte. */
function SessionScreen({ session }: { session: Exclude<SessionState, { kind: "ready" }> }) {
  switch (session.kind) {
    case "loading":
      return <SplashScreen text="Ouverture de votre session…" />;
    case "loggedOut":
      return <LoginScreen error={session.error} notice={session.notice} />;
    case "loggingIn":
      return <WaitingBrowser homeserver={session.homeserver} />;
    case "syncing":
      return <SyncingSplash />;
    case "rescue":
      return <RescueScreen />;
    case "needsRecovery":
      return <RecoveryScreen error={session.error} />;
  }
}

