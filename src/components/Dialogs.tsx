// Fenêtres : « Aller à… » (Ctrl K), parcourir les canaux, nouveau canal.

import { useEffect, useMemo, useRef, useState, type ReactNode } from "react";
import { errorText, fold, plural } from "../lib/format";
import {
  browseTeam,
  byRecency,
  canCreateChannels,
  channelTitle,
  closeModal,
  createChannel,
  getState,
  joinChannel,
  openChannel,
  OTHER_TEAM,
  railTeams,
  teamLabel,
  useStore,
} from "../lib/store";
import type { BrowseItem, Channel } from "../lib/types";
import { IconAlert, IconClose, IconGrid, IconHash, IconLock, IconSearch } from "./icons";
import { ChannelIcon } from "./ui";

function Overlay({ children, label, top = 80 }: { children: ReactNode; label: string; top?: number }) {
  return (
    <div
      className="overlay"
      style={{ paddingTop: top }}
      onMouseDown={(e) => {
        if (e.target === e.currentTarget) closeModal();
      }}
    >
      <div role="dialog" aria-modal="true" aria-label={label} className="dialog-shell">
        {children}
      </div>
    </div>
  );
}

function DialogHead({ title, sub }: { title: string; sub: string }) {
  return (
    <div className="dialog-head">
      <div style={{ flex: 1, minWidth: 0 }}>
        <h2>{title}</h2>
        <p>{sub}</p>
      </div>
      <button type="button" className="icon-btn icon-btn-lg" onClick={closeModal} aria-label="Fermer" title="Fermer">
        <IconClose />
      </button>
    </div>
  );
}

// ---------------------------------------------------------------- Aller à…

function score(c: Channel, q: string): number {
  if (!q) return 1;
  const name = fold(c.name);
  if (name.startsWith(q)) return 3;
  if (name.split(/[\s\-_.,]+/).some((w) => w.startsWith(q))) return 2;
  return name.includes(q) ? 1 : 0;
}

export function QuickSwitcher() {
  const channels = useStore((s) => s.channels);
  const [query, setQuery] = useState("");
  const [index, setIndex] = useState(0);
  const list = useRef<HTMLDivElement>(null);

  const items = useMemo(() => {
    const q = fold(query.trim());
    return channels
      .map((c) => ({ c, score: score(c, q) }))
      .filter((x) => x.score > 0)
      .sort(
        (a, b) =>
          b.score - a.score ||
          Number(b.c.mentions > 0) - Number(a.c.mentions > 0) ||
          Number(b.c.unread) - Number(a.c.unread) ||
          byRecency(a.c, b.c),
      )
      .slice(0, 50)
      .map((x) => x.c);
  }, [channels, query]);

  useEffect(() => setIndex(0), [query]);
  useEffect(() => {
    list.current?.querySelector<HTMLElement>(`[data-index="${index}"]`)?.scrollIntoView({ block: "nearest" });
  }, [index]);

  const pick = (c: Channel | undefined) => c && void openChannel(c.id, true);

  return (
    <Overlay label="Aller à un canal ou une personne" top={96}>
      <div className="dialog">
        <div className="switch-input">
          <IconSearch size={18} />
          <label htmlFor="switch" className="sr-only">
            Aller à
          </label>
          <input
            id="switch"
            value={query}
            autoFocus
            autoComplete="off"
            spellCheck={false}
            placeholder="Canal ou personne…"
            role="combobox"
            aria-expanded="true"
            aria-controls="switch-list"
            aria-activedescendant={items[index] ? `switch-${index}` : undefined}
            onChange={(e) => setQuery(e.target.value)}
            onKeyDown={(e) => {
              if (e.key === "ArrowDown") {
                e.preventDefault();
                setIndex((i) => Math.min(i + 1, items.length - 1));
              } else if (e.key === "ArrowUp") {
                e.preventDefault();
                setIndex((i) => Math.max(i - 1, 0));
              } else if (e.key === "Enter") {
                e.preventDefault();
                pick(items[index]);
              } else if (e.key === "Escape") {
                e.preventDefault();
                closeModal();
              }
            }}
          />
          <button type="button" className="icon-btn icon-btn-lg" onClick={closeModal} aria-label="Fermer" title="Fermer">
            <IconClose />
          </button>
        </div>
        <div className="switch-list" id="switch-list" role="listbox" ref={list}>
          {items.map((c, i) => (
            <button
              key={c.id}
              id={`switch-${i}`}
              data-index={i}
              type="button"
              role="option"
              aria-selected={i === index}
              className={`switch-item${c.unread || c.mentions ? " unread" : ""}`}
              onMouseMove={() => setIndex(i)}
              onClick={() => pick(c)}
            >
              <ChannelIcon channel={c} />
              <span className="ellipsis" style={{ flex: 1 }}>
                {channelTitle(c)}
              </span>
              {c.mentions > 0 && <span className="badge">{c.mentions}</span>}
              <span className="switch-team">{teamLabel(getState(), c)}</span>
            </button>
          ))}
          {items.length === 0 && <p className="empty">Aucun résultat.</p>}
        </div>
        <div className="switch-foot">Flèches pour naviguer · Entrée pour ouvrir · Échap pour fermer</div>
      </div>
    </Overlay>
  );
}

// ---------------------------------------------------------------- parcourir

export function BrowseDialog() {
  const teamId = useStore((s) => s.teamId);
  const team = useStore((s) => railTeams(s.teams, s.channels).find((t) => t.id === s.teamId)?.name ?? "");
  const [items, setItems] = useState<BrowseItem[] | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [query, setQuery] = useState("");
  const [busy, setBusy] = useState<string | null>(null);
  const isSpace = teamId !== OTHER_TEAM;

  useEffect(() => {
    if (!isSpace) return;
    let live = true;
    browseTeam(teamId)
      .then((list) => live && setItems(list))
      .catch((e) => live && setError(errorText(e)));
    return () => {
      live = false;
    };
  }, [teamId, isSpace]);

  const shown = useMemo(() => {
    const q = fold(query.trim());
    return (items ?? [])
      .filter((b) => !q || fold(`${b.name} ${b.topic}`).includes(q))
      .sort((a, b) => Number(a.kind === "space") - Number(b.kind === "space") || a.name.localeCompare(b.name, "fr"));
  }, [items, query]);

  const join = async (b: BrowseItem) => {
    setBusy(b.id);
    if (await joinChannel(b.id, b.via)) closeModal();
    setBusy(null);
  };

  return (
    <Overlay label="Parcourir les canaux" top={72}>
      <div className="dialog dialog-wide">
        <DialogHead
          title="Parcourir les canaux"
          sub={isSpace ? `${team} · canaux ouverts à toute l’équipe` : "Salons hors espace"}
        />
        {isSpace ? (
          <>
            <div style={{ padding: "0 20px 12px" }}>
              <label htmlFor="browse" className="sr-only">
                Filtrer les canaux
              </label>
              <input
                id="browse"
                className="field"
                type="search"
                value={query}
                autoFocus
                placeholder="Filtrer par nom ou par objet"
                onChange={(e) => setQuery(e.target.value)}
              />
            </div>
            <div className="browse-list">
              {!items && !error && (
                <div className="history-status">
                  <div className="spinner" style={{ margin: "8px auto" }} />
                </div>
              )}
              {error && <p className="empty">Impossible de lire l’espace : {error}</p>}
              {shown.map((b) => (
                <div className="browse-row" key={b.id}>
                  <span className="browse-icon" aria-hidden="true">
                    {b.kind === "space" ? <IconGrid /> : b.kind === "team" ? <IconHash /> : <IconLock />}
                  </span>
                  <div style={{ flex: 1, minWidth: 0 }}>
                    <div style={{ fontWeight: 700 }}>
                      {b.name}
                      {b.kind === "space" && <span className="msg-time"> · sous-espace</span>}
                    </div>
                    <div className="browse-info ellipsis">
                      {plural(b.memberCount, "membre", "membres")}
                      {b.topic ? ` · ${b.topic}` : ""}
                    </div>
                  </div>
                  {b.joined ? (
                    <button type="button" className="btn btn-secondary btn-sm" onClick={() => void openChannel(b.id, true)}>
                      Ouvrir
                    </button>
                  ) : b.kind === "invite" ? (
                    <span className="msg-time">Sur invitation</span>
                  ) : (
                    <button
                      type="button"
                      className="btn btn-primary btn-sm"
                      disabled={busy === b.id}
                      onClick={() => void join(b)}
                    >
                      {busy === b.id ? "…" : "Rejoindre"}
                    </button>
                  )}
                </div>
              ))}
              {items && shown.length === 0 && <p className="empty">Aucun canal ne correspond.</p>}
            </div>
          </>
        ) : (
          <p className="empty" style={{ padding: "0 20px 12px" }}>
            Ces salons ne sont rangés dans aucun espace Tchap : il n’y a rien à parcourir ici. Utilisez « Aller à… » ou
            demandez une invitation.
          </p>
        )}
        <div className="dialog-foot">
          <span className="grow">Les canaux sur invitation n’apparaissent pas ici.</span>
        </div>
      </div>
    </Overlay>
  );
}

// ---------------------------------------------------------------- nouveau canal

export function CreateChannelDialog() {
  const teamId = useStore((s) => s.teamId);
  const team = useStore((s) => railTeams(s.teams, s.channels).find((t) => t.id === s.teamId)?.name ?? "");
  const [name, setName] = useState("");
  const [topic, setTopic] = useState("");
  const [access, setAccess] = useState<"team" | "invite">("team");
  const [external, setExternal] = useState(false);
  const [busy, setBusy] = useState(false);
  const available = canCreateChannels();
  const slug = name
    .trim()
    .toLowerCase()
    .replace(/\s+/g, "-")
    .replace(/[^\p{L}\p{N}_-]/gu, "");
  const valid = slug.length >= 2;

  const submit = async () => {
    if (!valid || !available || busy) return;
    setBusy(true);
    await createChannel({ teamId: teamId === OTHER_TEAM ? null : teamId, name: slug, topic: topic.trim(), access, external });
    setBusy(false);
  };

  return (
    <Overlay label="Nouveau canal" top={56}>
      <div className="dialog">
        <DialogHead title="Nouveau canal" sub={teamId === OTHER_TEAM ? "Hors équipe" : `Dans l’équipe ${team}`} />
        <form
          className="dialog-body"
          onSubmit={(e) => {
            e.preventDefault();
            void submit();
          }}
        >
          {!available && (
            <div className="note warn">
              <IconAlert />
              <span>
                La création de canaux arrive dans une prochaine version : elle doit appliquer les règles d’accès de Tchap
                (externes, chiffrement). En attendant, créez le canal depuis Tchap : il apparaîtra ici automatiquement.
              </span>
            </div>
          )}
          <div>
            <label htmlFor="cname" className="label">
              Nom
            </label>
            <input
              id="cname"
              className="field"
              value={name}
              autoFocus
              autoComplete="off"
              placeholder="ex. : projet-atlas"
              onChange={(e) => setName(e.target.value)}
            />
          </div>
          <div>
            <label htmlFor="cpurpose" className="label">
              Objet <small>(facultatif)</small>
            </label>
            <input
              id="cpurpose"
              className="field"
              value={topic}
              autoComplete="off"
              placeholder="À quoi sert ce canal ?"
              onChange={(e) => setTopic(e.target.value)}
            />
          </div>
          <fieldset style={{ margin: 0, padding: 0, border: "none", display: "flex", flexDirection: "column", gap: 8 }}>
            <legend className="label" style={{ padding: 0 }}>
              Qui peut le rejoindre ?
            </legend>
            <label className={`choice${access === "team" ? " on" : ""}`}>
              <input type="radio" name="access" checked={access === "team"} onChange={() => setAccess("team")} />
              <span>
                <span className="choice-title">Toute l’équipe</span>
                <span className="choice-desc">
                  Visible dans « Parcourir les canaux ». Les membres de {team || "l’équipe"} le rejoignent en un clic, sans
                  invitation.
                </span>
              </span>
            </label>
            <label className={`choice${access === "invite" ? " on" : ""}`}>
              <input type="radio" name="access" checked={access === "invite"} onChange={() => setAccess("invite")} />
              <span>
                <span className="choice-title">Sur invitation</span>
                <span className="choice-desc">Invisible pour les autres membres. Vous invitez chaque personne.</span>
              </span>
            </label>
          </fieldset>
          <label className="choice" style={{ border: "none", padding: 0 }}>
            <input type="checkbox" checked={external} onChange={(e) => setExternal(e.target.checked)} />
            <span>
              <span className="choice-title">Autoriser les invités externes</span>
              <span className="choice-desc">
                Prestataires et partenaires, invités nommément. Les messages restent chiffrés.
              </span>
            </span>
          </label>
          <div className="note">
            <IconLock size={14} />
            <span>Chiffré de bout en bout. Un forum ouvert à tout Tchap reste possible depuis les options avancées.</span>
          </div>
          <div className="dialog-foot" style={{ padding: "4px 0 20px" }}>
            <button type="button" className="btn btn-secondary" onClick={closeModal}>
              Annuler
            </button>
            <button type="submit" className="btn btn-primary" disabled={!valid || !available || busy}>
              Créer le canal
            </button>
          </div>
        </form>
      </div>
    </Overlay>
  );
}

export function Modals() {
  const modal = useStore((s) => s.modal);
  if (modal === "switcher") return <QuickSwitcher />;
  if (modal === "browse") return <BrowseDialog />;
  if (modal === "create") return <CreateChannelDialog />;
  return null;
}
