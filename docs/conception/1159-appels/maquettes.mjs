// Maquettes de #1159 : injectées dans le mode démo, avec les styles de l'app.
// Aucun code de l'app n'est modifié. Lancer `npm run dev -- --port 1437 --strictPort`,
// puis `node docs/conception/1159-appels/maquettes.mjs`.
import { chromium } from "playwright";
import { fileURLToPath } from "node:url";

const URL_DEMO = process.env.ALPAGA_DEMO ?? "http://localhost:1437";
const sortie = fileURLToPath(new URL("./captures/", import.meta.url));

// Le combiné : l'appel. La caméra reste à la « Visio » (#840).
const combine = (t = 16) =>
  `<svg width="${t}" height="${t}" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true" class="icon"><path d="M22 16.9v3a2 2 0 0 1-2.2 2 19.8 19.8 0 0 1-8.6-3.1 19.5 19.5 0 0 1-6-6A19.8 19.8 0 0 1 2.1 4.2 2 2 0 0 1 4.1 2h3a2 2 0 0 1 2 1.7c.1 1 .4 1.9.7 2.8a2 2 0 0 1-.5 2.1L8.1 9.9a16 16 0 0 0 6 6l1.3-1.3a2 2 0 0 1 2.1-.4c.9.3 1.8.6 2.8.7a2 2 0 0 1 1.7 2z"/></svg>`;

const STYLE = `
.a-bandeau{justify-content:flex-start}
.a-bandeau .grow{flex:1;min-width:0}
.a-bandeau .btn{height:30px;padding:0 12px;white-space:nowrap}
.a-appel{display:inline-flex;align-items:center;gap:3px;color:var(--link);font-size:12px;font-weight:600}
.a-barre{display:flex;flex-wrap:wrap;align-items:center;gap:6px 8px;padding:8px 12px;border-top:1px solid var(--side-line);color:var(--side-strong);font-size:13px}
.a-barre b{display:block}.a-barre .grow{flex:1 1 150px;min-width:0}.a-barre .btn{flex:1;height:28px;padding:0 8px;font-size:12px}
.p-planche{display:grid;grid-template-columns:repeat(2,600px);gap:20px;padding:20px;background:var(--side);width:max-content;color:var(--text)}
.p-planche h3{margin:0 0 6px;font-size:14px}
.p-fen{border:1px solid var(--line);border-radius:10px;overflow:hidden;background:var(--bg);box-shadow:0 6px 20px rgba(0,0,0,.15)}
.p-titre{display:flex;align-items:center;gap:8px;padding:0 12px;height:30px;border-bottom:1px solid var(--line);font-size:12.5px;font-weight:600}
.p-titre i{width:11px;height:11px;border-radius:50%;background:var(--line)}
.p-ec{height:250px;background:#101317;color:#c9ced6;display:flex;align-items:center;justify-content:center;text-align:center;font-size:13px;padding:0 40px}
.p-msg{height:250px;display:flex;flex-direction:column;align-items:center;justify-content:center;gap:10px;text-align:center;padding:0 60px;font-size:13.5px}
.p-msg strong{font-size:16px}.p-msg p{margin:0;color:var(--muted)}.p-msg div{display:flex;gap:8px}
.p-tel{width:290px;border:1px solid var(--line);border-radius:22px;overflow:hidden;background:var(--bg)}
.p-tel .a-bandeau{padding:8px 12px}
`;

const bandeau = (texte, action, classe = "btn-primary") =>
  `<div class="banner banner-info a-bandeau" role="group" aria-label="Appel de groupe">${combine()}<span class="grow">${texte}</span>${
    action ? `<button type="button" class="btn ${classe}">${action}</button>` : ""
  }</div>`;
const EN_COURS = "<strong>Appel de groupe en cours</strong> · 3 participants";

const fen = (titre, etiquette, corps) =>
  `<section><h3>${etiquette}</h3><div class="p-fen"><div class="p-titre"><i></i><i></i><i></i>${titre}</div>${corps}</div></section>`;
const msg = (t, p, ...boutons) =>
  `<div class="p-msg"><strong>${t}</strong><p>${p}</p><div>${boutons
    .map((b, i) => `<button type="button" class="btn ${i ? "btn-secondary" : "btn-primary"}">${b}</button>`)
    .join("")}</div></div>`;
const T = "Appel de groupe · #migration-tchap";

const PLANCHE = `<div class="p-planche">
${fen(T, "1. Fenêtre d’appel (960 × 640, mini 640 × 480)", `<div class="p-ec">Écran d’Element Call, tel quel : participants,<br>micro, caméra, partage d’écran, raccrocher</div>`)}
${fen(T, "2. Micro refusé par macOS", msg("Alpaga n’a pas accès au micro", "Autorisez Alpaga dans Réglages Système, Confidentialité et sécurité, Microphone.", "Ouvrir les réglages", "Réessayer"))}
${fen(T, "3. L’appel ne se charge pas", msg("Impossible de rejoindre l’appel", "La connexion au serveur d’appel a échoué.", "Réessayer", "Ouvrir dans Tchap web"))}
${fen("Alpaga", "4. Déjà en appel ailleurs", msg("Quitter l’appel de #migration-tchap ?", "Vous ne pouvez être que dans un appel à la fois.", "Quitter et rejoindre", "Annuler"))}
<section><h3>5. Sans fenêtre d’appel (Windows, Linux, téléphone au début)</h3><div class="p-fen">${bandeau(EN_COURS, "Ouvrir dans Tchap web", "btn-secondary")}</div>
<h3 style="margin-top:20px">6. Serveur sans appels de groupe</h3><div class="p-fen">${bandeau(EN_COURS + "<br>Votre serveur ne permet pas de le rejoindre.", "")}</div></section>
<section><h3>7. Téléphone, esquisse (plus tard)</h3><div class="p-tel"><div class="p-titre">‹ #migration-tchap</div>${bandeau("<strong>Appel en cours</strong> · 3", "Rejoindre")}<div style="height:150px"></div></div></section>
</div>`;

async function ouvrir(browser, theme) {
  const page = await browser.newPage({ viewport: { width: 1280, height: 720 }, colorScheme: theme });
  await page.goto(URL_DEMO);
  await page.getByRole("button", { name: /^migration-tchap/ }).click();
  await page.locator(".head-visio").waitFor();
  await page.addStyleTag({ content: STYLE });
  return page;
}

// Fenêtre principale : appel à rejoindre (avant), ou rejoint (pendant).
async function principale(page, dedans) {
  await page.evaluate(
    ({ html, icone, dedans }) => {
      document.querySelectorAll(".a-bandeau,.a-appel,.a-barre").forEach((e) => e.remove());
      document.querySelector("header.head").insertAdjacentHTML("afterend", html);
      const rang = [...document.querySelectorAll(".srow")].find((e) => e.textContent.includes("migration-tchap"));
      rang.insertAdjacentHTML("beforeend", `<span class="a-appel">${icone}${dedans ? 4 : 3}</span>`);
      if (dedans) {
        const pied = [...document.querySelectorAll("button")].find((b) => b.textContent.includes("Parcourir les canaux"));
        pied.parentElement.insertAdjacentHTML(
          "beforebegin",
          `<div class="a-barre" role="group" aria-label="Appel en cours">${icone}<span class="grow ellipsis"><b>En appel</b>#migration-tchap</span><button type="button" class="btn btn-secondary">Revenir</button><button type="button" class="btn btn-secondary">Quitter</button></div>`,
        );
      }
    },
    {
      html: dedans ? bandeau("<strong>Vous êtes dans l’appel</strong> · 4 participants", "Revenir à l’appel") : bandeau(EN_COURS, "Rejoindre l’appel"),
      icone: combine(13),
      dedans,
    },
  );
}

const jpg = (nom) => ({ path: `${sortie}${nom}.jpg`, type: "jpeg", quality: 72 });
const browser = await chromium.launch({ channel: "chrome" }).catch(() => chromium.launch());
try {
  for (const [theme, nom] of [["light", "clair"], ["dark", "sombre"]]) {
    const page = await ouvrir(browser, theme);
    await principale(page, false);
    await page.screenshot(jpg(`canal-appel-en-cours-${nom}`));
    await principale(page, true);
    await page.screenshot(jpg(`canal-dans-l-appel-${nom}`));
    await page.setViewportSize({ width: 1260, height: 1000 });
    await page.evaluate((html) => (document.body.innerHTML = html), PLANCHE);
    await page.locator(".p-planche").screenshot(jpg(`fenetre-et-limites-${nom}`));
    await page.close();
  }
} finally {
  await browser.close();
}
console.log("captures écrites dans", sortie);
