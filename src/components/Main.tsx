// Zone principale : un canal (en-tête, messages, saisie), la vue « Fils de discussion » ou la Synthèse.

import { memo, useEffect, useId, useLayoutEffect, useMemo, useRef, useState } from "react";
import { callCount, callText } from "../lib/a11y";
import { clip, coverage, digestStatus, digestTitle, EXCERPT_MAX, groupItems, latestDigest, period } from "../lib/digest";
import { closeDrawer, drawerClosedBy, isNarrow, openDrawer, useDrawer } from "../lib/drawer";
import { focusChannelList, focusComposer } from "../lib/focus";
import { formatDay, formatRelative, formatTime, plainPreview, plural } from "../lib/format";
import { openExternal } from "../lib/links";
import { DOWN_BANNER } from "../lib/panne";
import { tchapWebRoom } from "../lib/permalinks";
import { newMessagesLine } from "../lib/readmarker";
import {
  announce,
  channelById,
  channelTitle,
  chooseDigestModel,
  copyChannelLink,
  declineInvite,
  directKey,
  dismissUpdate,
  getState,
  goToMessage,
  installUpdate,
  isDirect,
  isExternal,
  joinChannel,
  knownThreads,
  backToLive,
  loadNewer,
  loadOlder,
  mainLabel,
  NOTIFY_CHOICES,
  openFiles,
  openPins,
  openMembers,
  openModal,
  openThread,
  railTeams,
  openDigestSetup,
  requestDigestKey,
  runDigest,
  send,
  sendFirstMessage,
  setNotifyMode,
  setState,
  setThreadsFilter,
  teamLabel,
  type TimelineState,
  tlKey,
  useStore,
} from "../lib/store";
import { notesOf } from "../lib/releaseNotes";
import type { Channel, DigestEntry, Person } from "../lib/types";
import { Composer } from "./Composer";
import { ErrorReportsNotice } from "./ErrorReports";
import { ReplacedBanner } from "./ReplacedBanner";
import {
  IconAlert,
  IconBell,
  IconCall,
  IconCheck,
  IconFile,
  IconChevron,
  IconDownload,
  IconLink,
  IconLock,
  IconLogout,
  IconMenu,
  IconPin,
  IconSettings,
  IconUserPlus,
  IconUsers,
  IconVideo,
} from "./icons";
import { BackToLive, BottomScroller, MessageRows, NewBelow, scrollBehavior, useArrivedBelow } from "./Messages";
import { Result } from "./RightPanel";
import { Bookmarks, VisioButton } from "./Suite";
import { DropTarget } from "./Uploads";
import { accessLabel, Avatar, channelIntro, channelName, EmptyState, isolated, MessageTime, sentence, useMenu } from "./ui";

function SessionBanner() {
  const unverified = useStore((s) => s.mode === "tauri" && s.session.kind === "ready" && !s.session.verified);
  const syncDown = useStore((s) => s.syncDown);
  const resuming = useStore((s) => s.syncResuming);
  // Synchronisation en panne (#563) : sans bandeau, rien ne disait que les messages n’arrivaient plus.
  // La zone d’annonce reste en place, vide quand tout va bien : une zone insérée déjà remplie
  // n’est pas toujours lue par les lecteurs d’écran.
  const sync = (
    <div role="status">
      {syncDown && (
        <div className="banner">
          <IconAlert />
          <span style={{ flex: 1 }}>
            {DOWN_BANNER[syncDown]}
          </span>
        </div>
      )}
      {/* Sortie de veille, nouveau réseau (#700) : sans ce bandeau, la liste figée avait l’air à jour. */}
      {resuming && !syncDown && (
        <div className="banner banner-info">
          <span style={{ flex: 1 }}>
            {resuming === "veille" ? "Sortie de veille" : "Nouveau réseau"} : mise à jour des messages…
          </span>
        </div>
      )}
    </div>
  );
  return (
    <>
      {sync}
      <UpdateBanner />
      <ErrorReportsNotice />
      {unverified && !syncDown && (
        <div className="banner" role="status">
          <IconAlert />
          <span style={{ flex: 1 }}>
            Session non vérifiée : l’historique chiffré peut rester illisible sur cet appareil.
          </span>
          <button type="button" className="btn-link" onClick={() => setState({ showRecovery: true })}>
            Saisir la clé de récupération
          </button>
        </div>
      )}
    </>
  );
}

/**
 * Nouvelle version de l’app de bureau (#10) : proposée, jamais imposée. « Plus tard » ferme
 * l’avis jusqu’au prochain lancement ; la mise à jour reste dans « À propos d’Alpaga ».
 */
function UpdateBanner() {
  const update = useStore((s) => s.update);
  const dismissed = useStore((s) => s.updateDismissed);
  let body = null;
  if (update.kind === "available" && dismissed !== update.version) {
    body = (
      <>
        <span className="grow">Alpaga {update.version} est disponible.</span>
        {notesOf(update).length > 0 && (
          <button type="button" className="btn-link" onClick={() => openModal("release-notes")}>
            Nouveautés
          </button>
        )}
        <button type="button" className="btn-link" onClick={() => void installUpdate()}>
          Installer et redémarrer
        </button>
        <button type="button" className="btn-link" onClick={dismissUpdate}>
          Plus tard
        </button>
      </>
    );
  } else if (update.kind === "installing") {
    body = (
      // Le pourcentage change sans cesse : il se voit, mais la zone d’annonce ne dit l’installation qu’une fois.
      <span className="grow">
        Installation d’Alpaga {update.version}
        {update.percent === null ? (
          "…"
        ) : (
          <>
            <span aria-hidden="true">{`\u00a0: ${update.percent}\u00a0%`}</span>.
          </>
        )}{" "}
        Alpaga redémarrera de lui-même.
      </span>
    );
  } else if (update.kind === "failed" && update.version && dismissed !== update.version) {
    body = (
      <>
        <span className="grow">La mise à jour vers Alpaga {update.version} a échoué{"\u00a0"}: {update.message}</span>
        <button type="button" className="btn-link" onClick={() => void installUpdate()}>
          Réessayer
        </button>
        <button type="button" className="btn-link" onClick={dismissUpdate}>
          Plus tard
        </button>
      </>
    );
  }
  // Zone d’annonce toujours en place, comme celle de la synchronisation.
  return (
    <div role="status">
      {body && (
        <div className="banner banner-info">
          <IconDownload />
          {body}
        </div>
      )}
    </div>
  );
}

function ChannelHeader({ c }: { c: Channel }) {
  const external = useStore((s) => isExternal(s, c));
  const direct = isDirect(c);
  return (
    <header className="head">
      <div className="grow">
        <div style={{ display: "flex", alignItems: "center", gap: 10, minWidth: 0 }}>
          {direct ? <h1 className="ellipsis">{channelTitle(c)}</h1> : <ChannelMenu c={c} />}
          <span className={`chip${c.encrypted ? "" : " warn"}`} title={accessLabel(c, external)}>
            <IconLock size={12} />
            <span className="chip-text">{accessLabel(c, external)}</span>
          </span>
        </div>
        <div className="head-topic ellipsis">{c.topic || (direct ? "Conversation privée" : "Aucun objet défini")}</div>
      </div>
      {!c.invited && <VisioButton c={c} />}
      {!c.invited && <PinsButton roomId={c.id} />}
      {!direct && c.memberCount > 0 && <MembersButton count={c.memberCount} />}
    </header>
  );
}

/**
 * Appel de groupe en cours dans le canal (#1160), sous l’en-tête. Tant qu’Alpaga n’a pas sa
 * fenêtre d’appel (#1161), le bouton mène à Tchap web. L’appel est dit une fois, à l’ouverture
 * du canal ou quand il y commence, pas à chaque arrivée.
 */
function CallBanner({ c }: { c: Channel }) {
  const participants = c.callParticipants ?? 0;
  const active = participants > 0;
  // Le nombre ne relance pas l’annonce : il n’est pas parmi les dépendances.
  useEffect(() => {
    if (active) announce(callText(c, participants));
  }, [c.id, active]);
  if (!active) return null;
  return (
    <div className="banner banner-info" role="group" aria-label="Appel de groupe">
      <IconCall />
      <span className="grow">
        <strong>Appel de groupe en cours</strong> · {callCount(participants)}
      </span>
      <button type="button" className="btn btn-sm btn-secondary" onClick={() => openExternal(tchapWebRoom(c.id))}>
        Ouvrir dans Tchap web
      </button>
    </div>
  );
}

function InviteView({ c }: { c: Channel }) {
  return (
    <div className="invite">
      <h2>Invitation à rejoindre {channelName(c)}</h2>
      <p>{c.topic || "Vous avez été invité dans cette conversation."}</p>
      <div className="actions">
        <button type="button" className="btn btn-secondary" onClick={() => void declineInvite(c.id)}>
          Refuser
        </button>
        <button type="button" className="btn btn-primary" onClick={() => void joinChannel(c.id, [])}>
          Rejoindre
        </button>
      </div>
    </div>
  );
}

function ChannelView({ c }: { c: Channel }) {
  const timeline = useStore((s) => s.timelines[tlKey(c.id, null)]);
  const external = useStore((s) => isExternal(s, c));
  const teamName = useStore((s) => {
    const team = railTeams(s.teams, s.channels).find((t) => c.teamIds.includes(t.id));
    return team?.name ?? "l’équipe";
  });
  const newFrom = useNewMessagesLine(c, timeline);
  const items = timeline?.items ?? [];
  const atStart = timeline?.atStart ?? false;
  // Canal ouvert sur un message (#614) : la suite se charge à la demande.
  const focus = timeline?.focus ?? null;
  // Des messages arrivent pendant qu'on lit plus haut : un bouton ramène en bas (#358).
  const scroller = useRef<HTMLDivElement>(null);
  const below = useArrivedBelow(items);
  const jump = () => {
    below.reset();
    scroller.current?.scrollTo({ top: 0, behavior: scrollBehavior() });
    focusComposer();
  };

  return (
    <>
      <ChannelHeader c={c} />
      {!c.invited && <CallBanner c={c} />}
      {!c.invited && <Bookmarks c={c} />}
      <SessionBanner />
      <ReplacedBanner c={c} />
      {c.invited ? (
        <InviteView c={c} />
      ) : (
        <DropTarget draftKey={tlKey(c.id, null)} place={<>« {channelName(c)} »</>}>
          <BottomScroller
            resetKey={c.id}
            onNearTop={() => void loadOlder(c.id, null)}
            onBottom={below.onBottom}
            scrollerRef={scroller}
          >
            {atStart ? (
              <div className="intro">
                <div className="intro-title">
                  {isDirect(c) ? sentence`Conversation avec ${c.name}` : sentence`Début de ${channelName(c)}`}
                </div>
                <p>{channelIntro(c, teamName, external)}</p>
              </div>
            ) : timeline?.error ? (
              // Un élément à part (`key`) : une alerte n’est dite que si elle apparaît (#1031).
              <div key="erreur" className="history-status" role="alert">
                Impossible de charger ce canal : {timeline.error}
              </div>
            ) : (
              <div key="chargement" className="history-status">
                Chargement de l’historique…
              </div>
            )}
            <MessageRows
              roomId={c.id}
              threadRoot={null}
              items={items}
              onOpenThread={(m) => m.eventId && void openThread(c.id, m.eventId)}
              newFrom={newFrom}
            />
            {focus && !focus.atEnd && (
              <div className="history-status">
                <button type="button" className="btn-link" onClick={() => void loadNewer(c.id)}>
                  Afficher les messages suivants
                </button>
              </div>
            )}
          </BottomScroller>
          {focus ? (
            <BackToLive
              onJump={() => {
                void backToLive(c.id);
                focusComposer();
              }}
            />
          ) : (
            <NewBelow count={below.count} onJump={jump} />
          )}
          <Composer
            draftKey={tlKey(c.id, null)}
            focusKey={c.id}
            roomId={c.id}
            label={`Message dans ${channelTitle(c)}`}
            placeholder={`Écrire dans ${channelTitle(c)}`}
            onSend={(body) => void send(c.id, null, body)}
          />
        </DropTarget>
      )}
    </>
  );
}

/**
 * Repère « Nouveaux messages » du canal ouvert (#358), d'après le moteur (#366) : l'`id` du
 * premier message nouveau, ou `null`. Il ne vaut que pour un canal non lu à l'ouverture.
 * L'historique plus haut se charge s'il le faut pour le trouver. Il ne bouge plus ensuite
 * pendant la visite, sauf pour aller au vrai repère quand l'historique chargé le fait
 * apparaître. Le canal s'ouvre sur lui quand il est plus haut que l'écran, si l'on n'a pas
 * déjà fait défiler soi-même.
 */
function useNewMessagesLine(c: Channel, timeline: TimelineState | undefined) {
  // Les non-lus à l'ouverture, avant que la lecture ne les efface.
  const [unread] = useState(() => Math.max(c.unreadCount ?? 0, c.unread ? 1 : 0));
  const [pages, setPages] = useState(0);
  // Marqué non lu à partir d’un message (#741) : le repère va au-dessus de lui, cherché plus
  // haut dans l’historique s’il le faut, même pendant la visite où on l’a marqué.
  const markedFrom = useStore((s) => s.unreadFrom[c.id] ?? null);
  const readMarker = markedFrom ?? timeline?.readMarker ?? null;
  const { from, more } = newMessagesLine({
    // Un canal rouvert montre d’abord des messages gardés, sans les nouveaux : le repère se
    // cherche dans la réponse du moteur (#1489).
    items: timeline && !timeline.loading ? timeline.items : [],
    atStart: timeline?.atStart ?? false,
    readMarker,
    unread: markedFrom ? Number.MAX_SAFE_INTEGER : unread,
    pages,
  });
  // Canal ouvert sur un message (#614) : le repère n'y est pas cherché plus haut.
  const focused = Boolean(timeline?.focus);
  useEffect(() => {
    if (!more || focused) return;
    let live = true;
    void loadOlder(c.id, null).then(() => live && setPages((n) => n + 1));
    return () => {
      live = false;
    };
  }, [more, pages, c.id, focused]);
  const kept = useRef<string | null>(null);
  if (from && (kept.current === null || from === readMarker)) kept.current = from;
  const line = kept.current;

  // Défilement fait par la personne, et non par le chargement de l'historique.
  const moved = useRef(false);
  useEffect(() => {
    const scroller = document.querySelector<HTMLElement>("main .scroller");
    if (!scroller) return;
    const stop = () => {
      moved.current = true;
    };
    const events = ["wheel", "touchmove", "keydown", "pointerdown"] as const;
    events.forEach((e) => scroller.addEventListener(e, stop, { passive: true }));
    return () => events.forEach((e) => scroller.removeEventListener(e, stop));
  }, []);
  // Une fois par visite : le canal s'ouvre sur le repère s'il est plus haut que l'écran.
  const shown = useRef(false);
  useLayoutEffect(() => {
    if (!line || shown.current) return;
    shown.current = true;
    if (moved.current) return;
    const el = document.querySelector<HTMLElement>("main .new-line");
    const scroller = el?.closest<HTMLElement>(".scroller");
    if (el && scroller && el.getBoundingClientRect().top < scroller.getBoundingClientRect().top) {
      el.scrollIntoView({ block: "start" });
    }
  }, [line]);
  return line;
}

function ThreadsView() {
  const timelines = useStore((s) => s.timelines);
  const channels = useStore((s) => s.channels);
  const participated = useStore((s) => s.participated);
  const threadsRead = useStore((s) => s.threadsRead);
  const filter = useStore((s) => s.threadsFilter);
  const loading = useStore((s) => s.participatedLoading);
  const threads = useMemo(
    () => knownThreads(getState()),
    [timelines, channels, participated, threadsRead, filter],
  );
  const mode = useStore((s) => s.mode);
  const mine = filter === "mine";
  return (
    <>
      <header className="head">
        <div className="grow">
          <h1>Fils de discussion</h1>
          <div className="head-topic">
            {mine
              ? "Les fils où vous avez participé, dans tous vos canaux"
              : mode === "demo"
                ? "Les fils de toutes vos équipes"
                : "Les fils des canaux consultés sur cet appareil et ceux où vous avez participé"}
            {loading && " · recherche en cours…"}
          </div>
        </div>
        <div className="segmented" role="group" aria-label="Fils affichés" style={{ flex: "none" }}>
          <button type="button" aria-pressed={mine} onClick={() => setThreadsFilter("mine")}>
            Mes fils
          </button>
          <button type="button" aria-pressed={!mine} onClick={() => setThreadsFilter("all")}>
            Tous les fils
          </button>
        </div>
      </header>
      <SessionBanner />
      <div className="cards">
        {threads.length === 0 && (
          <EmptyState pose={loading ? "ordinateur" : "casque"}>
            {loading
              ? "Recherche des fils dans vos canaux…"
              : mine
                ? "Aucun fil pour l’instant : répondez dans un fil, il apparaîtra ici."
                : "Aucun fil pour l’instant. Ouvrez un canal : ses fils apparaîtront ici."}
          </EmptyState>
        )}
        {/* Pas de liste vide : sans fil, le message ci-dessus suffit. */}
        <div className="flex-list" role={threads.length > 0 ? "list" : undefined}>
          {threads.map(({ roomId, root, fresh }) => {
            const c = channelById(getState(), roomId);
            if (!c || !root.thread || !root.eventId) return null;
            const rootId = root.eventId;
            return (
              <div key={rootId} role="listitem">
                <button
                  type="button"
                  className={`card${fresh ? " fresh" : ""}`}
                  onClick={() => void openThread(roomId, rootId)}
                >
                  <span className="card-where">
                    <span>
                      {channelName(c)} · {isolated(teamLabel(getState(), c))}
                    </span>
                    {fresh && <span className="card-new">Nouvelles réponses</span>}
                  </span>
                  <span className="card-row">
                    <Avatar id={root.sender} name={root.senderName} size={28} avatar={root.senderAvatar} />
                    <span style={{ display: "block", minWidth: 0 }}>
                      <span style={{ display: "block", fontWeight: 700 }}>{root.senderName}</span>
                      <span className="result-text">{plainPreview(root.body)}</span>
                      <span className="card-meta">
                        {plural(root.thread.count, "réponse", "réponses")}
                        {root.thread.latestTs ? ` · dernière ${formatRelative(root.thread.latestTs)}` : ""}
                        {root.thread.latestSender ? sentence` par ${root.thread.latestSender}` : ""}
                      </span>
                    </span>
                  </span>
                </button>
              </div>
            );
          })}
        </div>
      </div>
    </>
  );
}

/**
 * La Synthèse (#1022) : les synthèses que le moteur a écrites, de la plus ancienne à la plus
 * récente comme un canal, ouverte sur la plus récente. Titres, résumés et extraits viennent
 * d’un modèle et de messages d’autres comptes : rendus en texte, jamais en HTML ni en liens.
 */
function DigestView() {
  const digest = useStore((s) => s.digest);
  const failure = useStore((s) => s.digestError);
  const status = digestStatus(digest, failure);
  const latest = latestDigest(digest);
  // « Nouvelle » ne bouge pas pendant la visite : ouvrir la vue avance aussitôt le repère de lecture.
  const [seenAtOpen] = useState(digest.seen);
  // « Aujourd’hui » et « Hier » dépendent du jour, relu à chaque rendu de la vue : les cartes sont
  // redessinées au premier état reçu du moteur après minuit, pas à minuit même.
  const day = new Date().toDateString();
  const list = useRef<HTMLDivElement>(null);
  /** Où la vue a posé la liste, `null` avant de l’avoir posée. */
  const placed = useRef<number | null>(null);
  /**
   * La liste est-elle restée où la vue l’a posée, ou plus bas ? Noté à chaque défilement, et non
   * relu de `placed` à l’arrivée d’une synthèse : quand la liste grandit (fenêtre agrandie,
   * bandeau fermé), sa fin remonte au-dessus de `placed` sans que personne n’ait rien lu d’ancien.
   */
  const following = useRef(true);
  /**
   * Date de la plus récente des synthèses qui sont venues à l’écran. Celles d’après sont arrivées
   * pendant qu’on en lisait une ancienne : la vue ouverte, le repère de lecture les compte déjà
   * lues, et « ↓ N nouvelles synthèses » y mène, comme « ↓ N nouveaux messages » dans un canal.
   */
  const [shown, setShown] = useState(latest);
  const below = digest.entries.filter((entry) => entry.ts > shown).length;
  const latestNow = useRef(latest);
  latestNow.current = latest;
  /**
   * Le titre de la plus récente est entier à l’écran, ou déjà passé : elle est vue, et celles
   * d’avant aussi. Son bord seul ne suffit pas : la liste au bas, une carte ajoutée en montre
   * quelques pixels (la marge du bas de la liste dépasse l’écart entre deux cartes).
   */
  const sawLatest = (el: HTMLElement) => {
    const title = el.querySelector("article:last-of-type h2");
    if (title && title.getBoundingClientRect().bottom <= el.getBoundingClientRect().bottom) setShown(latestNow.current);
  };
  /**
   * Le focus est-il dans la liste ? Une synthèse est focalisable pour que « ↓ » y mène le focus :
   * un clic dans son texte la focalise aussi, sans qu’on y lise au clavier. Celle-là ne compte pas.
   */
  const focusIn = (el: HTMLElement) => {
    const active = document.activeElement;
    return !!active && el.contains(active) && !active.matches("article:not(:focus-visible)");
  };
  /** Le début de la plus récente en haut de la liste. `following` suit au défilement que cela provoque. */
  const place = (el: HTMLElement) => {
    el.scrollTop = el.scrollHeight;
    const last = el.querySelector("article:last-of-type");
    // Plus haute que l’écran, la synthèse se lit depuis son titre, pas depuis sa fin.
    const hidden = last ? el.getBoundingClientRect().top - last.getBoundingClientRect().top : 0;
    if (hidden > 0) el.scrollTop -= hidden + 16;
    placed.current = el.scrollTop;
    setShown(latestNow.current);
  };
  useEffect(() => {
    const el = list.current;
    if (!el) return;
    const onScroll = () => {
      following.current =
        placed.current === null || el.scrollTop >= Math.min(placed.current, el.scrollHeight - el.clientHeight) - 1;
      sawLatest(el);
    };
    el.addEventListener("scroll", onScroll);
    // La liste agrandie (fenêtre, bandeau fermé) peut découvrir la synthèse arrivée sans défilement.
    const resized = new ResizeObserver(() => sawLatest(el));
    resized.observe(el);
    return () => {
      el.removeEventListener("scroll", onScroll);
      resized.disconnect();
    };
  }, []);
  // À l’ouverture, et quand une synthèse arrive : le début de la plus récente en haut de la liste.
  // La liste remontée vers une ancienne, ou le focus dans la liste : rien ne bouge sous les yeux,
  // et la synthèse arrivée, si elle n’est pas déjà à l’écran, attend sous « ↓ ».
  useLayoutEffect(() => {
    const el = list.current;
    if (!el) return;
    if (placed.current !== null && (!following.current || focusIn(el))) {
      sawLatest(el);
      return;
    }
    place(el);
  }, [latest]);
  /** « ↓ N nouvelles synthèses » : la plus récente à l’écran ; le focus du bouton, qui disparaît, passe à elle. */
  const jump = (button: HTMLButtonElement) => {
    const el = list.current;
    if (!el) return;
    const keyboard = button.matches(":focus-visible");
    place(el);
    if (keyboard) el.querySelector<HTMLElement>("article:last-of-type")?.focus({ preventScroll: true });
  };
  return (
    <>
      <header className="head">
        <div className="grow">
          <h1>Synthèse</h1>
          {/* Zone d’annonce toujours en place, comme celle de la synchronisation. */}
          <div className="head-topic" role="status">
            {!status.error && status.text}
          </div>
        </div>
        <button
          type="button"
          className="btn btn-secondary"
          style={{ flex: "none" }}
          // Pendant l’exécution, le bouton garde le focus : aria-disabled, pas disabled.
          aria-disabled={digest.running || undefined}
          aria-busy={digest.running || undefined}
          onClick={() => void runDigest()}
        >
          Actualiser
        </button>
        {/* Une icône : avec « Actualiser », un second libellé sortirait d’une fenêtre de 320 px. */}
        <button type="button" className="icon-btn icon-btn-lg" aria-label="Réglages" title="Réglages" onClick={openDigestSetup}>
          <IconSettings />
        </button>
      </header>
      <SessionBanner />
      {/* L’échec, dit tout de suite ; les synthèses déjà écrites restent dessous. */}
      <div role="alert">
        {status.error && (
          <div className="banner">
            <IconAlert />
            {/* Le texte vient du service du modèle : sans espace, il est coupé où il faut. */}
            <span style={{ flex: 1, minWidth: 0, overflowWrap: "anywhere" }}>{status.text}</span>
            {/* La clé se saisit dans la fenêtre de confirmation, que le moteur ouvre. */}
            {status.needsKey && (
              <button type="button" className="btn btn-secondary btn-sm" style={{ flex: "none" }} onClick={() => void requestDigestKey()}>
                {digest.pendingAddress !== null ? "Rouvrir la fenêtre de confirmation" : "Saisir la clé…"}
              </button>
            )}
            {/* Le modèle se choisit dans les réglages, qui demandent aussitôt la liste au service. */}
            {status.needsModel && (
              <button type="button" className="btn btn-secondary btn-sm" style={{ flex: "none" }} onClick={chooseDigestModel}>
                Choisir un modèle…
              </button>
            )}
          </div>
        )}
      </div>
      <div className="cards" ref={list}>
        {digest.entries.length === 0 && <EmptyState pose="cafe">Aucune synthèse pour l’instant.</EmptyState>}
        {digest.entries.map((entry) => (
          <DigestCard key={entry.id} entry={entry} fresh={entry.ts > seenAtOpen} day={day} />
        ))}
      </div>
      <NewBelow count={below} onJump={jump} one="nouvelle synthèse" many="nouvelles synthèses" />
    </>
  );
}

/**
 * Une synthèse. Son contenu ne change plus une fois écrit, mais sa date se dit d’après le jour
 * courant (`day`) : la carte n’est redessinée que pour une autre synthèse (`id`, `ts`), un autre
 * « Nouvelle » ou un autre jour, pas à chaque état reçu du moteur.
 */
export const DigestCard = memo(
  function DigestCard({
    entry,
    fresh,
    still = false,
  }: {
    entry: DigestEntry;
    fresh: boolean;
    day: string;
    /** Synthèse d’essai (#1023) : ses sources se lisent sans s’ouvrir. */
    still?: boolean;
  }) {
    const titleId = `synthese-${useId()}`;
    return (
      // Focalisable sans être un arrêt du clavier : « ↓ N nouvelles synthèses » y mène le focus.
      <article className={`card${fresh ? " fresh" : ""}`} aria-labelledby={titleId} tabIndex={-1} style={{ flex: "none" }}>
        <div className="card-where">
          <MessageTime ts={entry.ts}>
            {formatDay(entry.ts)} à {formatTime(entry.ts)}
          </MessageTime>
          {fresh && <span className="card-new">Nouvelle</span>}
        </div>
        <h2 id={titleId} dir="auto" style={{ margin: "6px 0 0", fontSize: 16, overflowWrap: "anywhere" }}>
          {digestTitle(entry.title)}
        </h2>
        <div className="card-meta">
          {coverage(entry)}, {period(entry)}
          {entry.truncated && " · des messages sont restés hors de la synthèse"}
        </div>
        {groupItems(entry.items).map((group) => (
          <div key={group.importance}>
            <h3 className="menu-label" style={{ margin: "12px 0 0", padding: 0 }}>
              {group.label}
            </h3>
            {group.items.map((item, i) => {
              const title = digestTitle(item.title);
              return (
                <div key={i} style={{ marginTop: 8 }}>
                  <h4 dir="auto" style={{ margin: 0, fontSize: 14, overflowWrap: "anywhere" }}>
                    {title}
                  </h4>
                  <p dir="auto" style={{ margin: "2px 0 6px", whiteSpace: "pre-line", overflowWrap: "anywhere" }}>
                    {item.summary}
                  </p>
                  {/* Pas de liste vide : un point sans source n’a que son résumé. */}
                  {item.sources.length > 0 && (
                    <div role="list" aria-label={`Messages d’origine\u00a0: ${title}`}>
                      {item.sources.map((source, n) => (
                        <Result
                          key={`${n}-${source.eventId}`}
                          roomId={source.roomId}
                          roomName={source.roomName}
                          threadRoot={source.threadRoot}
                          senderId={source.sender}
                          senderName={source.senderName}
                          ts={source.ts}
                          body={clip(source.excerpt, EXCERPT_MAX)}
                          onOpen={() => void goToMessage(source.roomId, source.eventId, source.threadRoot)}
                          still={still}
                        />
                      ))}
                    </div>
                  )}
                </div>
              );
            })}
          </div>
        ))}
      </article>
    );
  },
  (before, after) =>
    before.fresh === after.fresh &&
    before.still === after.still &&
    before.day === after.day &&
    before.entry.id === after.entry.id &&
    before.entry.ts === after.entry.ts,
);

/** Nombre de membres, qui ouvre le panneau « Membres » (liste et invitations). */
/**
 * Nom du canal, qui ouvre son menu comme dans Mattermost : inviter, membres
 * (rôles, retraits) et paramètres. Chaque fenêtre dit ce que les droits de
 * l'utilisateur permettent.
 */
function ChannelMenu({ c }: { c: Channel }) {
  const { open, setOpen, ref } = useMenu();
  const pick = (action: () => void) => () => {
    setOpen(false);
    action();
  };
  return (
    <div ref={ref} className="head-menu">
      <h1>
        <button
          type="button"
          className="head-name"
          aria-haspopup="menu"
          aria-expanded={open}
          title="Gérer le canal"
          onClick={() => setOpen(!open)}
        >
          <span className="ellipsis">{channelTitle(c)}</span>
          <IconChevron />
        </button>
      </h1>
      {open && (
        <div className="menu menu-channel" role="menu" aria-label={`Canal ${channelTitle(c)}`}>
          <button type="button" role="menuitem" className="menu-item" onClick={pick(() => openModal("invite", c.id))}>
            <IconUserPlus />
            Inviter des personnes
          </button>
          <button type="button" role="menuitem" className="menu-item" onClick={pick(() => openMembers("channel", false))}>
            <IconUsers />
            Membres du canal
          </button>
          <button type="button" role="menuitem" className="menu-item" onClick={pick(() => openFiles(c.id))}>
            <IconFile />
            Fichiers du canal
          </button>
          <button type="button" role="menuitem" className="menu-item" onClick={pick(() => openPins(c.id))}>
            <IconPin />
            Messages épinglés
          </button>
          <button type="button" role="menuitem" className="menu-item" onClick={pick(() => openModal("settings", c.id))}>
            <IconSettings />
            Paramètres du canal
          </button>
          <div className="menu-sep" />
          <div role="group" aria-labelledby="channel-notify-label">
            <div className="menu-label" id="channel-notify-label">
              Notifications
            </div>
            {NOTIFY_CHOICES.map((choice) => (
              <button
                key={choice.label}
                type="button"
                role="menuitemradio"
                aria-checked={choice.mode === c.notify}
                className="menu-item"
                onClick={pick(() => {
                  if (choice.mode !== c.notify) void setNotifyMode(c.id, choice.mode);
                })}
              >
                <span className="menu-check">{choice.mode === c.notify && <IconCheck />}</span>
                {choice.label}
              </button>
            ))}
            {/* Les quatre choix rapides restent ; la fenêtre les explique (#500). */}
            <button
              type="button"
              role="menuitem"
              className="menu-item"
              onClick={pick(() => openModal("channel-notifications", c.id))}
            >
              <span className="menu-check">
                <IconBell />
              </span>
              Préférences de notification…
            </button>
          </div>
          <div className="menu-sep" />
          <button type="button" role="menuitem" className="menu-item" onClick={pick(() => openModal("visio", c.id))}>
            <IconVideo />
            Réunion Visio du canal…
          </button>
          <button type="button" role="menuitem" className="menu-item" onClick={pick(() => openModal("bookmark", c.id))}>
            <IconPin />
            Ajouter un signet…
          </button>
          <button type="button" role="menuitem" className="menu-item" onClick={pick(() => void copyChannelLink(c.id))}>
            <IconLink />
            Copier le lien du canal
          </button>
          <div className="menu-sep" />
          <button
            type="button"
            role="menuitem"
            className="menu-item menu-danger"
            onClick={pick(() => openModal("leave-channel", c.id))}
          >
            <IconLogout />
            Quitter le canal…
          </button>
        </div>
      )}
    </div>
  );
}

/** Le nombre de messages épinglés (#780), s’il y en a : ouvre leur liste. */
function PinsButton({ roomId }: { roomId: string }) {
  const count = useStore((s) => s.pins[roomId]?.items.length ?? 0);
  const open = useStore((s) => s.rhs?.kind === "pins" && s.rhs.roomId === roomId);
  if (count === 0) return null;
  const label = plural(count, "message épinglé", "messages épinglés");
  return (
    <button
      type="button"
      className={`head-members${open ? " on" : ""}`}
      aria-pressed={open}
      aria-label={`Messages épinglés : ${label}`}
      title={`${label} dans ce canal`}
      onClick={() => openPins(roomId)}
    >
      <IconPin />
      {count.toLocaleString("fr-FR")}
    </button>
  );
}

function MembersButton({ count }: { count: number }) {
  const open = useStore((s) => s.rhs?.kind === "members" && s.rhs.scope === "channel");
  return (
    <button
      type="button"
      className={`head-members${open ? " on" : ""}`}
      aria-pressed={open}
      aria-label={`Membres du canal : ${plural(count, "membre", "membres")}`}
      title={`${plural(count, "membre", "membres")} : membres du canal et invitations`}
      onClick={() => openMembers("channel")}
    >
      <IconUsers />
      {count.toLocaleString("fr-FR")}
    </button>
  );
}

/**
 * Conversation directe pas encore créée, comme dans Element : elle n’existe
 * qu’au premier message, que le moteur envoie en la créant.
 */
function DirectDraftView({ person }: { person: Person }) {
  const sending = useStore((s) => s.directSending);
  const key = directKey(person.userId ?? person.name);
  return (
    <>
      <header className="head">
        <div className="grow">
          <div style={{ display: "flex", alignItems: "center", gap: 10, minWidth: 0 }}>
            <h1 className="ellipsis">{person.name}</h1>
            {person.external && (
              <span className="ext-tag" title="Externe">
                EXT
              </span>
            )}
          </div>
          <div className="head-topic ellipsis">Nouvelle conversation privée</div>
        </div>
      </header>
      <SessionBanner />
      <BottomScroller resetKey={key} onNearTop={() => {}}>
        <div className="intro">
          <div style={{ marginBottom: 12 }}>
            <Avatar id={person.userId ?? person.name} name={person.name} size={56} avatar={person.avatar} />
          </div>
          <div className="intro-title">Conversation avec {isolated(person.name)}</div>
          <p>
            {sending
              ? "Création de la conversation…"
              : sentence`Votre premier message crée la conversation : elle sera chiffrée, et ${person.name} recevra une invitation.`}
          </p>
        </div>
      </BottomScroller>
      <Composer
        draftKey={key}
        focusKey={key}
        label={`Message à ${person.name}`}
        placeholder={`Écrire à ${person.name}`}
        onSend={(body) => void sendFirstMessage(body)}
      />
    </>
  );
}

/**
 * Fenêtre très étroite ou zoomée (#160) : le bouton ☰ ouvre la colonne des
 * canaux en tiroir (drawer.ts). Caché au-delà de 600 px.
 */
export function DrawerToggle() {
  const open = useDrawer();
  const ref = useRef<HTMLButtonElement>(null);
  const shown = useRef(false);
  useEffect(() => {
    if (open) {
      shown.current = true;
      focusChannelList();
      return;
    }
    if (!shown.current) return;
    shown.current = false;
    // Fenêtre élargie : la colonne reste à l'écran, et le focus avec elle.
    if (!isNarrow()) return;
    // Le focus était dans le tiroir : il va au contenu choisi (zone de saisie,
    // sinon ce bouton), ou revient à ce bouton si l'on a refermé sans rien
    // choisir. Un panneau de droite qui s'ouvre le prend ensuite de lui-même.
    const active = document.activeElement;
    if (active && active !== document.body && !active.closest(".side")) return;
    if (drawerClosedBy() === "choice") focusComposer();
    else ref.current?.focus();
  }, [open]);
  return (
    <button
      ref={ref}
      type="button"
      className="icon-btn side-toggle"
      aria-label="Liste des canaux"
      title="Liste des canaux"
      aria-expanded={open}
      aria-controls="canaux"
      onClick={() => (open ? closeDrawer() : openDrawer())}
    >
      <IconMenu size={18} />
    </button>
  );
}

export function Main() {
  const drawer = useDrawer();
  const view = useStore((s) => s.view);
  const channel = useStore((s) => channelById(s, s.channelId));
  const draft = useStore((s) => s.directDraft);
  const loaded = useStore((s) => s.channels.length > 0);
  // Nom du repère « contenu principal » : ce qui y est affiché, comme le titre de la fenêtre.
  const label = useStore(mainLabel);
  // Conversation centrée (#1007) : messages et zone de saisie dans une colonne au milieu.
  const centered = useStore((s) => s.centered);
  return (
    <main className={centered ? "main centered" : "main"} aria-label={label} inert={drawer}>
      <DrawerToggle />
      {view === "threads" ? (
        <ThreadsView />
      ) : view === "digest" ? (
        <DigestView />
      ) : view === "direct" && draft ? (
        <DirectDraftView key={draft.userId} person={draft} />
      ) : channel ? (
        <ChannelView key={channel.id} c={channel} />
      ) : (
        <div className="invite">
          {loaded ? (
            <>
              <h1>Aucun canal sélectionné</h1>
              <p>Choisissez un canal dans la liste, ou parcourez les canaux de l’équipe.</p>
            </>
          ) : (
            <>
              <div className="spinner" style={{ margin: "0 auto 16px" }} />
              <ChargementSalons />
            </>
          )}
        </div>
      )}
    </main>
  );
}

/**
 * « Chargement de vos salons… », au lancement, tant que la liste n’est pas arrivée (RGAA 7.5,
 * #1474). La phrase est dite par la région `status` de l’app, déjà en place (`announce`) : une
 * région montée en même temps que son texte n’est pas toujours lue, et l’élément visible n’en
 * porte pas, pour ne pas risquer de la dire deux fois. Même remède que #1462.
 *
 * Dite seulement si l’attente dure : un lancement qui n’attend pas (la démo, des salons déjà
 * là) reste silencieux.
 */
function ChargementSalons() {
  useEffect(() => {
    const dit = window.setTimeout(() => announce("Chargement de vos salons…"), 500);
    return () => window.clearTimeout(dit);
  }, []);
  return <p>Chargement de vos salons…</p>;
}
