// Recherche dans les messages (#178) : filtres du panneau, état de l’index, passages
// trouvés, ouverture d’un résultat.

import { useMemo, type ReactNode } from "react";
import { fold } from "../lib/format";
import { DATES, indexLabel, roomGroups, senders, type Hit } from "../lib/search";
import { getState, goToMessage, openChannel, openThread, useStore, type SearchFilters } from "../lib/store";
import { IconAt, IconChevron, IconLock } from "./icons";
import { channelName, isolated } from "./ui";

/** Le texte, avec chaque passage qui contient `query` (sans accents ni majuscules) marqué. */
export function Marked({ text, query }: { text: string; query: string }) {
  const q = fold(query.trim());
  if (q.length < 2) return <>{text}</>;
  const folded = fold(text);
  const parts: ReactNode[] = [];
  let from = 0;
  let index = folded.indexOf(q);
  while (index >= 0 && parts.length < 40) {
    parts.push(text.slice(from, index), <mark key={index}>{text.slice(index, index + q.length)}</mark>);
    from = index + q.length;
    index = folded.indexOf(q, from);
  }
  parts.push(text.slice(from));
  return <>{parts}</>;
}

/** Ouvre le canal ou le fil du résultat, puis fait défiler jusqu’au message et le surligne. */
export function openHit({ roomId, threadRoot, m }: Hit) {
  // Au bureau, le canal s'ouvre sur le message, même hors de ce qui est chargé (#614).
  if (m.eventId) {
    void goToMessage(roomId, m.eventId, threadRoot);
    return;
  }
  if (threadRoot) void openThread(roomId, threadRoot);
  else void openChannel(roomId, true);
  let tries = 0;
  const look = () => {
    const el = document.querySelector<HTMLElement>(`.msg[data-id="${CSS.escape(m.id)}"]`);
    if (el) {
      el.scrollIntoView({ block: "center" });
      el.classList.add("found");
      window.setTimeout(() => el.classList.remove("found"), 2000);
    } else if (++tries < 20) window.setTimeout(look, 50);
  };
  window.setTimeout(look, 50);
}

/** Ce que couvre la recherche : les messages chargés, ou tout l’historique une fois indexé. */
export function IndexNote() {
  const index = useStore((s) => s.searchIndex);
  const demo = useStore((s) => s.mode === "demo");
  return (
    <div className="rhs-note">
      <IconLock size={12} />
      <span>
        {indexLabel(index, demo)}
        {index.kind === "building" && (
          <progress className="index-progress" max={100} value={index.progress} aria-label="Indexation de l’historique" />
        )}
      </span>
    </div>
  );
}

interface ChipSelectProps {
  /** Nom du filtre, à l’écran. */
  label: string;
  /** Nom du menu pour un lecteur d’écran, qui dit aussi l’option choisie. */
  name: string;
  /** Option choisie, à côté du nom, isolée s’il le faut (#333) ; null : aucune (le filtre est éteint). */
  shown: ReactNode | null;
  value: string;
  onChange: (value: string) => void;
  children: ReactNode;
}

/** Un filtre en puce : un menu natif, invisible, posé sur la puce (clavier, lecteurs d’écran, téléphone). */
function ChipSelect({ label, name, shown, value, onChange, children }: ChipSelectProps) {
  return (
    <span className={`filter-chip filter-select${shown !== null ? " on" : ""}`}>
      <span className="ellipsis" aria-hidden="true">
        {shown === null ? (
          label
        ) : typeof shown === "string" ? (
          `${label} : ${shown}`
        ) : (
          <>
            {label} : {shown}
          </>
        )}
      </span>
      <IconChevron size={10} />
      <select aria-label={name} value={value} onChange={(e) => onChange(e.target.value)}>
        {children}
      </select>
    </span>
  );
}

interface FilterBarProps {
  filters: SearchFilters;
  onChange: (patch: Partial<SearchFilters>) => void;
}

/** Filtres de la recherche : Mentions de moi, Dans, De, Date. */
export function SearchFilterBar({ filters, onChange }: FilterBarProps) {
  const channels = useStore((s) => s.channels);
  const teams = useStore((s) => s.teams);
  const timelines = useStore((s) => s.timelines);
  // eslint-disable-next-line react-hooks/exhaustive-deps
  const groups = useMemo(() => roomGroups(getState()), [channels, teams]);
  // eslint-disable-next-line react-hooks/exhaustive-deps
  const people = useMemo(() => senders(getState()), [timelines]);
  const room = channels.find((c) => c.id === filters.room);
  const sender = people.find((p) => p.id === filters.sender);
  const date = DATES.find((d) => d.value === filters.date);
  return (
    <div className="search-filters" role="group" aria-label="Filtres de la recherche">
      <button
        type="button"
        className={`filter-chip${filters.mentions ? " on" : ""}`}
        aria-pressed={filters.mentions}
        onClick={() => onChange({ mentions: !filters.mentions })}
      >
        <IconAt size={13} />
        Mentions de moi
      </button>
      <ChipSelect
        label="Dans"
        name="Dans quel canal"
        shown={room ? channelName(room) : null}
        value={filters.room ?? ""}
        onChange={(v) => onChange({ room: v || null })}
      >
        <option value="">Tous les canaux</option>
        {groups.map((g) => (
          <optgroup key={g.label} label={g.label}>
            {g.rooms.map((r) => (
              <option key={r.id} value={r.id}>
                {r.title}
              </option>
            ))}
          </optgroup>
        ))}
      </ChipSelect>
      <ChipSelect
        label="De"
        name="Messages de"
        shown={sender ? isolated(sender.name) : null}
        value={filters.sender ?? ""}
        onChange={(v) => onChange({ sender: v || null })}
      >
        <option value="">Tout le monde</option>
        {people.map((p) => (
          <option key={p.id} value={p.id}>
            {p.name}
          </option>
        ))}
      </ChipSelect>
      <ChipSelect
        label="Date"
        name="Date des messages"
        shown={filters.date !== "all" && date ? date.label : null}
        value={filters.date}
        onChange={(v) => onChange({ date: (DATES.find((d) => d.value === v) ?? DATES[0]).value })}
      >
        {DATES.map((d) => (
          <option key={d.value} value={d.value}>
            {d.label}
          </option>
        ))}
      </ChipSelect>
    </div>
  );
}
