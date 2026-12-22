// Son des bannières, sous Linux (#993). Un bureau Linux ne joue pas toujours le son qu'une
// bannière demande (Cinnamon l'ignore) : le moteur montre la bannière sans son, puis demande à
// la page de jouer le son réglé, sauf si le bureau a supprimé la bannière. C'est celui que la
// personne a choisi, ou le son d'Alpaga, fabriqué ici. Sur Mac et Windows, la bannière garde le
// son du système.
//
// Les sons se lisent depuis un `blob:`, seule source de médias que permet la CSP.

import { hasVisibleText, stripBidiControls } from "./format";
import type { SoundCue } from "./types";

/** Taille maximale d'un son choisi, comme dans le moteur (`sound.rs`). */
export const MAX_SOUND_BYTES = 2 * 1024 * 1024;
/** Durée maximale d'un son choisi, en secondes : un son de notification est bref. */
export const MAX_SOUND_SECONDS = 10;
/** Longueur maximale du nom d'un son choisi, comme dans le moteur (`sound.rs`). */
const MAX_NAME = 100;

const RATE = 44_100;

/** Une note du son d'Alpaga : sa fréquence (Hz), son début et sa durée (s). */
const NOTES = [
  { frequency: 784, start: 0, length: 0.32 },
  { frequency: 1046.5, start: 0.12, length: 0.42 },
] as const;

/**
 * Le son d'Alpaga : deux notes brèves qui montent, comme une petite cloche, en WAV
 * (PCM 16 bits, mono). Chaque note a une attaque de 5 ms, sans clic, puis s'éteint ;
 * le son finit en silence.
 */
export function alpagaChime(): Uint8Array<ArrayBuffer> {
  const duration = Math.max(...NOTES.map((n) => n.start + n.length));
  const count = Math.round(duration * RATE);
  const samples = new Float64Array(count);
  for (const note of NOTES) {
    const first = Math.round(note.start * RATE);
    const length = Math.round(note.length * RATE);
    for (let i = 0; i < length && first + i < count; i++) {
      const t = i / RATE;
      const attack = Math.min(1, t / 0.005);
      // Décroissance exponentielle, ramenée à zéro en fin de note.
      const decay = Math.exp(-t * 9) * (1 - i / length);
      const tone =
        Math.sin(2 * Math.PI * note.frequency * t) + 0.25 * Math.sin(2 * Math.PI * 2 * note.frequency * t);
      samples[first + i] += attack * decay * tone;
    }
  }
  const peak = samples.reduce((max, s) => Math.max(max, Math.abs(s)), 0);
  const gain = 0.8 / peak;
  const wav = new DataView(new ArrayBuffer(44 + count * 2));
  const text = (offset: number, value: string) =>
    [...value].forEach((c, i) => wav.setUint8(offset + i, c.charCodeAt(0)));
  text(0, "RIFF");
  wav.setUint32(4, 36 + count * 2, true);
  text(8, "WAVE");
  text(12, "fmt ");
  wav.setUint32(16, 16, true);
  wav.setUint16(20, 1, true); // PCM
  wav.setUint16(22, 1, true); // mono
  wav.setUint32(24, RATE, true);
  wav.setUint32(28, RATE * 2, true);
  wav.setUint16(32, 2, true);
  wav.setUint16(34, 16, true);
  text(36, "data");
  wav.setUint32(40, count * 2, true);
  samples.forEach((s, i) => wav.setInt16(44 + i * 2, Math.round(s * gain * 32767), true));
  return new Uint8Array(wav.buffer);
}

/** Le volume réglé (0 à 100) pour un élément audio (0 à 1). */
export function audioVolume(volume: number): number {
  return Number.isFinite(volume) ? Math.min(1, Math.max(0, volume / 100)) : 0;
}

/**
 * Le nom d'un son choisi, tel que le moteur le garde (`readable_name`, `sound.rs`) : sur une
 * ligne, sans caractère de contrôle ni du sens d'écriture, coupé s'il est long ; sans rien de
 * lisible, « Son choisi ». Une moitié de caractère seule (nom de fichier sous Windows)
 * devient « � » : le JSON de l'envoi la refuserait.
 */
export function soundName(name: string): string {
  const clean = stripBidiControls(name)
    .replace(/\p{Cc}/gu, "")
    .replace(/[\uD800-\uDBFF](?![\uDC00-\uDFFF])|(?<![\uD800-\uDBFF])[\uDC00-\uDFFF]/g, "\uFFFD")
    .split(/\s+/)
    .filter(Boolean)
    .join(" ");
  const chars = [...clean];
  const cut = chars.length > MAX_NAME ? `${chars.slice(0, MAX_NAME - 1).join("")}…` : clean;
  return hasVisibleText(cut) ? cut : "Son choisi";
}

let chime: Blob | null = null;
/** Le son choisi, une fois lu dans le moteur, avec son type. */
let chosen: Blob | null = null;
/** Change à chaque nouveau son choisi : un chargement parti avant ne remplit pas le cache. */
let generation = 0;

/** Le son choisi a changé : il sera relu dans le moteur au prochain son. */
export function forgetChosenSound() {
  chosen = null;
  generation++;
}

/**
 * Le son à jouer : le son choisi (`custom`, son type), lu une fois dans le moteur par
 * `load`, ou le son d'Alpaga.
 */
export async function soundBlob(custom: string | null, load: () => Promise<ArrayBuffer>): Promise<Blob> {
  if (custom === null) {
    chime ??= new Blob([alpagaChime()], { type: "audio/wav" });
    return chime;
  }
  if (chosen?.type === custom) return chosen;
  const asked = generation;
  const blob = new Blob([await load()], { type: custom });
  // Un autre son a été choisi pendant la lecture : celui-ci est joué, sans être gardé.
  if (asked === generation) chosen = blob;
  return blob;
}

/** La lecture en cours : une nouvelle l'arrête, pour que deux sons ne se superposent pas. */
let playing: { audio: HTMLAudioElement; end: () => void; stopped: boolean } | null = null;

/** Arrête le son en cours, s'il y en a un. */
export function stopSound() {
  if (!playing) return;
  playing.stopped = true;
  playing.audio.pause();
  playing.end();
}

/** Joue ce son au volume réglé ; rejetée si la webview ne peut pas le lire. */
export async function playBlob(blob: Blob, volume: number): Promise<void> {
  stopSound();
  const level = audioVolume(volume);
  if (level === 0) return;
  const url = URL.createObjectURL(blob);
  const audio = new Audio(url);
  audio.volume = level;
  const current = {
    audio,
    stopped: false,
    end: () => {
      URL.revokeObjectURL(url);
      if (playing === current) playing = null;
    },
  };
  playing = current;
  audio.addEventListener("ended", current.end, { once: true });
  audio.addEventListener("error", current.end, { once: true });
  try {
    await audio.play();
  } catch (e) {
    current.end();
    // Arrêtée par la lecture suivante avant d'avoir commencé : ce n'est pas un échec.
    if (current.stopped) return;
    throw e;
  }
}

/** Le son d'une bannière (#993) : celui que le moteur demande, à son volume. */
export async function playCue(
  cue: SoundCue,
  load: () => Promise<ArrayBuffer>,
  play: (blob: Blob, volume: number) => Promise<void> = playBlob,
): Promise<void> {
  await play(await soundBlob(cue.custom, load), cue.volume);
}

/**
 * Vérifie que la webview sait lire ce fichier, et qu'il dure au plus
 * [`MAX_SOUND_SECONDS`], avant de le retenir : rejetée avec un message pour la personne
 * sinon.
 */
export function checkPlayable(blob: Blob): Promise<void> {
  return new Promise((resolve, reject) => {
    const url = URL.createObjectURL(blob);
    const audio = new Audio();
    const done = (error?: string) => {
      clearTimeout(timer);
      audio.removeAttribute("src");
      URL.revokeObjectURL(url);
      if (error) reject(new Error(error));
      else resolve();
    };
    const unreadable = "Alpaga ne sait pas lire ce fichier\u00a0: choisissez un son en MP3, OGG ou WAV.";
    const timer = setTimeout(() => done(unreadable), 10_000);
    audio.addEventListener(
      "loadedmetadata",
      () => {
        if (!Number.isFinite(audio.duration)) done(unreadable);
        else if (audio.duration > MAX_SOUND_SECONDS)
          done(`Ce son dure plus de ${MAX_SOUND_SECONDS}\u00a0s\u00a0: choisissez un son plus court.`);
        else done();
      },
      { once: true },
    );
    audio.addEventListener("error", () => done(unreadable), { once: true });
    audio.preload = "metadata";
    audio.src = url;
  });
}
