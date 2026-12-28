// La Suite numérique dans Alpaga : cartes sous les liens Visio, Docs… des
// messages, visio et signets du canal (ses messages épinglés), et le menu des
// services. Tout s’ouvre dans le navigateur, où la session ProConnect sert.

import { useMemo, type ComponentType } from "react";
import { openExternal } from "../lib/links";
import { messageLinks, type MessageLink } from "../lib/markdown";
import { openModal, setPinned, useStore } from "../lib/store";
import {
  serviceHome,
  siteOf,
  SUITE,
  SUITE_HOME,
  suiteLink,
  type ServiceId,
  type SuiteLink,
  type SuiteService,
} from "../lib/suite";
import type { Channel, Message } from "../lib/types";
import {
  IconChevron,
  IconClose,
  IconDoc,
  IconExternal,
  IconFolder,
  IconLink,
  IconPlus,
  IconSend,
  IconTable,
  IconVideo,
  IconWaffle,
} from "./icons";
import { useMenu } from "./ui";

const MARKS: Record<ServiceId, { color: string; Glyph: ComponentType<{ size?: number }> }> = {
  visio: { color: "#5b3fd0", Glyph: IconVideo },
  docs: { color: "#1d6fdb", Glyph: IconDoc },
  grist: { color: "#16935f", Glyph: IconTable },
  fichiers: { color: "#b86e0a", Glyph: IconFolder },
  transfert: { color: "#c93b30", Glyph: IconSend },
};

/** Pastille d’un service de La Suite, ou d’un lien quelconque. */
export function ServiceMark({ service, size = 32 }: { service: SuiteService | null; size?: number }) {
  const mark = service ? MARKS[service.id] : null;
  const Glyph = mark?.Glyph ?? IconLink;
  return (
    <span
      className={`service-mark${mark ? "" : " plain"}`}
      style={{ width: size, height: size, background: mark?.color }}
      aria-hidden="true"
    >
      <Glyph size={Math.round(size * 0.56)} />
    </span>
  );
}

// ------------------------------------------------------- cartes des messages

interface Card extends SuiteLink {
  label: string | null;
}

/** Sous un message, une carte par lien vers La Suite : rejoindre la visio, ouvrir le document. */
export function LinkCards({ links }: { links: MessageLink[] }) {
  const cards = links
    .flatMap((link): Card[] => {
      const found = suiteLink(link.href);
      return found ? [{ ...found, label: link.label }] : [];
    })
    .slice(0, 3);
  if (!cards.length) return null;
  return (
    <div className="link-cards">
      {cards.map((card) => (
        <LinkCard key={card.href} card={card} />
      ))}
    </div>
  );
}

function LinkCard({ card }: { card: Card }) {
  const { service } = card;
  const title = card.label ?? service.item;
  return (
    <div className="link-card">
      <ServiceMark service={service} size={36} />
      <div className="link-card-text">
        <div className="link-card-title ellipsis">{title}</div>
        <div className="link-card-sub ellipsis">{card.room ? `Visio · salle ${card.room}` : service.host}</div>
      </div>
      <button
        type="button"
        className={`btn btn-sm btn-icon ${service.id === "visio" ? "btn-primary" : "btn-secondary"}`}
        aria-label={`${service.action} : ${title}`}
        title={`${service.action} : ${card.href} (navigateur)`}
        onClick={() => openExternal(card.href)}
      >
        {service.id === "visio" ? <IconVideo size={16} /> : <IconExternal size={16} />}
      </button>
    </div>
  );
}

// ------------------------------------------------- visio et signets du canal

export interface PinnedLink extends MessageLink {
  /** Message épinglé qui porte le lien. */
  eventId: string;
  suite: SuiteLink | null;
}

/** Liens des messages épinglés : la visio du canal (la plus récente) et les signets. */
function pinnedLinks(items: Message[]): { visio: PinnedLink | null; bookmarks: PinnedLink[] } {
  const all: PinnedLink[] = [];
  for (const m of items) {
    if (!m.eventId) continue;
    for (const link of messageLinks(m.body, m.html)) {
      if (!all.some((x) => x.href === link.href)) all.push({ ...link, eventId: m.eventId, suite: suiteLink(link.href) });
    }
  }
  let visio: PinnedLink | null = null;
  for (const link of all) if (link.suite?.room) visio = link;
  return { visio, bookmarks: all.filter((link) => link !== visio) };
}

/**
 * Visio et signets d’un canal ; `loaded` : ses épinglés sont arrivés (et le droit d’épingler est
 * connu) ; `complete` : leur lecture est finie, chaque épinglé du canal est là (#1382).
 */
export function useChannelLinks(roomId: string | null) {
  const pins = useStore((s) => (roomId ? s.pins[roomId] : undefined));
  const links = useMemo(() => pinnedLinks(pins?.items ?? []), [pins]);
  return { ...links, canPin: !!pins?.canPin, loaded: !!pins, complete: !!pins?.complete };
}

/**
 * En-tête du canal : rejoindre sa réunion Visio d’un clic, ou lui en associer une. Toujours
 * « réunion Visio », jamais « visio » seul : l’appel de groupe de Tchap est autre chose (#1160).
 */
export function VisioButton({ c }: { c: Channel }) {
  const { visio } = useChannelLinks(c.id);
  const room = visio?.suite?.room;
  if (!visio || !room) {
    return (
      <button
        type="button"
        className="head-icon"
        aria-label="Réunion Visio"
        title="Réunion Visio : en lancer une, ou associer une salle à cette conversation"
        onClick={() => openModal("visio", c.id)}
      >
        <IconVideo size={18} />
      </button>
    );
  }
  return (
    <div className="head-visio">
      <button
        type="button"
        className="head-visio-join"
        aria-label="Rejoindre la réunion Visio"
        title={`Rejoindre la salle ${room} (navigateur)`}
        onClick={() => openExternal(visio.href)}
      >
        <IconVideo size={17} />
      </button>
      <button
        type="button"
        className="head-visio-more"
        aria-label="Changer ou retirer la réunion Visio"
        title="Changer ou retirer la réunion Visio"
        onClick={() => openModal("visio", c.id)}
      >
        <IconChevron />
      </button>
    </div>
  );
}

/** Signets du canal, sous l’en-tête : ses liens épinglés (Docs, Grist…). */
export function Bookmarks({ c }: { c: Channel }) {
  const { bookmarks, canPin } = useChannelLinks(c.id);
  if (!bookmarks.length) return null;
  return (
    <div className="bookmarks" role="group" aria-label="Signets du canal">
      {bookmarks.map((link) => (
        <Bookmark key={link.href} roomId={c.id} link={link} canPin={canPin} />
      ))}
      {canPin && (
        <button
          type="button"
          className="bookmark-add"
          aria-label="Ajouter un signet"
          title="Ajouter un signet"
          onClick={() => openModal("bookmark", c.id)}
        >
          <IconPlus size={14} />
        </button>
      )}
    </div>
  );
}

function Bookmark({ roomId, link, canPin }: { roomId: string; link: PinnedLink; canPin: boolean }) {
  const service = link.suite?.service ?? null;
  const label = link.label ?? service?.item ?? siteOf(link.href);
  return (
    <span className="bookmark">
      <button
        type="button"
        className="bookmark-open"
        title={`${link.href} (navigateur)`}
        onClick={() => openExternal(link.href)}
      >
        <ServiceMark service={service} size={18} />
        <span className="ellipsis">{label}</span>
      </button>
      {canPin && (
        <button
          type="button"
          className="bookmark-remove"
          aria-label={`Retirer « ${label} » des signets`}
          title="Retirer des signets (le message reste dans le canal)"
          onClick={() => void setPinned(roomId, link.eventId, false)}
        >
          <IconClose size={12} />
        </button>
      )}
    </span>
  );
}

// ------------------------------------------------------------ menu La Suite

/** Menu de La Suite numérique (la « gaufre ») : ses services, ouverts dans le navigateur. */
export function SuiteMenu() {
  const { open, setOpen, ref } = useMenu();
  const go = (url: string) => () => {
    setOpen(false);
    openExternal(url);
  };
  return (
    <div ref={ref}>
      <button
        type="button"
        className="rail-suite"
        aria-haspopup="menu"
        aria-expanded={open}
        aria-label="La Suite numérique"
        title="La Suite numérique"
        onClick={() => setOpen(!open)}
      >
        <IconWaffle />
      </button>
      {open && (
        <div className="menu menu-suite" role="menu" aria-label="La Suite numérique">
          <div className="menu-head">
            <div style={{ fontWeight: 700 }}>La Suite numérique</div>
            <div style={{ fontSize: 12, color: "var(--muted)" }}>Les outils de l’État, dans votre navigateur</div>
          </div>
          {SUITE.map((service) => (
            <button
              key={service.id}
              type="button"
              role="menuitem"
              className="menu-item menu-item-tall"
              onClick={go(serviceHome(service))}
            >
              <ServiceMark service={service} size={28} />
              <span className="menu-item-text">
                <span className="menu-item-name">{service.name}</span>
                <span className="menu-item-desc">{service.description}</span>
              </span>
            </button>
          ))}
          <div className="menu-sep" />
          <button type="button" role="menuitem" className="menu-item" onClick={go(SUITE_HOME)}>
            <IconExternal />
            Toute La Suite numérique
          </button>
        </div>
      )}
    </div>
  );
}
