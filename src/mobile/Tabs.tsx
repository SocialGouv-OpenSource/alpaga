// Onglets du bas autres que l’accueil : fils, mentions, recherche, compte.

import { useMemo, type ReactNode } from "react";
import { IconBell, IconBookmark, IconContrast, IconInfo, IconKey, IconLogout, IconUser } from "../components/icons";
import { MentionsPanel, SearchPanel } from "../components/RightPanel";
import { Avatar, EmptyState } from "../components/ui";
import { formatRelative, plainPreview, plural } from "../lib/format";
import {
  channelTitle,
  getState,
  knownThreads,
  logout,
  openModal,
  openPanel,
  openThread,
  setState,
  teamLabel,
  useStore,
} from "../lib/store";
import { IconNext } from "./icons";

export function ThreadsTab() {
  const timelines = useStore((s) => s.timelines);
  const channels = useStore((s) => s.channels);
  const participated = useStore((s) => s.participated);
  const threadsRead = useStore((s) => s.threadsRead);
  const threadsFilter = useStore((s) => s.threadsFilter);
  const threads = useMemo(
    () => knownThreads(getState()),
    // eslint-disable-next-line react-hooks/exhaustive-deps
    [timelines, channels, participated, threadsRead, threadsFilter],
  );
  return (
    <section className="m-screen" aria-label="Fils de discussion">
      <header className="m-head">
        <div className="m-head-text">
          <h1 className="m-head-title">Fils de discussion</h1>
          <span className="m-head-sub ellipsis">
            Les fils où vous avez participé, dans tous vos canaux
          </span>
        </div>
      </header>
      <div className="m-scroll m-cards">
        {threads.length === 0 && (
          <EmptyState pose="casque">Aucun fil pour l’instant : répondez dans un fil, il apparaîtra ici.</EmptyState>
        )}
        {/* Pas de liste vide : sans fil, le message ci-dessus suffit. */}
        <div className="flex-list" role={threads.length > 0 ? "list" : undefined}>
          {threads.map(({ roomId, root, fresh }) => {
            const c = channels.find((x) => x.id === roomId);
            if (!c || !root.thread || !root.eventId) return null;
            const rootId = root.eventId;
            return (
              <div key={rootId} role="listitem">
                <button type="button" className={`m-card${fresh ? " fresh" : ""}`} onClick={() => void openThread(roomId, rootId)}>
                  <span className="m-card-where ellipsis">
                    {channelTitle(c)} · {teamLabel(getState(), c)}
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

/** Panneaux du bureau, en page : leur en-tête sert de titre. */
export function MentionsTab() {
  return (
    <section className="m-screen m-panel-tab">
      <MentionsPanel />
    </section>
  );
}

export function SearchTab() {
  return (
    <section className="m-screen m-panel-tab">
      <SearchPanel />
    </section>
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
        </div>
        <div className="m-group" role="list">
          <Item icon={<IconUser size={20} />} label="Mon compte" onClick={() => openModal("account")} />
          {!session.verified && mode === "tauri" && (
            <Item icon={<IconKey size={20} />} label="Vérifier cette session" onClick={() => setState({ showRecovery: true })} />
          )}
          <Item icon={<IconBell size={20} />} label="Notifications" onClick={() => openModal("notifications")} />
          <Item icon={<IconContrast size={20} />} label="Apparence" onClick={() => openModal("appearance")} />
          <Item
            icon={<IconBookmark size={20} />}
            label={saved ? `Messages enregistrés (${saved})` : "Messages enregistrés"}
            onClick={() => openPanel("saved")}
          />
        </div>
        <div className="m-group" role="list">
          <Item icon={<IconInfo size={20} />} label="À propos d’Alpaga" onClick={() => openModal("about")} />
        </div>
        <div className="m-group" role="list">
          <Item
            icon={<IconLogout size={20} />}
            label={mode === "demo" ? "Quitter la démo" : "Se déconnecter"}
            onClick={() => void logout()}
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
