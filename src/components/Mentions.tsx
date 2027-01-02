// Liste des mentions au-dessus de la zone de saisie (#22) : les membres du canal, et ses
// invités, qui répondent à ce qui suit « @ », les plus actifs d’abord, puis « @room », puis les
// personnes que l’on connaît et qui n’y sont pas (#1824).

import { Fragment, useMemo, type ReactNode } from "react";
import { matchedRanges, matchesPerson, matchesRoom } from "../lib/mentions";
import { knownPeople } from "../lib/people";
import { isDirect, useStore, type TimelineState } from "../lib/store";
import { IconAt } from "./icons";
import { Avatar } from "./ui";
import { useKnownSources } from "./usePeople";

export type MentionOption =
  | { kind: "person"; userId: string; name: string; avatar: string | null; absent?: boolean }
  | { kind: "room"; count: number };

/** Membres proposés au plus, comme dans la maquette. */
const MAX_PEOPLE = 5;
/** Personnes absentes du canal, au plus, et le nombre de caractères tapés à partir duquel on les propose. */
const MAX_ABSENT = 3;
const ABSENT_FROM = 2;

/** Identifiant d’une ligne de la liste, pour `aria-activedescendant`. */
export const mentionOptionId = (listId: string, index: number) => `${listId}-${index}`;

/** Dernier message de chacun dans ce qui est chargé du canal : sa timeline et ses fils. */
function lastSpoken(timelines: Record<string, TimelineState>, roomId: string) {
  const seen = new Map<string, { ts: number; name: string; avatar: string | null }>();
  for (const [key, timeline] of Object.entries(timelines)) {
    if (key !== roomId && !key.startsWith(`${roomId}|`)) continue;
    for (const m of timeline.items) {
      if (m.kind === "membership") continue;
      const known = seen.get(m.sender);
      if (!known || known.ts < m.ts) seen.set(m.sender, { ts: m.ts, name: m.senderName, avatar: m.senderAvatar });
    }
  }
  return seen;
}

/**
 * Propositions pour ce qui suit « @ » (`query` nul : pas de mention en cours).
 * Tant que les membres ne sont pas lus, ceux qui ont écrit dans le canal.
 */
export function useMentionOptions(roomId: string | undefined, query: string | null) {
  const active = !!roomId && query !== null;
  const mentionable = useStore((s) => (active && roomId ? s.mentionable[roomId] : undefined));
  const timelines = useStore((s) => (active ? s.timelines : null));
  const me = useStore((s) => (s.session.kind === "ready" ? s.session.userId : ""));
  // Message direct ou de groupe : une conversation, pas un canal.
  const direct = useStore(
    (s) => active && [...s.channels, ...s.replaced].some((c) => c.id === roomId && isDirect(c)),
  );
  const { directs, team, ignored } = useKnownSources(active && !direct);
  const options = useMemo(() => {
    if (!roomId || query === null || !timelines) return [];
    const spoken = lastSpoken(timelines, roomId);
    const people = mentionable
      ? mentionable.people.map((m) => ({ userId: m.userId, name: m.name, avatar: m.avatar, invited: m.invited }))
      : [...spoken].map(([userId, p]) => ({ userId, name: p.name, avatar: p.avatar, invited: false }));
    // Les plus actifs d’abord, puis, comme dans Element, les membres entrés avant les invités.
    const found: MentionOption[] = people
      .filter((p) => p.userId !== me && matchesPerson(query, p.name, p.userId))
      .sort(
        (a, b) =>
          (spoken.get(b.userId)?.ts ?? 0) - (spoken.get(a.userId)?.ts ?? 0) ||
          Number(a.invited) - Number(b.invited) ||
          a.name.localeCompare(b.name, "fr"),
      )
      .slice(0, MAX_PEOPLE)
      .map(({ userId, name, avatar }) => ({ kind: "person", userId, name, avatar }));
    // « @room » seulement dans un canal, là où l’on a le droit de prévenir tout le monde. Il ne
    // prévient que les membres entrés : un invité ne reçoit rien du canal avant d’y entrer.
    const joined = mentionable ? mentionable.people.filter((m) => !m.invited).length : 0;
    if (mentionable?.canMentionRoom && !direct && joined > 2 && matchesRoom(query))
      found.push({ kind: "room", count: joined });
    // Les absents, en dernier : Entrée ne les choisit jamais à la place d’un membre ou de « @room ».
    // Seulement une fois les membres lus : avant, un membre passerait pour un absent.
    if (mentionable && ignored && !direct && query.trim().length >= ABSENT_FROM) {
      const here = new Set(mentionable.people.map((m) => m.userId));
      const accepts = (p: { userId: string; name: string }) =>
        p.userId !== me && !here.has(p.userId) && !ignored.has(p.userId) && matchesPerson(query, p.name, p.userId);
      for (const { userId, name, avatar } of knownPeople({ directs, team, accepts }, query).slice(0, MAX_ABSENT))
        found.push({ kind: "person", userId, name, avatar, absent: true });
    }
    return found;
  }, [roomId, query, timelines, mentionable, me, direct, directs, team, ignored]);
  return { options, direct };
}

/** Le nom, avec en gras le début des mots tapés. */
export function Marked({ name, query }: { name: string; query: string }) {
  const ranges = matchedRanges(name, query);
  const parts: ReactNode[] = [];
  let last = 0;
  ranges.forEach(([start, end], index) => {
    if (start > last) parts.push(name.slice(last, start));
    parts.push(<b key={index}>{name.slice(start, end)}</b>);
    last = end;
  });
  if (last < name.length) parts.push(name.slice(last));
  return <>{parts}</>;
}

export function MentionList({
  id,
  options,
  selected,
  query,
  direct,
  onHover,
  onChoose,
}: {
  id: string;
  options: MentionOption[];
  selected: number;
  query: string;
  direct: boolean;
  onHover: (index: number) => void;
  onChoose: (option: MentionOption) => void;
}) {
  return (
    <div
      className="mention-list"
      role="listbox"
      id={id}
      aria-label="Personnes à mentionner"
      // La zone de saisie garde le focus : un clic choisit sans la quitter.
      onMouseDown={(e) => e.preventDefault()}
    >
      {options.map((option, index) => (
        <Fragment key={option.kind === "person" ? option.userId : "@room"}>
          {index === 0 && option.kind === "person" && !option.absent && (
            <div className="mention-group" role="presentation">
              {direct ? "Membres de la conversation" : "Membres du canal"}
            </div>
          )}
          {option.kind === "person" && option.absent && options.findIndex((o) => o.kind === "person" && o.absent) === index && (
            <div className="mention-group" role="presentation">
              Pas dans ce canal
            </div>
          )}
          {option.kind === "room" && (
            <div className="mention-group" role="presentation">
              Tout le canal
            </div>
          )}
          <div
            className="mention-option"
            role="option"
            id={mentionOptionId(id, index)}
            aria-selected={index === selected}
            onMouseMove={() => index !== selected && onHover(index)}
            onClick={() => onChoose(option)}
          >
            {option.kind === "person" ? (
              <>
                <Avatar id={option.userId} name={option.name} size={24} avatar={option.avatar} />
                <span className="mention-name">
                  <Marked name={option.name} query={query} />
                </span>
                <span className="mention-id">{option.userId}</span>
                {option.absent && <span className="sr-only">, pas dans ce canal</span>}
              </>
            ) : (
              <>
                <span className="mention-room">
                  <IconAt size={14} />
                </span>
                <span className="mention-name">@room</span>
                <span className="mention-id">Prévenir les {option.count} membres du canal</span>
              </>
            )}
          </div>
        </Fragment>
      ))}
      <SuggestionHint />
    </div>
  );
}

/** Les touches de la liste, sous elle : pour l’œil seulement, le lecteur d’écran a les siennes. */
export function SuggestionHint() {
  return (
    <div className="mention-hint" aria-hidden="true">
      <span>
        <kbd>↑</kbd> <kbd>↓</kbd> pour choisir
      </span>
      <span>
        <kbd>Entrée</kbd> ou <kbd>Tab</kbd> pour insérer
      </span>
      <span>
        <kbd>Échap</kbd> pour fermer
      </span>
    </div>
  );
}
