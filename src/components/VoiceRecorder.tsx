// Enregistrer un message vocal (#964), comme dans Element : le micro de la zone de saisie
// enregistre, puis on réécoute, on envoie ou on jette. Le micro n'est demandé qu'au clic :
// le moteur n'accorde que cette demande-là (`capture.rs`), et le système garde son accord.
// L'enregistrement reste dans la page jusqu'à l'envoi ; jeté, il n'est gardé nulle part.

import { useEffect, useRef, useState } from "react";
import { isTauri } from "../lib/links";
import { allowMicrophone, announce, microphoneDone, notify, sendVoice } from "../lib/store";
import { IS_MOBILE } from "../mobile/platform";
import { IconSend, IconTrash } from "./icons";

/** Au-delà, l'enregistrement s'arrête de lui-même, comme dans Element. */
export const VOICE_MAX_MS = 5 * 60 * 1000;
/**
 * L'enregistreur doit avoir démarré dans ce délai, micro compris : sinon le micro est coupé,
 * « Enregistrement impossible » s'affiche et la zone de saisie est rendue. Un démarrage
 * suspendu sans erreur ne doit jamais la bloquer.
 */
export const VOICE_START_MS = 5000;
/** Ce que dit l'enregistreur qui n'a pas démarré à temps. */
export const VOICE_NO_ANSWER = "Enregistrement impossible : le micro ne répond pas. Réessayez dans un instant.";
/** Points de l'onde envoyée, comme Element. */
const WAVEFORM_POINTS = 100;
/** Un relevé du niveau du son tous les… */
const LEVEL_EVERY = 100;

/**
 * Dans l'app, sur Mac seulement : le moteur n'accorde le micro que là (`capture.rs`). Sous
 * Windows, WebView2 garderait l'accord dans son profil ; sous Linux, wry n'active pas le
 * micro ; au téléphone, il attend ses réglages. Dans un navigateur (démo), c'est lui qui
 * demande le micro : il suffit qu'il sache enregistrer.
 */
export const canRecordVoice = () =>
  !IS_MOBILE &&
  (!isTauri() || /Mac/.test(navigator.platform)) &&
  typeof MediaRecorder !== "undefined" &&
  typeof navigator.mediaDevices?.getUserMedia === "function";

/** Le premier format que le navigateur sait enregistrer : Ogg Opus comme Element, sinon WebM, sinon MP4 (Mac). */
function recordingType(): string {
  return ["audio/ogg;codecs=opus", "audio/webm;codecs=opus", "audio/mp4"].find((t) => MediaRecorder.isTypeSupported(t)) ?? "";
}

/** Durée lisible : « 0:07 », « 2:15 ». */
export function voiceDuration(ms: number): string {
  const seconds = Math.floor(ms / 1000);
  return `${Math.floor(seconds / 60)}:${String(seconds % 60).padStart(2, "0")}`;
}

/** L'onde envoyée : `points` niveaux, de 0 à 1, rapportés au plus fort. */
export function waveform(levels: number[], points = WAVEFORM_POINTS): number[] {
  if (levels.length === 0) return [];
  const out = Array.from({ length: Math.min(points, levels.length) }, (_, i) => {
    const from = Math.floor((i * levels.length) / Math.min(points, levels.length));
    const to = Math.max(from + 1, Math.floor(((i + 1) * levels.length) / Math.min(points, levels.length)));
    return Math.max(...levels.slice(from, to));
  });
  const loudest = Math.max(...out);
  return loudest > 0 ? out.map((v) => Math.round((v / loudest) * 1000) / 1000) : out;
}

/** Ce qu'un refus du micro veut dire pour l'agent. */
function microphoneError(e: unknown): string {
  const name = e instanceof DOMException ? e.name : "";
  if (name === "NotAllowedError")
    return "Micro refusé. Sur Mac, autorisez Alpaga dans Réglages Système, Confidentialité et sécurité, Micro.";
  if (name === "NotFoundError") return "Aucun micro trouvé sur cet ordinateur.";
  return `Enregistrement impossible : ${e instanceof Error ? e.message : String(e)}`;
}

type Phase =
  | { kind: "starting" }
  | { kind: "recording"; started: number }
  | { kind: "recorded"; audio: Blob; url: string; duration: number; waveform: number[] }
  | { kind: "sending" };

interface Props {
  roomId: string;
  threadRoot: string | null;
  /** Envoyé, jeté ou refusé : la zone de saisie reprend la main. */
  onDone: () => void;
}

/** L'enregistreur, à la place des fichiers joints, au-dessus de la barre. Il commence à l'ouverture. */
export function VoiceRecorder({ roomId, threadRoot, onDone }: Props) {
  const [phase, setPhase] = useState<Phase>({ kind: "starting" });
  const [now, setNow] = useState(() => Date.now());
  const stopRef = useRef<() => void>(() => {});
  const first = useRef<HTMLButtonElement>(null);
  const done = useRef(onDone);
  done.current = onDone;

  useEffect(() => {
    let cancelled = false;
    let stream: MediaStream | null = null;
    let context: AudioContext | null = null;
    let recorder: MediaRecorder | null = null;
    let timer: number | undefined;
    // À chaque fin (arrêt, refus, sortie) : le micro est rendu, et le moteur retire son accord.
    const release = () => {
      window.clearInterval(timer);
      stream?.getTracks().forEach((t) => t.stop());
      void context?.close().catch(() => {});
      void microphoneDone();
    };
    // Pas démarré à temps : tout est arrêté, et la zone de saisie reprend la main.
    let live = false;
    const startup = window.setTimeout(() => {
      if (live || cancelled) return;
      cancelled = true;
      if (recorder?.state === "recording") recorder.stop();
      release();
      notify(VOICE_NO_ANSWER);
      done.current();
    }, VOICE_START_MS);
    void (async () => {
      try {
        await allowMicrophone();
        stream = await navigator.mediaDevices.getUserMedia({ audio: true });
      } catch (e) {
        release();
        if (!cancelled) {
          notify(microphoneError(e));
          done.current();
        }
        return;
      }
      if (cancelled) return release();
      // Un format refusé, un enregistreur qui ne démarre pas : le dire, et rendre la zone de
      // saisie, plutôt que de rester sur « Ouverture du micro… ».
      try {
        const type = recordingType();
        recorder = new MediaRecorder(stream, type ? { mimeType: type } : undefined);
        const chunks: Blob[] = [];
        const levels: number[] = [];
        // Le niveau du son, pour l'onde : la moyenne quadratique d'un court échantillon.
        context = new AudioContext();
        const analyser = context.createAnalyser();
        analyser.fftSize = 1024;
        context.createMediaStreamSource(stream).connect(analyser);
        const sample = new Uint8Array(analyser.fftSize);
        let started = Date.now();
        timer = window.setInterval(() => {
          analyser.getByteTimeDomainData(sample);
          let sum = 0;
          for (const v of sample) sum += ((v - 128) / 128) ** 2;
          levels.push(Math.sqrt(sum / sample.length));
          setNow(Date.now());
          if (Date.now() - started >= VOICE_MAX_MS) recorder?.stop();
        }, LEVEL_EVERY);
        recorder.ondataavailable = (e) => e.data.size > 0 && chunks.push(e.data);
        recorder.onstop = () => {
          const duration = Date.now() - started;
          release();
          if (cancelled) return;
          const audio = new Blob(chunks, { type: recorder?.mimeType || type || "audio/webm" });
          setPhase({ kind: "recorded", audio, url: URL.createObjectURL(audio), duration, waveform: waveform(levels) });
          announce(`Message vocal enregistré : ${voiceDuration(duration)}. Réécoutez-le, envoyez-le ou jetez-le.`);
        };
        stopRef.current = () => recorder?.state === "recording" && recorder.stop();
        // L'enregistrement n'est en cours qu'une fois que l'enregistreur le dit.
        recorder.onstart = () => {
          if (cancelled) return;
          live = true;
          window.clearTimeout(startup);
          started = Date.now();
          setPhase({ kind: "recording", started });
          announce("Enregistrement du message vocal en cours.");
        };
        recorder.start(250);
      } catch (e) {
        recorder = null;
        release();
        if (!cancelled) {
          notify(microphoneError(e));
          done.current();
        }
      }
    })();
    return () => {
      cancelled = true;
      window.clearTimeout(startup);
      if (recorder?.state === "recording") recorder.stop();
      release();
    };
  }, []);

  // L'adresse de l'enregistrement ne survit pas à l'enregistreur.
  const url = phase.kind === "recorded" ? phase.url : null;
  useEffect(() => () => void (url && URL.revokeObjectURL(url)), [url]);

  // Le focus suit l'étape : « Arrêter » pendant l'enregistrement, « Envoyer » après.
  useEffect(() => {
    if (phase.kind === "recording" || phase.kind === "recorded") first.current?.focus();
  }, [phase.kind]);

  const send = async () => {
    if (phase.kind !== "recorded") return;
    const { audio, duration, waveform: wave } = phase;
    setPhase({ kind: "sending" });
    const failure = await sendVoice(roomId, threadRoot, audio, duration, wave);
    if (failure) notify(failure);
    done.current();
  };

  return (
    <div className="voice-recorder" role="group" aria-label="Message vocal">
      {phase.kind === "starting" && <span className="voice-status">Ouverture du micro…</span>}
      {phase.kind === "recording" && (
        <>
          <span className="voice-dot" aria-hidden="true" />
          <span className="voice-status">
            Enregistrement <span className="voice-time">{voiceDuration(now - phase.started)}</span>
          </span>
          <span className="voice-grow" />
          <button type="button" className="btn btn-secondary btn-sm" onClick={() => done.current()}>
            <IconTrash size={14} />
            Jeter
          </button>
          <button ref={first} type="button" className="btn btn-primary btn-sm" onClick={() => stopRef.current()}>
            Arrêter
          </button>
        </>
      )}
      {phase.kind === "recorded" && (
        <>
          <audio className="voice-audio" controls src={phase.url} aria-label="Réécouter le message vocal" />
          {/* D’un bloc : dans une fenêtre étroite, tout passe sous le lecteur (#1484). */}
          <div className="voice-after">
            <span className="voice-time">{voiceDuration(phase.duration)}</span>
            <span className="voice-grow" />
            <button type="button" className="btn btn-secondary btn-sm" onClick={() => done.current()}>
              <IconTrash size={14} />
              Jeter
            </button>
            <button ref={first} type="button" className="btn btn-primary btn-sm" onClick={() => void send()}>
              <IconSend size={14} />
              Envoyer
            </button>
          </div>
        </>
      )}
      {phase.kind === "sending" && <span className="voice-status">Envoi du message vocal…</span>}
    </div>
  );
}
