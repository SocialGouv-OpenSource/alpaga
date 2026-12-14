// Accueil : équipes (espaces Tchap) à gauche s’il y en a plusieurs, canaux et
// conversations de l’équipe choisie, rangés comme sur le bureau.

import { useMemo } from "react";
import { IconAlert, IconChevron, IconGlobe, IconGrid, IconHash, IconHome, IconLock, IconSearch, IconUsers } from "../components/icons";
import { Avatar, AvatarImage, RoomImage } from "../components/ui";
import { channelRowLabel, teamRowLabel } from "../lib/a11y";
import { colorFor, initials, plural } from "../lib/format";
import { buildSections } from "../components/Navigation";
import {
  canCreateChannels,
  inTeam,
  isDirect,
  isExternal,
  openChannel,
  openModal,
  OTHER_TEAM,
  railTeams,
  sectionOrderOf,
  selectTeam,
  setState,
  toggleSection,
  useStore,
  type RailTeam,
} from "../lib/store";
import type { Channel } from "../lib/types";
import { IconCompose, IconDown } from "./icons";
import { openSheet } from "./nav";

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

function Row({ c }: { c: Channel }) {
  const external = useStore((s) => isExternal(s, c));
  const classes = ["m-row", (c.unread || c.invited) && "unread", c.lowPriority && "muted"].filter(Boolean).join(" ");
  return (
    <button
      type="button"
      className={classes}
      aria-label={channelRowLabel(c, external)}
      data-sheet-room={c.id}
      onClick={() => void openChannel(c.id, true)}
    >
      <RoomIcon c={c} />
      <span className="m-row-text">
        <span className="m-row-name ellipsis">{c.name}</span>
        {c.invited ? <span className="m-row-sub ellipsis">Invitation à rejoindre</span> : null}
      </span>
      {external && (
        <span className="ext-tag" title="Externes autorisés">
          EXT
        </span>
      )}
      {c.mentions > 0 ? <span className="badge">{c.mentions}</span> : c.unread ? <span className="m-unread-dot" /> : null}
    </button>
  );
}

function TeamRail({ teams, current }: { teams: RailTeam[]; current: string }) {
  const channels = useStore((s) => s.channels);
  return (
    <nav className="m-rail" aria-label="Équipes">
      {/* Une liste (RGAA 9.3) : un lecteur d'écran annonce le nombre d'équipes. */}
      <div className="flex-list" role="list">
        {teams.map((t) => {
          const own = channels.filter((c) => !isDirect(c) && inTeam(c, t.id));
          const mentions = own.reduce((n, c) => n + c.mentions, 0);
          const unread = own.some((c) => c.unread);
          return (
            <div key={t.id} role="listitem">
              <button
                type="button"
                className="m-rail-team"
                aria-pressed={t.id === current}
                aria-label={teamRowLabel(t.name, mentions, unread)}
                onClick={() => selectTeam(t.id)}
              >
                <TeamAvatar team={t} />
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
    </nav>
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
  const sections = useMemo(
    () => buildSections(channels, team?.id ?? "", custom, order, teams).filter((x) => x.items.length > 0),
    [channels, team?.id, custom, order, teams],
  );
  const realTeam = team && team.memberCount !== null;

  return (
    <section className="m-screen" aria-label="Canaux">
      <header className="m-head">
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
      <div className="m-home">
        {rail.length > 1 && <TeamRail teams={rail} current={team?.id ?? ""} />}
        <div className="m-scroll m-list">
          <button type="button" className="m-jump" onClick={() => openModal("switcher")}>
            <IconSearch size={18} />
            Aller à un canal ou une personne
          </button>
          <SessionBanner />
          {sections.map((section) => {
            const open = !collapsed[section.id];
            const items = open ? section.items : section.items.filter((c) => c.unread || c.mentions || c.invited);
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
                {items.length > 0 && (
                  <div role="list">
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
          {channels.length === 0 && (
            <div className="m-empty">
              <div className="spinner" />
              Chargement de vos salons…
            </div>
          )}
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
