// Son des bannières, sur l'ordinateur (#993). Le moteur montre la bannière du système,
// muette, et demande à la page de jouer le son réglé : celui que la personne a choisi, ou
// le son d'Alpaga, fabriqué ici. Un bureau ne joue pas toujours le son qu'une bannière
// demande (Cinnamon l'ignore) : seul un son joué par Alpaga s'entend partout.
//
// Les sons se lisent depuis un `blob:`, seule source de médias que permet la CSP.

/** Taille maximale d'un son choisi, comme dans le moteur (`sound.rs`). */
export const MAX_SOUND_BYTES = 2 * 1024 * 1024;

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

let chime: Blob | null = null;
/** Le son choisi, une fois lu dans le moteur, avec son type. */
let chosen: Blob | null = null;

/** Le son choisi a changé : il sera relu dans le moteur au prochain son. */
export function forgetChosenSound() {
  chosen = null;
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
  if (chosen?.type !== custom) chosen = new Blob([await load()], { type: custom });
  return chosen;
}

/** Joue ce son au volume réglé ; rejetée si la webview ne peut pas le lire. */
export async function playBlob(blob: Blob, volume: number): Promise<void> {
  const level = audioVolume(volume);
  if (level === 0) return;
  const url = URL.createObjectURL(blob);
  const audio = new Audio(url);
  audio.volume = level;
  const release = () => URL.revokeObjectURL(url);
  audio.addEventListener("ended", release, { once: true });
  audio.addEventListener("error", release, { once: true });
  try {
    await audio.play();
  } catch (e) {
    release();
    throw e;
  }
}

/**
 * Vérifie que la webview sait lire ce fichier avant de le retenir : rejetée avec un
 * message pour la personne sinon.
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
    audio.addEventListener("loadedmetadata", () => done(), { once: true });
    audio.addEventListener("error", () => done(unreadable), { once: true });
    audio.preload = "metadata";
    audio.src = url;
  });
}
