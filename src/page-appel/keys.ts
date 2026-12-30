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

/** L'index d'une clé va de 0 à 255. */
const KEYRING = 256;
/** La taille d'une clé d'appel, telle que matrix-js-sdk la tire. */
const KEY_BYTES = 32;
/** Les écarts gardés, au plus : l'appareil qu'ils nomment est celui que le message annonce. */
const DISCARDS = 256;
/** La taille d'un identifiant Matrix, au plus. */
const ID_LENGTH = 255;

/** Le trousseau d'une entrée dans l'appel : celui que LiveKit lit. */
export class Keyring extends BaseKeyProvider {
  /** Les identités dont une clé est rangée. */
  private readonly known = new Set<string>();
  /** Une clé à la fois : deux clés du même participant gardent leur ordre d'arrivée. */
  private queue: Promise<void> = Promise.resolve();

  constructor() {
    super({
      sharedKey: false,
      keySize: 128,
      keyringSize: KEYRING,
      ratchetSalt: "LKFrameEncryptionKey",
      // Matrix distribue une nouvelle clé, il ne fait pas avancer l'ancienne. Et une clé n'est
      // jamais écartée pour de bon : quelques images perdues n'éteignent pas un participant.
      ratchetWindowSize: 0,
      failureTolerance: -1,
    });
  }

  receive(key: Uint8Array, index: number, identity: string): Promise<void> {
    // Chaque index de plus est une entrée de plus dans le trousseau, qui n'a pas de limite à lui.
    if (!Number.isInteger(index) || index < 0 || index >= KEYRING || key.length !== KEY_BYTES) return this.queue;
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
}

/** Les motifs que le moteur dit d'une clé écartée : la liste est fermée. */
export type Discard = "non_verifie" | "ecartee";

/**
 * Les clés de l'appel, un trousseau neuf par entrée : LiveKit ne sait pas en retirer une, et
 * redonne toutes celles d'un trousseau à chaque salle. D'une salle à la suivante après une
 * coupure, c'est le même.
 */
export class CallKeys {
  ring = new Keyring();
  /** Notre présence en cours, telle que la page l'a écrite. */
  private own?: object;
  /** Les appareils dont le moteur a écarté une clé, et pourquoi. */
  private readonly discards = new Map<string, Discard>();
  /**
   * Les clés déjà reçues : l'objet même, que la bibliothèque redonne quand elle redit une clé à
   * une salle neuve (matrix-js-sdk 45.4.0). Rien de la clé n'est recopié.
   */
  private seen = new WeakSet<Uint8Array>();

  constructor(private readonly identity: string) {}

  /** Range chaque clé de l'appel, la nôtre comprise. À faire avant d'entrer. */
  follow(session: MatrixRTCSession): void {
    session.on(MatrixRTCSessionEvent.EncryptionKeyChanged, (key, index, member, identity) => {
      // Une clé jamais vue de cet appareil clôt son écart ; une clé redite à une salle neuve, non.
      if (!this.seen.has(key)) {
        this.seen.add(key);
        this.discards.delete(`${member.userId} ${member.deviceId}`);
      }
      // Un envoi d'une présence quittée peut aboutir après coup : sa clé, que les autres
      // n'attendent plus, ne doit ni compter comme la nôtre ni servir à chiffrer.
      if (identity === this.identity && (member as object) !== this.own) return;
      void this.ring.receive(key, index, identity);
    });
  }

  /** Une présence est écrite : nos clés viennent d'elle désormais. */
  entering(own: object): void {
    this.own = own;
  }

  knows(identity: string): boolean {
    return this.ring.knows(identity);
  }

  discard(user: string, device: string, why: unknown): void {
    if (user.length > ID_LENGTH || device.length > ID_LENGTH) return;
    const of = `${user} ${device}`;
    // Reposé à la fin : les plus anciens partent d'abord.
    this.discards.delete(of);
    this.discards.set(of, why === "non_verifie" ? why : "ecartee");
    if (this.discards.size > DISCARDS) this.discards.delete(this.discards.keys().next().value!);
  }

  discarded(user: string, device: string): Discard | undefined {
    return this.discards.get(`${user} ${device}`);
  }

  settled(): Promise<void> {
    return this.ring.settled();
  }

  /** Quitter l'appel : la prochaine entrée attend notre nouvelle clé avant de rien publier. */
  renew(): void {
    this.ring = new Keyring();
    this.own = undefined;
    this.discards.clear();
    this.seen = new WeakSet();
  }
}
