// Rapporteur de la CI, à côté de « list » : quand la suite s'arrête à sa durée limite
// (`globalTimeout`), il nomme les essais qui tournaient, et depuis combien de temps. Playwright
// ne le dit pas : il les compte parmi ceux qui n'ont pas tourné. Il le dit aussi en tête du
// lancement, sur GitHub : manquer de temps n'est pas un essai en échec (#1927).

import { appendFileSync } from "node:fs";
import type { FullConfig, FullResult, Reporter, Suite, TestCase, TestResult } from "@playwright/test/reporter";

export default class EssaisEnCours implements Reporter {
  private enCours = new Map<TestCase, number>();
  private finis = new Set<TestCase>();
  private total = 0;
  private minutes = 0;

  onBegin(config: FullConfig, suite: Suite) {
    this.total = suite.allTests().length;
    this.minutes = Math.round(config.globalTimeout / 60_000);
  }

  onTestBegin(essai: TestCase) {
    this.enCours.set(essai, Date.now());
  }

  onTestEnd(essai: TestCase, resultat: TestResult) {
    // Interrompu par l'arrêt de la suite : il tournait encore.
    if (resultat.status === "interrupted") return;
    this.enCours.delete(essai);
    this.finis.add(essai);
  }

  onEnd(resultat: FullResult) {
    if (resultat.status !== "timedout") return;
    const lignes = [...this.enCours].map(([essai, debut]) => {
      const [, projet, fichier] = essai.titlePath();
      const secondes = Math.round((Date.now() - debut) / 1000);
      return `[${projet}] ${fichier}:${essai.location.line} › ${essai.title}, depuis ${secondes} s`;
    });
    console.log(["\nEssais en cours à l'arrêt de la suite :", ...lignes.map((l) => `  ${l}`)].join("\n"));

    const resume = process.env.GITHUB_STEP_SUMMARY;
    if (!resume) return;
    const rates = [...this.finis].filter((essai) => essai.outcome() === "unexpected").length;
    const phrase =
      `La suite s'est arrêtée à sa limite de ${this.minutes} min, avec ${this.finis.size} essais finis sur ${this.total}. ` +
      (rates ? `Parmi eux, en échec : ${rates}.` : "Aucun n'a échoué : c'est le temps qui a manqué.");
    console.log(`::error title=Durée limite atteinte::${phrase}`);
    const liste = lignes.length ? `\n\nEssais en cours à l'arrêt :\n\n${lignes.map((l) => `- \`${l}\``).join("\n")}` : "";
    appendFileSync(resume, `**${phrase}**${liste}\n`);
  }

  printsToStdio() {
    return false;
  }
}
