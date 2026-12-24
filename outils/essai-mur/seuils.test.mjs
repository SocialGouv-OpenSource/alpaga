// `node --test outils/essai-mur/seuils.test.mjs` : chaque seuil refuse ce qu'il doit refuser.
import assert from "node:assert/strict";
import { test } from "node:test";
import { guetter, machine, manques, premierPlanSeul, rien, sorti, tenus, venu } from "./seuils.mjs";

const ecran = [0, 0, 1024, 768];
const barre = ["barre", "barre", "barre"];
const mur = { visible: true, devant: true, cadre: ecran, ecran, dessus: ["app", "app", "app"] };
const fenetre = { visible: true, devant: true, cadre: [10, 10, 900, 600], ecran, dessus: barre };
const cachee = { visible: false, devant: false, ecran, dessus: barre };

test("le mur : les quatre à la fois", () => {
  assert.ok(tenus(venu(mur)));
  for (const defaut of [{ visible: false }, { devant: false }, { cadre: [0, 0, 1024, 728] }, { cadre: undefined }, { dessus: ["app", "app", "barre"] }, { dessus: undefined }])
    assert.equal(manques(venu({ ...mur, ...defaut })).length, 1, JSON.stringify(defaut));
});

test("le premier plan seul manque : ce n'est pas un échec du mur", () => {
  assert.ok(premierPlanSeul(venu({ ...mur, devant: false })));
  assert.ok(!premierPlanSeul(venu(mur)));
  assert.ok(!premierPlanSeul(venu({ ...mur, visible: false })));
  assert.ok(!premierPlanSeul(venu({ ...mur, devant: false, dessus: barre })));
});

test("après Échap : la fenêtre ordinaire", () => {
  assert.ok(tenus(sorti(fenetre)));
  assert.ok(!tenus(sorti(mur)));
  assert.ok(!tenus(sorti(cachee)));
});

test("sans la clé : ni fenêtre, ni ligne au journal", () => {
  assert.ok(tenus(rien(cachee, "coque : rien à dire")));
  assert.ok(!tenus(rien(fenetre, "")));
  assert.ok(!tenus(rien(mur, "")));
  for (const ligne of ["onglet « parc » demandé au lancement, pas ouvert", "onglet « parc » ouvert au lancement", "plein écran pour l'onglet « parc »"])
    assert.ok(!tenus(rien(cachee, ligne)));
});

test("une machine sans barre des tâches ne prouve rien", () => {
  assert.ok(tenus(machine(cachee)));
  assert.ok(!tenus(machine({ ecran })));
});

test("on guette au moins une minute", () => {
  assert.equal(guetter(4), 60);
  assert.equal(guetter(40), 120);
});
