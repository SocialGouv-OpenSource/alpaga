// Notre présence dans l'appel. matrix-js-sdk la tient ; si elle y renonce, on rentre à nouveau,
// sauf quand le moteur a refusé, ou quand il ne reste personne.

import { MatrixRTCSessionEvent, type MatrixRTCSession } from "matrix-js-sdk/lib/matrixrtc/index";
import { OVER, refusalOf } from "./network";
import type { Settings } from "./settings";

export interface PresenceEvents {
  /** Le moteur a refusé une entrée : on ne la redemande pas. */
  refused(why: string): void;
  /** La présence s'est arrêtée et il ne reste personne dans l'appel. */
  nobody(): void;
  /** Trop d'arrêts de suite. */
  gaveUp(): void;
}

/** Rentrées permises en une minute. */
const AGAIN = 5;

export class Presence {
  private wanted = false;
  private tries: number[] = [];
  private timer?: ReturnType<typeof setTimeout>;
  /** Le salon nous a montrés dans l'appel depuis cette entrée. */
  private shown = false;
  /** La fin de tous les départs demandés à la session. */
  private departure: Promise<unknown> = Promise.resolve();

  constructor(
    private readonly session: MatrixRTCSession,
    private readonly settings: Settings,
    /** Écrit la présence (`writePresence`). */
    private readonly write: () => void,
    private readonly events: PresenceEvents,
  ) {
    session.on(MatrixRTCSessionEvent.MembershipManagerError, (error) => this.stopped(error));
    session.on(MatrixRTCSessionEvent.MembershipsChanged, () => this.changed());
  }

  enter(): void {
    this.wanted = true;
    this.shown = false;
    this.tries = [];
    this.write();
  }

  /** `timeout` : au-delà, on n'attend plus le serveur ; le départ programmé nous retirera. */
  async leave(timeout: number): Promise<void> {
    this.wanted = false;
    clearTimeout(this.timer);
    let timer: ReturnType<typeof setTimeout> | undefined;
    const late = new Promise<void>((resolve) => (timer = setTimeout(resolve, timeout)));
    await Promise.race([this.quit(), late]);
    clearTimeout(timer);
  }

  /** Aboutit quand le salon n'a plus rien à recevoir de nos départs. */
  departed(): Promise<unknown> {
    return this.departure;
  }

  /** Sans délai : la session rendrait la main alors que le retrait court encore. */
  private quit(): Promise<unknown> {
    this.departure = Promise.all([this.departure, this.session.leave().catch(() => undefined)]);
    return this.departure;
  }

  /** Le salon nous montre dans l'appel : ce qu'il dit, et non ce que la page croit. */
  inside(): boolean {
    const { user, device } = this.settings;
    const seen = this.session.memberships.some((member) => member.userId === user && member.deviceId === device);
    return this.wanted && seen && this.session.isJoined() && !this.session.probablyLeft;
  }

  /** Les autres présences de l'appel, vues du salon. */
  others(): number {
    const { user, device } = this.settings;
    return this.session.memberships.filter((member) => !(member.userId === user && member.deviceId === device)).length;
  }

  /**
   * Retirés du salon alors qu'il n'y reste personne : l'appel est fini. matrix-js-sdk nous y
   * remettrait aussitôt, ce qui en lancerait un autre, et le moteur fermerait l'onglet sans un mot.
   * Elle nous prévient avant de le faire : quitter ici l'en empêche.
   */
  private changed(): void {
    if (!this.wanted) return;
    const { user, device } = this.settings;
    if (this.session.memberships.some((member) => member.userId === user && member.deviceId === device)) {
      this.shown = true;
    } else if (this.shown && this.others() === 0) {
      this.wanted = false;
      clearTimeout(this.timer);
      void this.quit();
      this.events.nobody();
    }
  }

  private stopped(error: unknown): void {
    // La gestion des clés s'arrête avec la présence : sans cela, l'ancienne écouterait encore.
    void this.quit();
    if (!this.wanted) return;
    const why = refusalOf(error);
    if (why || this.others() === 0) {
      this.wanted = false;
      // Un appel terminé n'est pas un refus à montrer.
      if (why && why !== OVER) this.events.refused(why);
      else this.events.nobody();
      return;
    }
    const now = Date.now();
    this.tries = [...this.tries.filter((at) => now - at < 60_000), now];
    if (this.tries.length > AGAIN) {
      this.wanted = false;
      this.events.gaveUp();
      return;
    }
    this.timer = setTimeout(() => this.wanted && this.write(), this.tries.length * 1_000);
  }
}
