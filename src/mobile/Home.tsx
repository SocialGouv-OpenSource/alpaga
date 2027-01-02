// Accueil : canaux et conversations de l’équipe choisie, rangés comme sur le bureau.
// Les équipes (espaces Tchap), s’il y en a plusieurs, attendent dans un tiroir caché
// par défaut (#269) : le bouton de l’en-tête ou un glissement vers la droite l’ouvre.

import { useCallback, useEffect, useLayoutEffect, useMemo, useRef, type PointerEvent } from "react";
import {
  IconAlert,
  IconBellOff,
  IconChevron,
  IconClose,
  IconGlobe,
  IconGrid,
  IconHash,
  IconHome,
  IconLock,
  IconPen,
  IconSearch,
  IconUsers,
} from "../components/icons";
import { Avatar, AvatarImage, isolated, RoomImage } from "../components/ui";
import { useThreads } from "../components/useThreads";
import { channelRowLabel, teamRowLabel } from "../lib/a11y";
import { neighbours, useDialogFocus, useFocusHandoff } from "../lib/focus";
import { colorFor, initials, plural } from "../lib/format";
import { ErrorReportsNotice } from "../components/ErrorReports";
import { buildSections, withTeamInvites } from "../components/Navigation";
import { DOWN_BANNER } from "../lib/panne";
import {
  announce,
  canCreateChannels,
  inTeam,
  isDirect,
  hasDraft,
  hasOtherReplies,
  isExternal,
  openChannel,
  openModal,
  OTHER_TEAM,
  railTeams,
  sectionOrderOf,
  selectTeam,
  setState,
  teamsWithUnreadThreads,
  toggleSection,
  useStore,
  type RailTeam,
} from "../lib/store";
import type { Channel, TeamInvite } from "../lib/types";
import { mentionCount } from "../lib/unread";
import { IconCompose, IconDown } from "./icons";
import { closeTeams, getNav, openSheet, openTeams, useNav } from "./nav";
import { rowState, spokenRow } from "./rows";

export function TeamAvatar({ team, size = 40 }: { team: RailTeam; size?: number }) {
  // Salons hors espace : une maison, comme sur le bureau.
  const home = team.id === OTHER_TEAM;
  return (
    <span
      className={home ? "m-team-avatar home" : "m-team-avatar"}
      aria-hidden="true"
      style={{ width: size, height: size, background: home ? undefined : colorFor(team.id), fontSize: Math.round(size * 0.38) }}
    >
      {home ? <IconHome size={Math.round(size * 0.6)} /> : initials(team.name)}
      {!home && <AvatarImage avatar={team.avatar} />}
    </span>
  );
}

/** Icône d’une ligne : avatar de la personne, ou carré du canal. */
export function RoomIcon({ c, size = 34 }: { c: Channel; size?: number }) {
  if (c.kind === "dm") return <Avatar id={c.peer ?? c.id} name={c.name} size={size} avatar={c.avatar} />;
  const icon =
    c.kind === "team" ? <IconHash size={18} /> : c.kind === "forum" ? <IconGlobe size={18} /> : c.kind === "group" ? <IconUsers size={18} /> : <IconLock size={18} />;
  return (
    <span className="m-room-icon" style={{ width: size, height: size }}>
      <RoomImage avatar={c.avatar}>{icon}</RoomImage>
    </span>
  );
}

/**
 * Un canal quitté ou masqué laisse le focus à son voisin dans la liste (#2081) ; rangé dans une
 * autre section, il le garde.
 */
const afterRow = (row: HTMLElement) => {
  const list = row.closest(".m-screen");
  const moved = `[data-sheet-room="${CSS.escape(row.dataset.sheetRoom ?? "")}"]`;
  return [
    () => list?.querySelector(moved) ?? null,
    ...neighbours(row, "[data-sheet-room]", list),
    list?.querySelector(".m-row-action"),
  ];
};

function Row({ c }: { c: Channel }) {
  const row = useRef<HTMLButtonElement>(null);
  useFocusHandoff(row, afterRow);
  const external = useStore((s) => isExternal(s, c));
  // Brouillon (#652) : un crayon, comme au bureau.
  const draft = useStore((s) => hasDraft(s, c.id));
  const { unread, count, mentions, dot } = rowState(c);
  // Réponses dans un fil où l’on n’a pas participé (#1786), comme au bureau : un point plus petit,
  // sans gras. Une pastille ou le point d’un non-lu passe avant.
  const otherReplies = useStore((s) => hasOtherReplies(s, c));
  const replies = otherReplies && !unread && mentions === 0 && count === 0;
  const classes = ["m-row", unread ? "unread" : "read", c.lowPriority && "muted"].filter(Boolean).join(" ");
  return (
    <button
      ref={row}
      type="button"
      className={classes}
      aria-label={channelRowLabel(spokenRow(c), external, draft, 0, replies)}
      data-sheet-room={c.id}
      onClick={() => void openChannel(c.id, true)}
    >
      <RoomIcon c={c} />
      <span className="m-row-text">
        <span className="m-row-name ellipsis">{c.name}</span>
        {c.invited ? <span className="m-row-sub ellipsis">Invitation à rejoindre</span> : null}
      </span>
      {draft && (
        <span className="m-row-mute">
          <IconPen size={16} />
        </span>
      )}
      {c.notify === "mute" && (
        <span className="m-row-mute">
          <IconBellOff size={16} />
        </span>
      )}
      {external && (
        <span className="ext-tag" title="Externes autorisés">
          EXT
        </span>
      )}
      {mentions > 0 ? (
        // Mentions, ou messages non lus d’une conversation privée (#491) : la pastille rouge.
        <span className="badge">{mentions > 99 ? "99+" : mentions}</span>
      ) : count > 0 ? (
        // Non-lus sans mention : leur nombre, dans la pastille neutre du bureau.
        <span className="badge neutral">{count > 99 ? "99+" : count}</span>
      ) : dot ? (
        // Le nom de la rangée dit déjà « non lu ».
        <span className="m-unread-dot" aria-hidden="true" />
      ) : replies ? (
        <span className="m-unread-dot replies" aria-hidden="true" />
      ) : null}
    </button>
  );
}

/**
 * Invitation à une équipe (#1080), comme au bureau : la toucher ouvre la fenêtre où répondre.
 * Pas d’appui long : tant qu’on n’y est pas entré, l’équipe n’a pas d’options.
 */
function TeamInviteRow({ invite }: { invite: TeamInvite }) {
  return (
    <button
      type="button"
      className="m-row unread"
      aria-label={`Équipe ${invite.name}, invitation à rejoindre`}
      aria-haspopup="dialog"
      onClick={() => openModal("team-invite", invite.id)}
    >
      <TeamAvatar team={{ ...invite, memberCount: null }} size={34} />
      <span className="m-row-text">
        <span className="m-row-name ellipsis">Équipe {isolated(invite.name)}</span>
        <span className="m-row-sub ellipsis">Invitation à rejoindre</span>
      </span>
      <span className="m-unread-dot" aria-hidden="true" />
    </button>
  );
}

/** Mentions et non-lus d’une équipe, hors messages directs : le total des pastilles de ses canaux. */
function teamState(channels: Channel[], teamId: string) {
  const own = channels.filter((c) => !isDirect(c) && inTeam(c, teamId));
  return { mentions: own.reduce((n, c) => n + mentionCount(c), 0), unread: own.some((c) => c.unread) };
}

/** Le clic qui suit un glissement (souris) n’ouvre pas, en plus, la rangée sous le pointeur. */
function swallowClick() {
  const stop = (e: MouseEvent) => {
    e.preventDefault();
    e.stopPropagation();
  };
  window.addEventListener("click", stop, { capture: true, once: true });
  window.setTimeout(() => window.removeEventListener("click", stop, { capture: true }), 300);
}

/**
 * Glissement franc du doigt vers la gauche ou la droite (60 px au moins, plus en largeur
 * qu’en hauteur). Il peut partir de n’importe où, pas seulement du bord : sur Android, le
 * bord gauche appartient au geste Retour du système.
 *
 * Au doigt, dès que le geste part à l’horizontale, la page ne défile plus du tout. Sinon,
 * sous Android, Chromium lançait un élan et prenait le toucher suivant pour l’arrêt de cet
 * élan, sans clic : l’équipe touchée aussitôt après n’était pas choisie (#277).
 */
function useSwipe(onSwipe: (dx: number) => void) {
  const start = useRef<{ x: number; y: number; id: number } | null>(null);
  const done = useRef(onSwipe);
  done.current = onSwipe;
  // Écouteurs natifs : ceux de React sont passifs, preventDefault n’y ferait rien.
  const ref = useCallback((el: HTMLElement | null) => {
    if (!el) return;
    let origin: { x: number; y: number } | null = null;
    let across = false;
    const down = (e: TouchEvent) => {
      const t = e.touches[0];
      origin = e.touches.length === 1 && t ? { x: t.clientX, y: t.clientY } : null;
      across = false;
    };
    const move = (e: TouchEvent) => {
      const t = e.touches[0];
      if (!origin || !t) return;
      if (!across) {
        const dx = Math.abs(t.clientX - origin.x);
        const dy = Math.abs(t.clientY - origin.y);
        if (Math.max(dx, dy) < 10) return;
        // Le premier mouvement net décide : en hauteur, la liste défile comme d’habitude.
        if (dx <= dy) {
          origin = null;
          return;
        }
        across = true;
      }
      if (e.cancelable) e.preventDefault();
    };
    el.addEventListener("touchstart", down, { passive: true });
    el.addEventListener("touchmove", move, { passive: false });
    return () => {
      el.removeEventListener("touchstart", down);
      el.removeEventListener("touchmove", move);
    };
  }, []);
  return {
    ref,
    onPointerDown: (e: PointerEvent<HTMLElement>) => {
      start.current = e.isPrimary ? { x: e.clientX, y: e.clientY, id: e.pointerId } : null;
    },
    onPointerUp: (e: PointerEvent<HTMLElement>) => {
      const from = start.current;
      start.current = null;
      if (!from || from.id !== e.pointerId) return;
      const dx = e.clientX - from.x;
      const dy = e.clientY - from.y;
      if (Math.abs(dx) < 60 || Math.abs(dy) > Math.abs(dx) / 2) return;
      // Au doigt, aucun clic ne suit un glissement : rien à avaler, sinon le toucher suivant
      // serait perdu.
      if (e.pointerType !== "touch") swallowClick();
      done.current(dx);
    },
    // Le défilement de la liste a pris la main.
    onPointerCancel: () => {
      start.current = null;
    },
  };
}

/** Bouton de l’en-tête : l’équipe affichée, et ce qui attend dans les autres. */
function TeamsButton({ rail, current }: { rail: RailTeam[]; current: RailTeam }) {
  const channels = useStore((s) => s.channels);
  const open = useNav((n) => n.teams);
  const waiting = useThreads(teamsWithUnreadThreads);
  let mentions = 0;
  let unread = false;
  for (const t of rail) {
    if (t.id === current.id) continue;
    const other = teamState(channels, t.id);
    mentions += other.mentions;
    // Ou un de « Mes fils », que l’onglet « Fils » ne montre pas d’ici (#1643).
    unread ||= other.unread || waiting.has(t.id);
  }
  const label =
    mentions > 0
      ? `Équipes, ${plural(mentions, "mention", "mentions")} dans les autres équipes`
      : unread
        ? "Équipes, non lu dans les autres équipes"
        : "Équipes";
  return (
    <button
      type="button"
      className="m-head-teams"
      aria-label={label}
      aria-haspopup="dialog"
      aria-expanded={open}
      onClick={openTeams}
    >
      <TeamAvatar team={current} size={32} />
      {mentions > 0 ? <span className="m-rail-badge">{mentions}</span> : unread ? <span className="m-rail-dot" /> : null}
    </button>
  );
}

/**
 * Tiroir des équipes (#269) : la barre des équipes, cachée par défaut, glisse depuis la
 * gauche. Le bouton de l’en-tête ou un glissement vers la droite l’ouvre ; choisir une
 * équipe, toucher à côté, glisser vers la gauche, Échap ou Retour le referment.
 */
export function TeamDrawer() {
  const open = useNav((n) => n.teams);
  return open ? <DrawerFrame /> : null;
}

function DrawerFrame() {
  const teams = useStore((s) => s.teams);
  const channels = useStore((s) => s.channels);
  const teamId = useStore((s) => s.teamId);
  const rail = useMemo(() => railTeams(teams, channels), [teams, channels]);
  const current = (rail.find((t) => t.id === teamId) ?? rail[0])?.id ?? "";
  const waiting = useThreads(teamsWithUnreadThreads);
  const frame = useRef<HTMLDivElement>(null);
  // Le focus va sur l’équipe affichée, puis revient au bouton de l’en-tête.
  useLayoutEffect(() => {
    frame.current?.querySelector<HTMLElement>('[aria-pressed="true"]')?.focus();
    return () => document.querySelector<HTMLElement>(".m-head-teams")?.focus();
  }, []);
  useDialogFocus(frame, closeTeams);
  const swipe = useSwipe((dx) => {
    if (dx < 0) closeTeams();
  });
  return (
    // Le glissement vers la gauche se prend sur tout le voile : il ferme aussi pendant que
    // le tiroir glisse encore, quand le doigt n'est pas encore dessus.
    <div
      className="m-drawer-backdrop"
      onClick={(e) => {
        if (e.target === e.currentTarget) closeTeams();
      }}
      {...swipe}
    >
      <div ref={frame} tabIndex={-1} className="m-drawer" role="dialog" aria-modal="true" aria-labelledby="m-drawer-title">
        <div className="m-drawer-head">
          <h2 id="m-drawer-title" className="m-drawer-title">
            Équipes
          </h2>
          {/* Un lecteur d'écran n'atteint ni le voile ni le glissement : il lui faut un bouton (#1337). */}
          <button type="button" className="m-icon-btn" aria-label="Fermer" onClick={closeTeams}>
            <IconClose />
          </button>
        </div>
        {/* Une liste (RGAA 9.3) : un lecteur d'écran annonce le nombre d'équipes. */}
        <div className="flex-list" role="list">
          {rail.map((t) => {
            const { mentions, unread: messages } = teamState(channels, t.id);
            const unread = messages || waiting.has(t.id);
            return (
              <div key={t.id} role="listitem">
                <button
                  type="button"
                  className="m-drawer-team"
                  aria-pressed={t.id === current}
                  aria-label={teamRowLabel(t.name, mentions, unread)}
                  onClick={() => {
                    selectTeam(t.id);
                    closeTeams();
                  }}
                >
                  <TeamAvatar team={t} />
                  <span className="m-drawer-name ellipsis">{t.name}</span>
                  {mentions > 0 ? (
                    <span className="m-rail-badge">{mentions}</span>
                  ) : unread ? (
                    <span className="m-rail-dot" />
                  ) : null}
                </button>
              </div>
            );
          })}
        </div>
      </div>
    </div>
  );
}

function SessionBanner() {
  const unverified = useStore((s) => s.mode === "tauri" && s.session.kind === "ready" && !s.session.verified);
  if (!unverified) return null;
  return (
    <button type="button" className="m-banner" onClick={() => setState({ showRecovery: true })}>
      <IconAlert />
      <span>Session non vérifiée : l’historique chiffré peut rester illisible. Toucher pour vérifier.</span>
    </button>
  );
}

/**
 * Synchronisation en panne (#572) : le bandeau du bureau (#563), au téléphone, dans la liste
 * et dans un canal. La zone d'annonce reste en place : un lecteur d'écran lit ce qui s'y ajoute.
 */
export function SyncBanner() {
  const down = useStore((s) => s.syncDown);
  return (
    <div className="m-sync" role="status">
      {down && (
        <div className="m-banner">
          <IconAlert />
          <span>{DOWN_BANNER[down]}</span>
        </div>
      )}
    </div>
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
  return (
    <div className="m-empty">
      <div className="spinner" />
      Chargement de vos salons…
    </div>
  );
}

export function Home() {
  const teams = useStore((s) => s.teams);
  const channels = useStore((s) => s.channels);
  const teamId = useStore((s) => s.teamId);
  const collapsed = useStore((s) => s.collapsed);
  const custom = useStore((s) => s.sections);
  const order = useStore(sectionOrderOf);
  const rail = useMemo(() => railTeams(teams, channels), [teams, channels]);
  const team = rail.find((t) => t.id === teamId) ?? rail[0];
  // Mêmes sections que sur le bureau (et que Tchap web) ; les vides ne prennent pas de place.
  // « Regrouper les non-lus en tête » (#649), comme sur le bureau.
  const grouping = useStore((s) => s.unreadFirst);
  const held = useStore((s) => s.unreadHeld);
  const unreadFirst = useMemo(() => (grouping ? { held } : null), [grouping, held]);
  const teamInvites = useStore((s) => s.teamInvites);
  const sections = useMemo(
    () =>
      withTeamInvites(
        buildSections(channels, team?.id ?? "", custom, order, teams, unreadFirst).filter((x) => x.items.length > 0),
        teamInvites.length,
      ),
    [channels, team?.id, custom, order, teams, unreadFirst, teamInvites.length],
  );
  const realTeam = team && team.memberCount !== null;
  const several = rail.length > 1;
  // Un glissement vers la droite sur la liste ouvre le tiroir des équipes.
  const swipe = useSwipe((dx) => {
    if (dx > 0 && several && !getNav().sheet) openTeams();
  });

  return (
    <section className="m-screen" aria-label="Canaux">
      <header className="m-head">
        {several && team && <TeamsButton rail={rail} current={team} />}
        {realTeam ? (
          // Le titre de l’écran entoure le bouton du menu de l’équipe, comme
          // le nom du canal sur le bureau.
          <h1 className="m-head-h">
            <button
              type="button"
              className="m-head-team"
              aria-haspopup="menu"
              onClick={() => openSheet({ kind: "team", teamId: team.id })}
            >
              <span className="m-head-text">
                <span className="m-head-title">
                  <span className="ellipsis">{team.name}</span>
                  <IconDown />
                </span>
                <span className="m-head-sub ellipsis">{plural(team.memberCount ?? 0, "membre", "membres")}</span>
              </span>
            </button>
          </h1>
        ) : (
          <div className="m-head-text m-head-team">
            <h1 className="m-head-title ellipsis">{team?.name ?? "Alpaga"}</h1>
            <span className="m-head-sub">Salons rangés dans aucun espace</span>
          </div>
        )}
        {canCreateChannels() && (
          <button type="button" className="m-icon-btn" aria-label="Nouveau canal" onClick={() => openModal("create")}>
            <IconCompose />
          </button>
        )}
      </header>
      <div className="m-home" {...swipe}>
        <div className="m-scroll m-list">
          <button type="button" className="m-jump" onClick={() => openModal("switcher")}>
            <IconSearch size={18} />
            Aller à un canal ou une personne
          </button>
          <SessionBanner />
          <SyncBanner />
          <ErrorReportsNotice />
          {sections.map((section) => {
            const open = !collapsed[section.id];
            const items = open ? section.items : section.items.filter((c) => c.unread || c.mentions || c.invited);
            const invitedTeams = section.id === "invites" ? teamInvites : [];
            return (
              <div className="m-section" key={section.id}>
                <h2 className="m-section-h">
                  <button
                    type="button"
                    className="m-section-head"
                    aria-expanded={open}
                    onClick={() => toggleSection(section.id)}
                  >
                    <IconChevron size={12} />
                    {section.label}
                  </button>
                </h2>
                {items.length + invitedTeams.length > 0 && (
                  <div role="list">
                    {invitedTeams.map((t) => (
                      <div key={t.id} role="listitem">
                        <TeamInviteRow invite={t} />
                      </div>
                    ))}
                    {items.map((c) => (
                      <div key={c.id} role="listitem">
                        <Row c={c} />
                      </div>
                    ))}
                  </div>
                )}
              </div>
            );
          })}
          {channels.length === 0 && teamInvites.length === 0 && <ChargementSalons />}
          {realTeam && (
            <button type="button" className="m-row m-row-action" onClick={() => openModal("browse")}>
              <span className="m-room-icon">
                <IconGrid size={18} />
              </span>
              <span className="m-row-text">
                <span className="m-row-name">Parcourir les canaux</span>
              </span>
            </button>
          )}
        </div>
      </div>
    </section>
  );
}
