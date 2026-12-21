// Commandes « / » (#742) : la liste qui s'ouvre à la frappe de « / » en début de message, comme
// dans Mattermost, chaque commande avec son aide d'une ligne. La même liste que les mentions.
import type { Command } from "../lib/commands";
import { mentionOptionId, SuggestionHint } from "./Mentions";

export function CommandSuggestions({
  id,
  options,
  selected,
  onHover,
  onChoose,
}: {
  id: string;
  options: Command[];
  selected: number;
  onHover: (index: number) => void;
  onChoose: (command: Command) => void;
}) {
  return (
    <div
      className="mention-list"
      role="listbox"
      id={id}
      aria-label="Commandes"
      // La zone de saisie garde le focus : un clic choisit sans la quitter.
      onMouseDown={(e) => e.preventDefault()}
    >
      <div className="mention-group" role="presentation">
        Commandes
      </div>
      {options.map((command, index) => (
        <div
          key={command.name}
          className="mention-option"
          role="option"
          id={mentionOptionId(id, index)}
          aria-selected={index === selected}
          onMouseMove={() => index !== selected && onHover(index)}
          onClick={() => onChoose(command)}
        >
          <span className="mention-name">
            /{command.name}
            {command.args && ` ${command.args}`}
          </span>
          <span className="mention-id">{command.help}</span>
        </div>
      ))}
      <SuggestionHint />
    </div>
  );
}
