// Branche jetable (#1489) : chaque geste marche-t-il dans la page ? Sans mesure. Usage : node verifier.mjs <url>
import { readFileSync } from "node:fs";
import { chromium } from "@playwright/test";
const navigateur = await chromium.launch();
const script = readFileSync(new URL("gestes.js", import.meta.url), "utf8");
for (const nom of ["photos"]) {
  const page = await navigateur.newPage({ viewport: { width: 1280, height: 800 } });
  page.on("pageerror", (e) => console.log("erreur de page :", e.message));
  page.on("console", (m) => console.log("   ", m.text()));
  await page.goto(process.argv[2]);
  await page.evaluate(script);
  await page.waitForFunction(() => window.__prete());
  const t = Date.now();
  const dit = await page.evaluate((n) => window.__jouer(n, 1, (m) => console.log(m)), nom).catch((e) => e.message.split("\n")[0]);
  console.log(nom, Date.now() - t, "ms", dit);
  await page.close();
}
await navigateur.close();
