// Onglets du bas autres que l’accueil : fils, mentions, recherche, compte.

import { useId, useMemo, useState, type ReactNode } from "react";
import { IconAlert, IconBell, IconBellOff, IconBookmark, IconClock, IconContrast, IconInfo, IconKey, IconLogout, IconPen, IconUser } from "../components/icons";
import { SearchPanel } from "../components/RightPanel";
import { Avatar, ChannelIcon, channelName, EmptyState, isolated, sentence } from "../components/ui";
import { usePeople } from "../components/usePeople";
import { noThreads, useThreads, useThreadsMissing, useThreadsPlace } from "../components/useThreads";
import { fold, formatRelative, plainPreview, plural, quietText } from "../lib/format";
import { DIRECTORY_PEOPLE, KNOWN_PEOPLE } from "../lib/people";
import { nameScore } from "../lib/search";
import {
  dueCount,
  channelById,
  channelTitle,
  draftList,
  getState,
  knownThreads,
  askLogout,
  messagePerson,
  NO_FILTERS,
  openChannel,
  openModal,
  openPanel,
  openThread,
  setSearch,
  setState,
  stopDoNotDisturb,
  teamLabel,
  useStore,
  type SearchFilters,
} from "../lib/store";
import type { Person } from "../lib/types";
import { IconNext } from "./icons";

export function ThreadsTab() {
  const threads = useThreads(knownThreads);
  const place = useThreadsPlace();
  const loading = useStore((s) => s.participatedLoading);
  const missing = useThreadsMissing("mine", loading);
  return (
    <section className="m-screen" aria-label="Fils de discussion">
      <header className="m-head">
        <div className="m-head-text">
          <h1 className="m-head-title">Fils de discussion</h1>
          {/* Le nom de l’équipe passe à la ligne plutôt que d’être coupé : il n’est écrit qu’ici. */}
          <span className={place ? "m-head-sub" : "m-head-sub ellipsis"}>
            {place ? sentence`Vos fils ${place}` : "Les fils où vous avez participé, dans tous vos canaux"}
          </span>
        </div>
      </header>
      <div className="m-scroll m-cards">
        {threads.length === 0 && (
          <EmptyState pose={loading ? "ordinateur" : "casque"}>
            {loading ? "Recherche des fils dans vos canaux…" : noThreads(place, true, missing)}
          </EmptyState>
        )}
        {missing && threads.length > 0 && <p className="m-note">{missing}</p>}
        {/* Pas de liste vide : sans fil, le message ci-dessus suffit. */}
        <div className="flex-list" role={threads.length > 0 ? "list" : undefined}>
          {threads.map(({ roomId, root, fresh }) => {
            const c = channelById(getState(), roomId);
            if (!c || !root.thread || !root.eventId) return null;
            const rootId = root.eventId;
            return (
              <div key={rootId} role="listitem">
                <button type="button" className={`m-card${fresh ? " fresh" : ""}`} onClick={() => void openThread(roomId, rootId)}>
                  <span className="m-card-where ellipsis">
                    {channelName(c)} · {isolated(teamLabel(getState(), c))}
                  </span>
                  <span className="m-card-row">
                    <Avatar id={root.sender} name={root.senderName} size={32} avatar={root.senderAvatar} />
                    <span className="m-card-text">
                      <span className="m-card-name">
                        {root.senderName}
                        {fresh && <span className="m-card-new">Nouveau</span>}
                      </span>
                      <span className="m-card-body">{plainPreview(root.body)}</span>
                      <span className="m-card-meta">
                        {plural(root.thread.count, "réponse", "réponses")}
                        {root.thread.latestTs ? ` · ${formatRelative(root.thread.latestTs)}` : ""}
                      </span>
                    </span>
                  </span>
                </button>
              </div>
            );
          })}
        </div>
      </div>
    </section>
  );
}

/**
 * Le panneau de recherche du bureau, en page : son en-tête sert de titre. L’onglet
 * Mentions a ses filtres à lui, « Mentions de moi » allumé ; l’onglet Rechercher a ceux
 * du store, avec les canaux et les personnes trouvés avant les messages (#178).
 */
export function MentionsTab() {
  const [filters, setFilters] = useState<SearchFilters>({ ...NO_FILTERS, mentions: true });
  return (
    <section className="m-screen m-panel-tab">
      <SearchPanel filters={filters} onChange={(patch) => setFilters((f) => ({ ...f, ...patch }))} />
    </section>
  );
}

export function SearchTab() {
  const filters = useStore((s) => s.search);
  return (
    <section className="m-screen m-panel-tab">
      <SearchPanel filters={filters} onChange={setSearch} before={<FoundPlaces text={filters.text} />} />
    </section>
  );
}

/**
 * Avant les messages : les canaux dont le nom correspond, les personnes que l’on connaît, puis
 * celles de l’annuaire (#1582).
 */
function FoundPlaces({ text }: { text: string }) {
  const channels = useStore((s) => s.channels);
  const q = fold(text.trim());
  const rooms = useMemo(
    () =>
      q.length < 2
        ? []
        : channels
            .filter((c) => !c.invited)
            .map((c) => ({ c, score: nameScore(c.name, q) }))
            .filter((x) => x.score > 0)
            .sort((a, b) => b.score - a.score || a.c.order - b.c.order)
            .slice(0, 5)
            .map((x) => x.c),
    [channels, q],
  );
  const unlisted = useMemo(() => {
    const listed = new Set(rooms.filter((c) => c.kind === "dm").map((c) => c.peer));
    return (p: Person) => !!p.userId && !listed.has(p.userId);
  }, [rooms]);
  const { known, directory } = usePeople(text, { limit: 5, directoryLimit: 5, accepts: unlisted });
  const roomsId = useId();
  return (
    <>
      {rooms.length > 0 && (
        <div className="rhs-group">
          <div className="result-where" id={roomsId}>
            Canaux
          </div>
          <div role="list" aria-labelledby={roomsId}>
            {rooms.map((c) => (
              <div key={c.id} role="listitem">
                <button type="button" className="switch-item" onClick={() => void openChannel(c.id, true)}>
                  <ChannelIcon channel={c} />
                  <span className="ellipsis" style={{ flex: 1 }}>
                    {channelTitle(c)}
                  </span>
                  <span className="switch-team">{teamLabel(getState(), c)}</span>
                </button>
              </div>
            ))}
          </div>
        </div>
      )}
      <FoundPersons title={KNOWN_PEOPLE} people={known} />
      <FoundPersons title={known.length ? DIRECTORY_PEOPLE : "Personnes de l’annuaire Tchap"} people={directory} />
    </>
  );
}

/** Un groupe de personnes trouvées, sous son titre ; rien s’il est vide. */
function FoundPersons({ title, people }: { title: string; people: Person[] }) {
  const id = useId();
  if (!people.length) return null;
  return (
    <div className="rhs-group">
      <div className="result-where" id={id}>
        {title}
      </div>
      <div role="list" aria-labelledby={id}>
        {people.map((p) => (
          <div key={p.userId} role="listitem">
            <button type="button" className="switch-item" data-person-row={p.userId} onClick={() => void messagePerson(p)}>
              <Avatar id={p.userId ?? p.name} name={p.name} size={20} avatar={p.avatar} />
              <span className="ellipsis" style={{ flex: 1 }}>
                {p.name}
              </span>
              <span className="switch-team">Écrire</span>
            </button>
          </div>
        ))}
      </div>
    </div>
  );
}

/** Une rangée d'un groupe du Compte : un élément de sa liste (RGAA 9.3). */
function Item({ icon, label, onClick, danger }: { icon: ReactNode; label: string; onClick: () => void; danger?: boolean }) {
  return (
    <div className="m-group-item" role="listitem">
      <button type="button" className={`m-item${danger ? " danger" : ""}`} onClick={onClick}>
        {icon}
        <span className="m-item-label">{label}</span>
        {!danger && <IconNext />}
      </button>
    </div>
  );
}

export function AccountTab() {
  const session = useStore((s) => s.session);
  const mode = useStore((s) => s.mode);
  const saved = useStore((s) => s.saved.length);
  const reminders = useStore((s) => s.reminders.length);
  const due = useStore((s) => dueCount(s.reminders));
  const asked = useStore((s) => s.doNotDisturb !== null);
  const quiet = useStore((s) => s.quiet);
  const drafts = useStore((s) => draftList(s).length);
  const reports = useStore((s) => !!s.errorReports?.available);
  if (session.kind !== "ready") return null;
  return (
    <section className="m-screen" aria-label="Compte">
      <header className="m-head">
        <div className="m-head-text">
          <h1 className="m-head-title">Compte</h1>
        </div>
      </header>
      <div className="m-scroll">
        <div className="m-profile">
          <Avatar id={session.userId} name={session.displayName} size={64} avatar={session.avatar} />
          <div className="m-profile-name">{session.displayName}</div>
          <div className="m-profile-id">{mode === "demo" ? "Mode démo : données fictives" : session.userId}</div>
          {quiet && <div className="m-profile-id">{quietText(quiet)}</div>}
        </div>
        <div className="m-group" role="list">
          <Item icon={<IconUser size={20} />} label="Mon compte" onClick={() => openModal("account")} />
          {!session.verified && mode === "tauri" && (
            <Item icon={<IconKey size={20} />} label="Vérifier cette session" onClick={() => setState({ showRecovery: true })} />
          )}
          <Item icon={<IconBell size={20} />} label="Notifications" onClick={() => openModal("notifications")} />
          {/* « Ne pas déranger » (#645) : la durée au choix, puis l’arrêt, comme dans le menu du compte du bureau (#959). */}
          <Item
            icon={<IconBellOff size={20} />}
            label={asked ? "Arrêter «\u00a0Ne pas déranger\u00a0»" : "Ne pas déranger"}
            onClick={() => (asked ? void stopDoNotDisturb() : openModal("do-not-disturb"))}
          />
          <Item icon={<IconContrast size={20} />} label="Apparence" onClick={() => openModal("appearance")} />
          <Item
            icon={<IconBookmark size={20} />}
            label={saved ? `Messages enregistrés (${saved})` : "Messages enregistrés"}
            onClick={() => openPanel("saved")}
          />
          {/* Brouillons (#662) : la vue du bureau, ouverte en couche. */}
          <Item
            icon={<IconPen size={20} />}
            label={drafts ? `Brouillons (${drafts})` : "Brouillons"}
            onClick={() => openPanel("drafts")}
          />
          {/* Rappels échus et à venir (#699, #2004), gardés sur ce téléphone. */}
          <Item
            icon={<IconClock size={20} />}
            label={reminders ? `Rappels (${reminders}${due ? `, dont ${plural(due, "échu", "échus")}` : ""})` : "Rappels"}
            onClick={() => openPanel("reminders")}
          />
        </div>
        <div className="m-group" role="list">
          {reports && <Item icon={<IconAlert size={20} />} label="Rapports d’erreur" onClick={() => openModal("error-reports")} />}
          <Item icon={<IconInfo size={20} />} label="À propos d’Alpaga" onClick={() => openModal("about")} />
        </div>
        <div className="m-group" role="list">
          <Item
            icon={<IconLogout size={20} />}
            label={mode === "demo" ? "Quitter la démo" : "Se déconnecter"}
            onClick={askLogout}
            danger
          />
        </div>
        <p className="m-note">
          Alpaga n’est pas édité par la DINUM ni par l’équipe Tchap : c’est un client Matrix qui se connecte aux serveurs
          Tchap avec votre compte.
        </p>
      </div>
    </section>
  );
}
