// Lecteur des sons (#1484), le même sur toutes les plateformes : lecture et pause, position, durée,
// son coupé ou non. Les commandes de WebKit ne montrent pas le focus sur le curseur, écrivent la
// durée en 3:1 et cachent le bouton du son dans un espace étroit (RGAA 10.7, 3.2 et 4.11). Le
// navigateur lit toujours le fichier ; seules les commandes sont à nous.

import { useRef, useState, type ChangeEvent, type CSSProperties, type KeyboardEvent, type RefObject } from "react";
import { clock, spokenTime } from "../lib/format";
import { IconMuted, IconPause, IconPlay, IconSound } from "./icons";

/** Une flèche avance ou recule d'autant de secondes ; Page précédente et Page suivante, de plus loin. */
const STEP = 5;
const LEAP = 15;

interface Props {
  src: string;
  /** Ce qui est lu, pour le lecteur d'écran : « Son note-vocale.wav ». */
  label: string;
  autoPlay?: boolean;
  /** « Lire » : le focus y va quand le lecteur remplace le bouton qui l'a ouvert. */
  playRef?: RefObject<HTMLButtonElement | null>;
  onError?: () => void;
}

export function MediaPlayer({ src, label, autoPlay, playRef, onError }: Props) {
  const media = useRef<HTMLAudioElement>(null);
  const range = useRef<HTMLInputElement>(null);
  const [playing, setPlaying] = useState(false);
  const [muted, setMuted] = useState(false);
  const [length, setLength] = useState(0);
  /** La position dessinée, et celle du curseur natif, que le lecteur d'écran relit dès qu'elle change. */
  const [at, setAt] = useState(0);
  const [said, setSaid] = useState(0);
  const dragging = useRef(false);
  /** Recherche de la durée en cours : reprendre la lecture ensuite, ou non. */
  const probing = useRef<{ resume: boolean } | null>(null);
  /** Une seule recherche par fichier : introuvable, la durée reste vide, et le son s'écoute quand même. */
  const probed = useRef(false);

  const play = () => {
    const el = media.current;
    if (!el) return;
    // Du bout, la lecture repart du début : placé là par le curseur, Chromium s'y arrêtait aussitôt.
    if (length && el.currentTime >= length - 0.1) el.currentTime = 0;
    void el.play().catch(() => {});
  };
  const toggle = () => (media.current?.paused ? play() : media.current?.pause());

  /** La position a changé. Pendant la lecture, le curseur qui a le focus se tait : sinon, il parlerait chaque seconde. */
  const follow = () => {
    const el = media.current;
    if (!el || probing.current) return;
    setAt(el.currentTime);
    if (el.paused || (document.activeElement !== range.current && !dragging.current)) setSaid(el.currentTime);
  };
  const seek = (to: number) => {
    const el = media.current;
    if (!el || !length) return;
    el.currentTime = Math.min(length, Math.max(0, to));
    setAt(el.currentTime);
    setSaid(el.currentTime);
  };

  /** Fin de la recherche, durée trouvée ou non : la lecture reprend du début si elle était lancée. */
  const endProbe = () => {
    const el = media.current;
    const probe = probing.current;
    if (!el || !probe) return;
    probing.current = null;
    el.currentTime = 0;
    if (probe.resume) play();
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
      el.pause();
      el.currentTime = Number.MAX_SAFE_INTEGER;
    }
  };

  const onKeyDown = (e: KeyboardEvent) => {
    if (e.altKey || e.ctrlKey || e.metaKey || e.shiftKey) return;
    const now = media.current?.currentTime ?? 0;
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
    seek(dragging.current ? value : (media.current?.currentTime ?? 0) + value - said);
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

  return (
    <div className="media-player" role="group" aria-label={label}>
      <audio
        ref={media}
        src={src}
        autoPlay={autoPlay}
        onLoadedMetadata={measure}
        onDurationChange={measure}
        onTimeUpdate={follow}
        onSeeked={endProbe}
        onPlay={() => setPlaying(true)}
        onPause={() => {
          setPlaying(false);
          follow();
        }}
        onVolumeChange={(e) => setMuted(e.currentTarget.muted)}
        onError={onError}
      />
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
          onFocus={() => setSaid(media.current?.currentTime ?? 0)}
        />
      </span>
      {/* D’un bloc : quand la place manque, la durée et le son passent ensemble à la ligne. */}
      <span className="media-end">
        {/* La même chose que le curseur, qui la dit. */}
        <span className="media-time" aria-hidden="true">
          {length ? `${clock(at)} / ${clock(length)}` : clock(at)}
        </span>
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
      </span>
    </div>
  );
}
