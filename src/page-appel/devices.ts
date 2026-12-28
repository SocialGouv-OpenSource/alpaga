// Le micro et la caméra d'une salle vidéo. Après `close()`, rien ne s'ouvre, et ce qui s'ouvrait
// est arrêté dès qu'il arrive.
//
// La page crée les pistes elle-même, puis les publie. `setMicrophoneEnabled` de `livekit-client` ne
// rend la piste qu'une fois publiée : après un départ, l'appareil resterait ouvert, hors de portée.

import { Track, type LocalParticipant, type LocalTrack } from "livekit-client";
import { EncryptionFailed } from "./encryption";

export type Device = "microphone" | "camera";

const SOURCES: Record<Device, Track.Source> = { microphone: Track.Source.Microphone, camera: Track.Source.Camera };

export class Devices {
  private closed = false;
  /** Toutes les pistes ouvertes pour cette salle, publiées ou non. */
  private readonly tracks = new Set<LocalTrack>();
  private readonly running = new Map<Device, Promise<void>>();

  constructor(
    private readonly local: LocalParticipant,
    /** Ce qu'on veut envoyer, relu après chaque attente. */
    private readonly wanted: Readonly<Record<Device, boolean>>,
  ) {}

  /** Arrête tout, sans attendre le serveur. */
  close(): void {
    this.closed = true;
    for (const track of this.tracks) track.stop();
  }

  /** La piste est publiée et n'est pas coupée. */
  sending(device: Device): boolean {
    const publication = this.local.getTrackPublication(SOURCES[device]);
    return !!publication && !publication.isMuted;
  }

  /** Ce que la salle envoie vraiment ; rien à en dire sans piste publiée, ou pendant qu'on la règle. */
  actual(device: Device): boolean | undefined {
    if (this.closed || this.running.has(device) || !this.local.getTrackPublication(SOURCES[device])) return undefined;
    return this.sending(device);
  }

  /** Une de nos publications est annoncée en clair. */
  clear(): boolean {
    return Object.values(SOURCES).some((source) => this.local.getTrackPublication(source)?.isEncrypted === false);
  }

  /** Met un appareil dans l'état voulu. Un geste fait pendant une ouverture est repris à sa fin. */
  apply(device: Device): Promise<void> {
    let job = this.running.get(device);
    if (!job) {
      job = this.follow(device).finally(() => this.running.delete(device));
      this.running.set(device, job);
    }
    return job;
  }

  private async follow(device: Device): Promise<void> {
    if (this.closed) return;
    let track = this.local.getTrackPublication(SOURCES[device])?.track;
    if (!track) {
      if (!this.wanted[device]) return;
      [track] = await this.local.createTracks(device === "microphone" ? { audio: true } : { video: true });
      // Parti, ou coupé pendant l'ouverture : la piste n'est pas publiée.
      if (this.closed || !this.wanted[device]) return track.stop();
      this.tracks.add(track);
      try {
        await this.local.publishTrack(track);
      } catch (error) {
        track.stop();
        throw error;
      }
      // Le chiffrement est demandé à la salle, pas à la piste : on relit ce qui en est annoncé.
      if (this.clear()) {
        track.stop();
        throw new EncryptionFailed();
      }
    }
    for (;;) {
      if (this.closed) return track.stop();
      const on = this.wanted[device];
      await (on ? track.unmute() : track.mute());
      if (this.closed) return track.stop();
      if (on === this.wanted[device]) return;
    }
  }
}
