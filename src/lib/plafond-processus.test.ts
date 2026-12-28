// La suite de l'interface lance peu de processus à la fois (#1520). Par défaut, Vitest en ouvre
// un par cœur moins un : sur un gros poste déjà chargé, le premier essai d'un fichier — celui qui
// importe le store — dépasse alors ses 5 s. Le plafond est dans vitest.config.ts ; cet essai
// l'y garde.

import { expect, test } from "vitest";
import configuration from "../../vitest.config";

test("la suite de l’interface lance huit processus au plus à la fois (#1520)", () => {
  // Sans plafond, c'est un par cœur moins un : l'essai le lit comme sans borne.
  expect(configuration.test?.maxWorkers ?? Infinity).toBeLessThanOrEqual(8);
});
