// Tests de l'interface (npm test) : fichiers *.test.ts(x) à côté du code.
// À part de vite.config.ts : le build de l'app ne dépend pas de Vitest.
import { defineConfig } from "vitest/config";
import react from "@vitejs/plugin-react";

export default defineConfig({
  plugins: [react()],
  test: {
    include: ["src/**/*.test.{ts,tsx}"],
  },
});
