// L'appel, du « Rejoindre » au départ : l'ordre des gestes, et le retour après une coupure.
// Rien ici ne touche à la page : `screen.ts` la dessine d'après cet état.

import { RoomEvent, type Room } from "livekit-client";
import { Devices, type Device } from "./devices";
import { EncryptionFailed } from "./encryption";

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
    /** Aboutit quand le salon n'a plus rien à recevoir de nos départs. */
    departed(): Promise<unknown>;
    inside(): boolean;
    others(): number;
  };
  keys: { knows(identity: string): boolean; renew(): void };
  /** Une salle chiffrée, connectée sous notre identité. `broken` : son chiffrement a lâché depuis. */
  connect(broken: () => void): Promise<Room>;
  /** Notre identité sur le serveur vidéo : `compte:appareil`. */
  identity: string;
  /** Redonne à une salle neuve les clés déjà reçues ; aboutit quand elles y sont. */
  resendKeys(): Promise<void>;
  /** Arrête les renvois de notre clé : nous quittons l'appel. */
  stopKeys(): void;
  /** Dit un fait à l'app, qui tient l'état de l'onglet. */
  tell(fact: "entre" | "quitte" | "micro", data?: Record<string, unknown>): void;
  changed(): void;
}

const LEFT: Phase = { name: "left" };
const UNENCRYPTED: Phase = { name: "lost", why: "Le chiffrement de l’appel ne fonctionne pas : l’appel est arrêté." };
/** Le temps laissé à notre présence et à notre clé pour arriver. */
const ENTRY_MS = 20_000;
/** Les attentes avant chaque retour au serveur vidéo : deux minutes en tout, environ. */
export const RETRY_MS = [0, 1_000, 2_000, 4_000, 8_000, 15_000, 15_000, 15_000, 15_000, 15_000, 15_000, 15_000];
/**
 * « Reconnexion… » ne dure pas plus, quoi que fassent le salon, la bibliothèque et nos essais :
 * au-delà, l'appel est dit perdu. Sans ce plafond, les essais de LiveKit puis les nôtres
 * s'ajoutent, et peuvent passer le quart d'heure.
 */
export const RECONNECT_MS = 180_000;
/** Au-delà, on n'attend plus le serveur pour dire qu'on part. */
const LEAVE_MS = 1_500;

/** Le système a refusé le micro ou la caméra à l'app. */
const denied = (error: unknown) => error instanceof Error && error.name === "NotAllowedError";
const DENIED: Record<Device, string> = {
  microphone:
    "Alpaga n’a pas accès au micro\u00a0: on ne vous entend pas. Autorisez-le dans les réglages du système, puis cliquez sur «\u00a0Ouvrir le micro\u00a0».",
  camera:
    "Alpaga n’a pas accès à la caméra\u00a0: on ne vous voit pas. Autorisez-la dans les réglages du système, puis cliquez sur «\u00a0Ouvrir la caméra\u00a0».",
};

const pause = (ms: number) => new Promise<void>((resolve) => setTimeout(resolve, ms));

/** Échoue si `what` n'a pas abouti à temps. */
function within(what: Promise<unknown>, ms: number): Promise<unknown> {
  let timer: ReturnType<typeof setTimeout> | undefined;
  const late = new Promise((_, reject) => (timer = setTimeout(() => reject(new Error("trop tard")), ms)));
  return Promise.race([what, late]).finally(() => clearTimeout(timer));
}

export class Call {
  phase: Phase = { name: "loading" };
  room?: Room;
  /** Le micro ou la caméra n'ont pas pu s'ouvrir. */
  problem = "";
  /** Ce qu'on veut envoyer, gardé d'une salle vidéo à la suivante. */
  readonly sending = { microphone: true, camera: false };
  /** Le micro et la caméra de la salle en cours. */
  private devices?: Devices;
  /** Court tant qu'on dit « Reconnexion… ». */
  private deadline?: ReturnType<typeof setTimeout>;
  /** La salle vidéo est là : ni coupée, ni en train de revenir. */
  private media = false;
  /** Change à chaque entrée et à chaque sortie : ce qui attendait l'ancienne s'arrête. */
  private turn = 0;
  /** Les départs en cours, jusqu'à ce que l'app les sache. */
  private leaving: Promise<void> = Promise.resolve();

  constructor(private readonly deps: CallDeps) {}

  ready(): void {
    this.set({ name: "ready" });
  }

  /** `wanted` : ce qui s'ouvre à l'entrée, comme les cases le disent. */
  async join(wanted: Readonly<Record<Device, boolean>> = { microphone: true, camera: false }): Promise<void> {
    if (!["ready", "left", "lost", "refused"].includes(this.phase.name)) return;
    const turn = ++this.turn;
    Object.assign(this.sending, wanted);
    this.problem = "";
    this.set({ name: "joining" });
    try {
      const started = Date.now();
      // Rien d'un départ d'avant ne doit toucher cette entrée : ni son « quitte » à l'app, ni
      // son retrait au salon.
      await this.leaving;
      await within(this.deps.presence.departed(), ENTRY_MS);
      if (turn !== this.turn) return;
      const room = await this.open(turn);
      if (!room) return;
      const entering = Date.now();
      this.deps.presence.enter();
      // La durée de chaque étape, pour le journal : la salle vidéo, puis, depuis l'entrée
      // écrite, notre présence et notre clé.
      let presence: number | undefined;
      let key: number | undefined;
      // Rien n'est publié avant notre clé, ni avant que le salon nous montre.
      for (let waited = 0; ; waited += 200) {
        if (this.deps.presence.inside()) presence ??= Date.now() - entering;
        if (this.deps.keys.knows(this.deps.identity)) key ??= Date.now() - entering;
        if (this.deps.keys.knows(this.deps.identity) && this.deps.presence.inside()) break;
        if (waited >= ENTRY_MS) throw new Error("entrée sans réponse");
        await pause(200);
        if (turn !== this.turn) return;
      }
      this.set({ name: "inside" });
      this.deps.tell("entre", { salle_ms: entering - started, presence_ms: presence, cle_ms: key });
      await this.publish();
    } catch (error) {
      const why: Phase = error instanceof EncryptionFailed ? UNENCRYPTED : { name: "lost", why: "L’appel n’a pas pu être rejoint." };
      if (turn === this.turn) await this.end(why);
    }
  }

  /** Éteint le micro et la caméra, puis quitte le salon et le serveur vidéo. */
  end(phase = LEFT): Promise<void> {
    if (this.phase.name === "loading") return Promise.resolve();
    ++this.turn;
    const room = this.room;
    this.closeDevices();
    this.room = undefined;
    this.media = false;
    this.set(phase);
    this.deps.stopKeys();
    this.deps.keys.renew();
    const gone = this.leave(room).catch(() => undefined);
    this.leaving = Promise.all([this.leaving, gone]).then(() => undefined);
    return this.leaving;
  }

  private async leave(room?: Room): Promise<void> {
    await this.deps.presence.leave(LEAVE_MS);
    await room?.disconnect(true).catch(() => undefined);
    this.deps.tell("quitte");
  }

  /** À relire souvent : ce que le salon et le serveur vidéo disent de nous. */
  check(): void {
    const { name } = this.phase;
    if (name !== "inside" && name !== "reconnecting") return;
    // LiveKit republie nos pistes après certaines coupures.
    if (this.devices?.clear()) return void this.end(UNENCRYPTED);
    this.resync();
    const inside = this.deps.presence.inside();
    if (inside && this.media) {
      if (name === "reconnecting") this.set({ name: "inside" });
    } else if (!inside && this.deps.presence.others() === 0) {
      void this.end({ name: "over" });
    } else if (name === "inside") {
      this.set({ name: "reconnecting" });
    }
  }

  async toggle(device: Device): Promise<void> {
    const { devices } = this;
    if (!devices || (this.phase.name !== "inside" && this.phase.name !== "reconnecting")) return;
    this.sending[device] = !this.sending[device];
    this.problem = "";
    await devices.apply(device).catch((error: unknown) => {
      if (devices !== this.devices) return;
      if (error instanceof EncryptionFailed) return void this.end(UNENCRYPTED);
      this.sending[device] = devices.sending(device);
      if (denied(error)) this.problem = DENIED[device];
      else this.problem = device === "microphone" ? "Le micro ne répond pas." : "La caméra ne répond pas.";
    });
    if (devices !== this.devices) return;
    if (device === "microphone") this.deps.tell("micro", { ouvert: this.sending.microphone });
    this.deps.changed();
  }

  /**
   * Une piste peut changer sans nous : le serveur vidéo la coupe ou la rouvre. Rouverte, elle est
   * recoupée ; coupée, les boutons le montrent. Dans les deux cas la page le dit.
   */
  private resync(): void {
    const { devices, sending } = this;
    if (!devices) return;
    for (const device of ["microphone", "camera"] as const) {
      const actual = devices.actual(device);
      if (actual === undefined || actual === sending[device]) continue;
      const mic = device === "microphone";
      if (actual) {
        this.problem = mic
          ? "Le micro s’est rouvert sans que vous le demandiez : il est recoupé."
          : "La caméra s’est rouverte sans que vous le demandiez : elle est recoupée.";
        void devices.apply(device).catch(() => undefined);
      } else {
        sending[device] = false;
        this.problem = mic ? "Le micro a été coupé sans que vous le demandiez." : "La caméra a été coupée sans que vous le demandiez.";
        if (mic) this.deps.tell("micro", { ouvert: false });
      }
      this.deps.changed();
    }
  }

  private closeDevices(): void {
    this.devices?.close();
    this.devices = undefined;
  }

  private set(phase: Phase): void {
    if (phase.name !== "reconnecting") {
      clearTimeout(this.deadline);
      this.deadline = undefined;
    } else {
      this.deadline ??= setTimeout(() => void this.end({ name: "lost", why: "La connexion à l’appel est perdue." }), RECONNECT_MS);
    }
    this.phase = phase;
    this.deps.changed();
  }

  private async open(turn: number): Promise<Room | undefined> {
    const room = await this.deps.connect(() => {
      // Le micro et la caméra d'abord : `end` les coupe avant toute attente.
      if (turn === this.turn) void this.end(UNENCRYPTED);
    });
    if (turn !== this.turn) {
      await room.disconnect(true).catch(() => undefined);
      return undefined;
    }
    this.room = room;
    this.devices = new Devices(room.localParticipant, this.sending);
    this.media = true;
    const here = () => turn === this.turn && this.room === room;
    room
      // Une piste passée en clair est masquée sans attendre la relecture suivante.
      .on(RoomEvent.ParticipantEncryptionStatusChanged, () => {
        if (!here()) return;
        this.check();
        this.deps.changed();
      })
      .on(RoomEvent.ActiveSpeakersChanged, () => {
        if (here()) this.deps.changed();
      })
      .on(RoomEvent.TrackMuted, () => {
        if (here()) this.check();
      })
      .on(RoomEvent.TrackUnmuted, () => {
        if (here()) this.check();
      })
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

  private async publish(): Promise<void> {
    const { devices, sending } = this;
    if (!devices) return;
    const failed: string[] = [];
    const refused: string[] = [];
    for (const [device, name] of [["microphone", "le micro"], ["camera", "la caméra"]] as const) {
      await devices.apply(device).catch((error: unknown) => {
        if (devices !== this.devices) return;
        if (error instanceof EncryptionFailed) return void this.end(UNENCRYPTED);
        sending[device] = false;
        if (denied(error)) refused.push(DENIED[device]);
        else failed.push(name);
      });
    }
    if (devices !== this.devices) return;
    if (failed.length) refused.push(`Impossible d’ouvrir ${failed.join(" ni ")}.`);
    if (refused.length) this.problem = refused.join(" ");
    this.deps.tell("micro", { ouvert: sending.microphone });
    this.deps.changed();
  }

  /** Le serveur vidéo nous a perdus : on y retourne, s'il reste quelqu'un dans l'appel. */
  private async comeBack(turn: number): Promise<void> {
    this.closeDevices();
    this.room = undefined;
    this.media = false;
    this.check();
    for (const wait of RETRY_MS) {
      await pause(wait);
      if (turn !== this.turn) return;
      if (this.deps.presence.others() === 0) return this.end({ name: "over" });
      let unencrypted = false;
      const room = await this.open(turn).catch((error: unknown) => {
        unencrypted = error instanceof EncryptionFailed;
        return undefined;
      });
      if (turn !== this.turn) return;
      // Réessayer n'y changerait rien.
      if (unencrypted) return this.end(UNENCRYPTED);
      if (!room) continue;
      // Avant notre clé courante, la salle neuve ne sait pas avec laquelle chiffrer.
      await this.deps.resendKeys();
      if (turn !== this.turn) return;
      await this.publish();
      this.check();
      return;
    }
    await this.end({ name: "lost", why: "La connexion au serveur vidéo est perdue." });
  }
}
