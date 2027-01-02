// Ce que les deux serveurs vidéo du banc, le faux (`video.ts`) et le vrai (`livekit.ts`), regardent
// dans la page : ce qui est déchiffré, et ce qui sort d'un envoi.

import { createKeyMaterialFromBuffer, type BaseKeyProvider } from "livekit-client";
import { Keyring } from "../../src/page-appel/keys";
import { encryptedRoom as realRoom } from "../../src/page-appel/media";

export type Kind = "audio" | "video";

export interface Cryptor {
  handleSender(sender: RTCRtpSender, track: string): void;
  handleReceiver(receiver: RTCRtpReceiver, track: string, identity: string, codec: undefined, trailer: boolean, encrypted: boolean): Promise<void>;
  on(event: "encryptionError", listener: (error: Error) => void): void;
  setLocalParticipantCryptorEnabled(enabled: boolean): void;
}

// Une image d'une seule teinte et un son continu : rien n'est demandé à la machine.
const tint = new URLSearchParams(window.name.split("|")[1] ?? "").get("teinte") ?? "#808080";
let sound: AudioContext | undefined;

/** Une image d'une seule teinte, avec un repère qui bouge. */
function picture(colour: string, width: number, height: number): MediaStreamTrack {
  const canvas = Object.assign(document.createElement("canvas"), { width, height });
  const pen = canvas.getContext("2d")!;
  let turn = 0;
  setInterval(() => {
    pen.fillStyle = colour;
    pen.fillRect(0, 0, width, height);
    pen.fillStyle = "white";
    pen.fillRect((turn++ * 4) % width, 0, 6, 12);
  }, 40);
  return canvas.captureStream(25).getVideoTracks()[0];
}

/** Un écran partagé : jaune, et d'un autre format que les caméras. */
export const screenPicture = () => picture("#e0c000", 640, 400);

export function source(kind: Kind): MediaStreamTrack {
  if (kind === "video") return picture(tint, 320, 180);
  sound ??= new AudioContext();
  // Sans un geste, le navigateur garde la source muette.
  document.addEventListener("click", () => void sound?.resume());
  void sound.resume();
  const out = sound.createMediaStreamDestination();
  const note = sound.createOscillator();
  note.connect(out);
  note.start();
  return out.stream.getAudioTracks()[0];
}

/** Ce que le navigateur dit avoir rassemblé, sans attendre sans fin : WebKit ne le dit pas toujours. */
export const gathered = (pc: RTCPeerConnection) =>
  new Promise<string>((done) => {
    const look = () => pc.iceGatheringState === "complete" && done(pc.localDescription!.sdp);
    pc.addEventListener("icegatheringstatechange", look);
    setTimeout(() => done(pc.localDescription!.sdp), 1_500);
    look();
  });

/** Un geste ou un appel de la page relance le son. */
export function wake(): void {
  void sound?.resume();
}

/** Ce que le navigateur compte en sortie du déchiffrement, et la teinte vue au milieu. */
export async function measure(receivers: (RTCRtpReceiver | undefined)[]) {
  const counted = { packets: 0, images: 0, energy: 0, colour: "" };
  for (const receiver of receivers) {
    (await receiver?.getStats())?.forEach((line) => {
      if (line.type !== "inbound-rtp") return;
      if (line.kind === "video") {
        counted.images = line.framesDecoded ?? 0;
        counted.packets = line.packetsReceived ?? 0;
      } else counted.energy = line.totalAudioEnergy ?? 0;
    });
  }
  const track = receivers.find((receiver) => receiver?.track.kind === "video")?.track;
  const video = [...document.querySelectorAll("video")].find(
    (element) => track && (element.srcObject as MediaStream | null)?.getTracks().includes(track),
  );
  const seen = video && middle(video);
  if (seen) {
    const [r, g, b] = seen;
    counted.colour = r + g + b < 60 ? "rien" : r > g && r > b ? "rouge" : g > b ? "verte" : "bleue";
  }
  return counted;
}

/** La couleur au milieu de l'image, s'il y en a une. */
export function middle(video: HTMLVideoElement): number[] | undefined {
  if (!video.videoWidth) return undefined;
  const pen = Object.assign(document.createElement("canvas"), { width: 1, height: 1 }).getContext("2d")!;
  pen.drawImage(video, video.videoWidth / 2, video.videoHeight / 2, 1, 1, 0, 0, 1, 1);
  return [...pen.getImageData(0, 0, 1, 1).data.slice(0, 3)];
}

/** Range de fausses clés à la place de celles de ce participant : ce qu'il envoie ne doit plus se lire. */
export async function spoil(provider: BaseKeyProvider, identity: string): Promise<void> {
  const keys = provider as unknown as {
    getKeys(): { participantIdentity?: string; keyIndex?: number }[];
    onSetEncryptionKey(key: CryptoKey, identity: string, index?: number): void;
  };
  for (const info of [...keys.getKeys()]) {
    if (info.participantIdentity !== identity) continue;
    const random = crypto.getRandomValues(new Uint8Array(32)).buffer;
    keys.onSetEncryptionKey(await createKeyMaterialFromBuffer(random), identity, info.keyIndex);
  }
}

/** Cette couleur est la teinte, à la compression près. */
export function isTint(colour: number[], wanted: string): boolean {
  return [1, 3, 5].every((at, index) => Math.abs(colour[index] - Number.parseInt(wanted.slice(at, at + 2), 16)) < 40);
}

/**
 * Ce qui sort d'un envoi chiffré, lu par un récepteur qui ne déchiffre rien : d'abord sans clé,
 * puis avec. Le trousseau, la salle et le fil de chiffrement sont ceux de la page.
 */
async function wire() {
  const keys = new Keyring();
  const { room: real, stop } = await realRoom(keys);
  const inside = real as unknown as { slots: { e2eeManager: Cryptor }; localParticipant: { identity: string } };
  const cryptor = inside.slots.e2eeManager;
  inside.localParticipant.identity = "seul";
  cryptor.setLocalParticipantCryptorEnabled(true);
  const sending = new RTCPeerConnection({ encodedInsertableStreams: true } as RTCConfiguration);
  const receiving = new RTCPeerConnection();
  let receiver: RTCRtpReceiver | undefined;
  receiving.ontrack = (event) => (receiver = event.receiver);
  const track = source("video");
  const sender = sending.addTransceiver(track, { direction: "sendonly" }).sender;
  cryptor.handleSender(sender, "epreuve");
  await sending.setLocalDescription(await sending.createOffer());
  await receiving.setRemoteDescription({ type: "offer", sdp: await gathered(sending) });
  await receiving.setLocalDescription(await receiving.createAnswer());
  await sending.setRemoteDescription({ type: "answer", sdp: await gathered(receiving) });
  const video = Object.assign(document.createElement("video"), { muted: true, playsInline: true, autoplay: true });
  video.srcObject = new MediaStream([receiver!.track]);
  document.body.append(video);
  void video.play().catch(() => undefined);
  const count = async () => {
    const seen = { connected: receiving.connectionState === "connected", packets: 0, clear: false };
    (await receiver!.getStats()).forEach((line) => {
      if (line.type === "inbound-rtp") seen.packets = line.packetsReceived ?? 0;
    });
    const colour = middle(video);
    // La teinte d'origine, à la compression près : l'image serait lisible.
    if (colour) seen.clear = isTint(colour, tint);
    return seen;
  };
  const wait = () => new Promise((done) => setTimeout(done, 3_000));
  await wait();
  const without = await count();
  await keys.receive(crypto.getRandomValues(new Uint8Array(32)), 0, "seul");
  await wait();
  const withKey = await count();
  sending.close();
  receiving.close();
  video.remove();
  stop();
  return { without, withKey };
}
(window as unknown as { epreuve: typeof wire }).epreuve = wire;
