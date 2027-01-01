// La page : ce qu'elle montre de l'appel. Tout texte venu d'ailleurs passe par `textContent`.

import { Track, type Participant } from "livekit-client";
import type { MatrixRTCSession } from "matrix-js-sdk/lib/matrixrtc/index";
import type { Call, Phase } from "./call";
import { withoutTrailingSlashes, type Settings } from "./settings";

const BUTTONS = ["join", "microphone", "camera", "sound", "leave"] as const;

export function say(phase: Phase): string {
  switch (phase.name) {
    case "loading":
      return "Chargement…";
    case "ready":
      return "Prêt. « Rejoindre » ouvre le micro et la caméra.";
    case "joining":
      return "Connexion à l’appel…";
    case "inside":
      return "Vous êtes dans l’appel.";
    case "reconnecting":
      return "Reconnexion…";
    case "left":
      return "Vous avez quitté l’appel.";
    case "over":
      return "L’appel est terminé. Vous pouvez fermer l’onglet.";
    case "lost":
      return `${phase.why} Vous n’êtes plus dans l’appel.`;
    case "refused":
      return `${phase.why} Vous n’êtes pas dans l’appel.`;
  }
}

interface Shown {
  participants: () => MatrixRTCSession["memberships"];
  nameOf: (user: string) => string | undefined;
  settings: Settings;
  service: string;
  knows: (identity: string) => boolean;
}

export class Screen {
  private readonly tiles = new Map<string, HTMLLIElement>();
  /** La piste que joue chaque élément, pour l'en détacher. */
  private readonly playing = new WeakMap<HTMLMediaElement, { detach(element: HTMLMediaElement): unknown }>();

  constructor(
    private readonly page: Document,
    private readonly call: Call,
    private readonly shown: Shown,
  ) {
    this.button("join").onclick = () => void call.join();
    this.button("leave").onclick = () => void call.end();
    this.button("microphone").onclick = () => void call.toggle("microphone");
    this.button("camera").onclick = () => void call.toggle("camera");
    this.button("sound").onclick = () => this.startSound();
    // Un clic débloque le son que le navigateur retient.
    page.addEventListener("click", () => this.startSound());
  }

  render(): void {
    const { phase, room, sending, problem } = this.call;
    const inCall = phase.name === "inside" || phase.name === "reconnecting";
    const parted = phase.name === "left" || phase.name === "lost" || phase.name === "refused";
    // Sans personne dans l'appel, on n'y retourne pas : ce serait en lancer un autre.
    const nobody = parted && this.others() === 0;
    const again = parted && !nobody;
    // Parti d'un appel que plus personne ne tient, il est terminé.
    this.text("status", say(nobody && phase.name === "left" ? { name: "over" } : phase));
    this.text("problem", problem);
    const visible: Record<(typeof BUTTONS)[number], boolean> = {
      join: phase.name === "ready" || again,
      microphone: inCall,
      camera: inCall,
      sound: inCall && !!room && !room.canPlaybackAudio,
      leave: inCall || phase.name === "joining",
    };
    const focused = this.page.activeElement;
    for (const id of BUTTONS) this.button(id).hidden = !visible[id];
    this.button("join").textContent = again ? "Rejoindre à nouveau" : "Rejoindre";
    this.button("microphone").textContent = sending.microphone ? "Couper le micro" : "Ouvrir le micro";
    this.button("camera").textContent = sending.camera ? "Couper la caméra" : "Ouvrir la caméra";
    // Un bouton qui disparaît emporte le clavier avec lui : il passe au premier qui reste.
    if (focused instanceof HTMLButtonElement && focused.hidden) {
      const next = BUTTONS.find((id) => visible[id]);
      if (next) this.button(next).focus();
    }
    this.renderTiles(inCall || phase.name === "joining");
  }

  /** Les autres présences de l'appel, vues du salon. */
  private others(): number {
    const { user, device } = this.shown.settings;
    return this.shown.participants().filter((member) => !(member.userId === user && member.deviceId === device)).length;
  }

  private renderTiles(inCall: boolean): void {
    const room = inCall ? this.call.room : undefined;
    const { user, device } = this.shown.settings;
    const present = new Set<string>();
    if (room?.localParticipant.identity) {
      const local = room.localParticipant;
      present.add(local.identity);
      this.tile(local.identity, "Vous", this.media(local), local);
    }
    for (const member of inCall ? this.shown.participants() : []) {
      if (member.userId === user && member.deviceId === device) continue;
      const identities = member.backendIdentities;
      const participant = identities.map((id) => room?.getParticipantByIdentity(id)).find(Boolean);
      const identity = participant?.identity ?? identities[0] ?? `${member.userId}:${member.deviceId}`;
      present.add(identity);
      const transport = member.getTransport() as { livekit_service_url?: string } | undefined;
      const service = transport?.livekit_service_url && withoutTrailingSlashes(transport.livekit_service_url);
      let state: string;
      if (service !== undefined && service !== withoutTrailingSlashes(this.shown.service)) {
        state = "Sur un autre serveur vidéo : vous ne vous voyez pas.";
      } else if (!participant) state = "Connexion…";
      else if (!this.shown.knows(identity)) state = "En attente de sa clé de chiffrement…";
      else state = this.media(participant);
      const name = this.shown.nameOf(member.userId!) ?? "Participant";
      this.tile(identity, name, state, participant);
    }
    for (const [identity, tile] of this.tiles) {
      if (present.has(identity)) continue;
      tile.querySelectorAll<HTMLMediaElement>("video, audio").forEach((element) => this.drop(element));
      tile.remove();
      this.tiles.delete(identity);
    }
  }

  /** Ce qu'on dit du son et de l'image d'un participant. */
  private media(participant: Participant): string {
    if (unencrypted(participant)) return "Son et image non chiffrés : masqués.";
    const open = (source: Track.Source) =>
      [...participant.trackPublications.values()].some((publication) => publication.source === source && !publication.isMuted);
    const closed = [
      open(Track.Source.Microphone) ? "" : "micro coupé",
      open(Track.Source.Camera) ? "" : "caméra coupée",
    ].filter(Boolean);
    const said = closed.join(", ");
    return said && said[0].toUpperCase() + said.slice(1);
  }

  private tile(identity: string, name: string, state: string, participant?: Participant): void {
    let tile = this.tiles.get(identity);
    if (!tile) {
      tile = this.page.createElement("li");
      tile.className = "participant";
      tile.append(this.page.createElement("p"), this.page.createElement("p"));
      this.page.getElementById("participants")!.append(tile);
      this.tiles.set(identity, tile);
    }
    const [who, what] = tile.querySelectorAll("p");
    if (who.textContent !== name) who.textContent = name;
    if (what.textContent !== state) what.textContent = state;
    this.attach(tile, participant);
  }

  /** Une piste en clair n'est jamais montrée ni jouée. */
  private attach(tile: HTMLElement, participant?: Participant): void {
    const wanted =
      participant && !unencrypted(participant)
        ? [...participant.trackPublications.values()].flatMap((publication) =>
            publication.track && !publication.isMuted ? [publication.track] : [],
          )
        : [];
    const elements = [...tile.querySelectorAll<HTMLMediaElement>("video, audio")];
    for (const element of elements) {
      if (!wanted.some((track) => track.sid === element.dataset.track)) this.drop(element);
    }
    for (const track of wanted) {
      // Notre propre son ne se rejoue pas.
      if (participant!.isLocal && track.source === Track.Source.Microphone) continue;
      if (elements.some((element) => element.dataset.track === track.sid)) continue;
      const element = track.attach();
      element.dataset.track = track.sid ?? "";
      this.playing.set(element, track);
      if (participant!.isLocal) element.muted = true;
      tile.prepend(element);
    }
  }

  /**
   * Retiré de la page sans être détaché, un élément resterait à sa piste, que « startAudio »
   * relance à chaque clic : un son masqué reprendrait.
   */
  private drop(element: HTMLMediaElement): void {
    this.playing.get(element)?.detach(element);
    element.remove();
  }

  private startSound(): void {
    void this.call.room?.startAudio().catch(() => undefined);
  }

  private button(id: (typeof BUTTONS)[number]): HTMLButtonElement {
    return this.page.getElementById(id) as HTMLButtonElement;
  }

  private text(id: string, said: string): void {
    const element = this.page.getElementById(id)!;
    // Réécrit, un texte serait annoncé à nouveau.
    if (element.textContent !== said) element.textContent = said;
  }
}

function unencrypted(participant: Participant): boolean {
  return [...participant.trackPublications.values()].some((publication) => !publication.isEncrypted);
}
