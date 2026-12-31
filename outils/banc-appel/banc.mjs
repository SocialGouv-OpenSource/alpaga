// La page d'appel à trois, sans serveur Tchap (#1161).
//
//   node outils/banc-appel/banc.mjs [chromium|webkit] [--livekit]
//
// `BANC_JOURNAL=<fichier>` y écrit ce que le moteur et le faux serveur ont dit : des faits, sans
// contenu de message.
//
// Ce qui est celui de l'app : la page construite (sous la politique de contenu de la coque), son
// pont, et, côté moteur, le tri des messages, la garde des entrées, les droits, le pilote du SDK et
// trois clients Matrix chiffrés face à un faux serveur (`src-tauri/src/appel/banc.rs`), qui jugent
// chaque clé comme l'app. Des appareils sans page en envoient aussi. Ce qui est
// faux : le service de jetons, et le serveur vidéo (`video.ts`, qui passe le son et l'image d'un
// cadre à l'autre). Ni compte, ni appel réel, ni micro ou caméra de la machine.
//
// Avec `--livekit`, la page garde son vrai `media.ts` et parle à un serveur LiveKit que le banc
// lance et arrête lui-même, à l'écoute de cette machine seulement. Il faut `livekit-server`
// (`brew install livekit`) : il n'est ni dans le dépôt, ni dans ses dépendances.
//
// Ne tourne pas en CI : il lui faut à la fois cargo, Node et les navigateurs de Playwright.
//
// Échec connu au 28/12/2026, sous WebKit avec `--livekit` : des connexions au serveur local ratent
// (`could not establish pc connection`), et une page coupée peut rester en « Reconnexion ». La
// cause n'est pas établie. Le banc ne relance rien et n'attend pas plus : il le montre.

import { spawn, spawnSync } from "node:child_process";
import { createHmac, randomBytes } from "node:crypto";
import { createSocket } from "node:dgram";
import { mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { createServer } from "node:http";
import { connect, createServer as createTcpServer } from "node:net";
import { tmpdir } from "node:os";
import { join, resolve, sep } from "node:path";
import { createInterface } from "node:readline";
import { chromium, webkit } from "@playwright/test";
import { build } from "vite";

const browserName = process.argv.includes("webkit") ? "webkit" : "chromium";
const real = process.argv.includes("--livekit");
const root = resolve(import.meta.dirname, "../..");
const pont = readFileSync(join(root, "src-tauri/src/appel/pont.js"), "utf8");
const output = mkdtempSync(join(tmpdir(), "alpaga-banc-appel-"));

let failures = 0;

const check = (said, ok, detail = "") => {
  if (!ok) failures++;
  console.log(`${ok ? "oui" : "NON"}  ${said}${ok ? "" : `  ${JSON.stringify(detail)}`}`);
};
const pause = (ms) => new Promise((done) => setTimeout(done, ms));
const until = async (what, delay = 25_000) => {
  const end = Date.now() + delay;
  for (;;) {
    const seen = await what().catch(() => undefined);
    if (seen || Date.now() >= end) return seen;
    await pause(250);
  }
};

// Ce que le banc lance s'arrête avec lui, quelle que soit sa fin.
const children = new Set();
process.on("exit", () => children.forEach((child) => child.kill("SIGKILL")));
for (const signal of ["SIGINT", "SIGTERM", "SIGHUP", "SIGALRM"]) process.on(signal, () => process.exit(1));
setTimeout(() => {
  console.log("ARRÊT  le banc dépasse un quart d'heure");
  process.exit(1);
}, 15 * 60_000).unref();
const launch = (command, args, options) => {
  const child = spawn(command, args, options);
  children.add(child);
  child.on("exit", () => children.delete(child));
  return child;
};

/** Le vrai serveur vidéo, pour `--livekit` : des clés inventées à chaque fois, des ports libres. */
const video = {
  key: `banc${randomBytes(4).toString("hex")}`,
  secret: randomBytes(32).toString("hex"),
  port: 0,
  server: undefined,
  /** Un jeton, comme en signe le service d'appel. */
  token(identity, grant) {
    const part = (value) => Buffer.from(JSON.stringify(value)).toString("base64url");
    const now = Math.floor(Date.now() / 1000);
    const read = `${part({ alg: "HS256", typ: "JWT" })}.${part({ iss: this.key, sub: identity, nbf: now - 10, exp: now + 900, video: grant })}`;
    return `${read}.${createHmac("sha256", this.secret).update(read).digest("base64url")}`;
  },
  async prepare() {
    if (spawnSync("livekit-server", ["--version"]).status !== 0) {
      console.log("PAS ESSAYÉ  livekit-server manque : `brew install livekit`, ou le banc sans --livekit.");
      process.exit(2);
    }
    const tcp = () => new Promise((done) => {
      const probe = createTcpServer().listen(0, "127.0.0.1", () => {
        const { port } = probe.address();
        probe.close(() => done(port));
      });
    });
    const udp = () => new Promise((done) => {
      const probe = createSocket("udp4");
      probe.bind(0, "127.0.0.1", () => {
        const { port } = probe.address();
        probe.close(() => done(port));
      });
    });
    this.port = await tcp();
    // `tcp_port: 0` : sinon le son et l'image par TCP écoutent sur toutes les interfaces.
    this.config = [
      `port: ${this.port}`,
      'bind_addresses: ["127.0.0.1"]',
      "rtc:",
      `  udp_port: ${await udp()}`,
      "  tcp_port: 0",
      "  use_external_ip: false",
      "  enable_loopback_candidate: true",
      "  interfaces: { includes: [lo0, lo] }",
      "  ips: { includes: [127.0.0.0/8] }",
      // Aucun serveur d'Internet n'est donné aux navigateurs pour trouver leur chemin.
      '  stun_servers: ["127.0.0.1:9"]',
      "",
    ].join("\n");
  },
  async start() {
    const server = launch(
      "livekit-server",
      ["--config-body", this.config, "--bind", "127.0.0.1", "--node-ip", "127.0.0.1", "--keys", `${this.key}: ${this.secret}`],
      { stdio: ["ignore", "pipe", "pipe"] },
    );
    this.server = server;
    const said = [];
    await new Promise((done, failed) => {
      for (const stream of [server.stdout, server.stderr]) {
        createInterface({ input: stream }).on("line", (line) => {
          said.push(line);
          if (line.includes("starting LiveKit server")) done();
        });
      }
      server.on("exit", () => failed(new Error(`livekit-server s'arrête :\n${said.slice(-5).join("\n")}`)));
    });
    await pause(500);
    // Rien ne doit écouter ailleurs que sur cette machine : on le vérifie à chaque lancement.
    const open = spawnSync("lsof", ["-nP", "-a", "-p", String(server.pid), "-iTCP", "-iUDP"], { encoding: "utf8" });
    const ports = open.stdout?.trim().split("\n").slice(1) ?? [];
    if (!ports.length || ports.some((line) => !/ 127\.0\.0\.1:\d+/.test(line))) {
      throw new Error(`livekit-server n'écoute pas que cette machine (ou lsof manque) :\n${ports.join("\n")}`);
    }
  },
  /** Comme une panne : sans laisser au serveur le temps de prévenir. */
  async stop() {
    const { server } = this;
    if (!server || server.exitCode !== null || server.signalCode) return;
    const gone = new Promise((done) => server.once("exit", done));
    server.kill("SIGKILL");
    await gone;
  },
  /** Le serveur met ce participant à la porte. */
  async remove(identity, room) {
    const answer = await fetch(`http://127.0.0.1:${this.port}/twirp/livekit.RoomService/RemoveParticipant`, {
      method: "POST",
      headers: { "content-type": "application/json", authorization: `Bearer ${this.token("banc", { roomAdmin: true, room })}` },
      body: JSON.stringify({ room, identity }),
    });
    if (!answer.ok) throw new Error(`le serveur vidéo ne retire pas ${identity} : ${answer.status}`);
  },
};
if (real) await video.prepare();

/**
 * Dans chaque page : les expressions à retour en arrière que le code fabrique pendant l'appel.
 * WebKit ne les lit que depuis macOS 13.3, et la construction en laisse passer cinq, écrites dans
 * des bibliothèques pour du code que la page n'appellerait pas (`NEVER_CALLED`,
 * `vite.config.appel.ts`). Une expression écrite telle quelle dans le code n'est pas vue ici : la
 * construction la refuse.
 */
function watchLookbehind() {
  const Native = RegExp;
  const seen = (pattern) => {
    const source = String(pattern?.source ?? pattern);
    if (/\(\?<[=!]/.test(source)) window.__versLeBanc(source);
  };
  window.RegExp = new Proxy(Native, {
    construct: (target, args, newTarget) => (seen(args[0]), Reflect.construct(target, args, newTarget)),
    apply: (target, that, args) => (seen(args[0]), Reflect.apply(target, that, args)),
  });
  // Ces méthodes fabriquent elles-mêmes l'expression d'un texte qu'on leur donne.
  for (const name of ["match", "matchAll", "search"]) {
    const native = String.prototype[name];
    String.prototype[name] = function (pattern) {
      if (typeof pattern === "string") seen(pattern);
      return native.call(this, pattern);
    };
  }
}

/** Dans chaque page : une image d'une teinte et un son continu à la place des périphériques. */
function inventedDevices() {
  const tint = new URLSearchParams(window.name.split("|")[1] ?? "").get("teinte") ?? "#808080";
  let sound;
  // Ce que la page a demandé et tient ; `retenir` fait durer la demande, comme celle de macOS.
  const devices = (window.appareils = { demandes: [], pistes: [], refuses: [], attente: undefined, rendre: () => {} });
  devices.retenir = () => {
    devices.attente = new Promise((done) => (devices.rendre = () => ((devices.attente = undefined), done())));
  };
  // Sur le prototype : WebKit oublie une méthode posée sur l'objet lui-même.
  MediaDevices.prototype.getUserMedia = async (asked) => {
    const kind = asked.video ? "video" : "audio";
    devices.demandes.push(kind);
    await devices.attente;
    if (devices.refuses.includes(kind)) throw new DOMException("refus du banc", "NotAllowedError");
    const tracks = [];
    if (asked.video) {
      const canvas = Object.assign(document.createElement("canvas"), { width: 320, height: 180 });
      const pen = canvas.getContext("2d");
      let turn = 0;
      setInterval(() => {
        pen.fillStyle = tint;
        pen.fillRect(0, 0, 320, 180);
        pen.fillStyle = "white";
        pen.fillRect((turn++ * 4) % 320, 0, 6, 12);
      }, 40);
      tracks.push(...canvas.captureStream(25).getVideoTracks());
    }
    if (asked.audio) {
      sound ??= new AudioContext();
      // Sans un geste, le navigateur garde la source muette.
      document.addEventListener("click", () => void sound.resume());
      void sound.resume();
      const out = sound.createMediaStreamDestination();
      const note = sound.createOscillator();
      note.connect(out);
      note.start();
      tracks.push(...out.stream.getAudioTracks());
    }
    devices.pistes.push(...tracks);
    return new MediaStream(tracks);
  };
}

/** La page ; sans `--livekit`, avec le faux serveur vidéo à la place du vrai. */
await build({
  configFile: join(root, "vite.config.appel.ts"),
  logLevel: "warn",
  build: { outDir: output },
  plugins: [
    {
      name: "banc-faux-serveur-video",
      enforce: "pre",
      resolveId(source, importer) {
        if (source === "./media" && importer?.replaceAll("\\", "/").endsWith("/src/page-appel/main.ts")) {
          return join(root, "outils/banc-appel", real ? "livekit.ts" : "video.ts");
        }
      },
    },
  ],
});

// La même que celle de l'onglet d'appel (`coque/reseau.rs`).
const POLICY =
  "default-src 'none'; script-src 'self'; style-src 'self'; img-src 'self'; media-src 'self'; font-src 'self'; worker-src 'self'; " +
  `connect-src 'self' https://jetons.exemple.fr ${real ? `ws://127.0.0.1:${video.port} http://127.0.0.1:${video.port}` : "wss://video.exemple.fr https://video.exemple.fr"}; ` +
  "frame-src 'none'; object-src 'none'; base-uri 'none'; form-action 'none'";
const NAMES = ["p0", "p1", "p2"];
const COLOURS = { p0: ["#d00000", "rouge"], p1: ["#00a000", "verte"], p2: ["#0000d0", "bleue"] };
/** Le fichier du fil de chiffrement n'est pas servi. */
let noWorker = false;
const site = createServer((request, response) => {
  const name = request.url.split("?")[0];
  if (noWorker && name.includes("e2ee.worker")) return response.writeHead(404).end();
  if (name === "/hote.html") {
    return response.setHeader("content-type", "text/html; charset=utf-8").end(
      `<!doctype html><title>Banc</title>${NAMES.map((id) => `<iframe name="${id}|teinte=${encodeURIComponent(COLOURS[id][0])}" width="420" height="640" allow="autoplay"></iframe>`).join("")}`,
    );
  }
  if (name === "/config.json") {
    return response.setHeader("content-type", "application/json").end('{"service":"https://jetons.exemple.fr"}');
  }
  try {
    // Rien hors du dossier construit : un chemin qui en remonte est refusé.
    const file = resolve(output, `.${name}`);
    if (!file.startsWith(output + sep)) throw new Error("hors du dossier");
    const body = readFileSync(file);
    const type = { html: "text/html", js: "text/javascript", css: "text/css" }[name.split(".").pop()] ?? "text/plain";
    response.setHeader("content-type", type).setHeader("content-security-policy", POLICY).end(body);
  } catch {
    response.writeHead(404).end();
  }
// Cette machine seulement.
}).listen(0, "127.0.0.1");

/** Le moteur : un essai de cargo, ignoré, qui attend trois pages. */
const journal = [];
const engine = launch(
  "cargo",
  ["test", "--manifest-path", join(root, "src-tauri/Cargo.toml"), "--locked", "--lib", "--", "--ignored", "--nocapture", "banc_des_pages"],
  { stdio: ["pipe", "pipe", "pipe"] },
);
let opened;
const port = new Promise((done) => (opened = done));
for (const stream of [engine.stdout, engine.stderr]) {
  createInterface({ input: stream }).on("line", (line) => {
    journal.push(line);
    const read = line.match(/BANC (\d+)/);
    if (read) opened(Number(read[1]));
  });
}
engine.on("exit", () => opened(0));
/** Donne un ordre au moteur, et attend qu'il l'ait pris. */
const order = async (said) => {
  const taken = () => journal.filter((line) => line === `ORDRE ${said}`).length;
  const before = taken();
  engine.stdin.write(`${said}\n`);
  if (!(await until(async () => taken() > before))) throw new Error(`le moteur ne prend pas l'ordre « ${said} »`);
};
const number = await port;
if (!number) throw new Error(`le moteur n'a pas démarré :\n${journal.slice(-15).join("\n")}`);

if (real) await video.start();
const browser = await (browserName === "webkit" ? webkit : chromium).launch({
  args:
    browserName === "webkit"
      ? []
      : ["--autoplay-policy=no-user-gesture-required", "--disable-features=WebRtcHideLocalIpsWithMdns", "--allow-loopback-in-peer-connection"],
});
const sockets = [];
try {
  const context = await browser.newContext({ viewport: { width: 1300, height: 700 } });
  const page = await context.newPage();
  const complaints = [];
  page.on("pageerror", (error) => complaints.push(error.message.slice(0, 200)));
  page.on("console", (said) => complaints.push(`console : ${said.text().slice(0, 200)}`));

  // Une connexion au moteur par page, dans l'ordre : il la prend pour son compte suivant.
  const links = new Map();
  for (const name of NAMES) {
    const socket = connect(number, "127.0.0.1");
    sockets.push(socket);
    const lines = createInterface({ input: socket })[Symbol.asyncIterator]();
    const { ancre } = JSON.parse((await lines.next()).value);
    links.set(name, { socket, lines, hash: ancre });
  }
  await page.exposeBinding("__versLeMoteur", ({ frame }, text) => {
    const { genre, contenu } = JSON.parse(text);
    if (genre === "widget") links.get(frame.name().split("|")[0]).socket.write(`${contenu}\n`);
    else complaints.push(`${genre} ${contenu}`);
  });
  const lookbehind = [];
  await page.exposeBinding("__versLeBanc", (_, source) => void lookbehind.push(source.slice(0, 80)));
  // Dans chaque cadre : la page s'y croit seule dans sa fenêtre, comme dans son onglet.
  await page.addInitScript({
    content: `if (window !== window.top) { window.parent = window; window.ipc = { postMessage: (t) => window.__versLeMoteur(t) };\n${pont}\n(${watchLookbehind})();\n(${inventedDevices})();\n}`,
  });
  // Quelle page demande un jeton, et jusqu'à quand le service le lui refuse.
  const owners = new Map(
    NAMES.map((name) => {
      const read = new URLSearchParams(links.get(name).hash.replace(/^\??/, ""));
      return [read.get("appareil"), { name, identity: `${read.get("compte")}:${read.get("appareil")}`, room: read.get("salon") }];
    }),
  );
  const unreachable = new Map();
  const access = { "access-control-allow-origin": "*", "access-control-allow-headers": "*" };
  await context.route("https://jetons.exemple.fr/**", (route) => {
    if (route.request().method() === "OPTIONS") return route.fulfill({ status: 200, headers: access });
    if (!real) return route.fulfill({ status: 200, headers: access, json: { url: "wss://video.exemple.fr", jwt: "un.jeton.invente" } });
    const { device_id: device, room } = route.request().postDataJSON();
    if (Date.now() < (unreachable.get(device) ?? 0)) return route.fulfill({ status: 503, headers: access });
    const jwt = video.token(owners.get(device).identity, { roomJoin: true, room, canPublish: true, canSubscribe: true });
    return route.fulfill({ status: 200, headers: access, json: { url: `ws://127.0.0.1:${video.port}`, jwt } });
  });

  const base = `http://127.0.0.1:${site.address().port}`;
  await page.goto(`${base}/hote.html`);
  const frames = {};
  for (const name of NAMES) {
    const element = await page.$(`iframe[name^="${name}|"]`);
    await element.evaluate((iframe, url) => (iframe.src = url), `${base}/index.html#${links.get(name).hash}`);
    frames[name] = await element.contentFrame();
    const { lines } = links.get(name);
    void (async () => {
      for await (const line of { [Symbol.asyncIterator]: () => lines }) {
        await frames[name].evaluate((message) => window.postMessage(message, window.location.origin), JSON.parse(line)).catch(() => undefined);
      }
    })();
  }

  const status = (name) => frames[name].locator("#status").innerText();
  const tiles = (name) => frames[name].locator("#participants li").allInnerTexts();
  const says = (name, text, delay) => until(async () => (await status(name)).includes(text), delay);
  const click = (name, id) => frames[name].locator(`#${id}`).click();
  /** Clique « Rejoindre », et dit si on y est, sans attendre plus après un échec. */
  const join = async (name) => {
    await frames[name].evaluate(() => (window.rates = []));
    await click(name, "join");
    const said = await until(async () => {
      const text = await status(name);
      return /Vous êtes dans l’appel|pas pu être rejoint/.test(text) && text;
    });
    return !!said && said.includes("Vous êtes dans l’appel");
  };
  const identity = (name) => frames[name].evaluate(() => window.banc.localParticipant.identity);
  const received = (name, from) => frames[name].evaluate((who) => window.banc.received(who), from);
  const sees = async (name, other) => {
    const from = await identity(other);
    const good = await until(async () => {
      const seen = await received(name, from);
      return seen.images > 5 && seen.energy > 0 && seen.colour === COLOURS[other][1] && seen;
    });
    check(`${name} voit l'image ${COLOURS[other][1]} de ${other} et l'entend`, good, {
      seen: await received(name, from).catch((error) => error.message),
      tiles: await tiles(name),
      errors: await frames[name].evaluate(() => window.banc.errors.slice(0, 4)),
    });
  };

  for (const name of NAMES) check(`${name} s'ouvre, reliée au moteur`, await says(name, "Vous n’êtes pas encore dans l’appel"), await status(name));
  // La caméra reste éteinte sans cette case ; la page garde le choix d'une entrée à la suivante.
  for (const name of NAMES) await frames[name].locator("#with-camera").check();

  // Le témoin : sans lui, une surveillance sourde passerait pour une page sans reproche.
  await frames.p0.evaluate(() => [new RegExp("(?<=temoin)a"), "b".match("(?<!temoin)b")]);
  const watched = await until(async () => lookbehind.length === 2, 5_000);
  check("les expressions que WebKit refuse avant macOS 13.3 sont vues quand la page en fabrique", watched, lookbehind);
  lookbehind.length = 0;

  console.log("== Le fichier du fil de chiffrement manque");
  noWorker = true;
  const before404 = complaints.length;
  // Avec `--livekit` : les connexions que la page ouvre vers le serveur vidéo.
  let calls = 0;
  const count = () => calls++;
  page.on("websocket", count);
  await click("p0", "join");
  check("la page le dit, et l'appel s'arrête", await says("p0", "Le chiffrement de l’appel ne fonctionne pas", 20_000), await status("p0"));
  const seats = await page.evaluate(() => window.salles?.size ?? 0);
  check("la page ne se connecte pas au serveur vidéo, donc ne publie rien", calls === 0 && seats === 0, { calls, seats });
  page.off("websocket", count);
  noWorker = false;
  // Le navigateur écrit le 404 que ce scénario provoque : ce n'est pas la page qui se plaint.
  complaints.push(...complaints.splice(before404).filter((said) => !said.startsWith("console : Failed to load resource")));

  console.log("== Une entrée dont le serveur ne donne pas les présences");
  await order("fantome");
  await pause(1_000);
  await order("refus 2 simplified_msc3575");
  const start = journal.length;
  await click("p0", "join");
  check("la page redemande, et entre quand le serveur répond", await says("p0", "Vous êtes dans l’appel"), await status("p0"));
  const since = journal.slice(start).filter((line) => /^(REFUSÉ|SERVEUR présence)/.test(line));
  check(
    "rien n'est envoyé tant que le moteur n'a pas pu lire",
    since.length > 2 && since[0].startsWith("REFUSÉ") && since[1].startsWith("REFUSÉ") && since[2].startsWith("SERVEUR présence"),
    since,
  );
  await click("p0", "leave");
  check("p0 repart", await says("p0", "Vous avez quitté"), await status("p0"));
  /** Les refus jusqu'ici : la suite n'en attend aucun autre. */
  const refusals = journal.filter((line) => line.startsWith("REFUSÉ")).length;
  await pause(3_000);

  console.log("== Trois participants, dont une clé qui arrive en retard");
  const enter = async (name) => {
    const inside = await join(name);
    check(`${name} entre dans l'appel`, inside, {
      status: await status(name),
      failed: await frames[name].evaluate(() => window.rates),
      journal: journal.filter((line) => /^(REFUS|LANCERAIT|FAIT)/.test(line)).slice(-6),
    });
    await frames[name].locator("h1").click();
  };
  await enter("p0");
  await enter("p1");
  await order("retiens 10000");
  await enter("p2");
  await order("parti");
  for (const name of NAMES) await frames[name].locator("h1").click();
  const late = await identity("p2");
  check("p0 dit attendre la clé de p2", await until(async () => (await tiles("p0")).some((tile) => tile.includes("attente de sa clé")), 6_000), await tiles("p0"));
  const waitingKey = await until(async () => {
    const seen = await received("p0", late);
    return seen.packets > 20 && seen;
  }, 5_000);
  await pause(1_000);
  const stillWaiting = await received("p0", late);
  // Sous WebKit, un premier paquet chiffré peut atteindre le décodeur avant la pose du
  // déchiffrement : un bruit, que le compteur garde. On juge donc ce qui s'ajoute ensuite.
  check(
    "sans la clé de p2, p0 reçoit ses paquets et n'en déchiffre rien",
    waitingKey && stillWaiting.packets > waitingKey.packets && stillWaiting.images === 0 && stillWaiting.energy === waitingKey.energy,
    { waitingKey, stillWaiting },
  );
  for (const name of NAMES) for (const other of NAMES) if (name !== other) await sees(name, other);
  check("chacun voit trois participants", await until(async () => (await Promise.all(NAMES.map(tiles))).every((list) => list.length === 3)), await Promise.all(NAMES.map(tiles)));
  const problems = await Promise.all(NAMES.map((name) => frames[name].locator("#problem").innerText()));
  check("aucune page ne dit que son micro ou sa caméra ne s'ouvre pas", problems.every((said) => !said), problems);

  // RGAA 10.11 : à 320 points de large, rien ne défile de côté.
  const wide = (width) => page.$eval('iframe[name^="p0|"]', (frame, size) => frame.setAttribute("width", size), width);
  await wide(320);
  const overflow = () => frames.p0.evaluate(() => [...document.querySelectorAll("*")].filter((element) => element.getBoundingClientRect().right > 320.5 && !element.closest(".cache")).map((element) => element.id || element.className || element.tagName).slice(0, 5));
  check("à 320 points de large, rien ne dépasse", await until(async () => (await overflow()).length === 0, 3_000), await overflow());
  await wide(420);

  console.log("== Le chiffrement");
  const wire = await frames.p0.evaluate(() => window.epreuve());
  check("sans clé, rien ne part", wire.without.connected && wire.without.packets === 0, wire);
  check("avec une clé, ce qui part ne se lit pas sans elle", wire.withKey.packets > 0 && !wire.withKey.clear, wire);
  const speaker = await identity("p0");
  await frames.p1.evaluate((who) => window.banc.spoil(who), speaker);
  await pause(2_000);
  const first = await received("p1", speaker);
  await pause(2_000);
  const later = await received("p1", speaker);
  check("avec une mauvaise clé, p1 reçoit des paquets de p0 et n'en déchiffre aucun", later.packets > first.packets && later.images === first.images && later.energy === first.energy, { first, later });

  if (real) {
    const [first] = owners.values();
    const tints = Object.fromEntries([...owners.values()].map((owner) => [owner.identity, COLOURS[owner.name][0]]));
    // Un témoin publie sans chiffrer, pour montrer que l'espion sait lire une image en clair.
    tints.temoin = COLOURS.p0[0];
    const seen = await frames.p0.evaluate(([url, spy, witness, tints]) => window.espion(url, spy, witness, tints), [
      `ws://127.0.0.1:${video.port}`,
      video.token("espion", { roomJoin: true, room: first.room, canPublish: false, canSubscribe: true }),
      video.token("temoin", { roomJoin: true, room: first.room, canPublish: true, canSubscribe: false }),
      tints,
    ]);
    const others = seen.filter((one) => one.identity !== "temoin");
    const witness = seen.find((one) => one.identity === "temoin");
    check("un espion sans les clés lit l'image d'un témoin qui ne chiffre pas, et voit son son en clair", witness?.clear && witness.sound?.bare > 0, seen);
    check("il reçoit les paquets des trois pages et ne lit aucune de leurs images", others.length === 3 && others.every((one) => one.packets > 0 && !one.clear), seen);
    check("toutes les trames de son des trois pages sont chiffrées", others.every((one) => one.sound?.sealed > 0 && one.sound.bare === 0), seen);
  }

  console.log("== Le moteur vérifie l'appareil qui envoie une clé");
  const tileOf = async (name, part) => (await tiles(name)).find((tile) => tile.includes(part));
  const discarded = (page, device, motif) => until(async () => journal.includes(`ÉCARTÉE p${page} ${device} ${motif}`), 10_000);
  const sentTo = (device) => journal.some((line) => line.startsWith("SERVEUR message d'appareil") && line.endsWith(` à ${device}`));

  // La page ignore qui elle ne sait pas membre : `gina`, absente de la liste, en témoigne.
  await order("liste frank");
  await order("arrive-seul gina");
  await order("arrive-seul frank");
  check("membre que la synchronisation n'a pas dit : le moteur remet son adhésion, la page le montre", await until(async () => journal.includes("ADHÉSION p0 @frank:example.org") && (await tileOf("p0", "@frank"))), await tiles("p0"));
  check("qui la liste des membres ne nomme pas n'a pas de vignette", (await tiles("p0")).length === 4, await tiles("p0"));
  await order("part-seul frank");
  await order("part-seul gina");
  check("parti, il n'a plus de vignette", await until(async () => (await tiles("p0")).length === 3), await tiles("p0"));

  // Un compte qui arrive dans le salon : ses appareils ne sont pas encore lus.
  await order("illisible 1");
  await order("arrive EVE");
  await order("cle EVE 0 0");
  check("sa première relecture ratée, la clé d'un nouvel arrivant est écartée", await discarded(0, "EVE", "ecartee"), journal.filter((line) => line.startsWith("ÉCARTÉE")));
  await order("illisible 0");
  await order("entre EVE");
  check("sa vignette le dit", await until(async () => (await tileOf("p0", "@eve"))?.includes("a été écartée")), await tiles("p0"));
  await order("cle EVE 0 1");
  check("la clé suivante est relue et passe : la vignette redevient normale", await until(async () => journal.includes("CLÉ p0 EVE") && (await tileOf("p0", "@eve"))?.includes("Connexion")), await tiles("p0"));
  await order("sort EVE");
  check("parti, il n'a plus de vignette", await until(async () => (await tiles("p0")).length === 3), await tiles("p0"));

  await order("entre DAVE2");
  await order("cle DAVE2 0 0");
  check("la clé d'un appareil non signé est écartée", await discarded(0, "DAVE2", "non_verifie"), journal.filter((line) => line.startsWith("ÉCARTÉE")));
  check("sa vignette le dit, avec le compte et l'appareil", await until(async () => (await tileOf("p0", "DAVE2"))?.includes("n’est pas vérifié")), await tiles("p0"));
  await pause(1_000);
  check("les pages ne lui envoient pas leur clé", !sentTo("DAVE2") && sentTo("CARL"), journal.filter((line) => line.includes("message d'appareil")).slice(-6));
  await order("sort DAVE2");

  // Une clé qui n'annonce pas l'appareil qui l'envoie, vers deux pages.
  await order("cle ALICE2 0 0");
  await order("cle ALICE2 1 0");
  const first_device = new URLSearchParams(links.get("p0").hash.replace(/^\??/, "")).get("appareil");
  check("elle n'arrive à aucune des deux", (await discarded(0, first_device, "ecartee")) && (await discarded(1, first_device, "ecartee")), journal.filter((line) => line.startsWith("ÉCARTÉE")));
  const before = await received("p1", speaker);
  await pause(1_500);
  const after = await received("p0", await identity("p1"));
  check("l'appel continue de se voir et de s'entendre", (await received("p0", await identity("p2"))).images > 5 && after.images > 5 && !(await tileOf("p1", "masqués")), { before, after, tiles: await tiles("p1") });

  if (!real) {
    console.log("== Une piste reçue en clair");
    const bare = await identity("p2");
    const media = () => frames.p0.locator("#participants li", { hasText: "sans chiffrement" }).locator("video, audio").count();
    const played = () => frames.p0.locator("video, audio").count();
    const all = await played();
    await frames.p0.evaluate((who) => window.banc.announceBare(who, true), bare);
    check("la page le dit", await until(async () => (await tileOf("p0", "sans chiffrement"))?.includes("@carlg")), await tiles("p0"));
    check("elle n'est ni montrée ni jouée", (await media()) === 0 && (await played()) === all - 2, { all, left: await played() });
    await frames.p0.evaluate((who) => window.banc.announceBare(who, false), bare);
    check("chiffrée de nouveau, elle revient", await until(async () => !(await tileOf("p0", "sans chiffrement"))), await tiles("p0"));
  }

  console.log("== Un écran partagé");
  const share = (name, on) => frames[name].evaluate((yes) => window.banc.share(yes), on);
  /** Les vignettes d'écran : leur nom, la teinte au milieu de l'image, et leurs sons. */
  const screens = (name) =>
    frames[name].locator("#screens li").evaluateAll((list) =>
      list.map((tile) => {
        const video = tile.querySelector("video");
        const pen = Object.assign(document.createElement("canvas"), { width: 1, height: 1 }).getContext("2d");
        if (video?.videoWidth) pen.drawImage(video, video.videoWidth / 2, video.videoHeight / 2, 1, 1, 0, 0, 1, 1);
        const [r, g, b] = pen.getImageData(0, 0, 1, 1).data;
        return { name: tile.querySelector("b").textContent, yellow: r > 150 && g > 130 && b < 100, sounds: tile.querySelectorAll("audio").length };
      }),
    );
  /** `count` écrans jaunes, chacun avec son son s'il y en a un à entendre. */
  const shows = async (said, name, count) => {
    const good = await until(async () => {
      const list = await screens(name);
      return list.length === count && list.every((one) => one.yellow && one.name.startsWith("Écran de ") && one.sounds === (real ? 1 : 0));
    });
    check(said, good, { screens: await screens(name), tiles: await tiles(name) });
  };
  const announced = (name) => frames[name].locator("#announce").innerText();
  const counted = async (name) => [(await tiles(name)).length, await frames[name].locator("#head-count").innerText()];

  const people = await counted("p0");
  await share("p2", true);
  await shows("p0 voit l'écran de p2 dans sa propre vignette", "p0", 1);
  await shows("p1 aussi", "p1", 1);
  check("et le lecteur d'écran l'apprend", await until(async () => (await announced("p0")).includes("partage son écran")), await announced("p0"));
  await sees("p0", "p2");
  check("l'écran ne compte pas comme une personne", String(await counted("p0")) === String(people), { people, now: await counted("p0") });
  await share("p1", true);
  await shows("deux partages : deux vignettes d'écran", "p0", 2);
  await share("p1", false);
  await shows("p1 arrête : il n'en reste qu'une", "p0", 1);
  check("l'arrêt est annoncé", await until(async () => (await announced("p0")).includes("ne partage plus son écran")), await announced("p0"));

  /** L'écran entier à l'écran, ses commandes en dessous. */
  const whole = () =>
    frames.p0.evaluate(() => {
      const list = document.getElementById("screens");
      const video = list.querySelector("video");
      const seen = video.getBoundingClientRect();
      const controls = document.getElementById("controls").getBoundingClientRect();
      return {
        fit: getComputedStyle(video).objectFit,
        width: Math.round(seen.width),
        across: list.clientWidth,
        above: seen.bottom <= controls.top + 0.5,
        controls: controls.bottom <= innerHeight + 0.5,
      };
    });
  const tall = (height) => page.$eval('iframe[name^="p0|"]', (frame, size) => frame.setAttribute("height", size), height);
  for (const [width, height] of [[420, 640], [1200, 600], [320, 640]]) {
    await wide(width);
    await tall(height);
    await pause(700);
    const seen = await whole();
    check(
      `à ${width} points de large, l'écran prend la largeur, entier, au-dessus des commandes`,
      seen.fit === "contain" && seen.width >= seen.across - 30 && seen.above && seen.controls,
      seen,
    );
  }
  check("à 320 points de large avec un écran, rien ne dépasse", (await overflow()).length === 0, await overflow());
  await wide(420);
  await tall(640);

  if (!real) {
    const bare = await identity("p2");
    await frames.p0.evaluate((who) => window.banc.announceBare(who, true), bare);
    check("un écran reçu en clair n'a plus de vignette", await until(async () => (await screens("p0")).length === 0), await screens("p0"));
    check("la vignette de la personne dit pourquoi", (await tileOf("p0", "sans chiffrement"))?.includes("@carlg"), await tiles("p0"));
    await frames.p0.evaluate((who) => window.banc.announceBare(who, false), bare);
    await shows("chiffré de nouveau, l'écran revient", "p0", 1);
  }
  await share("p2", false);
  await shows("p2 arrête : plus d'écran", "p0", 0);
  // Gardé pendant la suite : p2 le trouvera en revenant.
  await share("p0", true);

  console.log("== Quelqu'un part et revient");
  const gone = await identity("p2");
  await click("p2", "leave");
  check("la page le dit à qui part", await says("p2", "Vous avez quitté"), await status("p2"));
  check("les autres ne le voient plus", await until(async () => (await tiles("p0")).length === 2 && (await tiles("p1")).length === 2), await tiles("p0"));
  await pause(11_000);
  check("il revient", await join("p2"), { status: await status("p2"), failed: await frames.p2.evaluate(() => window.rates) });
  await frames.p2.locator("h1").click();
  await sees("p0", "p2");
  await sees("p2", "p1");
  check("sous la même identité", (await identity("p2")) === gone);
  await shows("p2 trouve en entrant l'écran que p0 partageait déjà", "p2", 1);
  await share("p0", false);
  await shows("p0 arrête : plus d'écran", "p2", 0);

  const others = (name) => NAMES.filter((other) => other !== name);
  const state = async (name) => ({
    name,
    status: await status(name),
    video: await frames[name].evaluate(() => ({ state: window.banc?.state?.(), failed: window.rates?.slice(-4) })),
  });
  const expired = () => journal.filter((line) => line.includes("départ par expiration")).length;
  /** `name` perd Matrix et le serveur vidéo, un temps chacun. */
  const cut = async (name, matrix, away) => {
    await order(`panne ${matrix} ${NAMES.indexOf(name)}`);
    if (real) {
      const [device, owner] = [...owners].find(([, owner]) => owner.name === name);
      unreachable.set(device, Date.now() + away);
      await video.remove(owner.identity, owner.room);
    } else await frames[name].evaluate((ms) => window.banc.drop(ms), away);
    check(`${name} dit qu'il se reconnecte`, await says(name, "Reconnexion", 3_000), await status(name));
  };

  // Sur le faux serveur vidéo, la page n'ouvre aucun appareil : c'est la bibliothèque qui le fait.
  if (real) {
    console.log("== Partir pendant qu'un appareil s'ouvre");
    const devices = (name) => frames[name].evaluate(() => window.appareils);
    const live = () => frames.p2.evaluate(() => window.appareils.pistes.filter((track) => track.readyState === "live").map((track) => track.kind));
    const device = (what, ...args) => frames.p2.evaluate(([what, args]) => window.appareils[what](...args), [what, args]);
    const forget = () => frames.p2.evaluate(() => (window.appareils.demandes.length = 0));
    const asked = (kind) => until(async () => (await devices("p2")).demandes.includes(kind), 20_000);
    /** Quitte pendant la demande, la laisse aboutir, et dit ce qui reste tenu et demandé. */
    const leaveMeanwhile = async (said) => {
      await click("p2", "leave");
      await says("p2", "Vous avez quitté");
      // La réponse arrive une fois la salle fermée.
      await pause(3_000);
      await device("rendre");
      await pause(1_000);
      const left = { tenus: await live(), demandes: (await devices("p2")).demandes };
      check(said, left.tenus.length === 0 && left.demandes.length === 1, left);
      // Le départ programmé d'une entrée quittée trop vite doit être passé.
      await pause(11_000);
    };

    await click("p2", "leave");
    check("quitter lâche micro et caméra tout de suite", (await live()).length === 0, await live());
    await pause(11_000);

    await forget();
    await device("retenir");
    await click("p2", "join");
    await asked("audio");
    await leaveMeanwhile("à l'entrée : le micro est arrêté dès qu'il arrive, la caméra n'est pas demandée");

    await frames.p2.evaluate(() => window.appareils.refuses.push("audio"));
    await click("p2", "join");
    await says("p2", "Vous êtes dans l’appel");
    await until(async () => (await live()).includes("video"));
    await frames.p2.evaluate(() => (window.appareils.refuses.length = 0));
    await forget();
    await device("retenir");
    await click("p2", "microphone");
    await asked("audio");
    await leaveMeanwhile("au bouton du micro : rien ne reste ouvert");

    await click("p2", "join");
    await says("p2", "Vous êtes dans l’appel");
    await until(async () => (await live()).length === 2);
    await forget();
    await device("retenir");
    const [, owner] = [...owners].find(([, one]) => one.name === "p2");
    await video.remove(owner.identity, owner.room);
    await asked("audio");
    await leaveMeanwhile("au retour d'une coupure : rien ne reste ouvert ni ne s'ouvre");

    check("p2 revient pour la suite", await join("p2"), await status("p2"));
    await frames.p2.locator("h1").click();
    await sees("p0", "p2");
  }

  console.log("== Une coupure courte");
  const before_cut = expired();
  await cut("p2", 5_000, 3_000);
  check("p2 revient", await says("p2", "Vous êtes dans l’appel", 20_000), await state("p2"));
  for (const other of others("p2")) await sees("p2", other);
  await sees("p0", "p2");
  check("le serveur ne l'a pas retiré", expired() === before_cut, journal.filter((line) => line.includes("départ")).slice(-6));

  console.log("== Une coupure longue");
  await cut("p2", 30_000, 28_000);
  check("le serveur finit par le retirer, les autres ne le voient plus", await until(async () => (await tiles("p0")).length === 2, 30_000), { expired: expired(), tiles: await tiles("p0") });
  check("p2 revient, puisqu'il reste du monde", await says("p2", "Vous êtes dans l’appel", 45_000), await state("p2"));
  check("chacun revoit trois participants", await until(async () => (await Promise.all(NAMES.map(tiles))).every((list) => list.length === 3)), await Promise.all(NAMES.map(tiles)));
  for (const other of others("p2")) await sees("p2", other);
  await sees("p0", "p2");

  if (real) {
    const all = async (text, delay) => (await Promise.all(NAMES.map((name) => says(name, text, delay)))).every(Boolean);
    for (const [away, name] of [[3_000, "brièvement"], [60_000, "une minute"]]) {
      console.log(`== Le serveur vidéo s'arrête ${name}, puis repart`);
      await video.stop();
      check("les trois disent qu'elles se reconnectent", await all("Reconnexion", 30_000), await Promise.all(NAMES.map(status)));
      await pause(away);
      await video.start();
      check("les trois reviennent", await all("Vous êtes dans l’appel", 60_000), await Promise.all(NAMES.map(state)));
      for (const one of NAMES) for (const other of others(one)) await sees(one, other);
    }
  }

  console.log("== Une coupure dont on revient quand l'appel est fini");
  await cut("p2", 30_000, 28_000);
  await click("p0", "leave");
  await click("p1", "leave");
  check("p2 dit que l'appel est terminé", await says("p2", "L’appel est terminé", 60_000), await status("p2"));
  await pause(3_000);
  check("sans en lancer un autre", !journal.some((line) => line.startsWith("LANCERAIT")), journal.filter((line) => /^(LANCERAIT|FAIT|SERVEUR présence|SERVEUR départ d)/.test(line)).slice(-8));
  check("et sans autre refus du moteur", journal.filter((line) => line.startsWith("REFUSÉ")).length === refusals, journal.filter((line) => line.startsWith("REFUSÉ")));

  const devices = journal.filter((line) => line.includes("message d'appareil"));
  check("le serveur ne voit que des clés chiffrées", devices.length > 0 && devices.every((line) => line.includes("m.room.encrypted")), devices.slice(0, 4));
  const refused = journal.filter((line) => /not granted|Not allowed/i.test(line));
  check("le pilote ne refuse rien à la page", refused.length === 0, refused.slice(0, 4));
  // Avec un vrai serveur coupé exprès, le navigateur écrit lui-même ses échecs de réseau : la page
  // n'y peut rien. Tout le reste compte.
  const network = /^console : (Failed to load resource|WebSocket connection to )/;
  const own = real ? complaints.filter((said) => !network.test(said)) : complaints;
  check("aucune erreur dans les pages, rien d'elles dans la console", own.length === 0, own.slice(0, 8));
  check("aucune expression que WebKit refuse avant macOS 13.3 n'est fabriquée pendant ces appels", lookbehind.length === 0, lookbehind.slice(0, 5));
} catch (error) {
  failures++;
  console.log("ARRÊT", String(error.message).slice(0, 600), "\n", journal.slice(-15).join("\n"));
} finally {
  for (const socket of sockets) socket.destroy();
  engine.stdin.end();
  await video.stop();
  if (process.env.BANC_JOURNAL) writeFileSync(process.env.BANC_JOURNAL, `${journal.join("\n")}\n`);
  await browser.close();
  site.close();
  rmSync(output, { recursive: true, force: true });
}
const served = real ? "serveur LiveKit" : "faux serveur vidéo";
console.log(failures ? `${failures} échec(s) (${browserName}, ${served})` : `Tout passe (${browserName}, ${served})`);
process.exit(failures ? 1 : 0);
