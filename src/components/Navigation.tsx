// Barre des équipes (espaces Tchap) et barre latérale des canaux.

import { useMemo } from "react";
import { colorFor, initials, plural } from "../lib/format";
import {
  byName,
  byRecency,
  inTeam,
  isDirect,
  isExternal,
  knownThreads,
  logout,
  openChannel,
  openMembers,
  openModal,
  openPanel,
  OTHER_TEAM,
  railTeams,
  selectTeam,
  getState,
  setState,
  showThreads,
  toggleSection,
  useStore,
} from "../lib/store";
import type { Channel } from "../lib/types";
import {
  IconAt,
  IconBell,
  IconBookmark,
  IconChevron,
  IconGrid,
  IconKey,
  IconLogout,
  IconPen,
  IconPlus,
  IconSearch,
  IconSettings,
  IconThreads,
  IconUser,
  IconUserPlus,
  IconUsers,
} from "./icons";
import { Avatar, AvatarImage, ChannelIcon, useMenu } from "./ui";

export const IS_MAC = typeof navigator !== "undefined" && /Mac|iPhone|iPad/.test(navigator.platform);

// ---------------------------------------------------------------- équipes

export function TeamRail() {
  const teams = useStore((s) => s.teams);
  const channels = useStore((s) => s.channels);
  const teamId = useStore((s) => s.teamId);
  const rail = useMemo(() => railTeams(teams, channels), [teams, channels]);

  return (
    <nav className="rail" aria-label="Équipes">
      {rail.map((t) => {
        const inside = channels.filter((c) => !isDirect(c) && inTeam(c, t.id));
        const mentions = inside.reduce((n, c) => n + c.mentions, 0);
        const unread = inside.some((c) => c.unread || c.invited);
        return (
          <button
            key={t.id}
            type="button"
            className="rail-team"
            style={{ background: t.id === OTHER_TEAM ? "#3B4A66" : colorFor(t.id) }}
            aria-pressed={t.id === teamId}
            aria-label={`${t.name}${mentions ? `, ${plural(mentions, "mention", "mentions")}` : unread ? ", non lu" : ""}`}
            title={t.name}
            onClick={() => selectTeam(t.id)}
          >
            {t.id === OTHER_TEAM ? "…" : initials(t.name)}
            <AvatarImage avatar={t.avatar} />
            {mentions > 0 ? (
              <span className="badge rail-badge">{mentions}</span>
            ) : (
              unread && <span className="rail-dot" aria-hidden="true" />
            )}
          </button>
        );
      })}
      <span className="rail-spacer" />
      <UserMenu />
    </nav>
  );
}

/** Menu déroulant : se ferme au clic à l’extérieur ou sur Échap. */
function UserMenu() {
  const session = useStore((s) => s.session);
  const mode = useStore((s) => s.mode);
  const { open, setOpen, ref } = useMenu();

  if (session.kind !== "ready") return null;
  return (
    <div ref={ref}>
      <button
        type="button"
        className="rail-me"
        aria-label="Mon compte"
        aria-expanded={open}
        title={session.displayName}
        onClick={() => setOpen(!open)}
      >
        <Avatar id={session.userId} name={session.displayName} size={36} avatar={session.avatar} />
      </button>
      {open && (
        <div className="menu" role="menu">
          <div className="menu-head">
            <div style={{ fontWeight: 700 }}>{session.displayName}</div>
            <div className="ellipsis" style={{ fontSize: 12, color: "var(--muted)" }}>
              {mode === "demo" ? "Mode démo : données fictives" : session.userId}
            </div>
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
          <button
            type="button"
            role="menuitem"
            className="menu-item"
            onClick={() => {
              setOpen(false);
              void logout();
            }}
          >
            <IconLogout />
            {mode === "demo" ? "Quitter la démo" : "Se déconnecter"}
          </button>
        </div>
      )}
    </div>
  );
}

/** Menu de l’équipe, sous son nom, comme dans Mattermost. */
function TeamMenu({ teamId, name, sub }: { teamId: string; name: string; sub: string }) {
  const { open, setOpen, ref } = useMenu();
  const pick = (action: () => void) => () => {
    setOpen(false);
    action();
  };
  return (
    <div ref={ref} className="team-menu">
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
        </div>
      )}
    </div>
  );
}

// ---------------------------------------------------------------- canaux

interface Section {
  id: string;
  label: string;
  items: Channel[];
  canAdd?: boolean;
}

function buildSections(channels: Channel[], teamId: string): Section[] {
  const visible = channels.filter((c) => inTeam(c, teamId));
  const invites = visible.filter((c) => c.invited);
  const joined = visible.filter((c) => !c.invited);
  const favourites = joined.filter((c) => c.favourite);
  const rest = joined.filter((c) => !c.favourite && !c.lowPriority);
  const categories = [...new Set(rest.map((c) => c.category).filter((x): x is string => !!x))];
  return [
    { id: "invites", label: "Invitations", items: invites.sort(byRecency) },
    { id: "fav", label: "Favoris", items: favourites.sort(byName) },
    ...categories.map((cat) => ({
      id: `cat:${cat}`,
      label: cat,
      items: rest.filter((c) => c.category === cat && !isDirect(c)).sort(byName),
    })),
    {
      id: "channels",
      label: "Canaux",
      items: rest.filter((c) => !c.category && !isDirect(c)).sort(byName),
      canAdd: true,
    },
    { id: "dms", label: "Messages directs", items: rest.filter(isDirect).sort(byRecency) },
    { id: "low", label: "Basse priorité", items: joined.filter((c) => c.lowPriority && !c.favourite).sort(byName) },
  ].filter((section) => section.items.length > 0 || section.id === "channels");
}

function ChannelRow({ c, active }: { c: Channel; active: boolean }) {
  const external = useStore((s) => isExternal(s, c));
  const classes = ["srow", active && "active", (c.unread || c.invited) && "unread", c.lowPriority && "muted"]
    .filter(Boolean)
    .join(" ");
  return (
    <button
      type="button"
      className={classes}
      aria-current={active ? "page" : undefined}
      onClick={() => openChannel(c.id, true)}
      title={c.topic || c.name}
    >
      <ChannelIcon channel={c} presence />
      <span className="ellipsis" style={{ flex: 1 }}>
        {c.name}
      </span>
      {external && (
        <span className="ext-tag" title="Externes autorisés">
          EXT
        </span>
      )}
      {c.mentions > 0 && <span className="badge">{c.mentions}</span>}
    </button>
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
  const timelines = useStore((st) => st.timelines);
  const threadSeen = useStore((st) => st.threadSeen);
  const rail = useMemo(() => railTeams(teams, channels), [teams, channels]);
  const team = rail.find((t) => t.id === teamId) ?? rail[0];
  const sections = useMemo(() => buildSections(channels, teamId), [channels, teamId]);
  const mentionCount = channels.reduce((n, c) => n + c.mentions, 0);
  const freshThreads = useMemo(
    () => knownThreads(getState()).filter((t) => t.fresh).length,
    // eslint-disable-next-line react-hooks/exhaustive-deps
    [timelines, threadSeen],
  );
  const s = { channels, channelId, view, rhs, collapsed };
  const quick = [
    {
      key: "threads",
      label: "Fils de discussion",
      icon: <IconThreads />,
      count: freshThreads,
      active: s.view === "threads",
      onClick: showThreads,
    },
    {
      key: "mentions",
      label: "Mentions",
      icon: <IconAt />,
      count: mentionCount,
      active: s.rhs?.kind === "mentions",
      onClick: () => openPanel("mentions"),
    },
    {
      key: "saved",
      label: "Enregistrés",
      icon: <IconBookmark />,
      count: 0,
      active: s.rhs?.kind === "saved",
      onClick: () => openPanel("saved"),
    },
  ];

  return (
    <aside className="side" aria-label="Navigation">
      <div className="side-head">
        {team && team.memberCount !== null ? (
          <TeamMenu
            key={team.id}
            teamId={team.id}
            name={team.name}
            sub={`Espace Tchap · ${plural(team.memberCount, "membre", "membres")}`}
          />
        ) : (
          <div style={{ flex: 1, minWidth: 0 }}>
            <div className="side-title ellipsis">{team?.name ?? "Causerie"}</div>
            <div className="side-sub">Salons rangés dans aucun espace</div>
          </div>
        )}
        <button
          type="button"
          className="side-square"
          aria-label="Nouveau canal"
          title="Nouveau canal"
          onClick={() => openModal("create")}
        >
          <IconPen />
        </button>
      </div>
      <div style={{ padding: "0 12px 6px" }}>
        <button type="button" className="side-jump" onClick={() => openModal("switcher")}>
          <IconSearch />
          <span style={{ flex: 1 }}>Aller à…</span>
          <kbd>{IS_MAC ? "⌘ K" : "Ctrl K"}</kbd>
        </button>
      </div>
      <div className="side-scroll">
        {quick.map((q) => (
          <button
            key={q.key}
            type="button"
            className={`srow${q.active ? " active" : ""}${q.count ? " unread" : ""}`}
            onClick={q.onClick}
          >
            {q.icon}
            <span style={{ flex: 1 }}>{q.label}</span>
            {q.count > 0 && <span className="badge">{q.count}</span>}
          </button>
        ))}
        {sections.map((section) => {
          const open = !s.collapsed[section.id];
          const items = open
            ? section.items
            : section.items.filter((c) => c.id === s.channelId || c.unread || c.mentions || c.invited);
          return (
            <div className="section" key={section.id}>
              <div className="section-head">
                <button
                  type="button"
                  className="section-toggle"
                  aria-expanded={open}
                  onClick={() => toggleSection(section.id)}
                >
                  <IconChevron />
                  {section.label}
                </button>
                {section.canAdd && (
                  <button
                    type="button"
                    className="section-add"
                    aria-label="Nouveau canal"
                    title="Nouveau canal"
                    onClick={() => openModal("create")}
                  >
                    <IconPlus />
                  </button>
                )}
              </div>
              {items.map((c) => (
                <ChannelRow key={c.id} c={c} active={s.view === "channel" && c.id === s.channelId} />
              ))}
              {open && section.items.length === 0 && (
                <div className="side-empty">
                  {s.channels.length ? "Aucun canal rejoint ici." : "Chargement des salons…"}
                </div>
              )}
            </div>
          );
        })}
      </div>
      <div className="side-foot">
        <button type="button" className="srow" onClick={() => openModal("browse")}>
          <IconGrid />
          Parcourir les canaux
        </button>
      </div>
    </aside>
  );
}
