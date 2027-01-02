// Branche jetable (#1489) : les gestes joués dans la page, un par lancement. `marque(nom)` date un moment.
(() => {
  const pause = (ms) => new Promise((ok) => setTimeout(ok, ms));
  const attendre = async (quoi, dit) => {
    for (let i = 0; i < 200; i++) {
      const trouve = quoi();
      if (trouve) return trouve;
      await pause(50);
    }
    throw new Error(`introuvable : ${dit}`);
  };
  const ligne = (nom) => [...document.querySelectorAll(".srow")].find((e) => e.textContent.includes(nom));
  const ouvrir = async (nom) => {
    (await attendre(() => ligne(nom), nom)).click();
    await attendre(() => document.title.includes(nom), `titre ${nom}`);
    await attendre(() => document.querySelector(".msg[data-id]"), "messages");
    await pause(700);
  };
  const canal = (i) => `canal-${String(i).padStart(3, "0")}`;
  const defiler = () => document.querySelector("main .scroller");
  const vivantes = () => (window.__lignes ??= []).map((g) => g.filter((w) => w.deref()).length);
  const remonter = async () => {
      await ouvrir("historique-long");
      let avant = 0;
      for (let i = 0; i < 120; i++) {
        const el = defiler();
        el.scrollTop = -el.scrollHeight;
        await pause(150);
        const nombre = document.querySelectorAll("main .msg[data-id]").length;
        if (nombre >= 1000) break;
        avant = nombre;
      }
      const nombre = document.querySelectorAll("main .msg[data-id]").length;
      if (nombre < 1000) throw new Error(`historique : ${nombre} messages (avant : ${avant})`);
      // Les lignes des ouvertures d'avant sont-elles encore en mémoire, faute de ramasse-miettes ?
      const anciennes = vivantes();
      window.__lignes.push([...document.querySelectorAll("main .msg[data-id]")].map((e) => new WeakRef(e)));
      window.__marque?.(`mille messages affichés, anciennes lignes vivantes : ${anciennes.join(" / ") || "aucune ouverture"}`);
  };
  const gestes = {
    repos: async () => {},
    // Vingt canaux jamais vus à chaque répétition : ce qui est gardé par canal s'y voit.
    canaux: async (n) => {
      for (let i = 0; i < 20; i++) await ouvrir(canal(10 + n * 20 + i));
    },
    // Les mêmes vingt canaux à chaque fois.
    retours: async () => {
      for (let i = 0; i < 20; i++) await ouvrir(canal(10 + i));
    },
    historique: async () => {
      await remonter();
      // Redescendre en passant sur tout : ce qui se dessine se garde.
      const el = defiler();
      for (let y = -el.scrollHeight; y < 0; y += 700) {
        el.scrollTop = y;
        await pause(30);
      }
      await ouvrir(canal(1));
    },
    // Le même, avec une minute dans l'autre canal avant d'y revenir.
    posement: async (n) => {
      if (n) await pause(60000);
      await gestes.historique();
    },
    // Remonter à mille, partir une minute, puis revenir sans remonter : le plus haut du seul retour.
    retour: async () => {
      await remonter();
      await ouvrir(canal(1));
      await pause(60000);
      let lignes = 0;
      const compter = () => (lignes = Math.max(lignes, document.querySelectorAll("main .msg[data-id]").length));
      const vues = new MutationObserver(() => document.title.includes("historique-long") && compter());
      window.__marque?.("RETOUR");
      vues.observe(document.body, { childList: true, subtree: true });
      const debut = performance.now();
      await ouvrir("historique-long");
      const duree = performance.now() - debut - 700;
      await pause(5000);
      vues.disconnect();
      window.__marque?.(`FIN RETOUR, ${lignes} lignes au plus, ouvert en ${duree.toFixed(0)} ms`);
      await ouvrir(canal(1));
    },
    // Mille messages affichés : combien prend l'arrivée d'un message, jusqu'à la mise en page faite ?
    arrivee: async () => {
      await remonter();
      defiler().scrollTop = 0;
      await pause(2000);
      const temps = [];
      for (let i = 0; i < 40; i++) {
        const donner = window.__arrivee();
        await pause(150);
        const debut = performance.now();
        const id = donner();
        while (!document.querySelector(`main .msg[data-id="${id}"]`)) await Promise.resolve();
        void defiler().scrollHeight;
        temps.push(performance.now() - debut);
      }
      temps.sort((a, b) => a - b);
      window.__marque?.(`ARRIVÉE d'un message : médiane ${temps[20].toFixed(0)} ms, de ${temps[0].toFixed(0)} à ${temps[39].toFixed(0)} ms`);
      await ouvrir(canal(1));
    },
    photos: async () => {
      await ouvrir("photos");
      await attendre(() => document.querySelector("main .msg-image img"), "photo");
      const el = defiler();
      for (let y = 0; y > -el.scrollHeight; y -= 300) {
        el.scrollTop = y;
        await pause(80);
      }
      await ouvrir(canal(1));
    },
    engrand: async () => {
      await ouvrir("photos");
      await attendre(() => document.querySelectorAll("main .msg-image-open").length >= 10, "photos à ouvrir");
      for (let i = 0; i < 10; i++) {
        document.querySelectorAll("main .msg-image-open")[i].click();
        await attendre(() => [...document.querySelectorAll('[role="dialog"] img')].some((e) => !e.hidden && e.complete && e.naturalWidth > 2000), "photo en grand");
        await pause(500);
        window.dispatchEvent(new KeyboardEvent("keydown", { key: "Escape", bubbles: true }));
        await attendre(() => !document.querySelector('[role="dialog"]'), "photo refermée");
        await pause(200);
      }
      await ouvrir(canal(1));
    },
    emoji: async () => {
      const bouton = () => document.querySelector('main button[aria-label="Insérer un emoji"]');
      (await attendre(bouton, "bouton emoji")).click();
      const grille = await attendre(() => document.querySelector(".emoji-grid"), "grille");
      await attendre(() => document.querySelectorAll(".emoji-cell").length > 500, "tous les emoji");
      for (let y = 0; y < grille.scrollHeight; y += 250) {
        grille.scrollTop = y;
        await pause(40);
      }
      bouton().click();
      await attendre(() => !document.querySelector(".emoji-grid"), "sélecteur refermé");
      await pause(500);
    },
    fil: async () => {
      await ouvrir(canal(0));
      for (let i = 0; i < 5; i++) {
        (await attendre(() => document.querySelector("main .thread-link"), "fil")).click();
        await attendre(() => document.querySelectorAll(".rhs-list .msg[data-id]").length > 90, "réponses");
        await pause(600);
        window.dispatchEvent(new KeyboardEvent("keydown", { key: "Escape", bubbles: true }));
        await attendre(() => !document.querySelector(".rhs-list"), "fil refermé");
        await pause(300);
      }
    },
  };
  gestes.tout = async (n) => {
    for (const nom of ["canaux", "historique", "photos", "engrand", "emoji", "fil"]) await gestes[nom](n);
  };
  window.__jouer = async (nom, fois, marque) => {
    window.__marque = marque;
    for (let n = 0; n < fois; n++) {
      await gestes[nom](n);
      marque(`fin ${n + 1}`);
      await pause(3000);
    }
    return `${document.querySelectorAll("*").length} éléments dans la page, lignes vivantes par ouverture : ${vivantes().join(" / ")}`;
  };
  window.__prete = () => !!ligne("canal-000") && !!document.querySelector(".msg[data-id]");
})();
