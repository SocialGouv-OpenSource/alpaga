// Recherche dans les messages (#178) : filtres du panneau, état de l’index, passages
// trouvés, ouverture d’un résultat.

import { useEffect, useMemo, type ReactNode, type RefObject } from "react";
import { fold } from "../lib/format";
import {
  DATES,
  dayStart,
  filterBeingTyped,
  indexLabel,
  nameScore,
  parseDay,
  parseQuery,
  roomGroups,
  senders,
  withoutTyped,
  type Hit,
} from "../lib/search";
import { channelById, getState, goToMessage, openChannel, openThread, refreshIndexState, useStore, type SearchFilters } from "../lib/store";
import { IconAt, IconChevron, IconClose, IconLock } from "./icons";
import { channelName, isolated } from "./ui";

/**
 * Le texte, avec chaque passage trouvé marqué (sans accents ni majuscules) : chacun des mots
 * et des expressions entre guillemets de `query`, sans ses filtres (#670).
 */
export function Marked({ text, query }: { text: string; query: string }) {
  const terms = parseQuery(query).terms.filter((t) => t.length >= 2);
  if (!terms.length) return <>{text}</>;
  const folded = fold(text);
  // Les passages de tous les termes, triés ; un passage qui en chevauche un autre est laissé.
  const spans: [number, number][] = [];
  for (const term of terms) {
    for (let i = folded.indexOf(term); i >= 0 && spans.length < 40; i = folded.indexOf(term, i + term.length)) {
      spans.push([i, i + term.length]);
    }
  }
  spans.sort((a, b) => a[0] - b[0]);
  const parts: ReactNode[] = [];
  let from = 0;
  for (const [start, end] of spans) {
    if (start < from) continue;
    parts.push(text.slice(from, start), <mark key={start}>{text.slice(start, end)}</mark>);
    from = end;
  }
  parts.push(text.slice(from));
  return <>{parts}</>;
}

/** Libellé d’un jour AAAA-MM-JJ : « 1 déc. 2026 ». */
const dayLabel = (day: string) =>
  new Date(dayStart(day)).toLocaleDateString("fr-FR", { day: "numeric", month: "short", year: "numeric" });

/**
 * Suggestions pendant qu’on tape un filtre (#670), comme dans Mattermost : `de:` une personne,
 * `dans:` un canal, `avant:`, `après:` et `le:` un jour. Un choix devient une pastille du panneau.
 */
export function FilterSuggestions({
  filters,
  onChange,
  field,
}: FilterBarProps & { field?: RefObject<HTMLInputElement | null> }) {
  const typed = filterBeingTyped(filters.text);
  const channels = useStore((s) => s.channels);
  const timelines = useStore((s) => s.timelines);
  // eslint-disable-next-line react-hooks/exhaustive-deps
  const people = useMemo(() => senders(getState()), [timelines]);
  if (!typed) return null;
  const text = withoutTyped(filters.text, typed.start);
  const q = fold(typed.value.replace(/^[@#]/, ""));
  let options: { key: string; label: ReactNode; pick: Partial<SearchFilters> }[] = [];
  if (typed.prefix === "de") {
    options = people
      .filter((p) => !q || fold(p.name).includes(q) || fold(p.id).includes(q))
      .slice(0, 6)
      .map((p) => ({ key: p.id, label: isolated(p.name), pick: { text, sender: p.id } }));
  } else if (typed.prefix === "dans") {
    options = channels
      .filter((c) => !c.invited && (!q || fold(c.name).includes(q)))
      .sort((a, b) => nameScore(b.name, q) - nameScore(a.name, q))
      .slice(0, 6)
      .map((c) => ({ key: c.id, label: channelName(c), pick: { text, room: c.id } }));
  } else {
    const field = typed.prefix === "avant" ? "before" : typed.prefix === "après" ? "after" : "on";
    const days = [parseDay(typed.value), parseDay("aujourd’hui"), parseDay("hier")].filter(
      (d, i, all): d is string => d !== null && all.indexOf(d) === i,
    );
    options = days.map((d) => ({ key: d, label: dayLabel(d), pick: { text, [field]: d } }));
  }
  const hint =
    typed.prefix === "de"
      ? "Une personne"
      : typed.prefix === "dans"
        ? "Un canal ou une conversation"
        : "Un jour : AAAA-MM-JJ, JJ/MM/AAAA, aujourd’hui ou hier";
  return (
    <div className="filter-suggestions">
      <div className="result-where">{hint}</div>
      {options.length > 0 && (
        <div role="list" aria-label="Suggestions">
          {options.map((o) => (
            <div role="listitem" key={o.key}>
              <button
                type="button"
                className="switch-item"
                onClick={() => {
                  onChange(o.pick);
                  backToField(field);
                }}
              >
                {o.label}
              </button>
            </div>
          ))}
        </div>
      )}
    </div>
  );
}

/**
 * Après le choix d’une suggestion, le champ reprend le focus, curseur à la fin, comme dans
 * Mattermost : on continue d’écrire sans recliquer. Sans cela, WebKit sur Mac (l’app Mac)
 * ne donne pas le focus au bouton cliqué et le curseur ne revient pas à la fin du champ.
 * Après le rendu : le champ a déjà perdu le texte du filtre.
 */
function backToField(field?: RefObject<HTMLInputElement | null>) {
  window.setTimeout(() => {
    const input = field?.current;
    if (!input) return;
    input.focus();
    input.setSelectionRange(input.value.length, input.value.length);
  });
}

/** Entrée dans le champ : la première suggestion du filtre en cours, s’il y en a une sûre (un jour). */
export function pickTypedDay(filters: SearchFilters): Partial<SearchFilters> | null {
  const typed = filterBeingTyped(filters.text);
  if (!typed || (typed.prefix !== "avant" && typed.prefix !== "après" && typed.prefix !== "le")) return null;
  const day = parseDay(typed.value);
  if (!day) return null;
  const field = typed.prefix === "avant" ? "before" : typed.prefix === "après" ? "after" : "on";
  return { text: withoutTyped(filters.text, typed.start), [field]: day };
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
  // L’état de l’index a pu changer avant l’ouverture du panneau (#672).
  useEffect(() => {
    if (!demo) refreshIndexState();
  }, [demo]);
  return (
    <div className="rhs-note">
      <IconLock size={12} />
      <span>
        {indexLabel(index, demo)}
        {index.kind === "building" && (
          // Sans pourcentage, la barre ne dirait que la phrase d’avant : le lecteur d’écran la saute.
          <progress
            className="index-progress"
            max={100}
            value={index.progress}
            aria-label={index.progress === undefined ? undefined : "Indexation de l’historique"}
            aria-hidden={index.progress === undefined ? true : undefined}
          />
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

const KINDS = [
  { files: false, label: "Messages" },
  { files: true, label: "Fichiers" },
];

/** Ce que l’on cherche : des messages ou des fichiers (#1829). Les filtres valent pour les deux. */
export function SearchKind({ filters, onChange }: FilterBarProps) {
  return (
    <div className="search-filters" role="group" aria-label="Chercher">
      {KINDS.map(({ files, label }) => (
        <button
          key={label}
          type="button"
          className={`filter-chip${filters.files === files ? " on" : ""}`}
          aria-pressed={filters.files === files}
          onClick={() => onChange({ files })}
        >
          {label}
        </button>
      ))}
    </div>
  );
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
  const room = channelById(getState(), filters.room);
  const sender = people.find((p) => p.id === filters.sender);
  const date = DATES.find((d) => d.value === filters.date);
  return (
    <div className="search-filters" role="group" aria-label="Filtres de la recherche">
      <button
        type="button"
        className={`filter-chip${filters.mentions ? " on" : ""}`}
        aria-pressed={filters.mentions}
        onClick={() => onChange({ mentions: !filters.mentions, files: false })}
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
      {/* Jours choisis par `avant:`, `après:` ou `le:` (#670) : une pastille, qu’un clic retire. */}
      {(
        [
          ["before", "Avant le"],
          ["after", "Après le"],
          ["on", "Le"],
        ] as const
      ).map(([field, label]) =>
        filters[field] ? (
          <button
            key={field}
            type="button"
            className="filter-chip on"
            aria-label={`${label} ${dayLabel(filters[field]!)}, retirer ce filtre`}
            title="Retirer ce filtre"
            onClick={() => onChange({ [field]: null })}
          >
            {label} {dayLabel(filters[field]!)}
            <IconClose size={12} />
          </button>
        ) : null,
      )}
    </div>
  );
}
