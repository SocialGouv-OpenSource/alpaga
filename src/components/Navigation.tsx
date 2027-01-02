// Barre des équipes (espaces Tchap) et barre latérale des canaux.

import { useEffect, useLayoutEffect, useMemo, useRef, useState, type CSSProperties } from "react";
import { callCount, channelRowLabel, teamRowLabel } from "../lib/a11y";
import { unreadDigests } from "../lib/digest";
import { onChannelListKey, useChannelList } from "../lib/channellist";
import { closeOnRowChoice } from "../lib/drawer";
import { focusAfter } from "../lib/focus";
import { colorFor, initials, plural, quietText } from "../lib/format";
import {
  canHide,
  channelById,
  announce,
  byName,
  byRecency,
  hasDraft,
  hasOtherReplies,
  inTeam,
  isDirect,
  isExternal,
  askLogout,
  moveSection,
  moveTeam,
  placeTeam,
  openChannel,
  openMembers,
  openFiles,
  openDigestSetup,
  openModal,
  stopDoNotDisturb,
  openMentions,
  openPanel,
  undecided,
  dueCount,
  firstTeam,
  OTHER_TEAM,
  placeChannel,
  quitApp,
  railTeams,
  sectionHome,
  sectionOrderOf,
  selectTeam,
  getState,
  defaultSectionSort,
  setSectionSort,
  type HeldPlace,
  type SectionSort,
  setChannelUnread,
  setConversationHidden,
  setState,
  showDigest,
  showThreads,
  toggleSection,
  teamsWithUnreadThreads,
  unreadThreadCount,
  useStore,
} from "../lib/store";
import type { Channel, Placement, Section, Team, TeamInvite } from "../lib/types";
import { useSideWidth } from "../lib/sidewidth";
import { mentionCount } from "../lib/unread";
import {
  IconAlert,
  IconArrowDown,
  IconArrowUp,
  IconAt,
  IconBell,
  IconBellOff,
  IconContrast,
  IconBookmark,
  IconCall,
  IconClock,
  IconCheck,
  IconChevron,
  IconClose,
  IconFile,
  IconFolder,
  IconGrid,
  IconHash,
  IconHome,
  IconInfo,
  IconKey,
  IconKeyboard,
  IconList,
  IconLogout,
  IconMessage,
  IconMore,
  IconPen,
  IconSend,
  IconPlus,
  IconSearch,
  IconSettings,
  IconThreads,
  IconTrash,
  IconUser,
  IconUserPlus,
  IconUsers,
} from "./icons";
import { SideResizer } from "./PanelResizer";
import { SuiteMenu } from "./Suite";
import { Avatar, AvatarImage, ChannelIcon, isolated, useMenu } from "./ui";
import { useThreads } from "./useThreads";

/** Nombre d'une pastille : « 99+ » au-delà, pour qu'elle garde sa taille. */
const capped = (count: number) => (count > 99 ? "99+" : count);

export const IS_MAC = typeof navigator !== "undefined" && /Mac|iPhone|iPad/.test(navigator.platform);

// ---------------------------------------------------------------- équipes

export function TeamRail() {
  const teams = useStore((s) => s.teams);
  const channels = useStore((s) => s.channels);
  const teamId = useStore((s) => s.teamId);
  const rail = useMemo(() => railTeams(teams, channels), [teams, channels]);
  const waiting = useThreads(teamsWithUnreadThreads);
  // Équipe glissée (#1816), et où elle irait : avant une équipe, ou à la fin (`before` nul).
  // Au clavier : « Monter » et « Descendre », dans le menu de l’équipe.
  const [dragged, setDragged] = useState<string | null>(null);
  const [drop, setDrop] = useState<{ over: string; after: boolean } | null>(null);
  const ids = teams.map((t) => t.id);
  const beforeOf = (at: { over: string; after: boolean }) => (at.after ? (ids[ids.indexOf(at.over) + 1] ?? null) : at.over);
  /** Lâchée là, elle ne bougerait pas. */
  const still = (at: { over: string; after: boolean }) => {
    const before = beforeOf(at);
    return dragged === before || (!!dragged && (ids[ids.indexOf(dragged) + 1] ?? null) === before);
  };
  const release = () => {
    setDragged(null);
    setDrop(null);
  };
  // Sa rangée change de place dans la page : si elle avait le focus, elle le reprend.
  const placed = useRef<string | null>(null);
  useLayoutEffect(() => {
    const id = placed.current;
    placed.current = null;
    if (id && focusLost()) document.querySelector<HTMLElement>(`[data-team="${CSS.escape(id)}"]`)?.focus();
  }, [teams]);

  return (
    <nav className="rail" aria-label="Équipes">
      {/* Une liste (RGAA 9.3) : un lecteur d'écran annonce le nombre d'équipes. */}
      <div className="flex-list" role="list">
        {rail.map((t) => {
          const inside = channels.filter((c) => !isDirect(c) && inTeam(c, t.id));
          // Total des pastilles rouges de ses canaux (#491).
          const mentions = inside.reduce((n, c) => n + mentionCount(c), 0);
          // Ou un de « Mes fils » qui attend dans cette équipe, et qu’on ne voit pas d’ici (#1643).
          const unread = inside.some((c) => c.unread || c.invited) || waiting.has(t.id);
          const mark = drop?.over === t.id && (drop.after ? " drop-after" : " drop-before");
          return (
            <div
              key={t.id}
              role="listitem"
              className={`rail-slot${mark || ""}${dragged === t.id ? " dragging" : ""}`}
              onDragOver={(e) => {
                if (!dragged || t.id === OTHER_TEAM || !e.dataTransfer.types.includes(TEAM_DRAG_TYPE)) return;
                const box = e.currentTarget.getBoundingClientRect();
                const at = { over: t.id, after: e.clientY > box.top + box.height / 2 };
                if (still(at)) return setDrop(null);
                e.preventDefault();
                e.dataTransfer.dropEffect = "move";
                setDrop((cur) => (cur?.over === at.over && cur.after === at.after ? cur : at));
              }}
              onDragLeave={(e) => {
                if (e.currentTarget.contains(e.relatedTarget as Node | null)) return;
                setDrop((cur) => (cur?.over === t.id ? null : cur));
              }}
              onDrop={(e) => {
                const id = e.dataTransfer.getData(TEAM_DRAG_TYPE);
                const at = drop;
                release();
                if (!id || !at) return;
                e.preventDefault();
                if (document.activeElement?.getAttribute("data-team") === id) placed.current = id;
                void placeTeam(id, beforeOf(at));
              }}
            >
              <button
                type="button"
                data-team={t.id}
                draggable={CAN_DRAG && t.id !== OTHER_TEAM && teams.length > 1}
                onDragStart={(e) => {
                  e.dataTransfer.setData(TEAM_DRAG_TYPE, t.id);
                  e.dataTransfer.effectAllowed = "move";
                  setDragged(t.id);
                }}
                onDragEnd={release}
                className={t.id === OTHER_TEAM ? "rail-team home" : "rail-team"}
                style={t.id === OTHER_TEAM ? undefined : { background: colorFor(t.id) }}
                aria-pressed={t.id === teamId}
                aria-label={teamRowLabel(t.name, mentions, unread)}
                title={t.name}
                onClick={() => selectTeam(t.id)}
              >
                {t.id === OTHER_TEAM ? <IconHome size={26} /> : initials(t.name)}
                <AvatarImage avatar={t.avatar} />
                {mentions > 0 ? (
                  <span className="badge rail-badge">{capped(mentions)}</span>
                ) : (
                  unread && <span className="rail-dot" aria-hidden="true" />
                )}
              </button>
            </div>
          );
        })}
      </div>
      <span className="rail-spacer" />
      <SuiteMenu />
      <UserMenu />
    </nav>
  );
}

/** Menu déroulant : se ferme au clic à l’extérieur ou sur Échap. */
function UserMenu() {
  const session = useStore((s) => s.session);
  const mode = useStore((s) => s.mode);
  const quiet = useStore((s) => s.quiet);
  const asked = useStore((s) => s.doNotDisturb !== null);
  const digestAvailable = useStore((s) => s.digest.available || s.digestUnreadable !== null);
  const reports = useStore((s) => !!s.errorReports?.available);
  const { open, setOpen, ref } = useMenu();

  if (session.kind !== "ready") return null;
  // « Ne pas déranger » (#645) ou hors des heures choisies (#1813) : une marque sur l’avatar, et l’heure de fin.
  const quietLabel = quiet ? quietText(quiet) : null;
  const label = [
    "Mon compte",
    !session.verified && mode === "tauri" ? "session non vérifiée" : null,
    quietLabel?.toLowerCase(),
  ]
    .filter(Boolean)
    .join(", ");
  return (
    <div ref={ref}>
      <button
        type="button"
        className="rail-me"
        aria-label={label}
        aria-haspopup="menu"
        aria-expanded={open}
        title={quietLabel ? `${session.displayName} · ${quietLabel}` : session.displayName}
        onClick={() => setOpen(!open)}
      >
        <Avatar id={session.userId} name={session.displayName} size={36} avatar={session.avatar} />
        {quiet && (
          <span className="rail-me-quiet" aria-hidden="true">
            <IconBellOff size={11} />
          </span>
        )}
      </button>
      {open && (
        <div className="menu" role="menu" aria-label="Mon compte">
          <div className="menu-head">
            <div style={{ fontWeight: 700 }}>{session.displayName}</div>
            <div className="ellipsis" style={{ fontSize: 12, color: "var(--muted)" }}>
              {mode === "demo" ? "Mode démo : données fictives" : session.userId}
            </div>
            {quietLabel && <div className="menu-head-quiet">{quietLabel}</div>}
          </div>
          <button
            type="button"
            role="menuitem"
            className="menu-item"
            onClick={() => {
              setOpen(false);
              openModal("account");
            }}
          >
            <IconUser />
            Mon compte
          </button>
          {!session.verified && mode === "tauri" && (
            <button
              type="button"
              role="menuitem"
              className="menu-item"
              onClick={() => {
                setOpen(false);
                setState({ showRecovery: true });
              }}
            >
              <IconKey />
              Vérifier cette session
            </button>
          )}
          <button
            type="button"
            role="menuitem"
            className="menu-item"
            onClick={() => {
              setOpen(false);
              openModal("notifications");
            }}
          >
            <IconBell />
            Notifications
          </button>
          {asked ? (
            <button
              type="button"
              role="menuitem"
              className="menu-item"
              onClick={() => {
                setOpen(false);
                void stopDoNotDisturb();
              }}
            >
              <IconBell />
              Arrêter «{"\u00a0"}Ne pas déranger{"\u00a0"}»
            </button>
          ) : (
            <button
              type="button"
              role="menuitem"
              className="menu-item"
              onClick={() => {
                setOpen(false);
                openModal("do-not-disturb");
              }}
            >
              <IconBellOff />
              Ne pas déranger…
            </button>
          )}
          {/* Synthèse (#1023) : proposée par le moteur, sur ordinateur seulement ; l’assistant, puis les réglages. */}
          {digestAvailable && (
            <button
              type="button"
              role="menuitem"
              className="menu-item"
              onClick={() => {
                setOpen(false);
                openDigestSetup();
              }}
            >
              <IconList />
              Synthèse…
            </button>
          )}
          <button
            type="button"
            role="menuitem"
            className="menu-item"
            onClick={() => {
              setOpen(false);
              openModal("appearance");
            }}
          >
            <IconContrast />
            Apparence
          </button>
          {/* Rapports d’erreur (#1695) : rien tant que la version n’a pas où les envoyer. */}
          {reports && (
            <button
              type="button"
              role="menuitem"
              className="menu-item"
              onClick={() => {
                setOpen(false);
                openModal("error-reports");
              }}
            >
              <IconAlert />
              Rapports d’erreur
            </button>
          )}
          <button
            type="button"
            role="menuitem"
            className="menu-item"
            onClick={() => {
              setOpen(false);
              openModal("about");
            }}
          >
            <IconInfo />
            À propos d’Alpaga
          </button>
          <button
            type="button"
            role="menuitem"
            className="menu-item"
            onClick={() => {
              setOpen(false);
              openModal("shortcuts");
            }}
          >
            <IconKeyboard />
            Raccourcis clavier
          </button>
          <button
            type="button"
            role="menuitem"
            className="menu-item"
            onClick={() => {
              setOpen(false);
              openModal("welcome");
            }}
          >
            <IconHome />
            Découvrir Alpaga
          </button>
          <button
            type="button"
            role="menuitem"
            className="menu-item"
            onClick={() => {
              setOpen(false);
              askLogout();
            }}
          >
            <IconLogout />
            {mode === "demo" ? "Quitter la démo" : "Se déconnecter"}
          </button>
          {/* Fermer la fenêtre laisse Alpaga ouvert pour prévenir : on le quitte ici (#557). */}
          {mode === "tauri" && (
            <button
              type="button"
              role="menuitem"
              className="menu-item"
              onClick={() => {
                setOpen(false);
                quitApp();
              }}
            >
              <IconClose />
              Quitter Alpaga
            </button>
          )}
        </div>
      )}
    </div>
  );
}

/** Menu de l’équipe, sous son nom, comme dans Mattermost. */
function TeamMenu({ teamId, name, sub }: { teamId: string; name: string; sub: string }) {
  const { open, setOpen, ref } = useMenu();
  const at = useStore((s) => s.teams.findIndex((t) => t.id === teamId));
  const last = useStore((s) => s.teams.length - 1);
  const pick = (action: () => void) => () => {
    setOpen(false);
    action();
  };
  return (
    <div ref={ref} className="team-menu">
      {/* Titre de la colonne : il entoure le bouton du menu, comme le nom du canal (h1). */}
      <h2 className="side-h">
        <button
          type="button"
          className="side-team"
          aria-haspopup="menu"
          aria-expanded={open}
          title="Gérer l’équipe"
          onClick={() => setOpen(!open)}
        >
          <span className="side-title team-name">
            <span className="ellipsis">{name}</span>
            <IconChevron />
          </span>
          <span className="side-sub ellipsis">{sub}</span>
        </button>
      </h2>
      {open && (
        <div className="menu menu-team" role="menu" aria-label={`Équipe ${name}`}>
          <button type="button" role="menuitem" className="menu-item" onClick={pick(() => openModal("invite", teamId))}>
            <IconUserPlus />
            Inviter des personnes
          </button>
          <button type="button" role="menuitem" className="menu-item" onClick={pick(() => openMembers("team", false))}>
            <IconUsers />
            Membres de l’équipe
          </button>
          <button type="button" role="menuitem" className="menu-item" onClick={pick(() => openModal("settings", teamId))}>
            <IconSettings />
            Paramètres de l’équipe
          </button>
          {/* Sa place dans la colonne des équipes (#1816). Aux extrémités, le choix reste dans le
              menu, estompé, comme pour une section (#172). */}
          {last > 0 && (
            <>
              <button
                type="button"
                role="menuitem"
                className="menu-item"
                aria-disabled={at <= 0 || undefined}
                onClick={at <= 0 ? undefined : pick(() => moveTeam(teamId, -1))}
              >
                <IconArrowUp />
                <span>Monter l’équipe</span>
              </button>
              <button
                type="button"
                role="menuitem"
                className="menu-item"
                aria-disabled={at >= last || undefined}
                onClick={at >= last ? undefined : pick(() => moveTeam(teamId, 1))}
              >
                <IconArrowDown />
                <span>Descendre l’équipe</span>
              </button>
            </>
          )}
          <div className="menu-sep" />
          <button type="button" role="menuitem" className="menu-item" onClick={pick(() => openModal("mark-all-read", teamId))}>
            <IconCheck />
            Tout marquer comme lu…
          </button>
        </div>
      )}
    </div>
  );
}

// ---------------------------------------------------------------- canaux

export interface SidebarSection {
  id: string;
  label: string;
  items: Channel[];
  /** Bouton « + » de l’en-tête : nouveau canal ou nouveau message. */
  add?: "channel" | "message";
  /** Section personnelle : elle se renomme, se déplace et se supprime. */
  custom?: boolean;
  /** Son tri se choisit dans son menu « … » (#743) : par nom ou par activité récente. */
  sortable?: boolean;
  /** Vide, montrée seulement le temps d’un glisser, pour y déposer un canal (#870). */
  zone?: boolean;
}

/**
 * « Regrouper les non-lus en tête » (#649) : la section « Non lus ». `held` : les places
 * gelées jusqu’au prochain canal ouvert (#857), dans « Non lus » (vrai, « mention » en tête)
 * ou hors (faux), pour qu’une ligne ne saute pas sous le pointeur.
 */
export interface UnreadFirst {
  held: Record<string, HeldPlace>;
}

/** Non lu, pour la section « Non lus » : un non-lu ou une mention. */
const isUnread = (c: Channel) => c.unread || c.mentions > 0;

/** Les mentions d’abord, puis le plus récent. */

/**
 * Sections de la barre latérale, dans l’ordre d’Element : Invitations et
 * Favoris en tête, Basse priorité en bas, et entre les deux, dans l’ordre
 * enregistré, les sections personnelles, Canaux (le Général d’abord, voir
 * `byName`) et Messages directs. Avec `unreadFirst` (#649, activé par défaut
 * depuis #766), les canaux non lus quittent leur section pour « Non lus », sous
 * les Invitations et au-dessus des Favoris ; rien n’est écrit dans le compte.
 */
export function buildSections(
  channels: Channel[],
  teamId: string,
  sections: Section[],
  order: string[],
  teams: Team[],
  unreadFirst: UnreadFirst | null = null,
  sorts: Record<string, SectionSort> = {},
) {
  // Masquée de la liste (#1825) : elle se retrouve par « Aller à… ».
  const visible = channels.filter((c) => inTeam(c, teamId) && !c.hidden);
  const invites = visible.filter((c) => c.invited);
  const unread = unreadFirst
    ? visible.filter((c) => !c.invited && (unreadFirst.held[c.id] ?? isUnread(c)))
    : [];
  const apart = new Set(unread.map((c) => c.id));
  // Les mentionnés d’abord ; un canal gelé garde le rang qu’il avait (#857) : lu, il ne
  // descend pas sous le pointeur.
  const urgent = (c: Channel) =>
    unreadFirst && c.id in unreadFirst.held ? unreadFirst.held[c.id] === "mention" : c.mentions > 0;
  const byUrgency = (a: Channel, b: Channel) => Number(urgent(b)) - Number(urgent(a)) || byRecency(a, b);
  const custom = new Map(sections.map((x) => [x.id, x]));
  // Comme Element : les Favoris l’emportent sur la section, la section sur la Basse priorité.
  const placeOf = (c: Channel) =>
    c.favourite
      ? "fav"
      : c.section && custom.has(c.section)
        ? c.section
        : c.lowPriority
          ? "low"
          : isDirect(c)
            ? "dms"
            : "channels";
  const groups = new Map<string, Channel[]>();
  for (const c of visible) {
    if (c.invited || apart.has(c.id)) continue;
    const key = placeOf(c);
    groups.set(key, [...(groups.get(key) ?? []), c]);
  }
  // Tri choisi par section (#743), sinon celui par défaut : par nom, les messages directs par activité.
  const sorted = (id: string, items: Channel[]) =>
    items.sort((sorts[id] ?? defaultSectionSort(id)) === "recent" ? byRecency : byName);
  const middle = order.flatMap((id): SidebarSection[] => {
    const items = groups.get(id) ?? [];
    if (id === "channels")
      return [{ id, label: "Canaux", items: sorted(id, items), add: "channel" as const, sortable: true }];
    if (id === "dms")
      return [{ id, label: "Messages directs", items: sorted(id, items), add: "message" as const, sortable: true }];
    const section = custom.get(id);
    // Vide, une section ne se montre que dans l’équipe où elle a été créée, comme dans Element.
    if (!section || (!items.length && sectionHome(section, teams) !== teamId)) return [];
    return [{ id, label: section.name, items: sorted(id, items), custom: true, sortable: true }];
  });
  return [
    { id: "invites", label: "Invitations", items: invites.sort(byRecency) },
    { id: "unread", label: "Non lus", items: unread.sort(byUrgency) },
    { id: "fav", label: "Favoris", items: sorted("fav", groups.get("fav") ?? []), sortable: true },
    ...middle,
    { id: "low", label: "Basse priorité", items: sorted("low", groups.get("low") ?? []), sortable: true },
  ].filter((section) => section.items.length > 0 || section.add || section.custom);
}

/** Place d’un canal : Favoris, une section personnelle, Basse priorité, ou aucune (`none`). */
export function placementOf(c: Channel, sections: Section[]): Placement {
  return c.favourite
    ? "fav"
    : c.section && sections.some((x) => x.id === c.section)
      ? c.section
      : c.lowPriority
        ? "low"
        : "none";
}

/** Type des données d’un canal glissé (#743) : rien d’autre, ni fichier ni texte, ne se dépose. */
const DRAG_TYPE = "application/x-alpaga-canal";
/** Une équipe glissée dans sa colonne (#1816). */
const TEAM_DRAG_TYPE = "application/x-alpaga-equipe";

/**
 * Où va un canal glissé sur une section (#743), ou `null` si elle ne le prend pas : ni
 * Invitations ni Non lus, Canaux sans les messages directs, Messages directs sans les canaux,
 * et pas la section où il est déjà. Mêmes choix que le menu « Ranger dans ».
 */
export function dropPlacement(
  section: Pick<SidebarSection, "id" | "custom">,
  c: Channel,
  sections: Section[],
): Placement | null {
  if (c.invited) return null;
  const target = section.custom
    ? section.id
    : section.id === "fav" || section.id === "low"
      ? section.id
      : section.id === (isDirect(c) ? "dms" : "channels")
        ? "none"
        : null;
  return target && target !== placementOf(c, sections) ? target : null;
}

/** La section « Invitations », même sans canal, quand une équipe attend une réponse (#1080). */
export const withTeamInvites = (shown: SidebarSection[], teams: number): SidebarSection[] =>
  teams && !shown.some((x) => x.id === "invites") ? [{ id: "invites", label: "Invitations", items: [] }, ...shown] : shown;

/**
 * Pendant un glisser, Favoris et Basse priorité se montrent même vides (#870), pour y déposer le
 * canal : à leur place habituelle, et seulement si elles le prennent.
 */
export function withDropZones(shown: SidebarSection[], dragged: Channel, custom: Section[]): SidebarSection[] {
  const missing = (id: "fav" | "low", label: string): SidebarSection[] =>
    shown.some((x) => x.id === id) || !dropPlacement({ id }, dragged, custom) ? [] : [{ id, label, items: [], zone: true }];
  // Favoris vient après Invitations et Non lus, Basse priorité à la fin.
  const head = shown.filter((x) => x.id === "invites" || x.id === "unread");
  return [...head, ...missing("fav", "Favoris"), ...shown.slice(head.length), ...missing("low", "Basse priorité")];
}

/**
 * Canal précédent ou suivant de la liste affichée (#648), comme ⌥↑ / ⌥↓ dans Mattermost ;
 * `unreadOnly` : le non-lu précédent ou suivant (⌥⇧). Mêmes lignes qu’à l’écran : une
 * section repliée n’y garde que ses non-lus et le canal ouvert. On boucle aux deux bouts.
 * Rend faux s’il n’y a nulle part où aller.
 */
export function stepChannel(step: 1 | -1, unreadOnly: boolean): boolean {
  const s = getState();
  const unreadFirst = s.unreadFirst ? { held: s.unreadHeld } : null;
  const rows = buildSections(
    s.channels,
    s.teamId,
    s.sections,
    sectionOrderOf(s),
    s.teams,
    unreadFirst,
    s.sectionSort,
  ).flatMap((section) =>
    s.collapsed[section.id]
      ? section.items.filter((c) => c.id === s.channelId || c.unread || c.mentions || c.invited)
      : section.items,
  );
  const n = rows.length;
  const here = s.view === "channel" ? rows.findIndex((c) => c.id === s.channelId) : -1;
  const start = here >= 0 ? here : step > 0 ? -1 : n;
  for (let k = 1; k <= n; k++) {
    const next = rows[(((start + step * k) % n) + n) % n];
    if (next.id === s.channelId && s.view === "channel") continue;
    if (unreadOnly && (next.invited || !(next.unread || next.mentions > 0))) continue;
    void openChannel(next.id, true);
    return true;
  }
  return false;
}

/** Menu « … » d’un canal, ou clic droit : où le ranger. */
interface RowMenu {
  channelId: string;
  x: number;
  y: number;
  /** Depuis le bouton « … » : un second clic referme le menu. */
  toggle?: boolean;
}

interface RowProps {
  c: Channel;
  active: boolean;
  menuOpen: boolean;
  onMenu: (menu: RowMenu) => void;
  /** Glisser la rangée vers une section (#743) : son début (le canal), puis sa fin (`null`). */
  onDrag: (c: Channel | null) => void;
  dragging: boolean;
}

/** Le focus est perdu : sur la page, ou nulle part. */
const focusLost = () => !document.activeElement || document.activeElement === document.body;

/**
 * Rangée dont le bouton « … » doit reprendre le focus après un choix de son menu
 * (#386). Si le canal change de section, sa rangée est recréée ailleurs dans la liste :
 * c'est la nouvelle qui le reprend, en s'affichant. Le vœu ne vaut que quelques secondes.
 * `main` : le bouton du canal lui-même, après un glisser-déposer (#743).
 */
let refocusRow: { id: string; until: number; main?: boolean } | null = null;

/**
 * La rangée voisine de celle d’un canal, qui reprend le focus quand il sort de la liste (#1825) :
 * la suivante, sinon la précédente.
 */
function neighbourRow(id: string): string | null {
  const rows = [...document.querySelectorAll<HTMLElement>("[data-row]")].map((row) => row.dataset.row ?? "");
  const at = rows.indexOf(id);
  return at < 0 ? null : (rows[at + 1] ?? rows[at - 1] ?? null);
}

/**
 * Glisser une rangée (#743) : à la souris ou au pavé, pas au doigt, où l'appui long d'iOS la
 * soulèverait. Au clavier comme au doigt, « Ranger dans » fait la même chose.
 */
const CAN_DRAG = typeof matchMedia === "function" && matchMedia("(pointer: fine)").matches;

function ChannelRow({ c, active, menuOpen, onMenu, onDrag, dragging }: RowProps) {
  const external = useStore((s) => isExternal(s, c));
  // Brouillon (#652) : un crayon, sauf sur le canal ouvert, où il se voit dans la zone de saisie.
  const draft = useStore((s) => !active && hasDraft(s, c.id));
  const more = useRef<HTMLButtonElement>(null);
  const main = useRef<HTMLButtonElement>(null);
  useLayoutEffect(() => {
    const want = refocusRow;
    if (!want || want.id !== c.id || Date.now() > want.until || !focusLost()) return;
    refocusRow = null;
    (want.main ? main : more).current?.focus();
  }, [c.id]);
  // Canal en sourdine (#391), comme dans Mattermost : en retrait, sans gras, sans nombre ni
  // point, même non lu. Seule la pastille rouge de ses mentions se montre.
  const quiet = c.notify === "mute" && !c.invited;
  const unread = !quiet && (c.unread || c.invited);
  // Pastille rouge (#491) : les mentions ; dans une conversation privée, où chaque message
  // compte comme une mention, les messages non lus. Elle passe avant la pastille neutre, qui
  // reste celle d'un canal réglé sur « Tous les messages ».
  const mentions = c.invited ? c.mentions : mentionCount(c);
  const count = quiet || c.invited ? 0 : (c.unreadCount ?? 0);
  // Appel de groupe en cours (#1160) : visible même en sourdine, et jamais un non-lu.
  const call = c.invited ? 0 : (c.callParticipants ?? 0);
  // Réponses dans un fil où l'on n'a pas participé (#1740) : un point plus petit, sans gras. Une
  // pastille ou le point d'un non-lu passe avant.
  const otherReplies = useStore((s) => hasOtherReplies(s, c));
  const replies = otherReplies && !unread && mentions === 0 && count === 0;
  // Salon lu : en retrait, pour que les non-lus ressortent d'un coup d'œil (#358).
  const classes = [
    "srow",
    active && "active",
    unread && "unread",
    !unread && !active && "read",
    c.lowPriority && "muted",
  ]
    .filter(Boolean)
    .join(" ");
  const menuAt = (x: number, y: number, toggle = false) => onMenu({ channelId: c.id, x, y, toggle });
  return (
    <div
      className={`srow-wrap${menuOpen ? " menu-open" : ""}${dragging ? " dragging" : ""}`}
      role="listitem"
      onContextMenu={(e) => {
        if (c.invited) return;
        e.preventDefault();
        // Au clavier (touche Menu, Maj+F10), pas de position : sous la rangée.
        const box = e.currentTarget.getBoundingClientRect();
        if (e.clientX || e.clientY) menuAt(e.clientX, e.clientY);
        else menuAt(box.left + 24, box.bottom);
      }}
    >
      <button
        type="button"
        className={classes}
        aria-current={active ? "page" : undefined}
        aria-label={channelRowLabel(c, external, draft, call, replies)}
        onClick={() => openChannel(c.id, true)}
        // Glisser vers une section (#743), comme dans Mattermost. Au clavier : « Ranger dans »,
        // dans le menu « … » de la rangée.
        ref={main}
        data-row={c.id}
        data-stop={`canal:${c.id}`}
        draggable={CAN_DRAG && !c.invited}
        onDragStart={(e) => {
          e.dataTransfer.setData(DRAG_TYPE, c.id);
          e.dataTransfer.effectAllowed = "move";
          onDrag(c);
        }}
        onDragEnd={() => onDrag(null)}
        title={c.topic || c.name}
      >
        <ChannelIcon channel={c} />
        <span className="ellipsis" style={{ flex: 1 }}>
          {c.name}
        </span>
        {draft && (
          <span className="srow-mute" title="Brouillon">
            <IconPen size={13} />
          </span>
        )}
        {c.notify === "mute" && (
          <span className="srow-mute" title="Notifications coupées">
            <IconBellOff size={14} />
          </span>
        )}
        {external && (
          <span className="ext-tag" title="Externes autorisés">
            EXT
          </span>
        )}
        {call > 0 && (
          <span className="srow-call" title={`Appel de groupe en cours, ${callCount(call)}`}>
            <IconCall size={13} />
            {capped(call)}
          </span>
        )}
        {mentions > 0 ? (
          <span className="badge">{capped(mentions)}</span>
        ) : count > 0 ? (
          // Non-lus sans mention : leur nombre, dans une pastille neutre (#358).
          <span className="badge neutral">{capped(count)}</span>
        ) : (
          // Non lu sans nombre (réponses de fil seules d'un canal, salon ou conversation
          // privée marqués non lus) : un point. Le nom de la rangée dit déjà « non lu ».
          unread ? (
            <span className="srow-dot" aria-hidden="true" />
          ) : (
            replies && <span className="srow-dot replies" aria-hidden="true" title="Nouvelles réponses dans un fil" />
          )
        )}
      </button>
      {!c.invited && (
        <button
          ref={more}
          type="button"
          className="srow-more"
          aria-haspopup="menu"
          aria-expanded={menuOpen}
          aria-label={`Options de ${c.name}`}
          title="Options"
          data-row-menu={c.id}
          onClick={(e) => {
            const box = e.currentTarget.getBoundingClientRect();
            menuAt(box.left, box.bottom + 4, true);
          }}
        >
          <IconMore />
        </button>
      )}
    </div>
  );
}

/** Où ranger un canal : Favoris, une section, Canaux, Basse priorité. Une seule place à la fois. */
function PlaceMenu({ menu, onClose }: { menu: RowMenu; onClose: () => void }) {
  const c = useStore((s) => channelById(s, menu.channelId));
  // Un non-lu, une mention, ou le point des réponses de fil (#1740) : il y a de quoi marquer lu.
  const toRead = useStore((s) => !!c && (c.unread || c.mentions > 0 || hasOtherReplies(s, c)));
  const sections = useStore((s) => s.sections);
  const order = useStore(sectionOrderOf);
  const ref = useRef<HTMLDivElement>(null);
  const [opener] = useState(() => document.activeElement as HTMLElement | null);
  const [pos, setPos] = useState({ left: menu.x, top: menu.y });

  useLayoutEffect(() => {
    const el = ref.current;
    if (!el) return;
    const box = el.getBoundingClientRect();
    // Reste dans la fenêtre.
    setPos({
      left: Math.max(8, Math.min(menu.x, window.innerWidth - box.width - 8)),
      top: Math.max(8, Math.min(menu.y, window.innerHeight - box.height - 8)),
    });
    (el.querySelector<HTMLElement>('[aria-checked="true"]') ?? el.querySelector<HTMLElement>(".menu-item"))?.focus();
  }, [menu.x, menu.y]);

  useEffect(() => {
    /** Fermé par un clic ailleurs : le focus va là où l'on a cliqué. */
    let clickedAway = false;
    const close = (e: MouseEvent) => {
      const target = e.target as Element;
      // Le bouton « … » de la rangée referme lui-même son menu.
      if (ref.current?.contains(target) || target.closest?.(`[data-row-menu="${CSS.escape(menu.channelId)}"]`)) return;
      clickedAway = true;
      onClose();
    };
    const keys = (e: KeyboardEvent) => {
      if (e.key === "Escape") {
        // Échap ferme le menu, et seulement lui : pas le tiroir ni le panneau (raccourci de App).
        e.preventDefault();
        onClose();
        if (opener?.isConnected) opener.focus();
        return;
      }
      if (e.key === "Tab") {
        // Comme les autres menus (useMenu) : Tab le ferme et passe à ce qui suit le
        // bouton « … », Maj+Tab revient au bouton (#172).
        const inside = ref.current?.contains(document.activeElement);
        onClose();
        if (!inside || !opener?.isConnected) return;
        e.preventDefault();
        if (e.shiftKey) opener.focus();
        else focusAfter(opener, ref.current);
        return;
      }
      if (!ref.current?.contains(document.activeElement)) return;
      const items = [...ref.current.querySelectorAll<HTMLElement>(".menu-item")];
      const at = items.indexOf(document.activeElement as HTMLElement);
      const next =
        e.key === "ArrowDown"
          ? (at + 1) % items.length
          : e.key === "ArrowUp"
            ? (at <= 0 ? items.length : at) - 1
            : e.key === "Home"
              ? 0
              : e.key === "End"
                ? items.length - 1
                : -1;
      if (next < 0 || items.length === 0) return;
      e.preventDefault();
      items[next].focus();
    };
    window.addEventListener("mousedown", close);
    document.addEventListener("keydown", keys);
    window.addEventListener("resize", onClose);
    const id = menu.channelId;
    return () => {
      window.removeEventListener("mousedown", close);
      document.removeEventListener("keydown", keys);
      window.removeEventListener("resize", onClose);
      // Un choix disparaît avec le menu : le focus tomberait sur la page (#386). Il revient
      // au bouton « … » de la rangée, ou à celui de sa nouvelle place.
      if (clickedAway) return;
      requestAnimationFrame(() => {
        if (!focusLost()) return;
        document.querySelector<HTMLElement>(`[data-row-menu="${CSS.escape(id)}"]`)?.focus();
        refocusRow = { id, until: Date.now() + 5000 };
      });
    };
  }, [onClose, opener, menu.channelId]);

  if (!c) return null;
  const current = placementOf(c, sections);
  const home = isDirect(c) ? "Messages directs" : "Canaux";
  const names = new Map(sections.map((x) => [x.id, x.name]));
  // Dans l’ordre de la barre : Favoris, puis sections et Canaux (ou Messages directs), puis Basse priorité.
  const middle = order.flatMap((id) => {
    if (id === "channels") return isDirect(c) ? [] : [{ id: "none", label: home }];
    if (id === "dms") return isDirect(c) ? [{ id: "none", label: home }] : [];
    const name = names.get(id);
    return name ? [{ id, label: name }] : [];
  });
  const choices = [{ id: "fav", label: "Favoris" }, ...middle, { id: "low", label: "Basse priorité" }];
  const pick = (target: string) => {
    onClose();
    if (target !== current) void placeChannel(c.id, target);
  };
  return (
    <div
      ref={ref}
      className="menu menu-pop"
      role="menu"
      aria-label={`Canal ${c.name}`}
      style={{ left: pos.left, top: pos.top }}
    >
      <div className="menu-label">Ranger dans</div>
      {choices.map((choice) => (
        <button
          key={choice.id}
          type="button"
          role="menuitemradio"
          aria-checked={choice.id === current}
          className="menu-item"
          onClick={() => pick(choice.id)}
        >
          <span className="menu-check">{choice.id === current && <IconCheck />}</span>
          <span className="ellipsis">{choice.label}</span>
        </button>
      ))}
      <div className="menu-sep" />
      <button
        type="button"
        role="menuitem"
        className="menu-item"
        onClick={() => {
          onClose();
          openModal("new-section", c.id);
        }}
      >
        <span className="menu-check">
          <IconPlus />
        </span>
        Nouvelle section…
      </button>
      {/* Comme dans Element : le canal entier, un accusé de lecture ne pouvant pas reculer (#498). */}
      {!c.invited && (
        <>
          <div className="menu-sep" />
          <button
            type="button"
            role="menuitem"
            className="menu-item"
            onClick={() => {
              onClose();
              void setChannelUnread(c.id, !toRead);
            }}
          >
            <span className="menu-check" />
            {toRead ? "Marquer comme lu" : "Marquer comme non lu"}
          </button>
        </>
      )}
      {/* Les fichiers d’un canal, ou d’une conversation privée, qui n’a pas de menu (#671). */}
      {!c.invited && (
        <button
          type="button"
          role="menuitem"
          className="menu-item"
          onClick={() => {
            onClose();
            openFiles(c.id);
          }}
        >
          <span className="menu-check">
            <IconFile />
          </span>
          Fichiers…
        </button>
      )}
      {/* Régler un canal sans l’ouvrir (#500). */}
      <div className="menu-sep" />
      <button
        type="button"
        role="menuitem"
        className="menu-item"
        onClick={() => {
          onClose();
          openModal("channel-notifications", c.id);
        }}
      >
        <span className="menu-check">
          <IconBell />
        </span>
        Notifications…
      </button>
      {!c.invited && <div className="menu-sep" />}
      {/* On n’en sort pas : elle revient au message suivant (#1825). */}
      {canHide(c) && (
        <button
          type="button"
          role="menuitem"
          className="menu-item"
          onClick={() => {
            const next = neighbourRow(c.id);
            onClose();
            void setConversationHidden(c.id, true);
            // Après le menu, qui cherche la rangée masquée et ne la trouve pas.
            requestAnimationFrame(() =>
              requestAnimationFrame(() => {
                if (next && focusLost()) document.querySelector<HTMLElement>(`[data-row="${CSS.escape(next)}"]`)?.focus();
              }),
            );
          }}
        >
          <span className="menu-check" />
          Masquer de la liste
        </button>
      )}
      {/* Après une confirmation, qui dit comment revenir (#604). */}
      {!c.invited && (
        <>
          <button
            type="button"
            role="menuitem"
            className="menu-item menu-danger"
            onClick={() => {
              onClose();
              openModal("leave-channel", c.id);
            }}
          >
            <span className="menu-check">
              <IconLogout />
            </span>
            {isDirect(c) ? "Quitter la conversation…" : "Quitter le canal…"}
          </button>
        </>
      )}
    </div>
  );
}

/** Largeur des menus flottants (`.menu-pop`). */
const MENU_WIDTH = 240;
/**
 * Hauteur du menu d’une section : il s’ouvre au-dessus du bouton s’il n’a pas la place dessous.
 * Le tri (#743), puis, pour une section personnelle, ses actions.
 */
const SORT_MENU_HEIGHT = 110;
const SECTION_MENU_HEIGHT = SORT_MENU_HEIGHT + 214;

/** Les tris proposés dans le menu d’une section (#743), comme dans Mattermost. */
const SORTS: { sort: SectionSort; label: string }[] = [
  { sort: "name", label: "Par nom" },
  { sort: "recent", label: "Par activité récente" },
];

/**
 * Menu « … » d’une section : son tri (#743) ; une section personnelle se renomme aussi, se
 * déplace et se supprime.
 */
function SectionMenu({ id, name, shown, custom }: { id: string; name: string; shown: string[]; custom: boolean }) {
  const { open, setOpen, ref } = useMenu();
  // Menu fixe, placé sous le bouton : la barre qui défile le couperait.
  const [pos, setPos] = useState({ left: 0, top: 0 });
  const sort = useStore((s) => s.sectionSort[id] ?? defaultSectionSort(id));
  const at = shown.indexOf(id);
  const height = custom ? SECTION_MENU_HEIGHT : SORT_MENU_HEIGHT;
  const pick = (action: () => void) => () => {
    setOpen(false);
    action();
  };
  return (
    <div ref={ref}>
      <button
        type="button"
        className="section-add"
        aria-haspopup="menu"
        aria-expanded={open}
        aria-label={`Options de la section ${name}`}
        title="Options de la section"
        onClick={(e) => {
          const box = e.currentTarget.getBoundingClientRect();
          const below = box.bottom + 4 + height < window.innerHeight;
          setPos({ left: Math.max(8, box.right - MENU_WIDTH), top: below ? box.bottom + 4 : box.top - 4 - height });
          setOpen(!open);
        }}
      >
        <IconMore />
      </button>
      {open && (
        <div
          className="menu menu-pop"
          role="menu"
          aria-label={`Section ${name}`}
          style={{ left: pos.left, top: pos.top }}
        >
          <div className="menu-label">Trier</div>
          {SORTS.map((choice) => (
            <button
              key={choice.sort}
              type="button"
              role="menuitemradio"
              aria-checked={choice.sort === sort}
              className="menu-item"
              onClick={pick(() => {
                setSectionSort(id, choice.sort);
                announce(`Section « ${name} » triée ${choice.label.toLowerCase()}.`);
              })}
            >
              <span className="menu-check">{choice.sort === sort && <IconCheck />}</span>
              {choice.label}
            </button>
          ))}
          {custom && <SectionActions id={id} at={at} shown={shown} pick={pick} />}
        </div>
      )}
    </div>
  );
}

/** Les actions d’une section personnelle : renommer, déplacer, tout lire, supprimer. */
function SectionActions({
  id,
  at,
  shown,
  pick,
}: {
  id: string;
  at: number;
  shown: string[];
  pick: (action: () => void) => () => void;
}) {
  return (
    <>
      <div className="menu-sep" />
          <button type="button" role="menuitem" className="menu-item" onClick={pick(() => openModal("rename-section", id))}>
            <IconPen />
            Renommer…
          </button>
          {/* Indisponibles, Monter et Descendre restent atteignables aux flèches, comme le
              recommande WAI-ARIA : un lecteur d'écran les annonce estompés (#172). */}
          <button
            type="button"
            role="menuitem"
            className="menu-item"
            aria-disabled={at <= 0 || undefined}
            onClick={at <= 0 ? undefined : pick(() => void moveSection(id, shown, -1))}
          >
            <IconArrowUp />
            <span>Monter</span>
          </button>
          <button
            type="button"
            role="menuitem"
            className="menu-item"
            aria-disabled={at < 0 || at >= shown.length - 1 || undefined}
            onClick={at < 0 || at >= shown.length - 1 ? undefined : pick(() => void moveSection(id, shown, 1))}
          >
            <IconArrowDown />
            <span>Descendre</span>
          </button>
          <button type="button" role="menuitem" className="menu-item" onClick={pick(() => openModal("mark-all-read", id))}>
            <IconCheck />
            Tout marquer comme lu…
          </button>
          <div className="menu-sep" />
          <button
            type="button"
            role="menuitem"
            className="menu-item menu-danger"
            onClick={pick(() => openModal("delete-section", id))}
          >
            <IconTrash />
            Supprimer la section…
          </button>
    </>
  );
}

/** Bouton de création, en haut de la barre : canal ou section. */
function NewMenu() {
  const { open, setOpen, ref } = useMenu();
  const [pos, setPos] = useState({ left: 0, top: 0 });
  const pick = (action: () => void) => () => {
    setOpen(false);
    action();
  };
  return (
    <div ref={ref}>
      <button
        type="button"
        className="side-square"
        aria-haspopup="menu"
        aria-expanded={open}
        aria-label="Créer"
        title="Créer"
        onClick={(e) => {
          const box = e.currentTarget.getBoundingClientRect();
          setPos({ left: Math.max(8, box.right - MENU_WIDTH), top: box.bottom + 6 });
          setOpen(!open);
        }}
      >
        <IconPen />
      </button>
      {open && (
        <div className="menu menu-pop" role="menu" aria-label="Créer" style={{ left: pos.left, top: pos.top }}>
          <button type="button" role="menuitem" className="menu-item" onClick={pick(() => openModal("new-message"))}>
            <IconMessage />
            Nouveau message…
          </button>
          <button type="button" role="menuitem" className="menu-item" onClick={pick(() => openModal("create"))}>
            <IconHash />
            Nouveau canal…
          </button>
          <button type="button" role="menuitem" className="menu-item" onClick={pick(() => openModal("new-section"))}>
            <IconFolder />
            Nouvelle section…
          </button>
        </div>
      )}
    </div>
  );
}

/** Invitation à une équipe (#1080) : sa réponse se donne dans une fenêtre, pas dans une conversation. */
function TeamInviteRow({ invite }: { invite: TeamInvite }) {
  return (
    <div className="srow-wrap" role="listitem">
      <button
        type="button"
        className="srow unread"
        data-stop={`equipe:${invite.id}`}
        aria-label={`Équipe ${invite.name}, invitation à rejoindre`}
        title={invite.topic || invite.name}
        onClick={() => openModal("team-invite", invite.id)}
      >
        <IconUsers />
        <span className="ellipsis" style={{ flex: 1 }}>
          Équipe {isolated(invite.name)}
        </span>
        <span className="srow-dot" aria-hidden="true" />
      </button>
    </div>
  );
}

export function Sidebar() {
  // Sélection champ par champ : la saisie d'un message ne redessine pas la barre.
  const teams = useStore((st) => st.teams);
  const channels = useStore((st) => st.channels);
  const teamId = useStore((st) => st.teamId);
  const channelId = useStore((st) => st.channelId);
  const view = useStore((st) => st.view);
  const rhs = useStore((st) => st.rhs);
  const collapsed = useStore((st) => st.collapsed);
  const mentionsOpen = useStore((st) => st.rhs?.kind === "search" && st.search.mentions);
  const customSections = useStore((st) => st.sections);
  const sectionOrder = useStore(sectionOrderOf);
  const [rowMenu, setRowMenu] = useState<RowMenu | null>(null);
  // Canal glissé (#743), et section qu’il survole.
  const [dragged, setDragged] = useState<Channel | null>(null);
  const [dropOver, setDropOver] = useState<string | null>(null);
  const onDrag = useMemo(
    () => (c: Channel | null) => {
      setDragged(c);
      setDropOver(null);
    },
    [],
  );
  // Favoris et Basse priorité vides s’ouvrent au dépôt une image après le début du geste (#870) :
  // Chromium annule le glisser si la page change à l’instant du `dragstart`.
  const [zones, setZones] = useState(false);
  useEffect(() => {
    if (!dragged) return;
    const frame = requestAnimationFrame(() => setZones(true));
    return () => {
      cancelAnimationFrame(frame);
      setZones(false);
    };
  }, [dragged]);
  // La zone Favoris s’ouvre au-dessus des autres sections : la liste défile d’autant, pour que la
  // section visée ne glisse pas sous le pointeur, puis revient.
  const scroller = useRef<HTMLDivElement>(null);
  useChannelList(scroller);
  const zonesOpen = !!dragged && zones;
  useLayoutEffect(() => {
    const box = scroller.current;
    const zone = zonesOpen ? box?.querySelector('[data-zone="fav"]') : null;
    const below = zone?.nextElementSibling;
    if (!box || !zone || !below) return;
    const before = box.scrollTop;
    box.scrollTop += below.getBoundingClientRect().top - zone.getBoundingClientRect().top;
    const moved = box.scrollTop - before;
    return () => {
      box.scrollTop -= moved;
    };
  }, [zonesOpen]);
  const side = useRef<HTMLElement>(null);
  const { width: sideWidth } = useSideWidth();
  const closeRowMenu = useMemo(() => () => setRowMenu(null), []);
  const openRowMenu = useMemo(
    () => (menu: RowMenu) => setRowMenu((cur) => (menu.toggle && cur?.channelId === menu.channelId ? null : menu)),
    [],
  );
  const rail = useMemo(() => railTeams(teams, channels), [teams, channels]);
  const team = rail.find((t) => t.id === teamId) ?? firstTeam(rail);
  // « Regrouper les non-lus en tête » (#649).
  const grouping = useStore((s) => s.unreadFirst);
  const held = useStore((s) => s.unreadHeld);
  const unreadFirst = useMemo(() => (grouping ? { held } : null), [grouping, held]);
  const sorts = useStore((s) => s.sectionSort);
  const sections = useMemo(
    () => buildSections(channels, teamId, customSections, sectionOrder, teams, unreadFirst, sorts),
    [channels, teamId, customSections, sectionOrder, teams, unreadFirst, sorts],
  );
  // Invitations à une équipe (#1080) : dans la section « Invitations » de toutes les équipes,
  // puisqu’elles ne sont d’aucune. Sans autre invitation, la section s’ouvre pour elles.
  const teamInvites = useStore((s) => s.teamInvites);
  // Sections déplaçables affichées ici, dans l’ordre : « Monter » et « Descendre » s’y repèrent.
  const shown = sections.filter((x) => x.custom || x.id === "channels" || x.id === "dms").map((x) => x.id);
  const allMentions = channels.reduce((n, c) => n + c.mentions, 0);
  const freshThreads = useThreads(unreadThreadCount);
  const s = { channels, channelId, view, rhs, collapsed };
  // La Synthèse (#1022) n’a sa ligne qu’une fois activée.
  const digestOn = useStore((st) => st.digest.enabled);
  const freshDigests = useStore((st) => unreadDigests(st.digest));
  const scheduled = useStore((st) => st.scheduled);
  // Rappels échus (#2004), pas encore ouverts ni retirés.
  const due = useStore((st) => dueCount(st.reminders));
  const quick = [
    ...(digestOn
      ? [
          {
            key: "digest",
            label: "Synthèse",
            icon: <IconList />,
            count: freshDigests,
            unread: plural(freshDigests, "synthèse non lue", "synthèses non lues"),
            active: s.view === "digest",
            page: true,
            onClick: showDigest,
          },
        ]
      : []),
    {
      key: "threads",
      label: "Fils de discussion",
      icon: <IconThreads />,
      count: freshThreads,
      unread: plural(freshThreads, "fil non lu", "fils non lus"),
      active: s.view === "threads",
      // Change la vue principale ; les autres ouvrent et ferment le panneau de droite.
      page: true,
      onClick: showThreads,
    },
    {
      key: "mentions",
      label: "Mentions",
      icon: <IconAt />,
      count: allMentions,
      unread: plural(allMentions, "non lue", "non lues"),
      active: mentionsOpen,
      page: false,
      onClick: openMentions,
    },
    {
      key: "saved",
      label: "Enregistrés",
      icon: <IconBookmark />,
      count: 0,
      unread: "",
      active: s.rhs?.kind === "saved",
      page: false,
      onClick: () => openPanel("saved"),
    },
    {
      key: "drafts",
      label: "Brouillons",
      icon: <IconPen />,
      count: 0,
      unread: "",
      active: s.rhs?.kind === "drafts",
      page: false,
      onClick: () => openPanel("drafts"),
    },
    {
      key: "reminders",
      label: "Rappels",
      icon: <IconClock />,
      count: due,
      unread: plural(due, "rappel échu", "rappels échus"),
      active: s.rhs?.kind === "reminders",
      page: false,
      onClick: () => openPanel("reminders"),
    },
    // Messages à envoyer plus tard (#1776) : seulement s’il y en a.
    ...(scheduled.length
      ? [
          {
            key: "scheduled",
            label: "Programmés",
            icon: <IconSend />,
            count: undecided(scheduled),
            unread: plural(undecided(scheduled), "à décider", "à décider"),
            active: s.rhs?.kind === "scheduled",
            page: false,
            onClick: () => openPanel("scheduled"),
          },
        ]
      : []),
  ];

  return (
    <nav
      ref={side}
      className="side"
      id="canaux"
      aria-label="Canaux"
      style={{ "--side-width": `${sideWidth}px` } as CSSProperties}
      onClick={closeOnRowChoice}
    >
      <div className="side-head">
        {team && team.memberCount !== null ? (
          <TeamMenu
            key={team.id}
            teamId={team.id}
            name={team.name}
            sub={`Espace Tchap · ${plural(team.memberCount, "membre", "membres")}`}
          />
        ) : (
          <div className="grow">
            <h2 className="side-title ellipsis">{team?.name ?? "Alpaga"}</h2>
            <div className="side-sub">Salons rangés dans aucun espace</div>
          </div>
        )}
        <NewMenu />
      </div>
      <div style={{ padding: "0 12px 6px" }}>
        <button type="button" className="side-jump" onClick={() => openModal("switcher")}>
          <IconSearch />
          <span style={{ flex: 1 }}>Aller à ou rechercher…</span>
          <kbd>{IS_MAC ? "⌘ K" : "Ctrl K"}</kbd>
        </button>
      </div>
      {/* Pendant le geste, pas d’ancrage du défilement par le navigateur : il compterait double. */}
      <div
        className="side-scroll"
        ref={scroller}
        onKeyDown={onChannelListKey}
        style={zones ? { overflowAnchor: "none" } : undefined}
      >
        <div role="list">
          {quick.map((q) => (
            <div key={q.key} role="listitem">
              <button
                type="button"
                data-stop={`vue:${q.key}`}
                className={`srow${q.active ? " active" : ""}${q.count ? " unread" : ""}`}
                aria-label={q.count > 0 ? `${q.label}, ${q.unread}` : undefined}
                aria-current={q.page && q.active ? "page" : undefined}
                // Les autres ouvrent et ferment le panneau de droite : un bouton bascule (RGAA 7.1).
                aria-pressed={q.page ? undefined : q.active}
                onClick={q.onClick}
              >
                {q.icon}
                <span style={{ flex: 1 }}>{q.label}</span>
                {q.count > 0 && <span className="badge">{q.count}</span>}
              </button>
            </div>
          ))}
        </div>
        {withTeamInvites(
          dragged && zonesOpen ? withDropZones(sections, dragged, customSections) : sections,
          teamInvites.length,
        ).map((section) => {
          const invitedTeams = section.id === "invites" ? teamInvites : [];
          const open = !s.collapsed[section.id];
          const items = open
            ? section.items
            : section.items.filter((c) => c.id === s.channelId || c.unread || c.mentions || c.invited);
          // La section prend-elle le canal glissé ? Seulement s’il vient de cette liste.
          const accepts = (e: React.DragEvent) =>
            !!dragged && e.dataTransfer.types.includes(DRAG_TYPE) && !!dropPlacement(section, dragged, customSections);
          return (
            <div
              className={`section${dropOver === section.id ? " drop-over" : ""}`}
              key={section.id}
              data-zone={section.zone ? section.id : undefined}
              onDragOver={(e) => {
                if (!accepts(e)) return;
                e.preventDefault();
                e.dataTransfer.dropEffect = "move";
                setDropOver(section.id);
              }}
              onDragLeave={(e) => {
                if (e.currentTarget.contains(e.relatedTarget as Node | null)) return;
                setDropOver((cur) => (cur === section.id ? null : cur));
              }}
              onDrop={(e) => {
                const c = channels.find((x) => x.id === e.dataTransfer.getData(DRAG_TYPE));
                const target = c && dropPlacement(section, c, customSections);
                setDragged(null);
                setDropOver(null);
                if (!c || !target) return;
                e.preventDefault();
                // La rangée est recréée dans sa nouvelle section : si elle avait le focus (un clic le
                // lui donne sous Windows et Linux), la nouvelle le reprend, au lieu de la page.
                if (document.activeElement?.getAttribute("data-row") === c.id)
                  refocusRow = { id: c.id, until: Date.now() + 5000, main: true };
                void placeChannel(c.id, target);
                announce(`${c.name} rangé dans ${section.label}`);
              }}
            >
              <div className="section-head">
                <h3 className="section-h">
                  <button
                    type="button"
                    className="section-toggle"
                    data-stop={`section:${section.id}`}
                    aria-expanded={open}
                    onClick={() => toggleSection(section.id)}
                  >
                    <IconChevron />
                    <span className="ellipsis">{section.label}</span>
                  </button>
                </h3>
                {section.add && (
                  <button
                    type="button"
                    className="section-add"
                    aria-label={section.add === "channel" ? "Nouveau canal" : "Nouveau message"}
                    title={section.add === "channel" ? "Nouveau canal" : "Nouveau message"}
                    onClick={() => openModal(section.add === "channel" ? "create" : "new-message")}
                  >
                    <IconPlus />
                  </button>
                )}
                {section.sortable && (
                  <SectionMenu id={section.id} name={section.label} shown={shown} custom={!!section.custom} />
                )}
              </div>
              {items.length + invitedTeams.length > 0 && (
                <div role="list">
                  {invitedTeams.map((t) => (
                    <TeamInviteRow key={t.id} invite={t} />
                  ))}
                  {items.map((c) => (
                    <ChannelRow
                      key={c.id}
                      c={c}
                      active={s.view === "channel" && c.id === s.channelId}
                      menuOpen={rowMenu?.channelId === c.id}
                      onMenu={openRowMenu}
                      onDrag={onDrag}
                      dragging={dragged?.id === c.id}
                    />
                  ))}
                </div>
              )}
              {(open || section.zone) && section.items.length + invitedTeams.length === 0 && (
                <div className="side-empty">
                  {section.zone
                    ? "Déposez un canal ici."
                    : section.custom
                    ? "Section vide : glissez-y un canal, ou rangez-le avec son bouton « … »."
                    : !s.channels.length
                      ? "Chargement des salons…"
                      : section.add === "message"
                        ? "Aucune conversation : « + » pour écrire à quelqu’un."
                        : "Aucun canal rejoint ici."}
                </div>
              )}
            </div>
          );
        })}
      </div>
      {rowMenu && <PlaceMenu menu={rowMenu} onClose={closeRowMenu} />}
      <div className="side-foot">
        <button type="button" className="srow" onClick={() => openModal("browse")}>
          <IconGrid />
          Parcourir les canaux
        </button>
      </div>
      <SideResizer panel={side} controls="canaux" />
    </nav>
  );
}
