// Suggestions d’emojis pendant la frappe d’un code « :nom: » (#286), comme dans Mattermost :
// la même liste que celle des mentions, au-dessus de la zone de saisie.

import { useEffect, useMemo, useState } from "react";
import { COMMON_EMOJI, emojiTone, loadEmoji, recentEmoji, searchEmoji, toned, type Emoji } from "../lib/emoji";
import { mentionOptionId, SuggestionHint } from "./Mentions";

/** Assez pour trouver, assez peu pour que la liste tienne au-dessus du clavier. */
const SHOWN = 8;

/**
 * Les emojis proposés pour un code tapé, et la liste entière (pour les codes complets).
 * Vide tant que la liste n’est pas chargée : elle l’est au premier code tapé.
 */
export function useEmojiOptions(query: string | null): { options: Emoji[]; all: Emoji[] | null } {
  const [all, setAll] = useState<Emoji[] | null>(null);
  const wanted = query !== null;
  useEffect(() => {
    if (!wanted || all) return;
    let live = true;
    loadEmoji().then(
      (list) => {
        if (live) setAll(list);
      },
      () => {},
    );
    return () => {
      live = false;
    };
  }, [wanted, all]);
  const options = useMemo(
    () => (all && query ? searchEmoji(all, query, SHOWN, [...recentEmoji(), ...COMMON_EMOJI]) : []),
    [all, query],
  );
  return { options, all };
}

export function EmojiSuggestions({
  id,
  options,
  selected,
  onHover,
  onChoose,
}: {
  id: string;
  options: Emoji[];
  selected: number;
  onHover: (index: number) => void;
  onChoose: (emoji: Emoji) => void;
}) {
  const tone = emojiTone();
  return (
    <div
      className="mention-list emoji-suggest"
      role="listbox"
      id={id}
      aria-label="Emojis"
      // La zone de saisie garde le focus : un clic choisit sans la quitter.
      onMouseDown={(e) => e.preventDefault()}
    >
      <div className="mention-group" role="presentation">
        Emojis
      </div>
      {options.map((emoji, index) => (
        <div
          key={emoji.unicode}
          className="mention-option"
          role="option"
          id={mentionOptionId(id, index)}
          aria-selected={index === selected}
          onMouseMove={() => index !== selected && onHover(index)}
          onClick={() => onChoose(emoji)}
        >
          <span className="emoji-suggest-char" aria-hidden="true">
            {toned(emoji, tone)}
          </span>
          <span className="mention-name">{emoji.label}</span>
          {emoji.codes[0] && <span className="mention-id">:{emoji.codes[0]}:</span>}
        </div>
      ))}
      <SuggestionHint />
    </div>
  );
}
