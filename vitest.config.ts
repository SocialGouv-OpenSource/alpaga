// Tests de l'interface (npm test) : fichiers *.test.ts(x) à côté du code.
// À part de vite.config.ts : le build de l'app ne dépend pas de Vitest.
import { defineConfig } from "vitest/config";
import react from "@vitejs/plugin-react";

export default defineConfig({
  plugins: [react()],
  test: {
    include: ["src/**/*.test.{ts,tsx}"],
    // Un processus par fichier d'essais, le réglage par défaut : les essais de temps de
    // markdown.test.ts comptent le temps du processeur de leur seul processus (#421).
    pool: "forks",
    // Huit processus au plus à la fois (#1520). Par défaut un par cœur moins un : trente et un
    // sur un gros poste, qui transforment chacun le graphe du store au même moment ; sur un
    // poste déjà saturé, les plus lents dépassent alors les 5 s d'un essai. Sur une machine de
    // huit cœurs au plus, le réglage par défaut reste sous le plafond : rien ne change.
    maxWorkers: 8,
  },
});
