// Pièces jointes des messages (#143) : l’image, ou la carte du fichier. Rien
// n’est téléchargé avant le feu vert de l’antivirus de Tchap ; un fichier
// refusé garde sa carte, en rouge, sans aperçu. L’image s’ouvre en grand et se
// copie ; une pièce jointe saine s’enregistre dans Téléchargements (#144). Un son ou
// une vidéo se lit dans la conversation (#779), depuis la mémoire de la page.
// Hors Tchap (#1724), pas d’antivirus : la carte le dit, et rien ne vient avant un clic.
import { useEffect, useRef, useState } from "react";
import {
  attachmentName,
  copyImage,
  fileMeta,
  fileType,
  formatSize,
  imageBox,
  imageMeta,
  knownVerdict,
  PLAY_LIMIT,
  playableType,
  scanAttachment,
  UNSCANNED,
} from "../lib/attachments";
import { useDialogFocus } from "../lib/focus";
import { errorText, formatDay, formatTime } from "../lib/format";
import {
  acceptAttachment,
  closeModal,
  foldImage,
  getState,
  mediaImage,
  mediaPlay,
  mediaScan,
  mediaSrc,
  notify,
  onOtherServer,
  openViewer,
  revealAttachment,
  saveAttachment,
  useStore,
  viewerImages,
  viewNeighbor,
  type Viewing,
} from "../lib/store";
import { setDarkScreen } from "../lib/theme";
import type { Attachment, MediaVerdict, Message } from "../lib/types";
import { canShare, KeepButtons } from "../mobile/keep";
import { IS_MOBILE } from "../mobile/platform";
import { useViewerGestures } from "../mobile/zoom";
import {
  IconAlert,
  IconArrowLeft,
  IconArrowRight,
  IconChevron,
  IconClose,
  IconCopy,
  IconDownload,
  IconFile,
  IconImage,
  IconMinus,
  IconPlay,
  IconPlus,
} from "./icons";
import { MediaPlayer } from "./MediaPlayer";
import { PAN_STEP, useViewerZoom, ZOOM_STEP } from "./viewerZoom";
import { Avatar } from "./ui";

/** `local` : message pas encore parti, rien à analyser. */
type Scan = MediaVerdict | "scanning" | "error" | "local";

/** En attendant le moteur : hors Tchap, personne n’analyse, et la carte le dit tout de suite. */
const waiting = (): Scan => (onOtherServer(getState()) ? "unscanned" : "scanning");

/** Le verdict, et de quoi le relire : après un échec, ou après le clic de la personne. */
function useScan(eventId: string | null): [Scan, () => void] {
  const [state, setState] = useState<Scan>(() => (eventId ? (knownVerdict(eventId) ?? waiting()) : "local"));
  const [attempt, setAttempt] = useState(0);
  useEffect(() => {
    if (!eventId) {
      setState("local");
      return;
    }
    const known = knownVerdict(eventId);
    if (known) {
      setState(known);
      return;
    }
    let live = true;
    setState(waiting());
    scanAttachment(eventId, mediaScan).then(
      (verdict) => live && setState(verdict),
      // Hors Tchap, la carte reste telle quelle : c’est le clic qui dira l’échec.
      () => live && setState(onOtherServer(getState()) ? "unscanned" : "error"),
    );
    return () => {
      live = false;
    };
  }, [eventId, attempt]);
  return [state, () => setAttempt((n) => n + 1)];
}

const Scanning = () => (
  <>
    <span className="spinner spinner-xs" aria-hidden="true" />
    Analyse antivirus…
  </>
);

const Failed = ({ retry }: { retry: () => void }) => (
  <>
    Analyse antivirus impossible ·{" "}
    <button type="button" className="btn-link" onClick={retry}>
      Réessayer
    </button>
  </>
);

const Downloading = () => (
  <>
    <span className="spinner spinner-xs" aria-hidden="true" />
    Téléchargement…
  </>
);

/** « Enregistré · Afficher dans le dossier » ; le toast a dit sous quel nom. */
const Downloaded = ({ eventId }: { eventId: string }) => (
  <>
    Enregistré ·{" "}
    <button type="button" className="btn-link" onClick={() => void revealAttachment(eventId)}>
      Afficher dans le dossier
    </button>
  </>
);

/** Enregistrer dans Téléchargements : en cours, puis le nom du fichier écrit. */
function useDownload(eventId: string | null) {
  const name = useStore((s) => (eventId ? s.downloaded[eventId] : undefined));
  const [busy, setBusy] = useState(false);
  const save = async () => {
    if (!eventId || busy) return;
    setBusy(true);
    await saveAttachment(eventId);
    setBusy(false);
  };
  return { name, busy, save };
}

export function MessageAttachment({ m, attachment }: { m: Message; attachment: Attachment }) {
  const [scan, retry] = useScan(m.eventId);
  // Image illisible (format inconnu du navigateur…) : la carte du fichier.
  const [broken, setBroken] = useState(false);
  // Hors Tchap (#1724), l’image ne vient qu’après « Afficher », sur la carte du fichier.
  const [asked, setAsked] = useState(false);
  const eventId = m.eventId;
  const show = async () => {
    if (!eventId) return;
    try {
      await acceptAttachment(eventId);
      setAsked(true);
      retry();
    } catch (e) {
      notify(errorText(e));
    }
  };
  if (m.kind === "image" && m.eventId && scan !== "blocked" && scan !== "unscanned" && !broken) {
    return (
      <MessageImage
        m={m}
        eventId={m.eventId}
        attachment={attachment}
        scan={scan}
        retry={retry}
        focused={asked}
        onBroken={() => setBroken(true)}
      />
    );
  }
  const playable = m.kind === "audio" || m.kind === "video" ? m.kind : null;
  return (
    <FileCard
      eventId={m.eventId}
      attachment={attachment}
      scan={scan}
      retry={retry}
      playable={playable}
      onShow={m.kind === "image" && scan === "unscanned" ? () => void show() : undefined}
    />
  );
}

/**
 * Son ou vidéo à lire dans la conversation (#779) : rien n’est téléchargé avant « Lire ».
 * Le moteur rend le fichier déchiffré après l’antivirus ; la page en fait un Blob, en
 * mémoire, jamais écrit en clair sur le disque, et le libère quand le message disparaît.
 */
type Playback =
  | { kind: "idle" }
  | { kind: "loading" }
  | { kind: "failed" }
  /** Le système ne sait pas lire ce format (Ogg sur un ancien macOS…) : reste le téléchargement. */
  | { kind: "unsupported" }
  | { kind: "ready"; url: string };

function usePlayback(eventId: string | null, mimetype: string | null) {
  const [playback, setPlayback] = useState<Playback>({ kind: "idle" });
  useEffect(() => {
    if (playback.kind !== "ready") return;
    return () => URL.revokeObjectURL(playback.url);
  }, [playback]);
  const play = async () => {
    if (!eventId || playback.kind === "loading") return;
    setPlayback({ kind: "loading" });
    try {
      const bytes = await mediaPlay(eventId);
      setPlayback({ kind: "ready", url: URL.createObjectURL(new Blob([bytes], { type: playableType(mimetype) })) });
    } catch {
      setPlayback({ kind: "failed" });
    }
  };
  const unsupported = () => setPlayback({ kind: "unsupported" });
  return { playback, play, unsupported };
}

/** Copie l’image entière d’un message ; le toast dit si c’est fait. */
async function copyAttachment(eventId: string) {
  try {
    await copyImage(() => mediaImage(eventId));
    notify("Image copiée");
  } catch {
    notify("La copie de l’image a échoué.");
  }
}

function MessageImage({
  m,
  eventId,
  attachment,
  scan,
  retry,
  focused,
  onBroken,
}: {
  m: Message;
  eventId: string;
  attachment: Attachment;
  scan: Scan;
  retry: () => void;
  /** Le bouton « Afficher », qui avait le focus, vient de laisser sa place à l’image (RGAA 12.8). */
  focused: boolean;
  onBroken: () => void;
}) {
  const box = imageBox(attachment);
  const name = attachmentName(attachment.name);
  const fold = useRef<HTMLButtonElement>(null);
  // Repliée (#1774) : par son bouton, sinon selon le réglage. Une image demandée par « Afficher »
  // s’affiche toujours.
  const folded = useStore((s) => !IS_MOBILE && (s.imageFolds[eventId] ?? (s.foldImages && !focused)));
  const src = !folded && (scan === "clean" || scan === "accepted") ? mediaSrc(eventId) : undefined;
  const download = useDownload(eventId);
  // La place de l’image est gardée pendant l’analyse : rien ne saute à son arrivée.
  const size = { width: box.width, aspectRatio: `${box.width} / ${box.height}` };
  return (
    <div className="msg-image">
      {src ? (
        <button
          type="button"
          className="msg-image-frame msg-image-open"
          style={size}
          aria-label={`Ouvrir ${name}`}
          autoFocus={focused}
          onClick={(e) => {
            // WebKit ne donne pas le focus au bouton cliqué : il doit lui revenir à la fermeture.
            e.currentTarget.focus();
            openViewer(m);
          }}
        >
          <img src={src} alt={name} width={box.width} height={box.height} onError={onBroken} />
        </button>
      ) : (
        !folded && <div className="msg-image-frame" style={size} />
      )}
      <div className="msg-image-foot">
        {!IS_MOBILE && (
          <button
            ref={fold}
            type="button"
            className="msg-image-fold"
            aria-label={`Image ${name}`}
            aria-expanded={!folded}
            title="Afficher ou replier l’image"
            onClick={() => {
              foldImage(eventId, !folded);
              // L’image est au-dessus : sans cela, le bouton pourrait sortir de la conversation.
              requestAnimationFrame(() => fold.current?.scrollIntoView({ block: "nearest" }));
            }}
          >
            <IconChevron />
          </button>
        )}
        <span className="msg-image-meta">
          {scan === "scanning" ? (
            <Scanning />
          ) : scan === "error" ? (
            <Failed retry={retry} />
          ) : download.busy ? (
            <Downloading />
          ) : download.name ? (
            <Downloaded eventId={eventId} />
          ) : (
            imageMeta(attachment)
          )}
        </span>
      </div>
      {scan === "accepted" && <span className="msg-image-meta">{UNSCANNED}</span>}
      {src && (
        <div className="attach-acts">
          <button
            type="button"
            className="icon-btn"
            aria-label={`Télécharger ${name}`}
            title="Télécharger"
            disabled={download.busy}
            onClick={() => void download.save()}
          >
            <IconDownload />
          </button>
          <button
            type="button"
            className="icon-btn"
            aria-label="Copier l’image"
            title="Copier l’image"
            onClick={() => void copyAttachment(eventId)}
          >
            <IconCopy />
          </button>
        </div>
      )}
    </div>
  );
}

/**
 * Image en grand (#144) : par-dessus le reste de l’app. Le focus va sur
 * « Fermer » ; Échap, « Fermer » ou un clic sur le fond referment, et le focus
 * revient sur la vignette. Au téléphone, les gestes du doigt (#336) : pincer ou
 * toucher deux fois pour zoomer, glisser vers le bas pour fermer, de côté pour passer à une image
 * voisine du canal (#2045), comme les deux boutons sous l’image. Au bureau (#781), ← et →
 * passent aux images voisines du canal, + − et 0 zooment, comme le double clic et le
 * pincement du pavé tactile ; l’image zoomée se déplace en la faisant glisser, ou avec les
 * quatre flèches (#882, WCAG 2.1.1).
 */
export function ImageViewer() {
  const viewing = useStore((s) => s.viewing);
  const eventId = viewing?.message.eventId;
  // Sans clé : la fenêtre reste quand on passe d’une image à l’autre, le focus aussi.
  return viewing && eventId ? <Viewer viewing={viewing} eventId={eventId} /> : null;
}

/** L’image d’un message dans la visionneuse : la vignette, déjà dans le cache, en attendant l’entière. */
function ViewerImage({ eventId, name }: { eventId: string; name: string }) {
  const [full, setFull] = useState(false);
  return (
    <>
      {!full && <img src={mediaSrc(eventId)} alt={name} draggable={false} />}
      <img src={mediaSrc(eventId, true)} alt={name} hidden={!full} draggable={false} onLoad={() => setFull(true)} />
    </>
  );
}

function Viewer({ viewing: { message: m, attachment }, eventId }: { viewing: Viewing; eventId: string }) {
  const shell = useRef<HTMLDivElement>(null);
  useDialogFocus(shell, closeModal);
  // Téléphone : l’heure et les icônes des barres du système en clair sur le noir (#336).
  useEffect(() => {
    setDarkScreen(true);
    return () => setDarkScreen(false);
  }, []);
  const download = useDownload(eventId);
  const name = attachmentName(attachment.name);
  // Les images voisines du canal (#781) ; au téléphone aussi (#2045).
  // Sa place, « rang/nombre » : une chaîne, que le store compare sans rendu de trop.
  const place = useStore((s) => {
    const images = viewerImages(s, eventId);
    return `${images.findIndex((x) => x.eventId === eventId)}/${images.length}`;
  });
  const [at, count] = place.split("/").map(Number) as [number, number];
  const position = count > 1 && at >= 0 ? `Image ${at + 1} sur ${count}` : null;
  const zoom = useViewerZoom(shell, !IS_MOBILE, eventId);
  const canTurn = (step: -1 | 1) => at >= 0 && at + step >= 0 && at + step < count;
  useViewerGestures(shell, { dismiss: closeModal, canTurn, turn: viewNeighbor }, IS_MOBILE, eventId);
  // Au bout de la liste, la flèche qui avait le focus disparaît : il passe à l’autre, sinon à
  // « Fermer », plutôt que de rester sur un bouton caché (RGAA 12.8).
  useEffect(() => {
    const root = shell.current;
    const active = document.activeElement;
    // Chromium ôte le focus d’un bouton désactivé (il va à la page) ; WebKit le lui laisse.
    if (!root || (active && root.contains(active) && !(active instanceof HTMLButtonElement && active.disabled))) return;
    const other = root.querySelector<HTMLButtonElement>(".viewer-nav:not(:disabled)");
    (other ?? root.querySelector<HTMLButtonElement>(".viewer-close"))?.focus();
  }, [at, count]);
  useEffect(() => {
    if (IS_MOBILE) return;
    const onKey = (e: KeyboardEvent) => {
      if (e.defaultPrevented || e.metaKey || e.ctrlKey || e.altKey) return;
      // Zoomée, l’image défile sous les flèches (#882) : la partie hors du cadre s’atteint
      // sans souris. Entière, ← et → passent aux images voisines, ↑ et ↓ ne font rien.
      const pan = (dx: number, dy: number) => zoom.current?.panBy(dx * PAN_STEP, dy * PAN_STEP) ?? false;
      const neighbor = (step: -1 | 1) => (viewNeighbor(step), true);
      const zoomBy = (factor: number) => (zoom.current?.zoomBy(factor), true);
      // Chaque touche dit si elle a servi. Le focus sur un bouton de la barre : ← et →
      // restent aux images, pas au bouton.
      const action: Record<string, () => boolean> = {
        ArrowLeft: () => pan(-1, 0) || neighbor(-1),
        ArrowRight: () => pan(1, 0) || neighbor(1),
        ArrowUp: () => pan(0, -1),
        ArrowDown: () => pan(0, 1),
        "+": () => zoomBy(ZOOM_STEP),
        "=": () => zoomBy(ZOOM_STEP),
        "-": () => zoomBy(1 / ZOOM_STEP),
        "0": () => (zoom.current?.reset(), true),
      };
      if (action[e.key]?.()) e.preventDefault();
    };
    document.addEventListener("keydown", onKey);
    return () => document.removeEventListener("keydown", onKey);
  }, [zoom]);
  const meta = [
    m.senderName,
    `${formatDay(m.ts)} à ${formatTime(m.ts)}`,
    attachment.size === null ? null : formatSize(attachment.size),
    // Au téléphone, le rang est sous l’image : la ligne, étroite, le couperait.
    IS_MOBILE ? null : position,
  ]
    .filter(Boolean)
    .join(" · ");
  const previous = (
    <button
      type="button"
      className="icon-btn viewer-nav viewer-prev"
      aria-label="Image précédente"
      title="Image précédente (←)"
      disabled={!canTurn(-1)}
      onClick={() => viewNeighbor(-1)}
    >
      <IconArrowLeft size={22} />
    </button>
  );
  const next = (
    <button
      type="button"
      className="icon-btn viewer-nav viewer-next"
      aria-label="Image suivante"
      title="Image suivante (→)"
      disabled={!canTurn(1)}
      onClick={() => viewNeighbor(1)}
    >
      <IconArrowRight size={22} />
    </button>
  );
  return (
    <div ref={shell} className="viewer" role="dialog" aria-modal="true" aria-label={name}>
      {/* L’image change sans que la fenêtre se ferme : son nom et sa place sont annoncés. */}
      {position && (
        <span className="sr-only" role="status">
          {`${name}, ${position.toLowerCase()}`}
        </span>
      )}
      <div className="viewer-bar">
        <Avatar id={m.sender} name={m.senderName} size={32} avatar={m.senderAvatar} />
        <div className="viewer-who">
          <strong className="full-text">{name}</strong>
          <span className="ellipsis">{meta}</span>
        </div>
        {!IS_MOBILE && (
          <>
            <button
              type="button"
              className="icon-btn"
              aria-label="Dézoomer"
              title="Dézoomer (−)"
              onClick={() => zoom.current?.zoomBy(1 / ZOOM_STEP)}
            >
              <IconMinus size={20} />
            </button>
            <button
              type="button"
              className="icon-btn"
              aria-label="Zoomer"
              title="Zoomer (+), ou double clic sur l’image"
              onClick={() => zoom.current?.zoomBy(ZOOM_STEP)}
            >
              <IconPlus size={20} />
            </button>
          </>
        )}
        {/* Téléphone : enregistrer (Android) et partager, par le système (#336). */}
        {IS_MOBILE ? (
          <KeepButtons eventId={eventId} />
        ) : (
          <button
            type="button"
            className="icon-btn"
            aria-label="Télécharger"
            title="Télécharger"
            disabled={download.busy}
            onClick={() => void download.save()}
          >
            <IconDownload size={20} />
          </button>
        )}
        <button
          type="button"
          className="icon-btn viewer-copy"
          aria-label="Copier l’image"
          title="Copier l’image"
          onClick={() => void copyAttachment(eventId)}
        >
          <IconCopy size={20} />
        </button>
        <button
          type="button"
          className="icon-btn viewer-close"
          aria-label="Fermer"
          title="Fermer (Échap)"
          onClick={closeModal}
          autoFocus
        >
          <IconClose size={20} />
        </button>
      </div>
      <div
        className="viewer-stage"
        onMouseDown={(e) => {
          // Au téléphone, toucher le fond ne ferme pas : il peut commencer un double toucher.
          if (IS_MOBILE || e.target !== e.currentTarget) return;
          // Sans quoi le navigateur déplacerait le focus après la fermeture, au lieu de le laisser sur la vignette.
          e.preventDefault();
          closeModal();
        }}
      >
        <ViewerImage key={eventId} eventId={eventId} name={name} />
        {count > 1 && !IS_MOBILE && (
          <>
            {previous}
            {next}
          </>
        )}
      </div>
      {/* Téléphone (#2045) : sous l’image, qui prend toute la largeur, les boutons ne la couvrent pas. */}
      {position && IS_MOBILE && (
        <div className="viewer-foot">
          {previous}
          <span>{position}</span>
          {next}
        </div>
      )}
    </div>
  );
}

function FileCard({
  eventId,
  attachment,
  scan,
  retry,
  playable = null,
  onShow,
}: {
  eventId: string | null;
  attachment: Attachment;
  scan: Scan;
  retry: () => void;
  /** Son ou vidéo, à lire dans la conversation (#779). */
  playable?: "audio" | "video" | null;
  /** Hors Tchap (#1724) : une image pas encore demandée. « Afficher » prend la place de « Télécharger ». */
  onShow?: () => void;
}) {
  const blocked = scan === "blocked";
  const unscanned = scan === "unscanned" || scan === "accepted";
  // Analysé et sain ; ou, hors Tchap, au choix de la personne : chaque bouton est son clic.
  const available = scan === "clean" || unscanned;
  const download = useDownload(eventId);
  const { playback, play, unsupported } = usePlayback(eventId, attachment.mimetype);
  const name = attachmentName(attachment.name);
  const type = fileType(name);
  const canPlay =
    !!playable &&
    available &&
    !!eventId &&
    (attachment.size === null || attachment.size <= PLAY_LIMIT) &&
    (playback.kind === "idle" || playback.kind === "loading");
  // Le bouton « Écouter » part une fois le son prêt : le focus suit (RGAA 12.8), vers le
  // lecteur, « Réessayer » ou « Télécharger ». Seulement après un clic de la personne.
  const asked = useRef(false);
  const playButton = useRef<HTMLButtonElement>(null);
  const retryButton = useRef<HTMLButtonElement>(null);
  const downloadButton = useRef<HTMLButtonElement>(null);
  const unsupportedNote = useRef<HTMLSpanElement>(null);
  useEffect(() => {
    if (!asked.current) return;
    if (playback.kind === "ready") playButton.current?.focus();
    else if (playback.kind === "failed") retryButton.current?.focus();
    // Au téléphone, le premier bouton pour garder le fichier ; sans lui (iPhone, #469), la
    // phrase qui le dit (#835).
    else if (playback.kind === "unsupported") (downloadButton.current ?? unsupportedNote.current)?.focus();
  }, [playback.kind]);
  const start = () => {
    asked.current = true;
    void play();
  };
  return (
    <>
      <div className={`attachment${blocked ? " blocked" : ""}`}>
        <span className="attachment-type" aria-hidden="true">
          {blocked ? <IconAlert size={20} /> : type || <IconFile size={18} />}
        </span>
        <span className="attachment-text">
          <span className="attachment-name">{name}</span>
          <span className="attachment-meta">
            {scan === "scanning" ? (
              <Scanning />
            ) : scan === "error" ? (
              <Failed retry={retry} />
            ) : blocked ? (
              "Bloqué par l’antivirus de Tchap"
            ) : playback.kind === "loading" ? (
              <>
                <span className="spinner spinner-xs" aria-hidden="true" />
                Chargement…
              </>
            ) : playback.kind === "unsupported" ? (
              <span ref={unsupportedNote} tabIndex={-1}>
                {!IS_MOBILE
                  ? "Format illisible ici : téléchargez le fichier"
                  : canShare()
                    ? "Format illisible sur ce téléphone : enregistrez ou partagez le fichier"
                    : "Format illisible sur ce téléphone : ouvrez le fichier depuis un ordinateur"}
              </span>
            ) : playback.kind === "failed" ? (
              <>
                Lecture impossible ·{" "}
                <button ref={retryButton} type="button" className="btn-link" onClick={start}>
                  Réessayer
                </button>
              </>
            ) : download.busy ? (
              <Downloading />
            ) : download.name && eventId ? (
              <Downloaded eventId={eventId} />
            ) : (
              fileMeta(attachment)
            )}
          </span>
          {unscanned && <span className="attachment-meta">{UNSCANNED}</span>}
        </span>
        {onShow && (
          <button type="button" className="icon-btn" aria-label={`Afficher ${name}`} title="Afficher" onClick={onShow}>
            <IconImage />
          </button>
        )}
        {canPlay && (
          <button
            type="button"
            className="icon-btn"
            aria-label={`${playable === "video" ? "Regarder" : "Écouter"} ${name}`}
            title={playable === "video" ? "Regarder" : "Écouter"}
            // Pendant le chargement, le bouton garde le focus : aria-disabled, pas disabled.
            aria-disabled={playback.kind === "loading" || undefined}
            onClick={start}
          >
            <IconPlay />
          </button>
        )}
        {scan === "clean" && eventId && IS_MOBILE && <KeepButtons eventId={eventId} name={name} firstRef={downloadButton} />}
        {available && !onShow && !IS_MOBILE && (
          <button
            ref={downloadButton}
            type="button"
            className="icon-btn"
            aria-label={`Télécharger ${name}`}
            title="Télécharger"
            disabled={download.busy}
            onClick={() => void download.save()}
          >
            <IconDownload />
          </button>
        )}
      </div>
      {playback.kind === "ready" && playable && (
        <MediaPlayer
          kind={playable}
          playRef={playButton}
          src={playback.url}
          autoPlay
          label={`${playable === "video" ? "Vidéo" : "Son"} ${name}`}
          onError={unsupported}
        />
      )}
    </>
  );
}
