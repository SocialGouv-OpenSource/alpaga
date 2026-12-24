// Parcours d'essai (branche jetable) : prépare la seconde compilation, sur la copie de la machine de
// GitHub, écrite par `apps.mjs`. Jamais commité. Le correctif et les filtres de l'app restent en place ; ce qui change :
//
// - **Mac** : la page du PARC reçoit la sonde (`sonde-page.js`), la variable
//   ALPAGA_ESSAI_SANS_BARRIERE saute le correctif, pour le témoin, comme celui du Dock, et le journal dit quels processus
//   font tourner les deux pages : le parcours doit en arrêter un sans se tromper ;
// - **Windows** : la politique de la page n'interdit plus ni le micro ni l'écran, pour voir ce que
//   font les filtres quand la demande leur parvient ; la même variable laisse passer l'écran, et le journal le dit.
//   L'option qui coupe la dictée est retirée : c'est son témoin, regardé sans être appelé.
//   La voix du PARC est compilée (`--features voix`), avec un moteur factice à la place de la
//   bibliothèque en C++. Le micro n'est accordé à la page que si ALPAGA_ESSAI_VOIX est posée : sans
//   elle, les témoins du micro, de l'écran et de la dictée voient la même page qu'avant ;
// - **les deux** : avec ALPAGA_ESSAI_OUVERTURE_LENTE, la page du PARC met une minute à s'ouvrir, et le
//   témoin ne referme pas celle qui arrive après la session.

import { readFileSync } from "node:fs";
import { join } from "node:path";

const SANS = 'std::env::var_os("ALPAGA_ESSAI_SANS_BARRIERE")';
const VOIX = 'std::env::var_os("ALPAGA_ESSAI_VOIX")';
const ici = (nom) => readFileSync(join(import.meta.dirname, nom), "utf8");

/** Mac : les processus des deux pages, au journal, trois secondes après la création de l'onglet. */
const MOTEURS = `
        let teller = app.clone();
        // Le témoin n'arrête aucun moteur : rien de plus que l'app ne doit y tourner.
        if ${SANS}.is_none() { std::thread::spawn(move || {
            std::thread::sleep(std::time::Duration::from_secs(3));
            let app = teller.clone();
            let _ = teller.run_on_main_thread(move || {
                unsafe fn engine(web: &objc2::runtime::AnyObject) -> i32 {
                    unsafe { msg_send![web, _webProcessIdentifier] }
                }
                let ours = with(key, |view| unsafe { engine(&*objc2::rc::Retained::as_ptr(&view.webview()).cast()) }).unwrap_or(0);
                if let Some(window) = app.get_webview_window("main") {
                    let _ = window.with_webview(move |view| {
                        let chat = unsafe { engine(&*view.inner().cast()) };
                        tracing::info!("coque : essai, moteurs : onglet {ours}, chat {chat}");
                    });
                }
            });
        }); }`;

/** Remplace un texte qui doit être là une fois, et une seule. */
function changer(texte, avant, apres) {
  const morceaux = texte.split(avant);
  if (morceaux.length !== 2) throw new Error(`« ${avant} » : ${morceaux.length - 1} trouvé(s), un seul attendu`);
  return morceaux.join(apres);
}

/** Le temps que la session se ferme, pendant que la page s'ouvre. */
const LENTE = {
  "src-tauri/src/parc.rs": (texte) =>
    changer(
      texte,
      "            open(&app).map(|()| Followup::default())",
      `            if std::env::var_os("ALPAGA_ESSAI_OUVERTURE_LENTE").is_some() {
                tracing::info!("coque : essai, ouverture lente");
                tokio::time::sleep(std::time::Duration::from_secs(60)).await;
                tracing::info!("coque : essai, la page s'ouvre");
            }
            open(&app).map(|()| Followup::default())`,
    ),
  "src-tauri/src/coque.rs": (texte) => changer(texte, "if ENDED.load(Ordering::SeqCst) != before {", `if ${SANS}.is_none() && ENDED.load(Ordering::SeqCst) != before {`),
};

export const changements = {
  darwin: {
    ...LENTE,
    // Le témoin garde le Dock de `tao`, qui vient avec la souris.
    "src-tauri/src/coque/ecran.rs": (texte) => changer(texte, "        set(app, true);\n        remove_dock();", `        set(app, true);\n        if ${SANS}.is_none() { remove_dock(); }`),
    "src-tauri/src/coque/vue.rs": (entier) => {
      const pose = "VIEWS.with(|views| views.borrow_mut().insert(key, view));";
      const texte = changer(entier, pose, pose + MOTEURS);
      return changer(texte, "if let Err(error) = webkit::close_captures(&view, devices)", `if ${SANS}.is_none()\n            && let Err(error) = webkit::close_captures(&view, devices)`);
    },
  },
  win32: {
    ...LENTE,
    "src-tauri/Cargo.toml": (texte) => changer(texte, 'voix = ["dep:ct2rs-sys"]', "voix = []"),
    "src-tauri/src/parc/voix/moteur.rs": () => ici("moteur-factice.rs"),
    "src-tauri/src/parc/ecoute.js": (texte) => changer(texte, 'envoyer("ecoute", 0, "revenue");', 'if (!window.__essaiMuette) envoyer("ecoute", 0, "revenue");'),
    "src-tauri/src/coque/regles.rs": (entier) => {
      const texte = changer(entier, "self.integration.allows(Permission::Microphone)", `${VOIX}.is_some() && self.integration.allows(Permission::Microphone)`);
      return changer(changer(texte, 'open("microphone", Asked::Microphone)', '"microphone=(self)".to_owned(), "display-capture=(self)".to_owned()'), /^ +"display-capture",\r?\n(?= +"encrypted-media")/m, "");
    },
    "src-tauri/src/coque/vue/webview2.rs": (entier) => {
      const texte = changer(entier, ",ScriptedSpeechRecognition,UnprefixedSpeechRecognition\"", '"');
      const debut = texte.indexOf("capture d'écran refusée");
      if (debut < 0) throw new Error("filtre de l'écran introuvable");
      const fin = texte.indexOf("})),", debut);
      // Le témoin laisse passer : son journal le dit, au lieu d'annoncer un refus.
      const ligne = texte.lastIndexOf("tracing::warn!", debut);
      const refus = texte.slice(ligne, texte.indexOf(";", debut) + 1);
      const passe = changer(refus, "capture d'écran refusée", "essai, capture d'écran laissée passer");
      const suite = changer(texte.slice(ligne, fin), "args.SetCancel(true)", `args.SetCancel(${SANS}.is_none())`);
      return texte.slice(0, ligne) + changer(suite, refus, `if ${SANS}.is_some() { ${passe} } else { ${refus} }`) + texte.slice(fin);
    },
  },
};

/**
 * Les fichiers changés, et leur nouveau texte. Rien n'est écrit : `apps.mjs` s'en sert pour compiler,
 * et pour la clé de l'app gardée.
 */
export function ouvertes(systeme) {
  const rendus = Object.fromEntries(Object.entries(changements[systeme]).map(([fichier, faire]) => [fichier, faire(readFileSync(fichier, "utf8"))]));
  if (systeme === "darwin") rendus["src-tauri/src/parc/mur.js"] = `${readFileSync("src-tauri/src/parc/mur.js", "utf8")}\n${ici("sonde-page.js")}`;
  return rendus;
}
