// Le PARC : écouter des ordres. La page n'ouvre le micro que si la coque l'accorde, et la
// coque le coupe sans lui demander : onglet passé derrière, fenêtre réduite, trois minutes
// sans ordre. Ici, on capte, on découpe en phrases, on envoie, et on suit ce que dit le moteur.

import { Phrases } from "./phrases.js";

/** Ce que dit la page quand c'est la personne qui a coupé. */
export const MICRO_COUPE = "Micro coupé.";

/** Le système refuse : où l'autoriser, avec les mots de ce système. */
const REFUSE = navigator.userAgent.includes("Windows")
  ? "Le micro est refusé. Autorisez-le pour les applications de bureau dans Paramètres, Confidentialité et sécurité, Microphone."
  : "Le micro est refusé. Autorisez Alpaga dans Réglages Système, Confidentialité et sécurité, Microphone.";

const envoyer = (genre, rang, contenu) => window.ipc.postMessage(JSON.stringify({ genre, rang, contenu }));

/** Des échantillons de 16 bits, en base 64. */
function enBase64(son) {
  const octets = new Uint8Array(son.buffer, son.byteOffset, son.byteLength);
  let texte = "";
  for (let i = 0; i < octets.length; i += 8192) texte += String.fromCharCode(...octets.subarray(i, i + 8192));
  return btoa(texte);
}

export class Ecoute {
  /**
   * `comprendre(texte)` rend ce que le texte a donné : `true` si un ordre a eu un effet,
   * sinon les rangs des produits à proposer pour une seconde lecture, ou `null`.
   * `libre()` : plus aucune phrase n'attend son texte.
   */
  constructor({ dire, montrer, comprendre, libre }) {
    Object.assign(this, { dire, montrer, comprendre, libre });
    this.etat = "ferme";
    /** Les phrases qui attendent leur texte, ou leur seconde lecture. */
    this.attendues = new Set();
    // Le numéro de l'écoute. Il part de l'heure : après un rechargement, il reste neuf.
    this.essai = Date.now();
    this.rang = 0;
    window.addEventListener("alpaga-voix", (e) => this.recevoir(e.detail));
  }

  basculer() {
    if (this.etat === "ferme") this.demander();
    else {
      envoyer("ecoute", 0, "fermer");
      this.quitter(MICRO_COUPE);
    }
  }

  /** La page ferme d'elle-même : ce qu'elle en dit doit survivre à un rechargement. */
  quitter(message, genre) {
    this.adieu = [message, genre];
    this.fermer(message, genre);
  }

  /**
   * La page s'est rechargée pendant qu'elle écoutait : la coque a coupé le micro. `raison` si
   * elle l'a déjà dite ; sinon la page la demande : elle a pu la manquer.
   */
  reprendre(raison) {
    this.reprise = true;
    if (raison) return this.recevoir({ etat: "coupe", raison });
    envoyer("ecoute", 0, "revenue");
    this.attendre("Alpaga a rechargé la page");
  }

  /**
   * La raison de la coque va venir : une seule phrase, dite une fois. Après trois secondes, la
   * page dit ce qu'elle sait ; la raison, si elle arrive plus tard, prend quand même sa place.
   */
  attendre(faute) {
    this.reprise = true;
    const essai = this.essai;
    setTimeout(() => this.reprise && essai === this.essai && this.dire(`Micro coupé\u00a0: ${faute}.`), 3000);
  }

  /** La piste s'est arrêtée toute seule : micro débranché, ou coupé par la coque. */
  perdre() {
    envoyer("ecoute", 0, "perdu");
    this.fermer(null);
    this.attendre("le micro ne répond plus");
  }

  demander() {
    this.essai += 1;
    this.reprise = false;
    this.adieu = null;
    this.changer("ouverture");
    this.dire("Préparation du micro…");
    try {
      // Dans le geste de la personne : plus tard, le navigateur refuserait.
      this.contexte = new AudioContext();
      void this.contexte.resume();
      envoyer("ecoute", this.essai, "ouvrir");
    } catch {
      this.fermer("Le micro n’est pas disponible ici.", "erreur");
    }
  }

  recevoir({ etat, raison, ecoute, rang, texte, seconde }) {
    if (etat === "refus") this.fermer(raison, "erreur");
    else if (etat === "coupe") {
      // Celle d'une écoute d'avant, arrivée tard, ne ferme pas celle qui est ouverte.
      if (this.etat !== "ferme" && ecoute !== this.essai) return;
      const dite = this.etat === "ferme" && !this.reprise;
      this.reprise = false;
      this.fermer(dite ? null : `Micro coupé\u00a0: ${raison}.`);
    }
    else if (etat === "pret" && this.etat === "ouverture") void this.ouvrir(this.essai);
    else if (etat === "texte" && this.etat === "ouvert") {
      this.attendues.delete(rang);
      this.lire(rang, texte, seconde);
      if (!this.attendues.size) this.libre();
    }
  }

  async ouvrir(essai) {
    try {
      const audio = { channelCount: 1, echoCancellation: true, noiseSuppression: true, autoGainControl: true };
      const flux = await navigator.mediaDevices.getUserMedia({ video: false, audio });
      if (essai !== this.essai) return flux.getTracks().forEach((piste) => piste.stop());
      this.flux = flux;
      await this.contexte.audioWorklet.addModule("capture.js");
      if (essai !== this.essai) return;
      const noeud = new AudioWorkletNode(this.contexte, "capture-parc");
      const phrases = new Phrases(this.contexte.sampleRate, (son) => {
        this.dire("Lecture de la phrase…");
        this.attendues.add(++this.rang);
        envoyer("phrase", this.rang, enBase64(son));
      });
      noeud.port.onmessage = (e) => {
        if (essai !== this.essai) return;
        const avant = phrases.commencee;
        this.montrer(this.etat, Math.min(1, phrases.pousser(e.data) * 10));
        if (phrases.commencee && !avant) this.dire("Je vous écoute…");
      };
      this.contexte.createMediaStreamSource(flux).connect(noeud);
      // La sortie est muette : rien ne revient dans les haut-parleurs.
      noeud.connect(this.contexte.destination);
      flux.getAudioTracks()[0].onended = () => essai === this.essai && this.perdre();
      this.changer("ouvert");
      this.dire("À l’écoute. Faites une courte pause après chaque ordre.");
    } catch (e) {
      if (essai !== this.essai) return;
      envoyer("ecoute", 0, "fermer");
      this.quitter(
        e.name === "NotAllowedError"
          ? REFUSE
          : "Aucun micro utilisable. Vérifiez votre entrée audio.",
        "erreur",
      );
    }
  }

  lire(rang, texte, seconde) {
    if (!texte.trim()) return this.dire("Je n’ai pas entendu d’ordre.", "erreur");
    const suite = this.comprendre(texte, seconde);
    if (suite === true) envoyer("ecoute", 0, "compris");
    else if (suite?.length && !seconde) {
      envoyer("relire", rang, suite.join(","));
      // Le moteur ne garde que la dernière phrase : une autre n'aura pas de seconde lecture.
      if (rang === this.rang) this.attendues.add(rang);
    }
  }

  fermer(message, genre) {
    this.essai += 1;
    this.flux?.getTracks().forEach((piste) => piste.stop());
    this.contexte?.close().catch(() => {});
    this.flux = this.contexte = null;
    this.changer("ferme");
    if (message) this.dire(message, genre);
    this.attendues.clear();
    this.libre();
  }

  changer(etat) {
    this.etat = etat;
    this.montrer(etat, 0);
  }
}
