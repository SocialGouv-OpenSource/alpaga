// Parcours d'essai de la source (branche jetable) : les trois serveurs que l'app rencontre, sur
// cette seule machine. Tout y est inventé : clé, produits, compte.
//
//   grist()  un Grist en https, qui compte ce qui lui arrive et regarde si la clé est la bonne ;
//   proxy()  un proxy de système, qui relaie et cherche la clé et l'adresse dans ce qu'il voit ;
//   matrix() un serveur Matrix réduit à une connexion, une synchronisation vide, une déconnexion.
//
// Aucun n'écoute ailleurs que sur 127.0.0.1, et aucun n'écrit la clé : ils disent « bonne »,
// « autre » ou « absente ».

import { randomBytes } from "node:crypto";
import http from "node:http";
import https from "node:https";
import net from "node:net";

const ICI = "127.0.0.1";
const ecouter = (serveur, port) =>
  new Promise((dit, echoue) => {
    serveur.once("error", echoue);
    serveur.listen(port, ICI, () => dit(serveur.address().port));
  });

/** Ferme un serveur et coupe ce qui est ouvert : une connexion gardée répondrait encore. */
const fermer = (serveur, prises) =>
  new Promise((dit) => {
    serveur.close(() => dit());
    for (const prise of prises) prise.destroy();
  });

const suivre = (serveur) => {
  const prises = new Set();
  serveur.on("connection", (prise) => {
    prises.add(prise);
    prise.on("error", () => {});
    prise.on("close", () => prises.delete(prise));
  });
  return prises;
};

/** Où la table inventée se lit. Le reste répond 404. */
export const CHEMIN = "/api/docs/docInvente/tables/Produits/records";

/**
 * Le faux Grist. `connexions` compte les prises ouvertes, `poignees` celles dont le chiffrement a
 * abouti, `demandes` ce qui a été lu ensuite. Un certificat refusé par l'app laisse donc
 * `connexions` monter et `demandes` vide.
 */
export async function grist({ cle, certificat, produits, port = 0 }) {
  const vu = { connexions: 0, poignees: 0, demandes: [] };
  const etat = { produits, panne: 0 };
  let serveur, prises, numero;
  const repondre = (demande, reponse) => {
    const porte = demande.headers.authorization;
    vu.demandes.push({
      methode: demande.method,
      chemin: demande.url,
      agent: demande.headers["user-agent"] ?? "",
      cle: porte === undefined ? "absente" : porte === `Bearer ${cle}` ? "bonne" : "autre",
    });
    const dire = (code, corps) => {
      reponse.writeHead(code, { "content-type": "application/json" });
      reponse.end(JSON.stringify(corps));
    };
    if (etat.panne) return dire(etat.panne, { error: "panne voulue par le parcours" });
    if (porte !== `Bearer ${cle}`) return dire(401, { error: "invalid API key" });
    if (demande.method !== "GET" || demande.url !== CHEMIN) return dire(404, { error: "not found" });
    dire(200, { records: etat.produits.map((fields, i) => ({ id: i + 1, fields })) });
  };
  const allumer = async () => {
    serveur = https.createServer({ key: certificat.cle, cert: certificat.chaine }, repondre);
    serveur.on("connection", () => vu.connexions++);
    serveur.on("secureConnection", () => vu.poignees++);
    serveur.on("tlsClientError", () => {});
    prises = suivre(serveur);
    numero = await ecouter(serveur, numero ?? port);
  };
  await allumer();
  return { vu, etat, port: numero, adresse: `https://localhost:${numero}`, allumer, eteindre: () => fermer(serveur, prises) };
}

/** Ce que quelqu'un placé sur le chemin pourrait reconnaître, sous ses formes courantes. */
function chercher(octets, { cle, chemin }) {
  const texte = octets.toString("latin1");
  const formes = [cle, Buffer.from(cle).toString("base64").replace(/=+$/, ""), encodeURIComponent(cle)];
  return { cle: formes.some((forme) => texte.includes(forme)), adresse: texte.includes(chemin) };
}

/**
 * Le proxy du système. Il relaie tout, pour que la machine garde son réseau, mais ne note que ce
 * qui va à `hote` (« localhost:port ») ; le reste est seulement compté. `etat.ferme` : il refuse
 * alors ce qui va à `hote`.
 */
export async function proxy({ cle, hote, chemin = CHEMIN, port = 0 }) {
  const vu = { tunnels: [], enClair: [], autres: 0, illisibles: 0 };
  const etat = { ferme: false };
  const tete = (demande) => chercher(Buffer.from(`${demande.url}\n${demande.rawHeaders.join("\n")}`), { cle, chemin });
  const serveur = http.createServer((demande, reponse) => {
    // Une demande en clair : c'est ainsi que l'adresse et la clé se verraient.
    if (demande.url.startsWith(`http://${hote}/`)) vu.enClair.push(tete(demande));
    else vu.autres++;
    reponse.writeHead(502).end();
  });
  // Quelqu'un qui parlerait chiffré au proxy lui-même.
  serveur.on("clientError", (_, prise) => {
    vu.illisibles++;
    prise.destroy();
  });
  serveur.on("connect", (demande, prise, debut) => {
    prise.on("error", () => {});
    const ici = demande.url === hote;
    const passe = { entete: tete(demande), octets: 0, tunnel: { cle: false, adresse: false } };
    if (ici) vu.tunnels.push(passe);
    else vu.autres++;
    if (ici && etat.ferme) return prise.end("HTTP/1.1 502 Bad Gateway\r\n\r\n");
    const coupe = demande.url.lastIndexOf(":");
    const nom = demande.url.slice(0, coupe).replace(/^\[|\]$/g, "");
    const la = net.connect(Number(demande.url.slice(coupe + 1)), ici ? ICI : nom, () => {
      prise.write("HTTP/1.1 200 Connection Established\r\n\r\n");
      if (debut.length) la.write(debut);
      let reste = Buffer.alloc(0);
      const lire = (morceau) => {
        passe.octets += morceau.length;
        // La fin du morceau précédent reste, pour ne pas manquer un mot coupé en deux.
        reste = Buffer.concat([reste, morceau]);
        const trouve = chercher(reste, { cle, chemin });
        passe.tunnel.cle ||= trouve.cle;
        passe.tunnel.adresse ||= trouve.adresse;
        reste = reste.subarray(-512);
      };
      if (ici) {
        lire(debut);
        prise.on("data", lire);
      }
      prise.pipe(la);
      la.pipe(prise);
    });
    la.on("error", () => prise.destroy());
    prise.on("close", () => la.destroy());
  });
  const prises = suivre(serveur);
  const numero = await ecouter(serveur, port);
  return { vu, etat, port: numero, arreter: () => fermer(serveur, prises) };
}

/**
 * Un serveur Matrix réduit au nécessaire : la connexion par mot de passe, la synchronisation
 * simplifiée d'un compte sans salon, les clés de chiffrement rendues telles quelles, la
 * déconnexion. Le moteur d'Alpaga, lui, est le vrai. `expirer()` : le serveur ne reconnaît plus la
 * session, comme après une expulsion.
 */
export async function matrix({ utilisateurs, motDePasse, port = 0 }) {
  // Un compte à la fois : le dernier entré. Pour en changer, `vider` d'abord.
  let moi = `@${utilisateurs[0]}:localhost`;
  const vu = { connexions: 0, deconnexions: 0, inconnues: new Set() };
  const jetons = new Map();
  let donnees = new Map();
  let appareils = {};
  let signatures = {};
  let tour = 0;
  const serveur = http.createServer(async (demande, reponse) => {
    const morceaux = [];
    for await (const morceau of demande) morceaux.push(morceau);
    let corps = {};
    try {
      corps = JSON.parse(Buffer.concat(morceaux).toString() || "{}");
    } catch {
      // Un corps illisible ne porte rien que ce serveur attende.
    }
    const dire = (code, contenu) => {
      reponse.writeHead(code, { "content-type": "application/json" });
      reponse.end(JSON.stringify(contenu));
    };
    const refuser = (code, errcode) => dire(code, { errcode, error: "refusé par le parcours" });
    const inconnu = () => dire(401, { errcode: "M_UNKNOWN_TOKEN", error: "session inconnue", soft_logout: false });
    const url = new URL(demande.url, "http://localhost");
    const chemin = decodeURIComponent(url.pathname).replace(/^\/_matrix\/client\/(r0|v1|v3|unstable)(?=\/)/, "");
    const cas = `${demande.method} ${chemin}`;

    if (cas === "GET /_matrix/client/versions") {
      const versions = Array.from({ length: 12 }, (_, i) => `v1.${i + 1}`);
      return dire(200, { versions, unstable_features: { "org.matrix.simplified_msc3575": true } });
    }
    if (cas === "GET /login") return dire(200, { flows: [{ type: "m.login.password" }] });
    if (cas === "POST /login") {
      const qui = corps.identifier?.user ?? corps.user;
      if (!utilisateurs.includes(qui) || corps.password !== motDePasse) return refuser(403, "M_FORBIDDEN");
      moi = `@${qui}:localhost`;
      const appareil = corps.device_id ?? randomBytes(5).toString("hex").toUpperCase();
      const jeton = randomBytes(12).toString("hex");
      jetons.set(jeton, appareil);
      vu.connexions++;
      return dire(200, { user_id: moi, device_id: appareil, access_token: jeton });
    }
    if (chemin.startsWith("/_matrix") || chemin.startsWith("/.well-known")) return refuser(404, "M_UNRECOGNIZED");
    const jeton = demande.headers.authorization?.replace(/^Bearer /, "");
    if (!jetons.has(jeton)) return inconnu();

    if (cas === "POST /logout") {
      jetons.delete(jeton);
      vu.deconnexions++;
      return dire(200, {});
    }
    if (cas === "POST /org.matrix.simplified_msc3575/sync") {
      const attente = url.searchParams.has("pos") ? Math.min(Number(url.searchParams.get("timeout") ?? 0), 20_000) : 0;
      // Rien ne vient jamais : la demande attend son délai, ou la fin de la session.
      for (let t = 0; t < attente && jetons.has(jeton) && !reponse.destroyed; t += 200) {
        await new Promise((dit) => setTimeout(dit, 200));
      }
      if (!jetons.has(jeton)) return inconnu();
      const lists = Object.fromEntries(Object.keys(corps.lists ?? {}).map((nom) => [nom, { count: 0 }]));
      const pos = String(++tour);
      const extensions = {
        to_device: { next_batch: pos, events: [] },
        e2ee: { device_one_time_keys_count: { signed_curve25519: 50 }, device_unused_fallback_key_types: ["signed_curve25519"] },
        account_data: { global: [...donnees].map(([type, content]) => ({ type, content })), rooms: {} },
      };
      return dire(200, { pos, lists, rooms: {}, extensions });
    }
    if (cas === "GET /account/whoami") return dire(200, { user_id: moi, device_id: jetons.get(jeton) });
    if (cas === "POST /keys/upload") {
      if (corps.device_keys) appareils[corps.device_keys.device_id] = corps.device_keys;
      return dire(200, { one_time_key_counts: { signed_curve25519: 50 } });
    }
    if (cas === "POST /keys/query") return dire(200, { device_keys: { [moi]: appareils }, failures: {}, ...signatures });
    if (cas === "POST /keys/device_signing/upload") {
      signatures = {
        master_keys: { [moi]: corps.master_key },
        self_signing_keys: { [moi]: corps.self_signing_key },
        user_signing_keys: { [moi]: corps.user_signing_key },
      };
      return dire(200, {});
    }
    if (cas === "POST /keys/signatures/upload") {
      for (const [nom, signe] of Object.entries(corps[moi] ?? {})) {
        if (appareils[nom]) appareils[nom] = { ...appareils[nom], signatures: signe.signatures };
      }
      return dire(200, { failures: {} });
    }
    if (cas === "POST /keys/claim") return dire(200, { one_time_keys: {}, failures: {} });
    if (cas === "GET /keys/changes") return dire(200, { changed: [], left: [] });
    if (cas.startsWith("GET /room_keys/version")) return refuser(404, "M_NOT_FOUND");
    if (cas === "GET /capabilities") return dire(200, { capabilities: {} });
    if (cas === "GET /joined_rooms") return dire(200, { joined_rooms: [] });
    if (cas === "GET /devices") return dire(200, { devices: [...jetons.values()].map((device_id) => ({ device_id })) });
    if (cas === "GET /pushrules/") return dire(200, { global: {} });
    if (cas === "GET /pushers") return dire(200, { pushers: [] });
    if (cas.startsWith(`GET /profile/${moi}`)) return dire(200, { displayname: "Compte inventé" });
    if (chemin.startsWith(`/user/${moi}/account_data/`)) {
      const type = chemin.split("/").pop();
      if (demande.method === "PUT") {
        donnees.set(type, corps);
        return dire(200, {});
      }
      return donnees.has(type) ? dire(200, donnees.get(type)) : refuser(404, "M_NOT_FOUND");
    }
    if (chemin.startsWith("/sendToDevice/")) return dire(200, {});
    vu.inconnues.add(cas.replaceAll(moi, "<compte>"));
    return refuser(404, "M_UNRECOGNIZED");
  });
  const prises = suivre(serveur);
  const numero = await ecouter(serveur, port);
  return {
    vu,
    adresse: `http://localhost:${numero}`,
    expirer: () => jetons.clear(),
    /** Un compte neuf : ni appareil, ni clé, ni donnée de la session d'avant. */
    vider() {
      jetons.clear();
      donnees = new Map();
      appareils = {};
      signatures = {};
    },
    arreter: () => fermer(serveur, prises),
  };
}
