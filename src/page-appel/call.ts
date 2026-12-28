// L'appel, du « Rejoindre » au départ : l'ordre des gestes, et le retour après une coupure.
// Rien ici ne touche à la page : `screen.ts` la dessine d'après cet état.

import { RoomEvent, type Room } from "livekit-client";

export type Phase =
  | { name: "loading" }
  | { name: "ready" }
  | { name: "joining" }
  | { name: "inside" }
  | { name: "reconnecting" }
  /** Parti de notre plein gré. */
  | { name: "left" }
  /** Il ne reste personne : on ne relance pas un appel. */
  | { name: "over" }
  | { name: "lost"; why: string }
  | { name: "refused"; why: string };

export interface CallDeps {
  presence: {
    enter(): void;
    leave(timeout: number): Promise<void>;
    inside(): boolean;
    others(): number;
  };
  keys: { knows(identity: string): boolean; forget(identity: string): void };
  /** Une salle chiffrée, connectée sous notre identité. */
  connect(): Promise<Room>;
  /** Notre identité sur le serveur vidéo : `compte:appareil`. */
  identity: string;
  /** Redonne à une salle neuve les clés déjà reçues. */
  resendKeys(): void;
  /** Dit un fait à l'app, qui tient l'état de l'onglet. */
  tell(fact: "entre" | "quitte" | "micro", data?: Record<string, unknown>): void;
  changed(): void;
}

/** Le temps laissé à notre présence et à notre clé pour arriver. */
const ENTRY_MS = 20_000;
/** Les attentes avant chaque retour au serveur vidéo : deux minutes en tout, environ. */
export const RETRY_MS = [0, 1_000, 2_000, 4_000, 8_000, 15_000, 15_000, 15_000, 15_000, 15_000, 15_000, 15_000];
/** Au-delà, on n'attend plus le serveur pour dire qu'on part. */
const LEAVE_MS = 1_500;

const pause = (ms: number) => new Promise<void>((resolve) => setTimeout(resolve, ms));

export class Call {
  phase: Phase = { name: "loading" };
  room?: Room;
  /** Le micro ou la caméra n'ont pas pu s'ouvrir. */
  problem = "";
  /** Ce qu'on veut envoyer, gardé d'une salle vidéo à la suivante. */
  readonly sending = { microphone: true, camera: true };
  /** La salle vidéo est là : ni coupée, ni en train de revenir. */
  private media = false;
  /** Change à chaque entrée et à chaque sortie : ce qui attendait l'ancienne s'arrête. */
  private turn = 0;

  constructor(private readonly deps: CallDeps) {}

  ready(): void {
    this.set({ name: "ready" });
  }

  async join(): Promise<void> {
    if (!["ready", "left", "lost", "refused"].includes(this.phase.name)) return;
    const turn = ++this.turn;
    this.sending.microphone = this.sending.camera = true;
    this.problem = "";
    this.set({ name: "joining" });
    try {
      const room = await this.open(turn);
      if (!room) return;
      this.deps.presence.enter();
      // Rien n'est publié avant notre clé, ni avant que le salon nous montre.
      for (let waited = 0; !(this.deps.keys.knows(this.deps.identity) && this.deps.presence.inside()); waited += 200) {
        if (waited >= ENTRY_MS) throw new Error("entrée sans réponse");
        await pause(200);
        if (turn !== this.turn) return;
      }
      this.set({ name: "inside" });
      this.deps.tell("entre");
      await this.publish(room);
    } catch {
      if (turn === this.turn) await this.end({ name: "lost", why: "L’appel n’a pas pu être rejoint." });
    }
  }

  /** Quitte le salon, puis le serveur vidéo : le micro et la caméra s'éteignent. */
  async end(phase: Phase = { name: "left" }): Promise<void> {
    if (this.phase.name === "loading") return;
    ++this.turn;
    const room = this.room;
    this.room = undefined;
    this.media = false;
    this.set(phase);
    await this.deps.presence.leave(LEAVE_MS);
    await room?.disconnect(true).catch(() => undefined);
    this.deps.keys.forget(this.deps.identity);
    this.deps.tell("quitte");
  }

  /** À relire souvent : ce que le salon et le serveur vidéo disent de nous. */
  check(): void {
    const { name } = this.phase;
    if (name !== "inside" && name !== "reconnecting") return;
    const inside = this.deps.presence.inside();
    if (inside && this.media) {
      if (name === "reconnecting") this.set({ name: "inside" });
    } else if (!inside && this.deps.presence.others() === 0) {
      void this.end({ name: "over" });
    } else if (name === "inside") {
      this.set({ name: "reconnecting" });
    }
  }

  async toggle(device: "microphone" | "camera"): Promise<void> {
    const local = this.room?.localParticipant;
    if (!local || (this.phase.name !== "inside" && this.phase.name !== "reconnecting")) return;
    const on = !this.sending[device];
    this.sending[device] = on;
    this.problem = "";
    await (device === "microphone" ? local.setMicrophoneEnabled(on) : local.setCameraEnabled(on)).catch(() => {
      this.sending[device] = !on;
      this.problem = device === "microphone" ? "Le micro ne répond pas." : "La caméra ne répond pas.";
    });
    if (device === "microphone") this.deps.tell("micro", { ouvert: this.sending.microphone });
    this.deps.changed();
  }

  private set(phase: Phase): void {
    this.phase = phase;
    this.deps.changed();
  }

  private async open(turn: number): Promise<Room | undefined> {
    const room = await this.deps.connect();
    if (turn !== this.turn) {
      await room.disconnect(true).catch(() => undefined);
      return undefined;
    }
    this.room = room;
    this.media = true;
    const here = () => turn === this.turn && this.room === room;
    room
      .on(RoomEvent.Reconnecting, () => {
        if (!here()) return;
        this.media = false;
        this.check();
      })
      .on(RoomEvent.Reconnected, () => {
        if (!here()) return;
        this.media = true;
        this.check();
      })
      .on(RoomEvent.Disconnected, () => {
        if (!here()) return;
        if (this.phase.name === "joining") void this.end({ name: "lost", why: "La connexion au serveur vidéo est perdue." });
        else void this.comeBack(turn);
      });
    return room;
  }

  private async publish(room: Room): Promise<void> {
    const failed: string[] = [];
    const local = room.localParticipant;
    const { sending } = this;
    if (sending.microphone)
      await local.setMicrophoneEnabled(true).catch(() => ((sending.microphone = false), failed.push("le micro")));
    if (sending.camera) await local.setCameraEnabled(true).catch(() => ((sending.camera = false), failed.push("la caméra")));
    if (failed.length) this.problem = `Impossible d’ouvrir ${failed.join(" ni ")}.`;
    this.deps.tell("micro", { ouvert: sending.microphone });
    this.deps.changed();
  }

  /** Le serveur vidéo nous a perdus : on y retourne, s'il reste quelqu'un dans l'appel. */
  private async comeBack(turn: number): Promise<void> {
    this.room = undefined;
    this.media = false;
    this.check();
    for (const wait of RETRY_MS) {
      await pause(wait);
      if (turn !== this.turn) return;
      if (this.deps.presence.others() === 0) return this.end({ name: "over" });
      const room = await this.open(turn).catch(() => undefined);
      if (turn !== this.turn) return;
      if (!room) continue;
      this.deps.resendKeys();
      await this.publish(room);
      this.check();
      return;
    }
    await this.end({ name: "lost", why: "La connexion au serveur vidéo est perdue." });
  }
}
