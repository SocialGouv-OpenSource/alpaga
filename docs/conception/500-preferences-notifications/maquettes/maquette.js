// Maquette du ticket #500 : préférences de notification d'un canal.
// Du HTML écrit à la main avec les classes de l'app (src/styles.css,
// src/components/Dialogs.css, src/mobile/mobile.css), sans React : ce fichier
// sert aux deux planches (bureau.html, telephone.html) et au script de captures,
// qui pose la même fenêtre par-dessus le mode démo. Ce n'est pas le code à livrer.

(function () {
  const icone = (trace, taille = 16) =>
    `<svg width="${taille}" height="${taille}" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true" class="icon">${trace}</svg>`;
  const TRACES = {
    fermer: '<path d="M18 6 6 18M6 6l12 12"/>',
    coche: '<path d="m5 12.5 4.5 4.5L19 7.5"/>',
    cloche: '<path d="M18 8A6 6 0 0 0 6 8c0 7-3 9-3 9h18s-3-2-3-9"/><path d="M13.73 21a2 2 0 0 1-3.46 0"/>',
    clocheCoupee:
      '<path d="M13.73 21a2 2 0 0 1-3.46 0"/><path d="M18.63 13A17.89 17.89 0 0 1 18 8"/><path d="M6.26 6.26A5.86 5.86 0 0 0 6 8c0 7-3 9-3 9h14"/><path d="M18 8a6 6 0 0 0-9.33-5"/><path d="m1 1 22 22"/>',
    arobase: '<circle cx="12" cy="12" r="4"/><path d="M16 8v5a3 3 0 0 0 6 0v-1a10 10 0 1 0-4 8"/>',
    inviter:
      '<path d="M16 21v-2a4 4 0 0 0-4-4H6a4 4 0 0 0-4 4v2"/><circle cx="9" cy="7" r="4"/><path d="M19 8v6M22 11h-6"/>',
    membres:
      '<path d="M16 21v-2a4 4 0 0 0-4-4H6a4 4 0 0 0-4 4v2"/><circle cx="9" cy="7" r="4"/><path d="M22 21v-2a4 4 0 0 0-3-3.87M16 3.13a4 4 0 0 1 0 7.75"/>',
    reglages: '<circle cx="12" cy="12" r="3"/><path d="M12 2v3M12 19v3M2 12h3M19 12h3M4.9 4.9l2.1 2.1M17 17l2.1 2.1M4.9 19.1 7 17M17 7l2.1-2.1"/>',
    visio: '<rect x="2" y="6" width="14" height="12" rx="2"/><path d="m16 10.5 6-3.5v10l-6-3.5"/>',
    signet: '<path d="M9 3h6l-1 6 3.5 4h-11L10 9z"/><path d="M12 13v8"/>',
    lien:
      '<path d="M10 13a5 5 0 0 0 7.54.54l3-3a5 5 0 0 0-7.07-7.07l-1.72 1.71"/><path d="M14 11a5 5 0 0 0-7.54-.54l-3 3a5 5 0 0 0 7.07 7.07l1.71-1.71"/>',
    dossier:
      '<path d="M3 7.5A2.5 2.5 0 0 1 5.5 5H9l2 2.5h7.5A2.5 2.5 0 0 1 21 10v7.5a2.5 2.5 0 0 1-2.5 2.5h-13A2.5 2.5 0 0 1 3 17.5z"/>',
    plus: '<path d="M12 5v14M5 12h14"/>',
    chevron: '<path d="m6 9 6 6 6-6"/>',
    telephone: '<rect x="7" y="2" width="10" height="20" rx="2"/><path d="M11 18h2"/>',
    info: '<circle cx="12" cy="12" r="9"/><path d="M12 11v5M12 8h.01"/>',
  };
  const ic = (nom, taille) => icone(TRACES[nom], taille);

  // Les quatre niveaux, dans l'ordre des menus d'aujourd'hui (NOTIFY_CHOICES).
  const niveaux = (direct) => [
    {
      id: "defaut",
      titre: "Par défaut",
      court: direct ? "Tous les messages" : "Mentions et mots-clés",
      desc: direct
        ? "Dans un message direct : tous les messages."
        : "Dans un canal : les mentions et vos mots-clés.",
    },
    { id: "tous", titre: "Tous les messages", desc: "Une notification à chaque nouveau message." },
    {
      id: "mentions",
      titre: "Mentions et mots-clés",
      desc: "Seulement quand on vous mentionne ou qu’un de vos mots-clés apparaît. Les autres messages restent comptés comme non lus.",
    },
    {
      id: "sourdine",
      titre: "Aucune : mettre en sourdine",
      court: "Ni notification ni non-lu",
      desc: direct
        ? "Ni notification ni non-lu : la conversation passe en retrait dans la liste."
        : "Ni notification ni non-lu : le canal passe en retrait dans la liste. Une mention de votre nom garde sa pastille rouge.",
    },
  ];

  /** Les états dessinés. `niveau` : defaut, tous, mentions ou sourdine. */
  const ETATS = {
    defaut: { canal: "#général", niveau: "defaut" },
    room: { canal: "#général", niveau: "tous", sansRoom: true, appareilCoupe: true },
    sourdine: { canal: "#équipe-produit", niveau: "sourdine" },
    direct: { canal: "Marie Lefèvre", direct: true, niveau: "defaut" },
    options: { canal: "#général", niveau: "mentions", sansRoom: true, aConfirmer: true },
    erreur: { canal: "#général", niveau: "defaut", erreur: true },
  };

  const etiquette = (texte) => `<span class="m500-tag">${texte}</span>`;

  function caseACocher({ titre, desc, coche, inactif, tag, id }) {
    return `<label class="choice plain${inactif ? " off" : ""}">
      <input type="checkbox"${coche ? " checked" : ""}${inactif ? ' aria-disabled="true"' : ""}${id ? ` aria-describedby="${id}"` : ""}>
      <span><span class="choice-title">${titre}${tag ? " " + etiquette(tag) : ""}</span>
      <span class="choice-desc"${id ? ` id="${id}"` : ""}>${desc}</span></span></label>`;
  }

  /** Bureau : la fenêtre « Notifications de … ». */
  function fenetre(nom, { telephone = false } = {}) {
    const e = ETATS[nom];
    const sourdine = e.niveau === "sourdine";
    const appareil = telephone ? "ce téléphone" : "cet ordinateur";
    const portee = e.direct
      ? "Pour cette conversation, sur tous vos appareils et dans Tchap web"
      : "Pour ce canal, sur tous vos appareils et dans Tchap web";
    const radios = niveaux(e.direct)
      .map(
        (n) => `<label class="choice${n.id === e.niveau ? " on" : ""}">
        <input type="radio" name="niveau-${nom}"${n.id === e.niveau ? " checked" : ""}>
        <span><span class="choice-title">${n.titre}</span><span class="choice-desc">${n.desc}</span></span></label>`,
      )
      .join("");
    const room = e.direct
      ? ""
      : caseACocher({
          titre: "Ignorer les mentions de tout le canal (@room)",
          desc: sourdine
            ? "Sans objet : le canal est en sourdine."
            : "Un message adressé à tout le canal compte comme un message ordinaire. Les mentions de votre nom vous préviennent toujours.",
          coche: e.sansRoom,
          inactif: sourdine,
          id: `room-${nom}`,
        });
    const aConfirmer = !e.aConfirmer
      ? ""
      : `<fieldset class="m500-group"><legend class="label">Fils de discussion</legend>
        ${caseACocher({
          titre: "Me prévenir des réponses dans les fils où j’ai participé",
          desc: `Sur ${appareil} seulement : Tchap ne sait pas encore suivre un fil.`,
          coche: true,
          tag: "À confirmer",
        })}
        ${caseACocher({
          titre: "Suivre tous les fils de ce canal",
          desc: "Chaque nouveau fil du canal rejoint « Mes fils ».",
          tag: "À confirmer",
        })}
        </fieldset>
        <fieldset class="m500-group"><legend class="label">Messages du canal</legend>
        ${caseACocher({
          titre: "Masquer les arrivées et les départs",
          desc: "« … a rejoint le canal », « … a quitté le canal » ne s’affichent plus ici.",
          tag: "À confirmer · hors ticket",
        })}
        </fieldset>`;
    const note = e.appareilCoupe
      ? `<div class="note warn">${ic("clocheCoupee")}<span>Les notifications sont coupées sur ${appareil} : ce canal ne vous y préviendra pas. <button type="button" class="btn-link">Les rétablir…</button></span></div>`
      : `<div class="note">${ic(telephone ? "telephone" : "info")}<span>Sur ${appareil} : bannières activées, avec le son. <button type="button" class="btn-link">Notifications de ${appareil}…</button></span></div>`;
    const erreur = e.erreur
      ? `<p class="row-error" role="alert">Réglage des notifications impossible : Tchap ne répond pas. Votre choix précédent est conservé.</p>`
      : "";
    return `<div class="overlay" style="--overlay-top: 56px">
      <div class="dialog-shell" role="dialog" aria-modal="true" aria-label="Notifications de ${e.canal}" tabindex="-1">
      <div class="dialog">
        <div class="dialog-head"><div style="flex: 1; min-width: 0"><h2>Notifications de ${e.canal}</h2><p>${portee}</p></div>
          <button type="button" class="icon-btn icon-btn-lg" aria-label="Fermer" title="Fermer">${ic("fermer", 18)}</button></div>
        <div class="dialog-body">
          <fieldset class="m500-group"><legend class="label">Me prévenir</legend>${radios}</fieldset>
          ${room}
          ${aConfirmer}
          ${erreur}
          ${note}
          <div class="dialog-foot" style="padding: 4px 0 20px">
            <span class="grow">Chaque choix est enregistré aussitôt.</span>
            <button type="button" class="btn btn-primary">Terminé</button>
          </div>
        </div>
      </div></div></div>`;
  }

  /** Bureau : le menu du titre du canal, avec sa nouvelle entrée. */
  function menuCanal() {
    const choix = ["Par défaut", "Tous les messages", "Mentions et mots-clés", "Aucune"]
      .map(
        (t, i) =>
          `<button type="button" role="menuitemradio" aria-checked="${i === 0}" class="menu-item"><span class="menu-check">${i === 0 ? ic("coche") : ""}</span>${t}</button>`,
      )
      .join("");
    return `<div class="menu menu-channel" role="menu" aria-label="Canal #général">
      <button type="button" role="menuitem" class="menu-item">${ic("inviter")}Inviter des personnes</button>
      <button type="button" role="menuitem" class="menu-item">${ic("membres")}Membres du canal</button>
      <button type="button" role="menuitem" class="menu-item">${ic("reglages")}Paramètres du canal</button>
      <div class="menu-sep"></div>
      <div role="group" aria-labelledby="m500-notif"><div class="menu-label" id="m500-notif">Notifications</div>${choix}
        <button type="button" role="menuitem" class="menu-item m500-nouveau"><span class="menu-check">${ic("cloche")}</span>Préférences de notification…</button></div>
      <div class="menu-sep"></div>
      <button type="button" role="menuitem" class="menu-item">${ic("visio")}Visio du canal…</button>
      <button type="button" role="menuitem" class="menu-item">${ic("signet")}Ajouter un signet…</button>
      <button type="button" role="menuitem" class="menu-item">${ic("lien")}Copier le lien du canal</button>
    </div>`;
  }

  /** Bureau : le menu d'une rangée de la barre latérale (clic droit), avec sa nouvelle entrée. */
  function menuRangee() {
    const choix = ["Favoris", "Migration Mattermost", "Canaux", "Basse priorité"]
      .map(
        (t, i) =>
          `<button type="button" role="menuitemradio" aria-checked="${i === 2}" class="menu-item"><span class="menu-check">${i === 2 ? ic("coche") : ""}</span><span class="ellipsis">${t}</span></button>`,
      )
      .join("");
    return `<div class="menu menu-pop" role="menu" aria-label="Canal général">
      <div class="menu-label">Ranger dans</div>${choix}
      <div class="menu-sep"></div>
      <button type="button" role="menuitem" class="menu-item"><span class="menu-check">${ic("plus")}</span>Nouvelle section…</button>
      <div class="menu-sep"></div>
      <button type="button" role="menuitem" class="menu-item m500-nouveau"><span class="menu-check">${ic("cloche")}</span>Notifications…</button>
    </div>`;
  }

  /** Téléphone : la feuille « Options du canal », point d'entrée (inchangée, sauf la valeur affichée). */
  function feuilleCanal() {
    const ligne = (i, t, v) =>
      `<button type="button" class="m-sheet-item">${ic(i, 20)}<span class="m-sheet-grow">${t}</span>${v ? `<span class="m-sheet-value">${v}</span>` : ""}</button>`;
    return `<div class="m-sheet-backdrop"><div class="m-sheet" role="dialog" aria-modal="true" aria-label="Options du canal" tabindex="-1">
      <div class="m-sheet-grip" aria-hidden="true"></div>
      <div class="m-sheet-title">#général</div><p class="m-sheet-topic">Informations de la direction</p>
      ${ligne("dossier", "Ranger dans…", "Canaux")}
      <button type="button" class="m-sheet-item m500-nouveau">${ic("cloche", 20)}<span class="m-sheet-grow">Notifications</span><span class="m-sheet-value">Par défaut</span></button>
      ${ligne("membres", "Membres du canal")}${ligne("inviter", "Inviter des personnes")}${ligne("reglages", "Paramètres du canal")}
      <button type="button" class="m-sheet-cancel">Annuler</button></div></div>`;
  }

  /** Téléphone : la feuille « Notifications de … ». */
  function feuille(nom) {
    const e = ETATS[nom];
    const sourdine = e.niveau === "sourdine";
    const id = `m500-titre-${nom}`;
    const radios = niveaux(e.direct)
      .map(
        (n) => `<button type="button" class="m-sheet-item${n.court ? " m500-deux" : ""}" role="radio" aria-checked="${n.id === e.niveau}">
        <span class="m-sheet-check">${n.id === e.niveau ? ic("coche", 18) : ""}</span>
        <span class="m-sheet-grow">${n.titre.replace(" : mettre en sourdine", " (sourdine)")}${n.court ? `<span class="m500-sous">${n.court}</span>` : ""}</span></button>`,
      )
      .join("");
    const room = e.direct
      ? ""
      : `<div class="m500-sep" role="separator"></div>
        <button type="button" class="m-sheet-item m500-deux" role="switch" aria-checked="${!!e.sansRoom && !sourdine}"${sourdine ? ' aria-disabled="true"' : ""}>
        ${ic("arobase", 20)}<span class="m-sheet-grow">Ignorer les mentions @room<span class="m500-sous">${
          sourdine ? "Sans objet : le canal est en sourdine" : "Les mentions de votre nom restent"
        }</span></span><span class="m500-bascule" aria-hidden="true"></span></button>`;
    const appareil = `<div class="m500-sep" role="separator"></div>
      <button type="button" class="m-sheet-item">${ic(e.appareilCoupe ? "clocheCoupee" : "telephone", 20)}<span class="m-sheet-grow">Notifications de ce téléphone</span><span class="m-sheet-value${e.appareilCoupe ? " m500-alerte" : ""}">${e.appareilCoupe ? "Coupées" : "Activées"}</span></button>`;
    return `<div class="m-sheet-backdrop"><div class="m-sheet" role="dialog" aria-modal="true" aria-labelledby="${id}" tabindex="-1">
      <div class="m-sheet-grip" aria-hidden="true"></div>
      <div class="m-sheet-title" id="${id}">Notifications de ${e.canal}</div>
      <p class="m-sheet-topic">Sur tous vos appareils et dans Tchap web</p>
      <div role="radiogroup" aria-labelledby="${id}">${radios}</div>
      ${room}${appareil}
      <button type="button" class="m-sheet-cancel">Fermer</button></div></div>`;
  }

  window.Maquette500 = { ETATS, fenetre, menuCanal, menuRangee, feuille, feuilleCanal };

  // Planches : chaque élément [data-maquette] reçoit son dessin.
  document.addEventListener("DOMContentLoaded", () => {
    const theme = new URLSearchParams(location.search).get("theme");
    if (theme === "sombre" || theme === "clair") {
      document.documentElement.dataset.theme = theme === "sombre" ? "dark" : "light";
    }
    document.querySelectorAll("[data-maquette]").forEach((el) => {
      const [genre, nom] = el.dataset.maquette.split(":");
      el.innerHTML = window.Maquette500[genre](nom);
    });
    document.querySelector("[data-bascule-theme]")?.addEventListener("click", () => {
      const root = document.documentElement;
      root.dataset.theme = root.dataset.theme === "dark" ? "light" : "dark";
    });
  });
})();
