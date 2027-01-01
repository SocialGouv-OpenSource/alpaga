// La page d'appel (#1161), construite à part de l'interface : `src/page-appel/` vers `dist-appel/`,
// que l'app pour Mac joint à ses ressources (`src-tauri/tauri.macos.conf.json`).
//
// À part, pour que ses bibliothèques n'entrent jamais dans la page du chat
// (`src/page-appel/construction.test.ts` lit les deux constructions).

import { readFileSync, readdirSync } from "node:fs";
import { resolve } from "node:path";
import { defineConfig, type Plugin } from "vite";
import { oldEngines } from "./vite.config.ts";

const HERE = import.meta.dirname;
/** Les dépendances de la page, en versions exactes dans package.json. */
export const LIBRARIES = ["matrix-js-sdk", "matrix-widget-api", "livekit-client"];
/** Le chiffrement de Matrix en WebAssembly : la page ne l'embarque pas, c'est le moteur qui chiffre. */
const CRYPTO_WASM = "@matrix-org/matrix-sdk-crypto-wasm";

/**
 * Son seul point d'entrée, remplacé : 5 Mo de moins, et la politique de la page refuse le
 * WebAssembly. S'il était appelé, l'erreur le dirait.
 */
const noMatrixCrypto: Plugin = {
  name: "alpaga-sans-chiffrement-matrix",
  enforce: "pre",
  load(id) {
    if (/matrix-js-sdk\/lib\/rust-crypto\/index\.js$/.test(id)) {
      return "export async function initRustCrypto() { throw new Error('chiffrement Matrix absent de la page'); }";
    }
  },
};

interface Locked {
  dependencies?: Record<string, string>;
  optionalDependencies?: Record<string, string>;
  peerDependencies?: Record<string, string>;
  peerDependenciesMeta?: Record<string, { optional?: boolean }>;
}

/** Les dossiers des bibliothèques et de tout ce qu'elles tirent, d'après le fichier de verrou. */
function locked(): string[] {
  const { packages } = JSON.parse(readFileSync(resolve(HERE, "package-lock.json"), "utf8")) as {
    packages: Record<string, Locked>;
  };
  const seen = new Set<string>();
  const visit = (from: string, name: string) => {
    // Comme Node : le `node_modules` le plus proche, puis en remontant.
    const under = (base: string) => `${base ? `${base}/` : ""}node_modules/${name}`;
    let base = from;
    while (base && !packages[under(base)]) {
      base = base.includes("/node_modules/") ? base.slice(0, base.lastIndexOf("/node_modules/")) : "";
    }
    const found = under(base);
    // Les types ne sont pas du code, et le chiffrement en WebAssembly est retiré.
    if (seen.has(found) || name === CRYPTO_WASM || name.startsWith("@types/")) return;
    const entry = packages[found];
    if (!entry) throw new Error(`${name} manque au fichier de verrou`);
    seen.add(found);
    const peers = Object.keys(entry.peerDependencies ?? {}).filter((peer) => !entry.peerDependenciesMeta?.[peer]?.optional);
    for (const next of [...Object.keys({ ...entry.dependencies, ...entry.optionalDependencies }), ...peers]) visit(found, next);
  };
  for (const name of LIBRARIES) visit("", name);
  return [...seen];
}

/**
 * Les licences de tout le code qui peut entrer dans la page, et leurs textes, joints à l'app.
 * Arrête la construction sur une licence absente ou GNU.
 *
 * Deux relevés ensemble : ce que la construction a pris, et tout ce que les bibliothèques tirent
 * d'après le fichier de verrou, car livekit-client embarque lui-même une partie des siennes, que
 * le paquet construit ne nommerait pas.
 */
function licences(used: Set<string>): Plugin {
  return {
    name: "alpaga-licences",
    apply: "build",
    generateBundle() {
      const folders = new Set([...locked(), ...used]);
      const texts = [...folders].sort((a, b) => a.localeCompare(b)).map((folder) => {
        const at = resolve(HERE, folder);
        const { name, version, license } = JSON.parse(readFileSync(resolve(at, "package.json"), "utf8")) as {
          name: string;
          version: string;
          license?: string;
        };
        if (!license) this.error(`${name} ne dit pas sa licence`);
        if (/GPL/i.test(license)) this.error(`${name} est sous ${license}`);
        let files = readdirSync(at)
          .filter((file) => /^(licen[cs]e|notice|copying)/i.test(file))
          .map((file) => resolve(at, file));
        // Un paquet sans fichier de licence : ses mentions sont reprises à la main.
        if (!files.length) files = [resolve(HERE, "src/page-appel/mentions", `${name.replace("/", "+")}.txt`)];
        const said = files.map((file) => readFileSync(file, "utf8").trim()).join("\n\n");
        return `======== ${name} ${version} : ${license}\n\n${said}`;
      });
      this.emitFile({ type: "asset", fileName: "LICENCES.txt", source: `${texts.join("\n\n")}\n` });
    },
  };
}

/** Les paquets dont un module est entré dans la construction, page et fil de chiffrement. */
function collect(used: Set<string>): Plugin {
  return {
    name: "alpaga-paquets-pris",
    apply: "build",
    moduleParsed({ id }) {
      const found = id.replaceAll("\\", "/").match(/^.*\/(node_modules\/(?:@[^/]+\/)?[^/]+)\//);
      if (found) used.add(found[1]);
    },
  };
}

/**
 * Des expressions que WebKit ne lit que depuis macOS 13.3, écrites dans des chaînes et passées à
 * `RegExp` par du code que la page n'appelle pas : les règles de notification, qu'elle ne charge
 * jamais, et la traduction d'expressions RE2. Sur macOS 13.0, le fichier se lit quand même.
 * Le banc (`outils/banc-appel`) échoue si l'une d'elles est fabriquée pendant ses appels.
 */
const NEVER_CALLED = /\/node_modules\/(matrix-js-sdk\/lib\/pushprocessor\.js$|re2js\/)/;

const used = new Set<string>();

export default defineConfig({
  root: resolve(HERE, "src/page-appel"),
  base: "./",
  publicDir: false,
  plugins: [noMatrixCrypto, collect(used), oldEngines(NEVER_CALLED), licences(used)],
  worker: { plugins: () => [collect(used), oldEngines()] },
  build: {
    outDir: resolve(HERE, "dist-appel"),
    emptyOutDir: true,
    // Comme l'interface : macOS 13.0 au moins.
    target: "safari16",
    // Tout dans des fichiers : la politique de la page refuse les adresses `data:`.
    assetsInlineLimit: 0,
    chunkSizeWarningLimit: 2_000,
  },
});
