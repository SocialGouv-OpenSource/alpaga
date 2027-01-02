// Canaux proposés après « # » dans la zone de saisie (#1812) : la même liste que celle des
// mentions. Ceux de l’équipe ouverte d’abord, puis les autres ; jamais une conversation privée.

import { Fragment, useMemo } from "react";
import { byName, byRecency, inTeam, isDirect, useStore } from "../lib/store";
import { plural } from "../lib/format";
import { matchesName } from "../lib/mentions";
import type { Channel, Team } from "../lib/types";
import { Marked, mentionOptionId, SuggestionHint } from "./Mentions";
import { ChannelIcon, isolated } from "./ui";

/** Assez pour trouver, assez peu pour que la liste tienne au-dessus du clavier. */
const SHOWN = 8;

export interface ChannelOption {
  channel: Channel;
  /** Dans l’équipe ouverte. */
  here: boolean;
  /** Son équipe, dite pour un canal d’une autre équipe ; vide s’il n’en a pas. */
  team: string;
  /** Texte inséré : « #nom », suivi de l’équipe si un canal d’une autre équipe porte le même nom. */
  label: string;
  /** Ce qui le distingue d’un canal du même nom et de la même équipe (#1910) ; vide sinon. */
  detail: string;
}

const NONE: ChannelOption[] = [];

/** Nombre de membres et objet ; et, s’ils sont les mêmes, le rang par activité récente. */
function detailAmong(channel: Channel, twins: Channel[]): string {
  const facts = (c: Channel) => [plural(c.memberCount, "membre", "membres"), c.topic.trim()].filter(Boolean);
  const same = twins.filter((c) => facts(c).join() === facts(channel).join()).sort(byRecency);
  const [members, ...topic] = facts(channel);
  const rank = same.length > 1 ? [`n° ${same.indexOf(channel) + 1} par activité récente`] : [];
  return [members, ...rank, ...topic].join(" · ");
}

/** Canaux qui répondent à `query`, ceux de l’équipe ouverte d’abord. */
export function channelOptions(query: string, channels: Channel[], teams: Team[], teamId: string): ChannelOption[] {
  const typed = query.toLocaleLowerCase("fr");
  const starts = (c: Channel) => c.name.toLocaleLowerCase("fr").startsWith(typed);
  const citable = channels.filter((c) => !isDirect(c) && !c.invited && !c.replacedBy);
  return citable
    .filter((c) => matchesName(query, c.name))
    .sort(
      (a, b) =>
        Number(inTeam(b, teamId)) - Number(inTeam(a, teamId)) || Number(starts(b)) - Number(starts(a)) || byName(a, b),
    )
    .slice(0, SHOWN)
    .map((channel) => {
      const teamOf = (c: Channel) => teams.find((t) => c.teamIds.includes(t.id))?.name ?? "";
      const team = teamOf(channel);
      const namesakes = citable.filter((c) => c.name === channel.name);
      const twins = namesakes.filter((c) => teamOf(c) === team);
      // Aussi pour l’équipe ouverte : dans une conversation privée, on peut changer d’équipe entre
      // deux choix, et deux canaux au même texte recevraient le même lien.
      const label = `#${channel.name}${team && twins.length < namesakes.length ? ` (${team})` : ""}`;
      return { channel, here: inTeam(channel, teamId), team, label, detail: twins.length > 1 ? detailAmong(channel, twins) : "" };
    });
}

/** Propositions pour ce qui suit « # » (`query` nul : rien en cours). */
export function useChannelOptions(query: string | null): ChannelOption[] {
  const active = query !== null;
  const channels = useStore((s) => (active ? s.channels : null));
  const teams = useStore((s) => s.teams);
  const teamId = useStore((s) => s.teamId);
  return useMemo(
    () => (query === null || !channels ? NONE : channelOptions(query, channels, teams, teamId)),
    [query, channels, teams, teamId],
  );
}

export function ChannelSuggestions({
  id,
  options,
  selected,
  query,
  roomId,
  onHover,
  onChoose,
}: {
  id: string;
  options: ChannelOption[];
  selected: number;
  query: string;
  /** Canal où l’on écrit : ses membres connaissent déjà son nom. */
  roomId: string | undefined;
  onHover: (index: number) => void;
  onChoose: (option: ChannelOption) => void;
}) {
  return (
    <div
      className="mention-list"
      role="listbox"
      id={id}
      aria-label="Canaux à citer"
      // La zone de saisie garde le focus : un clic choisit sans la quitter.
      onMouseDown={(e) => e.preventDefault()}
    >
      {options.map((option, index) => {
        const { channel, here, team, detail } = option;
        // Le citer montre son nom à qui n’y est pas.
        const warned = channel.kind === "invite" && channel.id !== roomId;
        const facts = [
          warned && "Canal privé : son nom sera lu ici",
          !here && team && isolated(team),
          detail && isolated(detail),
        ].filter(Boolean);
        return (
          <Fragment key={channel.id}>
            {(index === 0 || here !== options[index - 1].here) && (
              <div className="mention-group" role="presentation">
                {here ? "Canaux de l’équipe" : "Autres canaux"}
              </div>
            )}
            <div
              className={warned ? "mention-option warned" : "mention-option"}
              role="option"
              id={mentionOptionId(id, index)}
              aria-selected={index === selected}
              onMouseMove={() => index !== selected && onHover(index)}
              onClick={() => onChoose(option)}
            >
              <ChannelIcon channel={channel} />
              <span className="mention-name">
                <Marked name={channel.name} query={query} />
              </span>
              <span className={`mention-id${warned ? " mention-warning" : ""}${detail ? " twin" : ""}`}>
                {facts.map((fact, i) => (
                  <Fragment key={i}>
                    {i > 0 && " · "}
                    {fact}
                  </Fragment>
                ))}
              </span>
            </div>
          </Fragment>
        );
      })}
      <SuggestionHint />
    </div>
  );
}
