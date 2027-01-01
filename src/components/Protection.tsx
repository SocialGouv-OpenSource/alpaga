// Une erreur pendant l’affichage ne vide plus la fenêtre (#1694) : React retire tout ce qui entoure
// un composant qui échoue, jusqu’à la première protection. Il y en a une autour de chaque grande
// zone (canaux, conversation, panneau, fenêtres) et une autour de l’app. Bureau et téléphone.
// L’erreur n’est montrée nulle part : son texte peut contenir celui d’un message.

import { Component, createRef, type ReactNode } from "react";
import { focusComposer, focusIsLost } from "../lib/focus";

interface ProtectionProps {
  /** Ce qui ne s’affiche pas, en début de phrase : « Cette conversation ». */
  subject: string;
  /** La suite de la phrase. */
  help?: string;
  /** Rang du titre : 1 quand la zone porte celui de l’écran. */
  level?: 1 | 2;
  /** Ce que la zone montre. S’il change (autre canal, autre panneau), elle se réaffiche d’elle-même. */
  watch?: unknown;
  /** Sortie de la zone en panne : fermer le panneau, revenir à la liste. */
  close?: { label: string; run: () => void };
  /** Le repère de la zone (`main`, `nav`…), disparu avec elle. */
  frame?: (content: ReactNode) => ReactNode;
  /** Où va le focus quand « Réessayer » a remis la zone et que rien n’y a pris le focus. */
  focus?: () => void;
  children: ReactNode;
}

interface ProtectionState {
  failed: boolean;
  /** Nombre de « Réessayer » : la phrase change et se redit quand la zone échoue encore. */
  retries: number;
}

const REST = "Une erreur est survenue. Le reste d’Alpaga continue de fonctionner.";

export class Protection extends Component<ProtectionProps, ProtectionState, boolean> {
  state: ProtectionState = { failed: false, retries: 0 };
  private retry = createRef<HTMLButtonElement>();

  static getDerivedStateFromError(): Partial<ProtectionState> {
    return { failed: true };
  }

  /** Avant que la page change : le focus était-il quelque part ? */
  getSnapshotBeforeUpdate() {
    return !focusIsLost();
  }

  componentDidUpdate(previous: ProtectionProps, before: ProtectionState, hadFocus: boolean) {
    if (this.state.failed && previous.watch !== this.props.watch) {
      this.setState({ failed: false, retries: 0 });
      return;
    }
    if (!hadFocus || !focusIsLost()) return;
    // Le focus a disparu avec la zone, ou avec « Réessayer », que React refait à chaque échec : sans
    // cela, Tab repartirait du début (RGAA 12.8).
    if (this.state.failed) this.retry.current?.focus();
    else if (before.failed) this.props.focus?.();
  }

  render() {
    if (!this.state.failed) return this.props.children;
    const { subject, help = REST, level = 2, close, frame } = this.props;
    const { retries } = this.state;
    const Title = level === 1 ? "h1" : "h2";
    const content = (
      <div className="zone-failed">
        {/* `key` : une alerte n’est dite que si elle apparaît (#1031). */}
        <div key={retries} role="alert">
          <Title>
            {subject} ne s’affiche {retries > 0 && "toujours "}pas
          </Title>
          <p>{help}</p>
        </div>
        <div className="zone-failed-actions">
          <button
            ref={this.retry}
            type="button"
            className="btn btn-primary"
            onClick={() => this.setState({ failed: false, retries: retries + 1 })}
          >
            Réessayer
          </button>
          {close && (
            <button type="button" className="btn btn-secondary" onClick={close.run}>
              {close.label}
            </button>
          )}
        </div>
      </div>
    );
    return frame ? frame(content) : content;
  }
}

/** Autour de l’app : le dernier recours, quand l’erreur ne vient d’aucune de ses zones. */
export function AppProtection({ watch, children }: { watch?: unknown; children: ReactNode }) {
  return (
    <Protection
      subject="Alpaga"
      help="Une erreur est survenue. Si elle revient, quittez Alpaga, puis rouvrez-le."
      level={1}
      watch={watch}
      focus={focusComposer}
      frame={(content) => <main className="app-failed">{content}</main>}
    >
      {children}
    </Protection>
  );
}
