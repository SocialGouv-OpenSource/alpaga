import { defineConfig, type Plugin } from "vite";
import react from "@vitejs/plugin-react";
// @ts-expect-error type error without @types/node package
import process from "node:process";
const host = process.env.TAURI_DEV_HOST;

/**
 * Arrête la construction si le code livré, dépendances comprises, porte une assertion arrière
 * (#1243). WebKit ne les lit que depuis macOS 13.3 et iOS 16.4 ; avant, une seule suffit pour qu'il
 * refuse tout le fichier, et la construction ne les traduit pas. Celles d'une chaîne comptent
 * aussi : `new RegExp` échouerait. Les pages embarquées du moteur, qui ne passent pas par ici, ont
 * leur essai : `src/coque/moteurs-anciens.test.ts`.
 */
const oldEngines: Plugin = {
  name: "alpaga-moteurs-anciens",
  apply: "build",
  generateBundle: {
    order: "post",
    handler(_options, bundle) {
      const found = Object.values(bundle).flatMap((file) => {
        const text = file.type === "chunk" ? file.code : typeof file.source === "string" ? file.source : "";
        return [...text.matchAll(/\(\?<[=!]/g)].map(
          ({ index }) => `${file.fileName} : ${text.slice(Math.max(0, index - 40), index + 40)}`,
        );
      });
      if (found.length)
        this.error(`Assertion arrière, illisible avant macOS 13.3 et iOS 16.4 :\n${found.join("\n")}`);
    },
  },
};

// https://vite.dev/config/
export default defineConfig(() => ({
  plugins: [react(), oldEngines],

  // Deux pages : l'app, et la fenêtre de confirmation de l'adresse du service
  // de synthèse (#1033, src-tauri/src/digest_confirm.rs).
  build: {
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
