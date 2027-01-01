import { defineConfig, type Plugin } from "vite";
import react from "@vitejs/plugin-react";
// @ts-expect-error type error without @types/node package
import process from "node:process";
const host = process.env.TAURI_DEV_HOST;

/**
 * Ce que WebKit ne lit que depuis macOS 13.3 et iOS 16.4, après nos versions minimales. Trouvé dans
 * le code livré, dépendances comprises, cela arrête la construction :
 * - une assertion arrière (#1243) : écrite telle quelle, une seule suffit pour qu'il refuse tout le
 *   fichier. `build.target` n'en fait qu'un appel à `RegExp`, qui échoue quand il s'exécute, comme
 *   pour celles d'une chaîne ;
 * - une règle `@media` écrite avec `<` ou `>` (#1392) : il l'ignore. `build.target` les traduit.
 *   Celles de `@container` restent : il les lit depuis qu'il connaît `@container` (macOS 13).
 *
 * Les pages embarquées du moteur, qui ne passent pas par ici, ont leur essai :
 * `src/coque/moteurs-anciens.test.ts`.
 */
const LOOKBEHIND = /\(\?<[=!]/g;
/** Hors des scripts : un texte « @media » suivi d'une flèche `=>` y passerait pour une règle. */
const MEDIA_RANGE = /@media[^{;]*[<>]/g;

export const oldEngines = (unused?: RegExp): Plugin => ({
  name: "alpaga-moteurs-anciens",
  apply: "build",
  generateBundle: {
    order: "post",
    handler(_options, bundle) {
      const found = Object.values(bundle).flatMap((file) => {
        // `unused` : des modules dont le code cherché n'est jamais appelé, et qui sont donc laissés de côté.
        const code = () =>
          unused && file.type === "chunk"
            ? Object.entries(file.modules)
                .filter(([id]) => !unused.test(id.replaceAll("\\", "/")))
                .map(([, module]) => module.code ?? "")
                .join("\n")
            : "";
        const text = file.type === "chunk" ? (unused ? code() : file.code) : typeof file.source === "string" ? file.source : "";
        const ranges = file.type === "chunk" ? [] : [...text.matchAll(MEDIA_RANGE)];
        return [...text.matchAll(LOOKBEHIND), ...ranges].map(
          ({ index }) => `${file.fileName} : ${text.slice(Math.max(0, index - 40), index + 40)}`,
        );
      });
      if (found.length)
        this.error(`Illisible avant macOS 13.3 et iOS 16.4 :\n${found.join("\n")}`);
    },
  },
});

// https://vite.dev/config/
export default defineConfig(() => ({
  plugins: [react(), oldEngines()],

  // Deux pages : l'app, et la fenêtre de confirmation de l'adresse du service
  // de synthèse (#1033, src-tauri/src/digest_confirm.rs).
  build: {
    // Safari 16.0 : le WebKit d'iOS 16.0, un peu plus ancien que celui de macOS 13.0 (#1392). Ce sont
    // les versions minimales de `tauri.conf.json` et de `tauri.ios.conf.json` : les changer ensemble.
    // La cible traduit l'écriture, pas une fonction qui manquerait au système.
    target: "safari16",
    rolldownOptions: {
      input: {
        main: "index.html",
        "confirmer-adresse": "confirmer-adresse.html",
      },
    },
  },

  // Vite options tailored for Tauri development and only applied in `tauri dev` or `tauri build`
  //
  // 1. prevent Vite from obscuring rust errors
  clearScreen: false,
  // 2. tauri expects a fixed port, fail if that port is not available
  server: {
    port: 1420,
    strictPort: true,
    host: host || false,
    hmr: host
      ? {
          protocol: "ws",
          host,
          port: 1421,
        }
      : undefined,
    watch: {
      // 3. tell Vite to ignore watching `src-tauri`
      ignored: ["**/src-tauri/**"],
    },
  },
}));
