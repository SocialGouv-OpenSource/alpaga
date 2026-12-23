// Rapporteur de la CI, à côté de « list » : quand la suite s'arrête à sa durée limite
// (`globalTimeout`), il nomme les essais qui tournaient, et depuis combien de temps. Playwright
// ne le dit pas : il les compte parmi ceux qui n'ont pas tourné.

import type { FullResult, Reporter, TestCase, TestResult } from "@playwright/test/reporter";

export default class EssaisEnCours implements Reporter {
  private enCours = new Map<TestCase, number>();

  onTestBegin(essai: TestCase) {
    this.enCours.set(essai, Date.now());
  }

  onTestEnd(essai: TestCase, resultat: TestResult) {
    // Interrompu par l'arrêt de la suite : il tournait encore.
    if (resultat.status !== "interrupted") this.enCours.delete(essai);
  }

  onEnd(resultat: FullResult) {
    if (resultat.status !== "timedout") return;
    console.log("\nEssais en cours à l'arrêt de la suite :");
    for (const [essai, debut] of this.enCours) {
      const [, projet, fichier] = essai.titlePath();
      const secondes = Math.round((Date.now() - debut) / 1000);
      console.log(`  [${projet}] ${fichier}:${essai.location.line} › ${essai.title}, depuis ${secondes} s`);
    }
  }

  printsToStdio() {
    return false;
  }
}
