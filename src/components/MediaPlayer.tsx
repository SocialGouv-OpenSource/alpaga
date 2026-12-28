// Lecteur des sons et des vidéos (#1484), le même sur toutes les plateformes : lecture et pause, position, durée,
// son coupé ou non, et plein écran d'une vidéo. Les commandes de WebKit ne montrent pas le focus sur le curseur, écrivent la
// durée en 3:1 et cachent le bouton du son dans un espace étroit (RGAA 10.7, 3.2 et 4.11). Le
// navigateur lit toujours le fichier ; seules les commandes sont à nous.

import { useEffect, useRef, useState, type ChangeEvent, type CSSProperties, type KeyboardEvent, type RefObject } from "react";
import { clock, spokenTime } from "../lib/format";
import { announce } from "../lib/store";
import { IS_ANDROID } from "../mobile/platform";
import { IconFullscreen, IconFullscreenExit, IconMuted, IconPause, IconPlay, IconSound } from "./icons";

/** Une flèche avance ou recule d'autant de secondes ; Page précédente et Page suivante, de plus loin. */
const STEP = 5;
const LEAP = 15;

/** Vitesses d'un son (#1572). La dernière choisie vaut pour les lectures suivantes, tant que l'app est ouverte. */
const RATES = [1, 1.5, 2];
let lastRate = 1;
const rateName = (rate: number) => `${rate.toLocaleString("fr-FR")}×`;

/** Plein écran : les noms propres à WebKit, pour l'iPhone et les Mac d'avant Safari 16.4. */
type Screen = Document & { webkitFullscreenElement?: Element | null; webkitExitFullscreen?: () => void };
type Panel = HTMLElement & { webkitRequestFullscreen?: () => void };
type Video = HTMLVideoElement & { webkitEnterFullscreen?: () => void };

const fullscreenElement = () => document.fullscreenElement ?? (document as Screen).webkitFullscreenElement ?? null;

/** Avec nos commandes ; sur l'iPhone, qui ne le permet pas, dans le lecteur vidéo du système. */
async function enterFullscreen(panel: Panel | null, video: Video | null) {
  if (panel?.requestFullscreen) await panel.requestFullscreen();
  else if (panel?.webkitRequestFullscreen) panel.webkitRequestFullscreen();
  else video?.webkitEnterFullscreen?.();
}
async function exitFullscreen() {
  if (document.exitFullscreen) await document.exitFullscreen();
  else (document as Screen).webkitExitFullscreen?.();
}

interface Props {
  kind: "audio" | "video";
  src: string;
  /** Ce qui est lu, pour le lecteur d'écran : « Son note-vocale.wav », « Vidéo visite.mp4 ». */
  label: string;
  autoPlay?: boolean;
  /** « Lire » : le focus y va quand le lecteur remplace le bouton qui l'a ouvert. */
  playRef?: RefObject<HTMLButtonElement | null>;
  onError?: () => void;
}

export function MediaPlayer({ kind, src, label, autoPlay, playRef, onError }: Props) {
  const panel = useRef<HTMLDivElement>(null);
  const media = useRef<HTMLVideoElement>(null);
  const range = useRef<HTMLInputElement>(null);
  const [playing, setPlaying] = useState(false);
  const [muted, setMuted] = useState(false);
  const [length, setLength] = useState(0);
  const [full, setFull] = useState(false);
  const [rate, setRate] = useState(kind === "audio" ? lastRate : 1);
  /** La position dessinée, et celle du curseur natif, que le lecteur d'écran relit dès qu'elle change. */
  const [at, setAt] = useState(0);
  const [said, setSaid] = useState(0);
  const dragging = useRef(false);
  /** Recherche de la durée en cours : reprendre la lecture ensuite, ou non. */
  const probing = useRef<{ resume: boolean } | null>(null);
  /** Une seule recherche par fichier : introuvable, la durée reste vide, et le son s'écoute quand même. */
  const probed = useRef(false);
  /** Lecture demandée pendant un déplacement : elle part à son arrivée, sauf si « Pause » l'annule avant. */
  const waiting = useRef(false);
  /**
   * Le dernier endroit demandé, tant que la lecture n'en est pas repartie. Sous Linux, WebKit rend
   * parfois l'ancienne position juste après un déplacement : la touche suivante en partait (#1590).
   */
  const aimed = useRef<number | null>(null);
  const position = () => aimed.current ?? media.current?.currentTime ?? 0;

  useEffect(() => {
    const change = () => setFull(!!panel.current && fullscreenElement() === panel.current);
    const events = ["fullscreenchange", "webkitfullscreenchange"];
    events.forEach((e) => document.addEventListener(e, change));
    return () => events.forEach((e) => document.removeEventListener(e, change));
  }, []);

  // La voix garde sa hauteur : c'est le réglage de départ des navigateurs (`preservesPitch`).
  useEffect(() => {
    const el = media.current;
    if (!el) return;
    el.defaultPlaybackRate = rate;
    el.playbackRate = rate;
  }, [rate]);
  const changeRate = () => {
    lastRate = RATES[(RATES.indexOf(rate) + 1) % RATES.length];
    setRate(lastRate);
    announce(`Vitesse de lecture\u00a0: ${rateName(lastRate)}`);
  };

  const play = () => {
    const el = media.current;
    if (!el) return;
    // Du bout, la lecture repart du début : placé là par le curseur, Chromium s'y arrêtait aussitôt.
    if (length && position() >= length - 0.1) {
      aimed.current = 0;
      el.currentTime = 0;
    }
    // Dans WebKit, une première lecture lancée pendant un déplacement reste parfois bloquée là, sans
    // erreur, bouton sur « Pause » (#1590).
    waiting.current = el.seeking;
    if (waiting.current) {
      setPlaying(true);
      return;
    }
    void el.play().catch(() => {});
  };
  const toggle = () => {
    if (probing.current) {
      // Rien ne joue encore : le bouton choisit seulement si la lecture partira une fois la durée cherchée.
      probing.current.resume = !probing.current.resume;
      setPlaying(probing.current.resume);
    } else if (waiting.current) {
      waiting.current = false;
      setPlaying(false);
    } else if (media.current?.paused) play();
    else media.current?.pause();
  };

  /** La position a changé. Pendant la lecture, le curseur qui a le focus se tait : sinon, il parlerait chaque seconde. */
  const follow = () => {
    const el = media.current;
    if (!el || probing.current) return;
    // En lecture, le son repart de là : sa position fait de nouveau foi.
    if (!el.paused && !el.seeking) aimed.current = null;
    setAt(position());
    if (el.paused || (document.activeElement !== range.current && !dragging.current)) setSaid(position());
  };
  const seek = (to: number) => {
    const el = media.current;
    if (!el || !length) return;
    aimed.current = Math.min(length, Math.max(0, to));
    el.currentTime = aimed.current;
    setAt(aimed.current);
    setSaid(aimed.current);
  };

  /** Fin de la recherche, durée trouvée ou non : la lecture reprend du début si elle était lancée. */
  const endProbe = () => {
    const el = media.current;
    const probe = probing.current;
    if (!el || !probe) return;
    probing.current = null;
    aimed.current = 0;
    el.currentTime = 0;
    if (probe.resume) play();
  };
  const onSeeked = () => {
    if (probing.current) return endProbe();
    if (waiting.current) play();
  };
  // Un enregistrement de Chromium (WebM) ne dit pas sa durée : aller tout au bout la fait trouver.
  const measure = () => {
    const el = media.current;
    if (!el) return;
    if (Number.isFinite(el.duration)) {
      setLength(el.duration);
      endProbe();
    } else if (el.duration === Infinity && !probed.current) {
      probed.current = true;
      // Un fichier où l'on ne peut pas se déplacer : rien à chercher, et aucun `seeked` ne viendrait.
      if (!el.seekable.length) return;
      // La lecture automatique ne commence qu'après : à cet instant, le son est encore en pause.
      probing.current = { resume: !el.paused || !!autoPlay };
      setPlaying(probing.current.resume);
      el.pause();
      el.currentTime = Number.MAX_SAFE_INTEGER;
    }
  };

  const onKeyDown = (e: KeyboardEvent) => {
    if (e.altKey || e.ctrlKey || e.metaKey || e.shiftKey) return;
    const now = position();
    const action: Record<string, () => void> = {
      ArrowRight: () => seek(now + STEP),
      ArrowUp: () => seek(now + STEP),
      ArrowLeft: () => seek(now - STEP),
      ArrowDown: () => seek(now - STEP),
      PageUp: () => seek(now + LEAP),
      PageDown: () => seek(now - LEAP),
      Home: () => seek(0),
      End: () => seek(length),
      " ": toggle,
    };
    if (!action[e.key]) return;
    e.preventDefault();
    action[e.key]();
  };
  // Au doigt ou à la souris, la valeur est l'endroit visé. Un lecteur d'écran, lui, l'augmente ou la
  // baisse à partir de celle qu'il connaît, plus ancienne pendant la lecture : seul l'écart compte.
  const onChange = (e: ChangeEvent<HTMLInputElement>) => {
    const value = Number(e.target.value);
    seek(dragging.current ? value : position() + value - said);
  };
  const onPointerDown = () => {
    dragging.current = true;
    const done = () => {
      dragging.current = false;
      window.removeEventListener("pointerup", done);
      window.removeEventListener("pointercancel", done);
    };
    window.addEventListener("pointerup", done);
    window.addEventListener("pointercancel", done);
    setSaid(at);
  };

  const events = {
    src,
    autoPlay,
    onLoadedMetadata: measure,
    onDurationChange: measure,
    onTimeUpdate: follow,
    onSeeked,
    onPlay: () => setPlaying(true),
    onPause: () => {
      setPlaying(!!probing.current?.resume || waiting.current);
      follow();
    },
    onVolumeChange: () => setMuted(!!media.current?.muted),
    onError,
  };

  return (
    <div
      ref={panel}
      className={`media-player ${kind}${full ? " full" : ""}`}
      role="group"
      aria-label={label}
      // Échap quitte le plein écran, sans fermer aussi le fil ou la fenêtre du dessous.
      onKeyDown={(e) => e.key === "Escape" && full && e.stopPropagation()}
    >
      {/* `playsInline` : sans lui, l'iPhone ouvre la vidéo en plein écran dès la lecture. Un clic sur
          l'image lance ou arrête, en plus du bouton. */}
      {kind === "video" ? <video ref={media} playsInline onClick={toggle} {...events} /> : <audio ref={media} {...events} />}
      <div className="media-bar">
        <button
          ref={playRef}
          type="button"
          className="icon-btn"
          aria-label={playing ? "Pause" : "Lire"}
          title={playing ? "Pause" : "Lire"}
          onClick={toggle}
        >
          {playing ? <IconPause /> : <IconPlay />}
        </button>
        <span className="media-seek" style={{ "--at": length ? Math.min(1, at / length) : 0 } as CSSProperties}>
          <input
            ref={range}
            type="range"
            aria-label="Position"
            title="Position"
            min={0}
            max={length}
            step="any"
            value={Math.min(said, length)}
            aria-valuetext={length ? `${spokenTime(said)} sur ${spokenTime(length)}` : spokenTime(said)}
            aria-disabled={!length || undefined}
            onChange={onChange}
            onKeyDown={onKeyDown}
            onPointerDown={onPointerDown}
            onFocus={() => setSaid(position())}
          />
        </span>
        {/* D’un bloc : quand la place manque, la durée et les derniers boutons passent ensemble à la ligne. */}
        <span className="media-end">
          {/* La même chose que le curseur, qui la dit. */}
          <span className="media-time" aria-hidden="true">
            {length ? `${clock(at)} / ${clock(length)}` : clock(at)}
          </span>
          {kind === "audio" && (
            <button
              type="button"
              className="icon-btn media-rate"
              aria-label={`Vitesse de lecture\u00a0: ${rateName(rate)}`}
              title={`Vitesse de lecture\u00a0: ${rateName(rate)}`}
              onClick={changeRate}
            >
              {rateName(rate)}
            </button>
          )}
          <button
            type="button"
            className="icon-btn"
            aria-label={muted ? "Rétablir le son" : "Couper le son"}
            title={muted ? "Rétablir le son" : "Couper le son"}
            onClick={() => {
              if (media.current) media.current.muted = !muted;
            }}
          >
            {muted ? <IconMuted /> : <IconSound />}
          </button>
          {/* Sous Android, la fenêtre de l'app referme aussitôt tout plein écran (wry) : pas de bouton. */}
          {kind === "video" && !IS_ANDROID && (
            <button
              type="button"
              className="icon-btn"
              aria-label={full ? "Quitter le plein écran" : "Plein écran"}
              title={full ? "Quitter le plein écran" : "Plein écran"}
              onClick={() => void (full ? exitFullscreen() : enterFullscreen(panel.current, media.current)).catch(() => {})}
            >
              {full ? <IconFullscreenExit /> : <IconFullscreen />}
            </button>
          )}
        </span>
      </div>
    </div>
  );
}
