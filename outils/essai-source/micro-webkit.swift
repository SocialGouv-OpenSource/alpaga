// Parcours d'essai (branche jetable), Mac : une page à qui on vient de couper le micro peut-elle le
// rouvrir d'elle-même ? WebKit garde ses accords d'une demande à l'autre : la question est de savoir s'il
// redemande à l'app après une coupure. Sans l'app, dans une vraie vue, avec le micro inventé de WebKit :
// aucun vrai micro n'est ouvert, et macOS ne pose aucune question.
//
// Une ligne par mesure ; sort en erreur s'il y a un échec. Lancé par `micro-webkit.mjs`.

import AppKit
import WebKit

func attendre(_ secondes: Double) { RunLoop.main.run(until: Date(timeIntervalSinceNow: secondes)) }
func finir(_ mot: String) -> Never {
  print("::error::ÉCHEC : \(mot)")
  exit(1)
}

/// L'app : elle accorde tant que l'écoute est ouverte (`microphone_open`, coque.rs), et compte les questions.
final class App: NSObject, WKUIDelegate {
  var ouverte = true
  var questions = 0
  /// Joué aussitôt après l'accord, dans la même réponse : la capture n'a pas encore démarré.
  var apresAccord: (() -> Void)?
  func webView(
    _ vue: WKWebView, requestMediaCapturePermissionFor origine: WKSecurityOrigin, initiatedByFrame cadre: WKFrameInfo, type: WKMediaCaptureType,
    decisionHandler repondre: @escaping (WKPermissionDecision) -> Void
  ) {
    questions += 1
    let accorde = ouverte
    repondre(accorde ? .grant : .deny)
    if accorde { apresAccord?() }
  }
}

/// Un réglage privé des préférences : posé, puis relu.
func regler(_ preferences: WKPreferences, _ nom: String, _ oui: Bool) {
  let poser = Selector(("_set" + nom.prefix(1).uppercased() + nom.dropFirst() + ":"))
  let lire = Selector(("_" + nom))
  guard preferences.responds(to: poser), preferences.responds(to: lire) else { finir("WebKit n'a plus le réglage « \(nom) » : rien n'est demandé") }
  typealias Poser = @convention(c) (AnyObject, Selector, Bool) -> Void
  typealias Lire = @convention(c) (AnyObject, Selector) -> Bool
  unsafeBitCast(preferences.method(for: poser), to: Poser.self)(preferences, poser, oui)
  guard unsafeBitCast(preferences.method(for: lire), to: Lire.self)(preferences, lire) == oui else { finir("le réglage « \(nom) » ne se pose pas : rien n'est demandé") }
}

let app = NSApplication.shared
app.setActivationPolicy(.accessory)
let fenetre = NSWindow(contentRect: NSRect(x: 0, y: 0, width: 400, height: 300), styleMask: [.borderless], backing: .buffered, defer: false)
// Montrée : la page doit se savoir visible.
fenetre.orderFrontRegardless()

/// Une page neuve, devant une app neuve : les accords d'un cas ne servent pas au suivant.
final class Cas {
  let app = App()
  let vue: WKWebView
  init() {
    let reglages = WKWebViewConfiguration()
    reglages.websiteDataStore = .nonPersistent()
    // Avant toute page : sans lui, WebKit prendrait le vrai micro.
    regler(reglages.preferences, "mockCaptureDevicesEnabled", true)
    vue = WKWebView(frame: NSRect(x: 0, y: 0, width: 400, height: 300), configuration: reglages)
    vue.uiDelegate = app
    // Sans boucle d'événements d'app, macOS ne dit jamais à WebKit que la fenêtre se voit : la page se
    // croirait cachée, et sa demande resterait sans réponse.
    let suivre = Selector(("_setWindowOcclusionDetectionEnabled:"))
    guard vue.responds(to: suivre) else { finir("WebKit n'a plus de quoi ignorer ce qui couvre la fenêtre : rien n'est demandé") }
    typealias Suivre = @convention(c) (AnyObject, Selector, Bool) -> Void
    unsafeBitCast(vue.method(for: suivre), to: Suivre.self)(vue, suivre, false)
    fenetre.contentView = vue
    vue.loadHTMLString("<!doctype html><title>essai</title>", baseURL: URL(string: "https://essai.invalid/")!)
    let limite = Date(timeIntervalSinceNow: 15)
    while vue.isLoading, Date() < limite { attendre(0.05) }
  }
  func jouer(_ script: String) -> String {
    var rendu: String?
    vue.callAsyncJavaScript(script, arguments: [:], in: nil, in: .page) { resultat in
      switch resultat {
      case .success(let valeur): rendu = "\(valeur)"
      case .failure(let erreur): rendu = "erreur : \(erreur.localizedDescription)"
      }
    }
    let limite = Date(timeIntervalSinceNow: 15)
    while rendu == nil, Date() < limite { attendre(0.02) }
    return rendu ?? "sans réponse"
  }
  /// La page demande le micro d'elle-même, sans geste de personne.
  func demander() -> String {
    jouer("try { window.flux = await navigator.mediaDevices.getUserMedia({ audio: true }); return 'accordé'; } catch (e) { return e.name; }")
  }
  func piste() -> String { jouer("return window.flux.getAudioTracks()[0].readyState") }
  /// Ce que fait l'app pour couper (`mute`, vue.rs), une fois l'écoute fermée.
  func couper() {
    app.ouverte = false
    vue.setMicrophoneCaptureState(.none)
    let limite = Date(timeIntervalSinceNow: 5)
    while vue.microphoneCaptureState != .none, Date() < limite { attendre(0.05) }
  }
}

var (bons, echecs) = (0, 0)
func verifier(_ quoi: String, _ bon: Bool, _ lu: String) {
  if bon { bons += 1 } else { echecs += 1 }
  print("\(bon ? "OK" : "::error::ÉCHEC") : \(quoi) (\(lu))")
}
func ouvrir() -> Cas {
  let cas = Cas()
  let vue = cas.jouer("return document.visibilityState")
  guard vue == "visible" else { finir("la page ne se dit pas visible (« \(vue) », fenêtre à l'écran : \(fenetre.isVisible)) : WebKit ne répondrait pas") }
  let rendu = cas.demander()
  guard rendu == "accordé", cas.app.questions == 1, cas.piste() == "live" else { finir("au départ, le micro inventé ne s'ouvre pas : « \(rendu) », \(cas.app.questions) question(s)") }
  return cas
}

// Le témoin : ce que WebKit fait d'un accord quand personne ne coupe. L'essai n'en exige rien.
do {
  let cas = ouvrir()
  cas.app.ouverte = false
  let rendu = cas.demander()
  print("OBSERVÉ : sans coupure, l'app refusant désormais : « \(rendu) », \(cas.app.questions - 1) nouvelle(s) question(s)")
}
for (nom, avant) in [("la coque coupe", ""), ("la page ferme, puis la coque coupe", "window.flux.getTracks().forEach((p) => p.stop()); return 'fermé';")] {
  let cas = ouvrir()
  if !avant.isEmpty { _ = cas.jouer(avant) }
  cas.couper()
  verifier("\(nom) : la piste est finie", cas.piste() == "ended", cas.piste())
  for delai in [0.0, 2.0] {
    attendre(delai)
    let avant = cas.app.questions
    let rendu = cas.demander()
    verifier("\(nom) : la page redemande après \(Int(delai)) s, elle est refusée", rendu == "NotAllowedError", "« \(rendu) », \(cas.app.questions - avant) nouvelle(s) question(s)")
  }
  // Un refus ne doit pas fermer la porte à la personne qui rouvre le micro ensuite.
  cas.app.ouverte = true
  print("OBSERVÉ : \(nom), l'écoute rouverte ensuite : « \(cas.demander()) »")
}

// La coupure qui tombe pendant la demande : l'app accorde, puis coupe avant que la capture démarre,
// ou juste après. WebKit peut enregistrer l'accord une fois la coupure passée.
/// Coupe `delai` après l'accord. `veille` : relit l'état toutes les 100 ms, comme l'app, et recoupe.
/// Rend les pistes vivantes à la fin, le plus long temps de vie vu par la page, et les coupures refaites.
func course(_ delai: Double, veille: Bool) -> (vivante: Bool, vie: Int, reprises: Int, rendu: String, redemande: String) {
  let cas = Cas()
  var reprises = 0
  var fin: Date?
  let couper = {
    cas.app.ouverte = false
    cas.vue.setMicrophoneCaptureState(.none)
    fin = Date(timeIntervalSinceNow: 3)
  }
  cas.app.apresAccord = { if delai == 0 { couper() } else { DispatchQueue.main.asyncAfter(deadline: .now() + delai, execute: couper) } }
  let rendu = cas.jouer("""
    try {
      window.flux = await navigator.mediaDevices.getUserMedia({ audio: true });
      const [piste] = window.flux.getAudioTracks(), debut = performance.now();
      window.vie = () => Math.round((window.fin ?? performance.now()) - debut);
      piste.addEventListener("ended", () => { window.fin = performance.now(); });
      if (piste.readyState === "ended") window.fin = debut;
      return "accordé";
    } catch (e) { return e.name; }
    """)
  while fin == nil || Date() < fin! {
    if fin == nil, cas.app.questions == 0 { finir("la course : la page n'a rien demandé (« \(rendu) »)") }
    attendre(0.1)
    if veille, fin != nil, cas.vue.microphoneCaptureState != .none {
      reprises += 1
      cas.vue.setMicrophoneCaptureState(.none)
    }
  }
  let piste = cas.jouer("return window.flux ? window.flux.getAudioTracks()[0].readyState : 'aucune'")
  let vie = Int(cas.jouer("return String(window.vie ? window.vie() : 0)")) ?? -1
  return (piste == "live" || cas.vue.microphoneCaptureState != .none, vie, reprises, rendu, cas.demander())
}
for veille in [false, true] {
  for delai in [0.0, 0.01, 0.03, 0.06, 0.1, 0.2] {
    let tours = (1...4).map { _ in course(delai, veille: veille) }
    let vivantes = tours.filter { $0.vivante }.count
    let lu = "\(vivantes) micro(s) ouvert(s) sur \(tours.count) après 3 s ; vie la plus longue \(tours.map { $0.vie }.max()!) ms ; coupures refaites \(tours.map { $0.reprises }) ; la page a reçu \(tours.map { $0.rendu })"
    let nom = "coupée \(Int(delai * 1000)) ms après l'accord"
    if veille {
      verifier("\(nom), la coque relit et recoupe : le micro est fermé", vivantes == 0, lu)
      verifier("\(nom), la coque relit et recoupe : la page qui redemande est refusée", tours.allSatisfy { $0.redemande == "NotAllowedError" }, "\(tours.map { $0.redemande })")
    } else {
      // Une seule coupure ne suffit peut-être pas : c'est la question, pas une exigence.
      print("OBSERVÉ : \(nom), une seule fois : \(lu) ; la page redemande : \(tours.map { $0.redemande })")
    }
  }
}
print("=== Bilan : \(bons) bons, \(echecs) en échec")
exit(echecs == 0 ? 0 : 1)
