// Sondages de Tchap et d’Element (#627) : la question, les réponses, les votes, la clôture,
// et le vote de l’utilisateur, qu’il peut changer jusqu’à la clôture.

import { useEffect, useId, useRef, useState } from "react";
import { plural } from "../lib/format";
import { announce, endPoll, votePoll } from "../lib/store";
import type { Message, Poll } from "../lib/types";
import { IconPoll } from "./icons";

/** Délai avant d’envoyer le vote : parcourir les réponses aux flèches n’en envoie qu’un. */
const VOTE_DELAY = 600;

/** Bas du sondage : où il en est, et ce qu’on peut y faire. */
function pollFoot(poll: Poll, voted: boolean): string {
  const votes = plural(poll.voters, "vote", "votes");
  if (poll.ended) return `Sondage clos · ${votes}`;
  const rule = poll.maxSelections > 1 ? `jusqu’à ${poll.maxSelections} réponses` : "une seule réponse";
  const results = poll.disclosed ? votes : `${votes} · résultats à la clôture`;
  return voted ? `${results} · vous pouvez changer votre vote` : `${results} · ${rule}`;
}

export function PollCard({ m, roomId, threadRoot }: { m: Message; roomId: string; threadRoot: string | null }) {
  const poll = m.poll as Poll;
  const id = useId();
  const multiple = poll.maxSelections > 1;
  const mine = poll.answers.filter((a) => a.mine).map((a) => a.id);
  const mineKey = mine.join("|");
  /** Choix pas encore revenu du serveur : il s’affiche déjà. */
  const [choice, setChoice] = useState<string[] | null>(null);
  /** « Clore le sondage » : un second clic confirme, la clôture étant définitive. */
  const [closing, setClosing] = useState(false);
  const timer = useRef<number | undefined>(undefined);
  useEffect(() => setChoice(null), [mineKey]);
  useEffect(() => () => window.clearTimeout(timer.current), []);
  const chosen = choice ?? mine;
  // Votes masqués jusqu’à la clôture (`m.undisclosed`), comme dans Tchap.
  const results = poll.disclosed || poll.ended;
  const total = poll.answers.reduce((sum, a) => sum + a.votes, 0);
  const best = Math.max(0, ...poll.answers.map((a) => a.votes));

  const pick = (answer: string, checked: boolean) => {
    const next = multiple ? (checked ? [...chosen, answer] : chosen.filter((x) => x !== answer)) : [answer];
    if (next.length > poll.maxSelections) return;
    setChoice(next);
    window.clearTimeout(timer.current);
    timer.current = window.setTimeout(() => votePoll(roomId, threadRoot, m, next), VOTE_DELAY);
  };

  return (
    <fieldset className={`poll${poll.ended ? " ended" : ""}`}>
      <legend className="poll-question">
        <IconPoll size={16} />
        <bdi>{poll.question}</bdi>
      </legend>
      {poll.answers.map((a) => {
        const on = chosen.includes(a.id);
        const full = multiple && !on && chosen.length >= poll.maxSelections;
        const share = total ? Math.round((a.votes * 100) / total) : 0;
        return (
          <label key={a.id} className={`poll-answer${on ? " on" : ""}${poll.ended && a.votes === best && best > 0 ? " best" : ""}`}>
            <input
              type={multiple ? "checkbox" : "radio"}
              name={id}
              checked={on}
              disabled={poll.ended || full}
              onChange={(e) => pick(a.id, e.target.checked)}
            />
            <span className="poll-answer-text">
              <bdi>{a.text}</bdi>
            </span>
            {results && <span className="poll-count">{plural(a.votes, "vote", "votes")}</span>}
            {results && (
              <span className="poll-bar" aria-hidden="true">
                <span style={{ width: `${share}%` }} />
              </span>
            )}
          </label>
        );
      })}
      <p className="poll-foot">
        {pollFoot(poll, chosen.length > 0)}
        {m.own && !poll.ended && (
          <button
            type="button"
            className="btn-link poll-end"
            // Sous l’appui de confirmation, WebKit retirerait le focus au bouton, qui se
            // désarmerait juste avant son second clic (#984).
            onMouseDown={(e) => e.preventDefault()}
            onClick={(e) => {
              if (closing) return endPoll(roomId, threadRoot, m);
              // WebKit ne donne pas le focus au bouton cliqué : sans lui, `onBlur` ne viendrait
              // jamais, et la clôture resterait armée (#984).
              e.currentTarget.focus();
              setClosing(true);
              // Le bouton change de nom sous le focus : le lecteur d’écran l’entend (#666).
              announce("Cliquez de nouveau pour confirmer la clôture du sondage.");
            }}
            onBlur={() => setClosing(false)}
          >
            {closing ? "Confirmer la clôture" : "Clore le sondage"}
          </button>
        )}
      </p>
    </fieldset>
  );
}
