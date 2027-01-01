// Synthèse (#1023) : l’assistant qui l’active, en six étapes, et la fenêtre qui la règle une fois
// activée. La saisie vit dans le magasin (`digestSetup`). La clé du service ne passe jamais par
// la page : elle se saisit dans la fenêtre de confirmation, que le moteur ouvre à l’enregistrement
// d’une nouvelle adresse et à « Saisir la clé… ». Tout texte venu du moteur ou du service (refus,
// modèles, synthèse d’essai) est montré en texte brut.

import { useEffect, useId, useLayoutEffect, useMemo, useRef, useState, type ReactNode } from "react";
import { clip, DIGEST_STOPPED, exclusionText, NO_CONFIRMED_KEY, NO_KEY_STATUS } from "../lib/digest";
import { BRIEF_MAX, buildBrief, GROUPINGS, IGNORED, LENGTHS, MATTERS, type BriefChoice } from "../lib/digest-brief";
import {
  briefBlocker,
  channelGroups,
  chars,
  chosenLater,
  DEFAULT_DAILY,
  draftChanged,
  draftModel,
  keyBlocker,
  megabytes,
  offeredChannels,
  sameAddress,
  scheduleBlocker,
  scopeBlocker,
  SETUP_STEPS,
  shownRooms,
  stepBlocker,
  suggestionText,
  trialBlocker,
  unadmittedSummary,
  type DigestSetup,
  type DigestTrial,
} from "../lib/digest-setup";
import { plural } from "../lib/format";
import {
  channelTitle,
  checkDigestService,
  closeDigestSetup,
  closeModal,
  DIGEST_KEY_WINDOW,
  digestRoomChoice,
  disableDigest,
  editDigestDraft,
  digestWindowGone,
  installEngine,
  rebuildDigestBrief,
  requestDigestKey,
  retryDigest,
  saveDigest,
  setDigestQuestion,
  showDigestRooms,
  tryDigest,
  useStore,
} from "../lib/store";
import type { Channel, DigestAnswers, DigestSchedule } from "../lib/types";
import { DialogHead, Overlay } from "./Dialogs";
import { DigestCard } from "./Main";
import { ModelField } from "./ModelField";
import { ChannelIcon, channelName } from "./ui";

/** Nom de la fenêtre : celui de l’entrée « Synthèse… » du menu du compte, qui l’ouvre. */
const WINDOW_LABEL = "Synthèse…";

/** Longueur montrée d’un refus : le service du modèle peut répondre une page entière. */
const ERROR_MAX = 500;

/** Un refus du moteur, tel qu’il l’a dit, après ce qu’il empêche. */
const said = (lead: string, text: string) => `${lead}\u00a0: ${clip(text, ERROR_MAX)}`;

/** Un bouton au long libellé : sur plusieurs lignes dans une fenêtre étroite, au lieu de sortir de l’écran. */
const LONG_LABEL = { height: "auto", minHeight: 36, whiteSpace: "normal" } as const;

/** Zone d’erreur toujours en place : son texte est annoncé dès qu’il arrive. */
function Problem({ id, text }: { id?: string; text: string | null }) {
  return (
    <div role="alert" id={id}>
      {text && (
        <p className="row-error" style={{ margin: "6px 0 0", fontSize: 13, overflowWrap: "anywhere" }}>
          {text}
        </p>
      )}
    </div>
  );
}

/**
 * Le focus revient où il était quand une question se referme sans que rien ne soit fait. Ce qui
 * l’avait reste monté pendant la question, caché : c’est le même élément qui le retrouve. Il
 * n’est rendu que s’il est perdu : quand la question tombe d’elle-même pendant une frappe, le
 * champ où l’agent écrit le garde.
 */
function useFocusBack(open: boolean) {
  const from = useRef<HTMLElement | null>(null);
  const was = useRef(false);
  if (open && !was.current) from.current = document.activeElement instanceof HTMLElement ? document.activeElement : null;
  useLayoutEffect(() => {
    const lost = !document.activeElement || document.activeElement === document.body;
    if (was.current && !open && lost && from.current?.isConnected) from.current.focus();
    was.current = open;
  }, [open]);
}

/**
 * La question de fermeture. `loss` dit ce qu’une fermeture ferait perdre : tant qu’il y en a
 * une, ce par quoi l’agent demande à quitter la fenêtre (Échap, clic sur le fond, « Fermer »,
 * « Annuler ») pose la question au lieu de fermer. Un raccourci global ou une action du menu la
 * posent aussi, par le magasin. Tout le reste remplace cette fenêtre comme une autre. Une autre
 * question déjà posée prend Échap avant celle-ci (`useQuestionEscape`).
 */
function useGuardedClose(loss: string | null) {
  const [asking, setAsking] = useState(false);
  const live = useRef({ loss, asking });
  live.current = { loss, asking };
  useFocusBack(asking);
  const request = useRef(() => {
    if (live.current.loss === null) closeModal();
    else setAsking(true);
  }).current;
  useEffect(() => {
    setDigestQuestion(() => {
      if (live.current.loss === null) return false;
      setAsking(true);
      return true;
    });
    // En capture : le raccourci global d’Échap fermerait la fenêtre sans rien demander.
    const onKey = (e: KeyboardEvent) => {
      if (e.key !== "Escape") return;
      e.preventDefault();
      if (live.current.asking) setAsking(false);
      else request();
    };
    document.addEventListener("keydown", onKey, true);
    return () => {
      setDigestQuestion(null);
      document.removeEventListener("keydown", onKey, true);
      // La fenêtre quitte l’écran : fermée par autre chose que l’agent, elle le dit.
      digestWindowGone();
    };
  }, [request]);
  // Plus rien à perdre (l’enregistrement parti) : la question tombe, et ne revient pas d’elle-même
  // quand il y a de nouveau quelque chose à perdre.
  if (asking && loss === null) setAsking(false);
  return { asking, loss, request, stay: () => setAsking(false) };
}

/** Échap agit comme « Annuler » avant les raccourcis de la fenêtre, tant que la question peut être annulée. */
function useQuestionEscape(open: boolean, locked: boolean, setOpen: (open: boolean) => void) {
  useFocusBack(open);
  useEffect(() => {
    if (!open || locked) return;
    const onKey = (e: KeyboardEvent) => {
      if (e.key !== "Escape") return;
      e.preventDefault();
      e.stopPropagation();
      setOpen(false);
    };
    window.addEventListener("keydown", onKey, true);
    return () => window.removeEventListener("keydown", onKey, true);
  }, [open, locked, setOpen]);
}

/** Une question posée dans la fenêtre, avant un geste qui perd ou efface quelque chose. */
function Question({
  text,
  confirm,
  cancel,
  danger,
  busy,
  locked = busy,
  note,
  onConfirm,
  onCancel,
}: {
  text: string;
  confirm: string;
  cancel: string;
  danger?: boolean;
  busy?: boolean;
  /** « Annuler » sans effet : l'effacement est parti de cette fenêtre. Par défaut, `busy`. */
  locked?: boolean;
  note?: string | null;
  onConfirm: () => void;
  onCancel: () => void;
}) {
  const noteId = useId();
  return (
    // Un nom fixe : celui du texte répéterait les mots d’un champ voisin (« consigne »).
    <div role="group" aria-label="Confirmation" style={{ display: "flex", flexDirection: "column", gap: 10 }}>
      <div className="note warn" role="alert">
        <span style={{ minWidth: 0 }}>{text}</span>
      </div>
      {note && (
        <p className="field-hint" id={`${noteId}-wait`} style={{ margin: 0 }}>
          {note}
        </p>
      )}
      <div className="dialog-foot" style={{ padding: "0 0 20px", flexWrap: "wrap" }}>
        <span className="grow" />
        {/* Pendant que le moteur travaille, renoncer ne déferait rien : le bouton reste, sans effet. */}
        <button
          type="button"
          className="btn btn-secondary"
          autoFocus
          aria-disabled={locked || undefined}
          onClick={() => {
            if (!locked) onCancel();
          }}
        >
          {cancel}
        </button>
        <button
          type="button"
          className={`btn ${danger ? "btn-danger" : "btn-secondary"}`}
          aria-disabled={busy || undefined}
          aria-busy={busy || undefined}
          aria-describedby={note ? `${noteId}-wait` : undefined}
          onClick={onConfirm}
        >
          {confirm}
        </button>
      </div>
    </div>
  );
}

interface FieldsProps {
  setup: DigestSetup;
}

/**
 * Un refus du moteur ; celui qui tient à la clé (aucune n’est confirmée pour l’adresse) propose
 * de la saisir, dans la fenêtre de confirmation.
 */
function EngineProblem({ id, lead, text }: { id?: string; lead: string; text: string | null }) {
  return (
    <>
      <Problem id={id} text={text === null ? null : said(lead, text)} />
      {text === NO_CONFIRMED_KEY && <KeyButton label="Saisir la clé…" />}
    </>
  );
}

/** « Saisir la clé… » ou « Changer la clé… » : le moteur ouvre la fenêtre de confirmation. */
function KeyButton({ label, describedBy }: { label: string; describedBy?: string }) {
  const requesting = useStore((s) => !!s.digestSetup?.requesting);
  return (
    <button
      type="button"
      className="btn btn-secondary"
      style={LONG_LABEL}
      aria-describedby={describedBy}
      aria-disabled={requesting || undefined}
      aria-busy={requesting || undefined}
      onClick={() => void requestDigestKey()}
    >
      {label}
    </button>
  );
}

/**
 * Où en est la clé du service. Elle ne se saisit jamais ici : à la première activation et à
 * chaque nouvelle adresse, le moteur ouvre une fenêtre à part, qui montre l’adresse à confirmer
 * et reçoit la clé. Dans les réglages, la clé de l’adresse rangée se change par la même fenêtre.
 */
function KeyStatus({ setup }: FieldsProps) {
  const digest = useStore((s) => s.digest);
  const id = useId();
  const { draft } = setup;
  let text: string;
  let action: string | null = null;
  if (!digest.enabled) {
    text =
      "La clé du service ne se saisit pas ici\u00a0: après «\u00a0Activer\u00a0», une fenêtre à part s’ouvre pour confirmer l’adresse et recevoir la clé. Alpaga la range chiffrée sur cet appareil, pour cette adresse seulement.";
  } else if (!sameAddress(digest, draft.baseUrl)) {
    text =
      "Une autre adresse\u00a0: à l’enregistrement, une fenêtre à part s’ouvrira pour la confirmer et recevoir sa clé. La clé rangée ne part jamais vers une autre adresse.";
  } else if (digest.pendingAddress !== null) {
    text = DIGEST_KEY_WINDOW;
    action = "Rouvrir la fenêtre de confirmation";
  } else if (digest.hasKey) {
    text = "Une clé est confirmée pour cette adresse. Elle ne s’affiche pas.";
    action = "Changer la clé…";
  } else {
    text = NO_KEY_STATUS;
    action = "Saisir la clé…";
  }
  return (
    <div>
      <p className="label" style={{ margin: 0 }}>
        Clé du service
      </p>
      <p className="field-hint" id={`${id}-key`} role="status" style={{ marginTop: 2 }}>
        {text}
      </p>
      {action !== null && <KeyButton label={action} describedBy={`${id}-key`} />}
      <Problem text={setup.requestError === null ? null : said("La fenêtre de confirmation ne s’est pas ouverte", setup.requestError)} />
    </div>
  );
}

/** Ce qui est dit du modèle tant qu’aucun n’est choisi et que la clé reste à confirmer (#1670). */
const MODEL_AT_KEY = "Choisi à la confirmation de la clé";

/**
 * Le modèle conseillé par le moteur : proposé, jamais pris d’office. Choisi, le bouton reste à sa
 * place, inerte : rien ne remonte sous le pointeur.
 */
function Suggestion({ model, chosen }: { model: string; chosen: boolean }) {
  const id = useId();
  return (
    <div style={{ display: "flex", gap: 8, alignItems: "center", flexWrap: "wrap", marginTop: 6 }}>
      <p className="field-hint" id={id} style={{ margin: 0, minWidth: 0, overflowWrap: "anywhere" }}>
        {suggestionText(model)}
      </p>
      <button
        type="button"
        className="btn btn-secondary btn-sm"
        aria-describedby={id}
        aria-disabled={chosen || undefined}
        onClick={() => {
          if (!chosen) editDigestDraft({ model });
        }}
      >
        <SameWidth text={chosen ? "Choisi" : "Le choisir"} widest="Le choisir" />
      </button>
    </div>
  );
}

/**
 * Le modèle, dans les réglages : son nom, à chercher parmi ceux du service une fois « Vérifier »
 * passé, ou à saisir. Vide tant que la clé reste à confirmer, le moteur le choisira.
 */
function ModelChoice({ setup }: FieldsProps) {
  const digest = useStore((s) => s.digest);
  const id = useId();
  const { draft, models } = setup;
  const kept = draftModel(draft, digest.config);
  const later = chosenLater(draft, digest);
  const listed = models?.models.find((model) => model.id === kept);
  const unfit = listed?.tools === false;
  return (
    <div>
      <label className="label" htmlFor={id}>
        Modèle
      </label>
      <ModelField
        id={id}
        value={draft.model ?? kept}
        placeholder={later ? MODEL_AT_KEY : undefined}
        models={models?.models ?? null}
        describedBy={`${id}-hint${unfit ? ` ${id}-unfit` : ""}`}
        onChange={(model) => editDigestDraft({ model })}
      />
      <p className="field-hint" id={`${id}-hint`} style={{ overflowWrap: "anywhere" }}>
        {kept === "" && !later && "Aucun modèle n’est choisi. "}
        {!models
          ? later
            ? `${MODEL_AT_KEY}\u00a0: le modèle DeepSeek le plus récent du service. Vous pouvez aussi en saisir un.`
            : "«\u00a0Vérifier\u00a0» demande au service les modèles qu’il propose."
          : `${plural(models.models.length, "modèle proposé", "modèles proposés")} par le service. ${
              listed || kept === ""
                ? "Tapez pour chercher, ou saisissez un autre nom."
                : `«\u00a0${kept}\u00a0» n’en fait pas partie\u00a0: il sera demandé tel quel.`
            }`}
      </p>
      <div role="status">
        {unfit && (
          <p className="row-error" id={`${id}-unfit`} style={{ margin: "6px 0 0", fontSize: 13 }}>
            {"D’après le service, ce modèle ne convient pas à la Synthèse\u00a0: elle risque d’échouer."}
          </p>
        )}
      </div>
      {models?.suggested && <Suggestion model={models.suggested} chosen={kept === models.suggested} />}
    </div>
  );
}

/** Le service : son adresse, où en est sa clé, « Vérifier » une fois la clé confirmée, et le modèle. */
function ServiceFields({ setup }: FieldsProps) {
  const digest = useStore((s) => s.digest);
  const id = useId();
  const { draft } = setup;
  // L’assistant n’a pas encore de clé : le modèle se choisit quand elle est confirmée, et se change dans les réglages.
  const checkable = digest.enabled;
  const unchecked = keyBlocker(digest, draft.baseUrl);
  return (
    <>
      <div>
        <label className="label" htmlFor={`${id}-url`}>
          Adresse du service
        </label>
        <input
          id={`${id}-url`}
          className="field"
          type="text"
          inputMode="url"
          autoComplete="off"
          autoCapitalize="off"
          spellCheck={false}
          placeholder="https://modeles.exemple.fr"
          value={draft.baseUrl}
          aria-describedby={`${id}-url-hint${checkable ? ` ${id}-check` : ""}`}
          onChange={(e) => editDigestDraft({ baseUrl: e.target.value })}
        />
        <p className="field-hint" id={`${id}-url-hint`}>
          L’adresse en https du service qui donne accès au modèle. Les messages des canaux choisis y sont envoyés.
        </p>
      </div>
      <KeyStatus setup={setup} />
      {checkable && (
        <div>
          <button
            type="button"
            className="btn btn-secondary"
            disabled={unchecked !== null}
            aria-describedby={unchecked === null ? undefined : `${id}-check-why`}
            aria-disabled={setup.checking || undefined}
            aria-busy={setup.checking || undefined}
            onClick={() => void checkDigestService()}
          >
            {setup.checking ? "Vérification…" : "Vérifier"}
          </button>
          {unchecked !== null && (
            <p className="field-hint" id={`${id}-check-why`}>
              {"«\u00a0Vérifier\u00a0» attend la clé confirmée de cette adresse."}
            </p>
          )}
          <EngineProblem id={`${id}-check`} lead="La vérification du service a échoué" text={setup.modelsError} />
          {setup.modelsError !== null && <p className="field-hint">Vous pouvez saisir le nom du modèle à la main.</p>}
        </div>
      )}
      {checkable ? (
        <ModelChoice setup={setup} />
      ) : (
        <div>
          <p className="label" style={{ margin: 0 }}>
            Modèle
          </p>
          <p className="field-hint" style={{ marginTop: 2 }}>
            {`${MODEL_AT_KEY}\u00a0: le modèle DeepSeek le plus récent du service. Il se change ensuite dans les réglages.`}
          </p>
        </div>
      )}
    </>
  );
}

/**
 * Le moteur de synthèse (iterion) se télécharge seul, l’accord donné : dans l’assistant, dès
 * l’étape 2 (`agreed`) ; dans les réglages, dès leur ouverture, la Synthèse activée l’ayant déjà
 * reçu. Avant l’accord, rien ne part vers GitHub. Fenêtre ouverte, un échec ne relance rien de
 * lui-même : seul « Réessayer » relance ; rouverte, elle relit l’état du moteur, et le
 * téléchargement repart. Un téléchargement en cours n’est jamais doublé : `installEngine` le laisse
 * aller, quelle que soit la fenêtre qui le redemande.
 */
function useEngineAutoInstall(agreed: boolean) {
  const missing = useStore((s) => !!s.digestEngine.state?.supported && !s.digestEngine.state.installed);
  const failed = useStore((s) => s.digestEngine.error !== null);
  useEffect(() => {
    if (agreed && missing && !failed) void installEngine();
  }, [agreed, missing, failed]);
}

/** Le moteur de synthèse (iterion) : son état, l’avancée de son téléchargement, et « Réessayer » après un échec. */
function EngineBlock() {
  const engine = useStore((s) => s.digestEngine);
  const id = useId();
  const status = useRef<HTMLParagraphElement>(null);
  const retry = useRef<HTMLButtonElement>(null);
  const { state, download } = engine;
  const installed = !!state?.installed;
  const downloading = !!download;
  const failed = !!state?.supported && !installed && !downloading && engine.error !== null;
  // À l’échec, la ligne d’état laisse sa place à « Réessayer » ; au départ du téléchargement,
  // « Réessayer » la lui rend. Le focus de ce qui disparaît passe à ce qui le remplace. De
  // l’avancée à la fin, la ligne d’état reste le même élément : le focus y reste.
  const wasFailed = useRef(failed);
  useLayoutEffect(() => {
    if (failed === wasFailed.current) return;
    wasFailed.current = failed;
    const lost = !document.activeElement || document.activeElement === document.body;
    if (lost) (failed ? retry.current : status.current)?.focus();
  }, [failed]);
  // Le bloc garde sa hauteur du début du téléchargement à sa fin, et après : ce qui est sous
  // lui, « Suivant » compris, ne bouge pas sous le pointeur à chaque annonce d’avancée.
  const box = useRef<HTMLDivElement>(null);
  const [held, setHeld] = useState<number | null>(null);
  useLayoutEffect(() => {
    // La hauteur exacte, pas `offsetHeight` arrondi : un bloc de 163,5 px réservé à 163 remonterait d’un pixel.
    if (downloading && box.current) setHeld(box.current.getBoundingClientRect().height);
  }, [downloading]);
  const statusText = installed
    ? `Le moteur de synthèse (iterion) est téléchargé${state?.version ? ` (version ${state.version})` : ""}.`
    : downloading
      ? "Téléchargement du moteur de synthèse (iterion)…"
      : "Le moteur de synthèse (iterion) n’est pas encore téléchargé.";
  return (
    <div ref={box} style={held === null ? undefined : { minHeight: held }}>
      <h3 style={{ margin: "0 0 6px", fontSize: 14 }}>Moteur de synthèse (iterion)</h3>
      {!state && engine.error === null && <p style={{ margin: 0 }}>Recherche du moteur de synthèse (iterion)…</p>}
      {state && !state.supported && (
        <div className="note warn">
          <span>
            {"Ce système n’a pas de moteur de synthèse (iterion)\u00a0: la Synthèse ne peut pas y être activée."}
          </span>
        </div>
      )}
      {state?.supported && !installed && !failed && (
        <p style={{ margin: "0 0 8px" }}>
          {`La synthèse est écrite par un programme à part, le moteur de synthèse (iterion), qu’Alpaga télécharge une fois depuis GitHub (${megabytes(state.size)}). Le téléchargement continue pendant les étapes suivantes.`}
        </p>
      )}
      {state?.supported && !failed && (
        <p ref={status} tabIndex={-1} style={{ margin: 0, outline: "none" }}>
          {statusText}
        </p>
      )}
      {/* À l’échec, le message prend la place de la présentation et de la ligne d’état, et « Réessayer »
          celle de la barre, à la même hauteur : le bloc ne grandit pas, et « Suivant », dessous, ne bouge pas. */}
      <Problem
        id={`${id}-error`}
        text={
          engine.error === null
            ? null
            : said(
                state ? "Le téléchargement du moteur de synthèse (iterion) a échoué" : "Moteur de synthèse (iterion) introuvable",
                engine.error,
              )
        }
      />
      {state?.supported &&
        !installed &&
        (failed ? (
          <button
            ref={retry}
            type="button"
            className="btn btn-secondary"
            style={ENGINE_ROW}
            aria-describedby={`${id}-error`}
            onClick={() => void installEngine()}
          >
            Réessayer
          </button>
        ) : (
          // La barre et son pourcentage ont leur place dès avant le téléchargement, cachés : rien ne s’ajoute quand il part.
          <div style={{ ...ENGINE_ROW, display: "flex", alignItems: "center", gap: 8, visibility: downloading ? undefined : "hidden" }}>
            <progress
              className="index-progress"
              style={{ flex: 1, margin: 0 }}
              max={100}
              value={download?.percent ?? undefined}
              aria-label="Téléchargement du moteur de synthèse (iterion)"
            />
            <span aria-hidden="true" className="field-hint">
              {download && download.percent !== null ? `${download.percent}\u00a0%` : "\u00a0"}
            </span>
          </div>
        ))}
    </div>
  );
}

/** La ligne de la barre et « Réessayer », qui la remplace : même place, même hauteur. */
const ENGINE_ROW = { marginTop: 8, minHeight: 36 } as const;

/** Le nom d’un canal pour la liste, d’après la barre latérale ; inconnu d’elle, son identifiant. */
const roomLabel = (channels: Channel[], roomId: string): string => {
  const c = channels.find((x) => x.id === roomId);
  return c ? channelTitle(c) : roomId;
};

/**
 * « Tous », réglages rangés : les canaux rejoints depuis, que la synthèse ne lit qu’une fois
 * ajoutés. Le moteur range le choix tout de suite, sans attendre « Enregistrer ».
 */
function PendingRooms({ rooms }: { rooms: string[] }) {
  const channels = useStore((s) => s.channels);
  /** Le dernier geste, ou son refus : dit près des rangées, là où l’agent regarde. */
  const [told, setTold] = useState<{ text: string; refused: boolean } | null>(null);
  /** Les canaux rangés depuis l’ouverture de la fenêtre, par ce qui a été choisi. */
  const [done, setDone] = useState<ReadonlyMap<string, boolean>>(new Map());
  /** Le canal dont le choix est en vol : un seul à la fois, le moteur les range l’un après l’autre. */
  const [busy, setBusy] = useState<string | null>(null);
  // La garde, lue sans attendre un rendu : deux appuis dans le même instant n’envoient qu’un choix.
  const flight = useRef(false);
  /** L’ordre montré : une rangée rangée reste à sa place, rien ne glisse sous le pointeur. */
  const order = useRef<string[]>([]);
  const shown = (id: string) => rooms.includes(id) || done.has(id) || id === busy;
  const kept = order.current.filter(shown);
  order.current = [...kept, ...rooms.filter((id) => !kept.includes(id))];
  const choose = async (roomId: string, name: string, include: boolean) => {
    if (flight.current) return;
    flight.current = true;
    setBusy(roomId);
    setTold(null);
    try {
      const outcome = await digestRoomChoice(roomId, include);
      if (outcome.kind === "accepted") {
        setDone((before) => new Map(before).set(roomId, include));
        setTold({ text: include ? `${name} ajouté aux canaux lus.` : `${name} écarté.`, refused: false });
      } else if (outcome.kind === "refused") {
        // Vidée au clic, la ligne change : un même refus, de nouveau, est de nouveau annoncé.
        setTold({ text: said(include ? `${name} non ajouté` : `${name} non écarté`, outcome.text), refused: true });
      }
    } finally {
      flight.current = false;
      setBusy(null);
    }
  };
  return (
    <>
      {order.current.length > 0 && (
        <fieldset className="choice-group" style={{ gap: 4 }}>
          <legend className="label">Canaux rejoints depuis, à confirmer</legend>
          <p className="field-hint" style={{ margin: 0 }}>
            La synthèse ne les lit pas tant que vous ne les ajoutez pas. Ajouter ou écarter un canal est enregistré tout de suite.
          </p>
          {order.current.map((roomId) => (
            <PendingRow
              key={roomId}
              name={roomLabel(channels, roomId)}
              // Rejoint de nouveau après avoir été rangé : il attend un nouveau choix.
              done={rooms.includes(roomId) ? undefined : done.get(roomId)}
              busy={busy !== null}
              choose={(include) => void choose(roomId, roomLabel(channels, roomId), include)}
            />
          ))}
        </fieldset>
      )}
      {/* Sous les rangées, jamais au-dessus : un texte qui paraît ne les pousse pas sous le pointeur,
          et « Réessayer » au même endroit retombe sur la même rangée. En place même vides. */}
      <p className="field-hint" role="status" style={{ margin: 0 }}>
        {told && !told.refused ? told.text : null}
      </p>
      <Problem text={told?.refused ? told.text : null} />
    </>
  );
}

/**
 * Un libellé qui garde la largeur du plus long : « Ajouté » plus étroit que « Ajouter » élargirait
 * le nom de la rangée, qui pourrait perdre une ligne et faire remonter les rangées d’en dessous.
 */
function SameWidth({ text, widest }: { text: string; widest: string }) {
  // La cale (`::after`, voir `.same-width`) n’est pas du texte : le bouton ne dit que `text`.
  return (
    <span className="same-width" data-widest={widest}>
      <span>{text}</span>
    </span>
  );
}

/**
 * Une rangée à confirmer. Rangée, elle reste à sa place, ses deux boutons aussi, inertes
 * (`aria-disabled`) : le choisi dit « Ajouté » ou « Écarté ». Rien ne remonte ni ne disparaît sous
 * le pointeur ou le focus : un double-clic, ou la frappe suivante, ne range pas la rangée d’après.
 */
function PendingRow({
  name,
  done,
  busy,
  choose,
}: {
  name: string;
  done: boolean | undefined;
  busy: boolean;
  choose: (include: boolean) => void;
}) {
  const inert = busy || done !== undefined;
  // Rangée : plus aucun geste. En vol, `choose` laisse le second appui. Le second appui d’un
  // double-clic ne range jamais rien : quoi que ce soit qui ait bougé entre les deux (une réponse
  // au-dessus des rangées), il tomberait sur une autre rangée. Le clavier (`detail` 0) n’en est pas.
  const act = (include: boolean) =>
    done === undefined
      ? (e: React.MouseEvent) => {
          if (e.detail <= 1) choose(include);
        }
      : undefined;
  return (
    <div style={{ display: "flex", gap: 8, alignItems: "center", flexWrap: "wrap" }}>
      <bdi style={{ flex: 1, minWidth: 0, overflowWrap: "anywhere" }}>{name}</bdi>
      <button
        type="button"
        className="btn btn-secondary btn-sm"
        aria-label={done ? `${name} ajouté aux canaux lus` : `Ajouter ${name}`}
        aria-disabled={inert || undefined}
        onClick={act(true)}
      >
        <SameWidth text={done ? "Ajouté" : "Ajouter"} widest="Ajouter" />
      </button>
      <button
        type="button"
        className="btn btn-secondary btn-sm"
        aria-label={done === false ? `${name} écarté` : `Écarter ${name}`}
        aria-disabled={inert || undefined}
        onClick={act(false)}
      >
        <SameWidth text={done === false ? "Écarté" : "Écarter"} widest="Écarter" />
      </button>
    </div>
  );
}

/** Les canaux des réglages que la synthèse ne lit pas, à cet instant, et pourquoi (d’après le moteur). */
function ExcludedRooms() {
  const excluded = useStore((s) => s.digest.excludedRooms);
  const channels = useStore((s) => s.channels);
  if (excluded.length === 0) return null;
  return (
    <div>
      <p className="label" style={{ margin: 0 }}>
        Canaux des réglages que la synthèse ne lit pas
      </p>
      <ul style={{ margin: "4px 0 0", paddingLeft: 20 }}>
        {excluded.map((room) => (
          <li key={room.roomId} style={{ overflowWrap: "anywhere" }}>
            <bdi>{roomLabel(channels, room.roomId)}</bdi>
            {`\u00a0: ${exclusionText(room.reason)}`}
          </li>
        ))}
      </ul>
    </div>
  );
}

/**
 * Les canaux que la synthèse a le droit de lire : ceux cochés, ou tous. La liste ne propose que
 * ceux que le moteur dit lisibles (`joinedRooms`) : jamais un message direct, un salon ouvert aux
 * externes, ni un salon à la règle d’accès inconnue.
 */
function ChannelsFields({ setup }: FieldsProps) {
  const teams = useStore((s) => s.teams);
  const channels = useStore((s) => s.channels);
  const digest = useStore((s) => s.digest);
  const offered = useMemo(() => offeredChannels(channels, digest), [channels, digest]);
  const groups = useMemo(() => channelGroups(teams, offered), [teams, offered]);
  const unadmitted = unadmittedSummary(digest);
  const name = useId();
  const { draft } = setup;
  const picked = new Set(draft.rooms);
  const listed = groups.flatMap((group) => group.channels);
  const count = listed.filter((c) => picked.has(c.id)).length;
  // « Tous » rangé : le moteur en tient les listes ; au passage, il rangera les canaux montrés ici.
  const kept = digest.enabled && digest.config?.scope.kind === "all" ? digest.config.scope : null;
  const shown = useMemo(() => shownRooms(channels, digest), [channels, digest]);
  // Les canaux rangés que le moteur ne lit pas (exclus, listés plus bas avec leur raison) ne comptent pas.
  const excluded = new Set(digest.excludedRooms.map((room) => room.roomId));
  const read = kept ? kept.rooms.filter((id) => !excluded.has(id)).length : 0;
  // Ce que l’écran compte est ce qui part : la liste suit l’écran tant qu’il la montre, avant d’être peinte.
  useLayoutEffect(() => {
    if (draft.scope === "all" && !kept) showDigestRooms(shown);
  }, [draft.scope, kept, shown]);
  const toggle = (roomId: string, on: boolean) =>
    editDigestDraft({ rooms: on ? [...draft.rooms, roomId] : draft.rooms.filter((id) => id !== roomId) });
  return (
    <fieldset className="choice-group">
      <legend className="label">Canaux lus pour la synthèse</legend>
      <label className={`choice${draft.scope === "selected" ? " on" : ""}`}>
        <input
          type="radio"
          name={name}
          checked={draft.scope === "selected"}
          onChange={() => editDigestDraft({ scope: "selected" })}
        />
        <span>
          <span className="choice-title">Les canaux que je coche</span>
          <span className="choice-desc">Un canal rejoint plus tard n’est lu que si vous le cochez ici.</span>
        </span>
      </label>
      {draft.scope === "selected" && (
        <div style={{ display: "flex", flexDirection: "column", gap: 8 }}>
          <div style={{ display: "flex", gap: 8, alignItems: "center", flexWrap: "wrap" }}>
            <button
              type="button"
              className="btn btn-secondary btn-sm"
              onClick={() => editDigestDraft({ rooms: listed.map((c) => c.id) })}
            >
              Tout cocher
            </button>
            <button type="button" className="btn btn-secondary btn-sm" onClick={() => editDigestDraft({ rooms: [] })}>
              Tout décocher
            </button>
            <span className="field-hint" style={{ margin: 0 }} role="status">
              {count === 0 ? "Aucun canal coché" : plural(count, "canal coché", "canaux cochés")}
            </span>
          </div>
          <div
            style={{
              maxHeight: 260,
              overflowY: "auto",
              border: "1px solid var(--line)",
              borderRadius: 10,
              padding: "10px 4px",
              display: "flex",
              flexDirection: "column",
              gap: 12,
            }}
          >
            {groups.length === 0 && (
              <p className="field-hint" style={{ margin: "0 8px" }}>
                Aucun canal ne peut être lu pour l’instant.
              </p>
            )}
            {groups.map((group) => (
              <fieldset key={group.id} className="choice-group" style={{ gap: 2 }}>
                <legend className="menu-label">{group.label}</legend>
                {group.channels.map((c) => (
                  <label key={c.id} className="choice plain">
                    <input type="checkbox" checked={picked.has(c.id)} onChange={(e) => toggle(c.id, e.target.checked)} />
                    <span style={{ display: "inline-flex", gap: 6, alignItems: "center", minWidth: 0 }}>
                      <span aria-hidden="true" style={{ display: "inline-flex", flex: "none" }}>
                        <ChannelIcon channel={c} />
                      </span>
                      <span style={{ minWidth: 0, overflowWrap: "anywhere" }}>{channelName(c)}</span>
                    </span>
                  </label>
                ))}
              </fieldset>
            ))}
          </div>
        </div>
      )}
      <label className={`choice${draft.scope === "all" ? " on" : ""}`}>
        <input type="radio" name={name} checked={draft.scope === "all"} onChange={() => editDigestDraft({ scope: "all" })} />
        <span>
          <span className="choice-title">Tous les canaux que la synthèse peut lire</span>
          <span className="choice-desc">
            {/* Le compte sur sa propre ligne : qu’il change à « Ajouter » ne change pas le nombre de
                lignes du choix, et rien ne pousse les rangées à confirmer, dessous, sous le pointeur. */}
            <span style={{ display: "block" }}>
              {kept ? `${plural(read, "canal lu", "canaux lus")}.` : `${plural(offered.length, "canal aujourd’hui", "canaux aujourd’hui")}.`}
            </span>
            Un canal rejoint plus tard n’est lu qu’une fois ajouté ici.
          </span>
        </span>
      </label>
      {draft.scope === "all" && kept && <PendingRooms rooms={digest.pendingRooms} />}
      {digest.enabled && <ExcludedRooms />}
      {unadmitted !== null && (
        <p className="field-hint" style={{ margin: 0 }}>
          {unadmitted}
        </p>
      )}
      <p className="field-hint" style={{ margin: 0 }}>
        Un canal que vous quittez sort des réglages. Si vous le rejoignez de nouveau, il attend d’être coché, ou ajouté.
      </p>
    </fieldset>
  );
}

/** Une liste de cases dont les réponses gardent les identifiants cochés. */
function Checks({
  legend,
  choices,
  picked,
  onChange,
  children,
}: {
  legend: string;
  choices: BriefChoice[];
  picked: string[];
  onChange: (picked: string[]) => void;
  children?: ReactNode;
}) {
  return (
    <fieldset className="choice-group" style={{ gap: 2 }}>
      <legend className="label">{legend}</legend>
      {choices.map((choice) => (
        <label key={choice.id} className="choice plain">
          <input
            type="checkbox"
            checked={picked.includes(choice.id)}
            onChange={(e) =>
              onChange(e.target.checked ? [...picked, choice.id] : picked.filter((id) => id !== choice.id))
            }
          />
          <span>{choice.label}</span>
        </label>
      ))}
      {children}
    </fieldset>
  );
}

/** Un choix parmi quelques-uns, dont la réponse garde l’identifiant. */
function Radios({
  legend,
  choices,
  value,
  onChange,
}: {
  legend: string;
  choices: BriefChoice[];
  value: string;
  onChange: (id: string) => void;
}) {
  const name = useId();
  return (
    <fieldset className="choice-group" style={{ gap: 2 }}>
      <legend className="label">{legend}</legend>
      {choices.map((choice) => (
        <label key={choice.id} className="choice plain">
          <input type="radio" name={name} checked={value === choice.id} onChange={() => onChange(choice.id)} />
          <span>{choice.label}</span>
        </label>
      ))}
    </fieldset>
  );
}

/** Les questions de l’assistant : d’elles vient la consigne. */
function QuestionsFields({ setup }: FieldsProps) {
  const id = useId();
  const { answers } = setup.draft;
  const answer = (patch: Partial<DigestAnswers>) => editDigestDraft({ answers: { ...answers, ...patch } });
  return (
    <>
      <div>
        <label className="label" htmlFor={`${id}-role`}>
          Mon rôle et mes sujets
        </label>
        <textarea
          id={`${id}-role`}
          className="field field-area"
          rows={3}
          maxLength={1000}
          value={answers.role}
          aria-describedby={`${id}-role-hint`}
          onChange={(e) => answer({ role: e.target.value })}
        />
        <p className="field-hint" id={`${id}-role-hint`}>
          Par exemple, votre fonction, votre équipe et les projets que vous suivez.
        </p>
      </div>
      <Checks legend="Ce qui compte" choices={MATTERS} picked={answers.matters} onChange={(matters) => answer({ matters })}>
        <label className="sr-only" htmlFor={`${id}-matters`}>
          Autre chose qui compte
        </label>
        <input
          id={`${id}-matters`}
          className="field"
          type="text"
          maxLength={500}
          placeholder="Autre chose qui compte"
          title="Autre chose qui compte"
          autoComplete="off"
          value={answers.mattersMore}
          onChange={(e) => answer({ mattersMore: e.target.value })}
        />
      </Checks>
      <Checks
        legend="Ce qui ne compte pas"
        choices={IGNORED}
        picked={answers.ignore}
        onChange={(ignore) => answer({ ignore })}
      >
        <label className="sr-only" htmlFor={`${id}-ignore`}>
          Autre chose qui ne compte pas
        </label>
        <input
          id={`${id}-ignore`}
          className="field"
          type="text"
          maxLength={500}
          placeholder="Autre chose qui ne compte pas"
          title="Autre chose qui ne compte pas"
          autoComplete="off"
          value={answers.ignoreMore}
          onChange={(e) => answer({ ignoreMore: e.target.value })}
        />
      </Checks>
      <Radios legend="Longueur" choices={LENGTHS} value={answers.length} onChange={(length) => answer({ length })} />
      <Radios
        legend="Regroupement"
        choices={GROUPINGS}
        value={answers.grouping}
        onChange={(grouping) => answer({ grouping })}
      />
    </>
  );
}

/** La synthèse d’essai, ou ce qui l’a empêchée. Elle se lit comme dans la vue « Synthèse », sans s’ouvrir. */
function Trial({ trial }: { trial: DigestTrial }) {
  const stopped = trial.kind === "error" && trial.text === DIGEST_STOPPED;
  return (
    <>
      <div role="status">
        {trial.kind === "running" && "Essai en cours…"}
        {trial.kind === "empty" && "Rien à signaler sur les dernières 24 heures."}
        {trial.kind === "entry" && "Synthèse d’essai, non enregistrée\u00a0:"}
        {stopped && "L’essai a été arrêté\u00a0: ses réglages, sa clé ou ses canaux ont changé. «\u00a0Essayer\u00a0» le relance."}
      </div>
      {/* Arrêté par un changement, l’essai n’a pas échoué : la vue le dit de même (`digestStatus`). */}
      <EngineProblem lead="L’essai a échoué" text={trial.kind === "error" && !stopped ? trial.text : null} />
      {trial.kind === "entry" && (
        <div style={{ border: "1px solid var(--line)", borderRadius: 10, overflow: "hidden" }}>
          <DigestCard entry={trial.entry} fresh={false} day={new Date().toDateString()} still />
        </div>
      )}
    </>
  );
}

/**
 * La consigne, son compteur, et « Essayer ». `rebuild` : dans l’assistant, elle se reconstruit
 * des réponses ; modifiée à la main, elle n’est remplacée qu’après une question.
 */
function BriefFields({ setup, rebuild }: FieldsProps & { rebuild: boolean }) {
  const installed = useStore((s) => !!s.digestEngine.state?.installed);
  const digest = useStore((s) => s.digest);
  const [replacing, setReplacing] = useState(false);
  const id = useId();
  const { draft, trial } = setup;
  const length = chars(draft.brief);
  const over = length > BRIEF_MAX;
  const running = trial.kind === "running";
  // Le moteur n’emploie que la clé confirmée pour l’adresse des réglages, et un modèle choisi : sans eux, pas d’essai.
  const why = !installed
    ? "«\u00a0Essayer\u00a0» attend le moteur de synthèse (iterion), qui n’est pas encore téléchargé."
    : trialBlocker(draft, digest);
  useQuestionEscape(replacing, false, setReplacing);
  return (
    <>
      <div>
        <label className="label" htmlFor={`${id}-brief`}>
          Consigne
        </label>
        <textarea
          id={`${id}-brief`}
          className="field field-area"
          rows={10}
          value={draft.brief}
          aria-invalid={over || undefined}
          aria-describedby={`${id}-brief-hint ${id}-brief-count${over ? ` ${id}-brief-over` : ""}`}
          onChange={(e) => editDigestDraft({ brief: e.target.value, briefEdited: true })}
        />
        <p className="field-hint" id={`${id}-brief-hint`}>
          Ce que le modèle doit retenir et laisser de côté. Elle part vers le service avec les messages.
        </p>
        <p className="field-hint" id={`${id}-brief-count`}>
          {length} sur {BRIEF_MAX} caractères
        </p>
        {/* À part du compteur : annoncée une fois, au passage de la borne, pas à chaque touche. */}
        {over && (
          <p className="row-error" role="alert" id={`${id}-brief-over`}>
            La consigne est trop longue.
          </p>
        )}
        {rebuild && draft.briefEdited && buildBrief(draft.answers) !== draft.brief && (
          <p className="field-hint">
            {"Modifiée à la main, la consigne ne suit plus vos réponses\u00a0; «\u00a0Reconstruire depuis mes réponses\u00a0» la refait."}
          </p>
        )}
      </div>
      {replacing && (
        <Question
          text="La consigne modifiée à la main sera remplacée par celle de vos réponses."
          cancel="Garder la mienne"
          confirm="Remplacer"
          onCancel={() => setReplacing(false)}
          onConfirm={() => {
            setReplacing(false);
            rebuildDigestBrief();
          }}
        />
      )}
      <div style={{ display: replacing ? "none" : "flex", gap: 8, flexWrap: "wrap" }}>
        {rebuild && (
          <button
            type="button"
            className="btn btn-secondary"
            style={LONG_LABEL}
            onClick={() => (draft.briefEdited ? setReplacing(true) : rebuildDigestBrief())}
          >
            Reconstruire depuis mes réponses
          </button>
        )}
        <button
          type="button"
          className="btn btn-secondary"
          disabled={why !== null}
          aria-describedby={why === null ? undefined : `${id}-try-why`}
          aria-disabled={running || undefined}
          aria-busy={running || undefined}
          onClick={() => void tryDigest()}
        >
          Essayer
        </button>
      </div>
      {why !== null && (
        <p className="field-hint" id={`${id}-try-why`} style={{ margin: 0 }}>
          {why}
        </p>
      )}
      <Trial trial={trial} />
    </>
  );
}

const sameSchedule = (a: DigestSchedule, b: DigestSchedule) =>
  a.kind === b.kind && (a.kind !== "every" || (b.kind === "every" && a.hours === b.hours));

/** Le rythme : à la demande, toutes les 2 ou 4 heures, ou une fois par jour à une heure choisie. */
function ScheduleFields({ setup }: FieldsProps) {
  const name = useId();
  const { schedule } = setup.draft;
  const at = schedule.kind === "daily" ? schedule.at : DEFAULT_DAILY;
  const choices: { schedule: DigestSchedule; title: string; desc?: string }[] = [
    {
      schedule: { kind: "manual" },
      title: "À la demande",
      desc: "Seulement quand vous cliquez sur «\u00a0Actualiser\u00a0», dans la vue «\u00a0Synthèse\u00a0».",
    },
    { schedule: { kind: "every", hours: 2 }, title: "Toutes les 2 heures" },
    { schedule: { kind: "every", hours: 4 }, title: "Toutes les 4 heures" },
    { schedule: { kind: "daily", at }, title: "Une fois par jour" },
  ];
  return (
    <fieldset className="choice-group">
      <legend className="label">Quand écrire une synthèse</legend>
      {choices.map((choice) => {
        const on = sameSchedule(choice.schedule, schedule);
        return (
          <label key={choice.title} className={`choice${on ? " on" : ""}`}>
            <input type="radio" name={name} checked={on} onChange={() => editDigestDraft({ schedule: choice.schedule })} />
            <span>
              <span className="choice-title">{choice.title}</span>
              {choice.desc && <span className="choice-desc">{choice.desc}</span>}
            </span>
          </label>
        );
      })}
      {schedule.kind === "daily" && (
        <div>
          <label className="label" htmlFor={`${name}-at`}>
            Heure de la synthèse
          </label>
          <input
            id={`${name}-at`}
            className="field"
            type="time"
            required
            autoComplete="off"
            style={{ width: "auto" }}
            value={schedule.at}
            onChange={(e) => editDigestDraft({ schedule: { kind: "daily", at: e.target.value } })}
          />
        </div>
      )}
      <p className="field-hint" style={{ margin: 0 }}>
        Alpaga doit être ouvert pour écrire une synthèse.
      </p>
    </fieldset>
  );
}

/** Étape 1 : ce qui sort de l’appareil, et l’accord de l’agent. */
function ConsentFields({ setup }: FieldsProps) {
  const { consent } = setup.draft;
  return (
    <>
      <p style={{ margin: 0 }}>
        La Synthèse lit les messages récents des canaux que vous choisissez, et les envoie à un modèle d’IA qui en
        écrit un résumé. Elle est désactivée tant que vous ne l’activez pas ici.
      </p>
      <ul className="welcome-tour-list">
        <li>
          <strong>{"Ce qui part vers le service dont vous saisissez l’adresse\u00a0:"}</strong> le texte des messages
          des canaux choisis, le nom affiché de leur auteur, le nom du canal et l’heure, avec votre consigne (votre
          rôle et vos sujets compris). Ces messages sont chiffrés
          dans Tchap{"\u00a0"}; ils sont déchiffrés sur cet appareil avant de partir.
        </li>
        <li>
          <strong>{"Ce que GitHub voit\u00a0:"}</strong> l’adresse IP de ce poste, l’heure, qu’il s’agit d’Alpaga (sa
          version) et, par le fichier demandé, le système de l’ordinateur, au téléchargement du moteur de synthèse
          (iterion). Ce téléchargement commence dès votre accord, en passant à l’étape suivante.
        </li>
        <li>
          <strong>{"Ce qui reste sur cet appareil\u00a0:"}</strong> les synthèses, vos réglages et la clé du service,
          chiffrés, et effacés à la déconnexion.
        </li>
      </ul>
      <label className={`choice${consent ? " on" : ""}`}>
        <input type="checkbox" checked={consent} onChange={(e) => editDigestDraft({ consent: e.target.checked })} />
        <span>
          <span className="choice-title">
            J’ai compris que les messages des canaux choisis seront envoyés à ce service
          </span>
          <span className="choice-desc">Vérifiez que votre administration autorise ce service pour ces échanges.</span>
        </span>
      </label>
    </>
  );
}

/** Ce que l’agent lit d’un enregistrement qui n’a pas tout pris. */
function Notice({ text }: { text: string | null }) {
  return (
    <div role="alert">
      {text && (
        <div className="note warn">
          <span style={{ minWidth: 0 }}>{text}</span>
        </div>
      )}
    </div>
  );
}

/** Ce que dit une fenêtre rouverte pendant qu’une demande partie d’une autre ouverture attend le moteur. */
const WAITING = "Une demande partie d’une autre ouverture de cette fenêtre attend la réponse du moteur\u00a0: rien d’autre ne part avant elle.";

const SAVING_HERE = "«\u00a0Enregistrer\u00a0» attend la réponse du moteur\u00a0: rien d’autre ne part avant elle.";

/** L’assistant d’activation : une étape à la fois, « Précédent » et « Suivant », « Activer » à la fin. */
function DigestWizard({ setup }: FieldsProps) {
  const digest = useStore((s) => s.digest);
  const engine = useStore((s) => s.digestEngine);
  // Une demande partie d’une autre ouverture attend le moteur : « Activer » n’en lance pas une seconde.
  const busy = useStore((s) => setup.saving || s.digestPending);
  const waiting = useStore((s) => s.digestPending && !setup.saving);
  const { draft } = setup;
  const id = useId();
  const step = Math.min(Math.max(draft.step, 0), SETUP_STEPS.length - 1);
  const last = step === SETUP_STEPS.length - 1;
  const blocker = stepBlocker(step, draft, engine, digest);
  // L’accord est donné en quittant l’étape 1, case cochée : le moteur de synthèse part alors.
  useEngineAutoInstall(draft.consent && step >= 1);
  // Avant l’activation, les réponses sont gardées dans la session : fermer ne perd rien. « Activer »
  // accepté, l’assistant resté ouvert sur une saisie faite pendant l’attente : la Synthèse est
  // activée, la fenêtre rouvrira sur ses réglages, et cette saisie n’y sera pas. Pendant
  // « Activer », ce qui est parti au clic est parti, et son issue sera dite : pas de question.
  const unsaved = !setup.saving && digest.enabled && !!digest.config && draftChanged(draft, digest.config, digest);
  const close = useGuardedClose(unsaved ? UNSAVED : null);
  const heading = useRef<HTMLHeadingElement>(null);
  // Le focus va au titre de l’étape, dès l’ouverture : le lecteur d’écran lit où l’on est, et ce
  // qui sort de l’appareil avant la case qui l’accepte. Cet effet passe après celui de la fenêtre.
  useEffect(() => {
    heading.current?.focus();
  }, [step]);
  const go = (to: number) => editDigestDraft({ step: to });
  return (
    <Overlay label={WINDOW_LABEL} top={48} onClose={close.request}>
      <div className="dialog welcome-tour">
        <div className="dialog-body" style={{ paddingTop: 18 }}>
          <p className="welcome-tour-count" id={`${id}-count`}>
            Activer la Synthèse, étape {step + 1} sur {SETUP_STEPS.length}
          </p>
          <h2 ref={heading} tabIndex={-1} aria-describedby={`${id}-count`}>
            {SETUP_STEPS[step]}
          </h2>
          {step === 0 && <ConsentFields setup={setup} />}
          {step === 1 && (
            <>
              <ServiceFields setup={setup} />
              <EngineBlock />
            </>
          )}
          {step === 2 && <ChannelsFields setup={setup} />}
          {step === 3 && <QuestionsFields setup={setup} />}
          {step === 4 && <BriefFields setup={setup} rebuild />}
          {step === 5 && <ScheduleFields setup={setup} />}
          {/* À toutes les étapes : le refus arrive aussi à qui est revenu en arrière, et se lit pendant qu’on corrige. */}
          <Problem text={setup.error === null ? null : said("Le moteur a refusé d’activer la Synthèse", setup.error)} />
          <Notice text={setup.notice} />
          {blocker !== null && (
            <p className="field-hint" id={`${id}-why`} style={{ margin: 0 }}>
              {blocker}
            </p>
          )}
          {last && waiting && (
            <p className="field-hint" id={`${id}-wait`} style={{ margin: 0 }}>
              {WAITING}
            </p>
          )}
          <div className="welcome-tour-dots" aria-hidden="true">
            {SETUP_STEPS.map((title, i) => (
              <span key={title} className={i === step ? "on" : undefined} />
            ))}
          </div>
          {close.asking && close.loss !== null && (
            <Question
              text={close.loss}
              cancel="Continuer la saisie"
              confirm="Fermer"
              onCancel={close.stay}
              onConfirm={closeDigestSetup}
            />
          )}
        </div>
        {/* Caché pendant la question, pas démonté : son bouton retrouve le focus si l’agent reste. */}
        <div className="dialog-foot" style={close.asking ? { display: "none" } : undefined}>
          <button type="button" className="btn btn-secondary" onClick={close.request}>
            Fermer
          </button>
          <span className="grow" />
          {step > 0 && (
            <button type="button" className="btn btn-secondary" onClick={() => go(step - 1)}>
              Précédent
            </button>
          )}
          {last ? (
            <button
              type="button"
              className="btn btn-primary"
              disabled={blocker !== null}
              aria-describedby={[blocker === null ? "" : `${id}-why`, waiting ? `${id}-wait` : ""].join(" ").trim() || undefined}
              aria-disabled={busy || undefined}
              aria-busy={busy || undefined}
              onClick={() => void saveDigest()}
            >
              Activer
            </button>
          ) : (
            <button
              type="button"
              className="btn btn-primary"
              disabled={blocker !== null}
              aria-describedby={blocker === null ? undefined : `${id}-why`}
              onClick={() => go(step + 1)}
            >
              Suivant
            </button>
          )}
        </div>
      </div>
    </Overlay>
  );
}

const SECTION_TITLE = { margin: "6px 0 0", fontSize: 15 } as const;

const UNSAVED = "Vos changements ne sont pas enregistrés\u00a0: ils seront perdus à la fermeture.";

const ERASED =
  "Désactiver la Synthèse efface de cet appareil ses réglages, la clé du service et toutes les synthèses déjà écrites. Le moteur de synthèse (iterion) reste téléchargé.";

/** Les réglages de la Synthèse activée : les mêmes choix sur une page, et « Désactiver et effacer ». */
function DigestSettings({ setup }: FieldsProps) {
  const digest = useStore((s) => s.digest);
  const engine = useStore((s) => s.digestEngine);
  // Une demande partie d’une autre ouverture attend le moteur : « Enregistrer » et « Désactiver » attendent aussi.
  const busy = useStore((s) => setup.saving || s.digestPending);
  const waiting = useStore((s) => s.digestPending && !setup.saving);
  const { draft } = setup;
  const [erasing, setErasing] = useState(false);
  // L’effacement en vol est celui de cette fenêtre (sa demande : `saving`).
  const erased = useStore((s) => setup.saving && s.digestErasing);
  const refusal = setup.error ?? setup.eraseError;
  const id = useId();
  const changed = !!digest.config && draftChanged(draft, digest.config, digest);
  // Pendant « Enregistrer » ou l’effacement, ce qui est parti au clic est parti : pas de question.
  // Ce qui est saisi depuis se perd à la fermeture, et un message le dit alors.
  const close = useGuardedClose(changed && !setup.saving ? UNSAVED : null);
  // Demander à quitter renonce à effacer : une question à la fois, celle que l’agent vient de provoquer.
  if (erasing && !erased && close.asking) setErasing(false);
  useQuestionEscape(erasing, erased, setErasing);
  // D’une question à l’autre, le focus revient à ce qui a ouvert la première.
  useFocusBack(erasing || close.asking);
  // La Synthèse activée a reçu l’accord : un moteur qui manque (une mise à jour en épingle un autre) part à l’ouverture.
  useEngineAutoInstall(true);
  // Le bloc du moteur, montré tant qu’il manque, reste une fois le moteur là : sa ligne d’état reçoit le focus.
  const engineShown = useRef(false);
  if ((engine.state && !engine.state.installed) || engine.error !== null) engineShown.current = true;
  const blocker =
    stepBlocker(1, draft, engine, digest) ?? scopeBlocker(draft, digest.config) ?? briefBlocker(draft) ?? scheduleBlocker(draft);
  const question = erasing || close.asking;
  // La fenêtre ne raccourcit pas tant qu’elle est ouverte. Défilée vers le bas, un texte qui part
  // sous les canaux à confirmer (la ligne du geste, un refus, l’essai effacé) ferait reculer son
  // défilement, et descendre les rangées sous le pointeur.
  const body = useRef<HTMLDivElement>(null);
  useLayoutEffect(() => {
    const el = body.current;
    if (!el || typeof ResizeObserver === "undefined") return;
    let held = 0;
    let width = 0;
    const grown = new ResizeObserver(() => {
      // Une autre largeur (la fenêtre du système redimensionnée) : la hauteur repart de ce qu’elle
      // est à cette largeur, au lieu de garder la place vide de la plus étroite.
      const now = el.getBoundingClientRect().width;
      if (now !== width) {
        width = now;
        held = 0;
        el.style.minHeight = "";
      }
      const h = el.getBoundingClientRect().height;
      if (h <= held) return;
      held = h;
      el.style.minHeight = `${h}px`;
    });
    grown.observe(el);
    return () => grown.disconnect();
  }, []);
  return (
    <Overlay label={WINDOW_LABEL} top={48} onClose={close.request}>
      <div className="dialog dialog-wide">
        <DialogHead
          title="Réglages de la Synthèse"
          sub="Le service, les canaux lus, la consigne et le rythme."
          onClose={close.request}
        />
        <div className="dialog-body" ref={body}>
          <h3 style={SECTION_TITLE}>Service</h3>
          <ServiceFields setup={setup} />
          {engineShown.current && <EngineBlock />}
          <h3 style={SECTION_TITLE}>Canaux</h3>
          <ChannelsFields setup={setup} />
          <h3 style={SECTION_TITLE}>Consigne</h3>
          <BriefFields setup={setup} rebuild={false} />
          <h3 style={SECTION_TITLE}>Rythme</h3>
          <ScheduleFields setup={setup} />
          <Problem text={refusal === null ? null : said("Le moteur a refusé", refusal)} />
          <Notice text={setup.notice} />
          {blocker !== null && !question && (
            <p className="field-hint" id={`${id}-why`} style={{ margin: 0 }}>
              {blocker}
            </p>
          )}
          {waiting && !question && (
            <p className="field-hint" id={`${id}-wait`} style={{ margin: 0 }}>
              {WAITING}
            </p>
          )}
          {erasing && (
            <Question
              text={ERASED}
              cancel="Annuler"
              confirm="Désactiver et effacer"
              danger
              busy={busy}
              locked={erased}
              note={waiting ? WAITING : setup.saving && !erased ? SAVING_HERE : null}
              onCancel={() => setErasing(false)}
              onConfirm={() => void disableDigest()}
            />
          )}
          {!erasing && close.asking && close.loss !== null && (
            <Question
              text={close.loss}
              cancel="Continuer la saisie"
              confirm="Fermer sans enregistrer"
              onCancel={close.stay}
              onConfirm={closeDigestSetup}
            />
          )}
          {/* Caché pendant une question, pas démonté : son bouton retrouve le focus si l’agent renonce. */}
          <div
            className="dialog-foot"
            style={{ padding: "4px 0 20px", flexWrap: "wrap", display: question ? "none" : undefined }}
          >
            <button
              type="button"
              className="btn btn-secondary"
              onClick={() => setErasing(true)}
            >
              Désactiver et effacer…
            </button>
            <span className="grow" />
            <button type="button" className="btn btn-secondary" onClick={close.request}>
              Annuler
            </button>
            <button
              type="button"
              className="btn btn-primary"
              disabled={blocker !== null}
              aria-describedby={[blocker === null ? "" : `${id}-why`, waiting ? `${id}-wait` : ""].join(" ").trim() || undefined}
              aria-disabled={busy || undefined}
              aria-busy={busy || undefined}
              onClick={() => void saveDigest()}
            >
              Enregistrer
            </button>
          </div>
        </div>
      </div>
    </Overlay>
  );
}

/**
 * Le moteur n’a pas pu lire la Synthèse : son refus, « Réessayer », et « Désactiver et effacer »,
 * que le moteur garde possible pour sortir de là.
 */
function DigestUnreadable({ setup, text }: FieldsProps & { text: string }) {
  // Une demande partie d’une autre ouverture attend le moteur : « Désactiver et effacer » attend aussi.
  const busy = useStore((s) => setup.saving || s.digestPending);
  const waiting = useStore((s) => s.digestPending && !setup.saving);
  const erased = useStore((s) => setup.saving && s.digestErasing);
  const refusal = setup.error ?? setup.eraseError;
  const [erasing, setErasing] = useState(false);
  useQuestionEscape(erasing, erased, setErasing);
  return (
    <Overlay label={WINDOW_LABEL} top={48}>
      <div className="dialog">
        <DialogHead title="Réglages de la Synthèse" sub="Les données de la Synthèse sont illisibles." />
        <div className="dialog-body">
          <Problem text={said("Le moteur ne peut pas lire la Synthèse", text)} />
          <Problem text={refusal === null ? null : said("Le moteur a refusé", refusal)} />
          {erasing && (
            <Question
              text={ERASED}
              cancel="Annuler"
              confirm="Désactiver et effacer"
              danger
              busy={busy}
              locked={erased}
              note={waiting ? WAITING : setup.saving && !erased ? SAVING_HERE : null}
              onCancel={() => setErasing(false)}
              onConfirm={() => void disableDigest()}
            />
          )}
          <div
            className="dialog-foot"
            style={{ padding: "4px 0 20px", flexWrap: "wrap", display: erasing ? "none" : undefined }}
          >
            <button type="button" className="btn btn-secondary" onClick={() => setErasing(true)}>
              Désactiver et effacer…
            </button>
            <span className="grow" />
            <button type="button" className="btn btn-secondary" onClick={retryDigest}>
              Réessayer
            </button>
            <button type="button" className="btn btn-secondary" onClick={closeModal}>
              Fermer
            </button>
          </div>
        </div>
      </div>
    </Overlay>
  );
}

/**
 * « Synthèse… » : l’assistant tant que la fonction n’est pas activée, ses réglages ensuite.
 * Chaque ouverture monte une fenêtre neuve : rien de l’état d’une autre ouverture n’y reste.
 */
export function DigestSetupDialog() {
  const setup = useStore((s) => s.digestSetup);
  const unreadable = useStore((s) => s.digestUnreadable);
  if (!setup) return null;
  if (unreadable !== null) return <DigestUnreadable key={setup.opening} setup={setup} text={unreadable} />;
  return setup.kind === "setup" ? (
    <DigestWizard key={setup.opening} setup={setup} />
  ) : (
    <DigestSettings key={setup.opening} setup={setup} />
  );
}
