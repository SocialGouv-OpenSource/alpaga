// La jonction entre les clés de l'appel, que matrix-js-sdk échange, et le chiffrement du son et
// de l'image, que livekit-client fait.
//
// Écrit d'après la proposition MSC4195, « End-to-end encryption » :
// - la clé reçue (32 octets) est la matière brute de la dérivation HKDF de LiveKit, pas un mot de
//   passe : `createKeyMaterialFromBuffer`, jamais `createKeyMaterialFromString` (PBKDF2) ;
// - clé de chiffrement de 128 bits, sel « LKFrameEncryptionKey » ;
// - un trousseau de 256 places, car l'index va de 0 à 255. LiveKit en a 16 par défaut : la clé
//   d'index 16 prendrait la place de la clé 0 ;
// - rangée sous l'identité LiveKit de qui l'a envoyée, que matrix-js-sdk calcule.

import { BaseKeyProvider, createKeyMaterialFromBuffer } from "livekit-client";
import { MatrixRTCSessionEvent, type MatrixRTCSession } from "matrix-js-sdk/lib/matrixrtc/index";

export class CallKeys extends BaseKeyProvider {
  /** Les identités dont une clé est rangée. */
  private readonly known = new Set<string>();
  /** Une clé à la fois : deux clés du même participant gardent leur ordre d'arrivée. */
  private queue: Promise<void> = Promise.resolve();

  constructor() {
    super({
      sharedKey: false,
      keySize: 128,
      keyringSize: 256,
      ratchetSalt: "LKFrameEncryptionKey",
      // Matrix distribue une nouvelle clé, il ne fait pas avancer l'ancienne. Et une clé n'est
      // jamais écartée pour de bon : quelques images perdues n'éteignent pas un participant.
      ratchetWindowSize: 0,
      failureTolerance: -1,
    });
  }

  /** Range chaque clé de l'appel, la nôtre comprise. À faire avant d'entrer. */
  follow(session: MatrixRTCSession): void {
    session.on(MatrixRTCSessionEvent.EncryptionKeyChanged, (key, index, _member, identity) => {
      void this.receive(key, index, identity);
    });
  }

  receive(key: Uint8Array, index: number, identity: string): Promise<void> {
    // Une copie : le tampon d'origine peut être plus grand que la clé.
    const bytes = new Uint8Array(key).buffer;
    this.queue = this.queue
      .then(async () => {
        this.onSetEncryptionKey(await createKeyMaterialFromBuffer(bytes), identity, index);
        this.known.add(identity);
      })
      // Une clé illisible n'arrête pas les suivantes.
      .catch(() => undefined);
    return this.queue;
  }

  /** Aboutit quand les clés déjà reçues sont rangées. */
  settled(): Promise<void> {
    return this.queue;
  }

  knows(identity: string): boolean {
    return this.known.has(identity);
  }

  /** Quitter l'appel : la prochaine entrée attend notre nouvelle clé avant de rien publier. */
  forget(identity: string): void {
    this.known.delete(identity);
  }
}
