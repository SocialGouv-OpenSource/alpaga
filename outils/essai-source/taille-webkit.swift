// Parcours d'essai (branche jetable), Mac : la vraie page du PARC dans une vraie vue WebKit, sans l'app
// et sans rien montrer à l'écran. Un navigateur d'essai ne grandit pas une page comme l'app : il rétrécit
// sa fenêtre, et ne voit ni `1vw` compté deux fois, ni un message arrivé avant que la page écoute.
//
//   taille-webkit <dossier de la page> <script de la coque, SCRIPT à la place de ce qu'elle dit>
//
// Une ligne par mesure ; sort en erreur s'il y a un échec. Lancé par `taille-webkit.mjs`.

import AppKit
import WebKit

let dossier = URL(fileURLWithPath: CommandLine.arguments[1])
let modele = CommandLine.arguments[2]
let TYPES = ["html": "text/html", "css": "text/css", "js": "text/javascript", "json": "application/json"]

/// Les fichiers de la page, servis aussitôt : c'est là que WebKit la dit finie trop tôt.
final class Fichiers: NSObject, WKURLSchemeHandler {
  func webView(_ vue: WKWebView, start demande: WKURLSchemeTask) {
    let nom = demande.request.url!.lastPathComponent
    let lu = try? Data(contentsOf: dossier.appendingPathComponent(nom == "parc.json" ? "demonstration.json" : nom))
    let type = (TYPES[(nom as NSString).pathExtension] ?? "text/plain") + "; charset=utf-8"
    demande.didReceive(HTTPURLResponse(url: demande.request.url!, statusCode: lu == nil ? 404 : 200, httpVersion: nil, headerFields: ["Content-Type": type])!)
    demande.didReceive(lu ?? Data())
    demande.didFinish()
  }
  func webView(_ vue: WKWebView, stop demande: WKURLSchemeTask) {}
}

/// Ce que fait la coque : la taille d'abord, puis le message, à la fin de chaque chargement.
final class Coque: NSObject, WKNavigationDelegate {
  func webView(_ vue: WKWebView, didFinish navigation: WKNavigation!) {
    DispatchQueue.main.async { regler(vue, vue.pageZoom) }
  }
}

func attendre(_ secondes: Double) { RunLoop.main.run(until: Date(timeIntervalSinceNow: secondes)) }
func lire(_ vue: WKWebView, _ script: String) -> Any? {
  var (fini, rendu): (Bool, Any?) = (false, nil)
  vue.evaluateJavaScript(script) { valeur, _ in (fini, rendu) = (true, valeur) }
  let limite = Date(timeIntervalSinceNow: 10)
  while !fini, Date() < limite { attendre(0.01) }
  return rendu
}
func regler(_ vue: WKWebView, _ zoom: Double) {
  vue.pageZoom = zoom
  let message = "window.dispatchEvent(new CustomEvent('alpaga-taille-du-texte', { detail: \(zoom) }))"
  vue.evaluateJavaScript(modele.replacingOccurrences(of: "SCRIPT", with: message))
}
/// Une fenêtre cachée ne se redessine pas d'elle-même : une image l'y oblige.
func dessiner(_ vue: WKWebView) {
  for _ in 0..<2 {
    var fini = false
    vue.takeSnapshot(with: nil) { _, _ in fini = true }
    let limite = Date(timeIntervalSinceNow: 5)
    while !fini, Date() < limite { attendre(0.02) }
  }
}

let app = NSApplication.shared
app.setActivationPolicy(.prohibited)
let fenetre = NSWindow(contentRect: .zero, styleMask: [.borderless], backing: .buffered, defer: true)
let (fichiers, coque) = (Fichiers(), Coque())

func placer(_ vue: WKWebView, _ taille: NSSize) {
  fenetre.setContentSize(taille)
  vue.frame = NSRect(origin: .zero, size: taille)
}
func ouvrir(_ taille: NSSize, _ zoom: Double) -> WKWebView {
  let reglages = WKWebViewConfiguration()
  reglages.websiteDataStore = .nonPersistent()
  reglages.setURLSchemeHandler(fichiers, forURLScheme: "essai")
  reglages.userContentController.addUserScript(WKUserScript(source: "window.ipc = { postMessage() {} };", injectionTime: .atDocumentStart, forMainFrameOnly: true))
  let vue = WKWebView(frame: NSRect(origin: .zero, size: taille), configuration: reglages)
  vue.navigationDelegate = coque
  fenetre.contentView = vue
  placer(vue, taille)
  vue.pageZoom = zoom
  vue.load(URLRequest(url: URL(string: "essai://parc/index.html")!))
  let limite = Date(timeIntervalSinceNow: 15)
  while Date() < limite, lire(vue, "document.documentElement.dataset.pret === 'oui' && document.readyState === 'complete'") as? Bool != true { attendre(0.05) }
  return vue
}

/// Le texte de la page, celui du mur, en pixels de la page, et ce qui en sort.
let MESURE = """
(() => { const taille = (quoi) => parseFloat(getComputedStyle(document.querySelector(quoi)).fontSize);
  return [taille("body"), taille("#mur .tuile"), document.documentElement.scrollWidth > innerWidth + 1 ? 1 : 0]; })()
"""
var (bons, echecs) = (0, 0)
var depart: [CGFloat: [Double]] = [:]
func mesurer(_ vue: WKWebView) -> [Double] {
  dessiner(vue)
  return lire(vue, MESURE) as? [Double] ?? [0, 0, 1]
}
func verifier(_ quand: String, _ vue: WKWebView, _ zoom: Double) {
  let largeur = vue.frame.width
  let attendue = zoom * 100
  var (texte, mur, sort) = (0.0, 0.0, true)
  // Le message et la nouvelle largeur arrivent chacun à leur heure : on réessaie.
  for _ in 0..<10 {
    let lu = mesurer(vue)
    (texte, mur, sort) = (lu[0] * zoom / depart[largeur]![0] * 100, lu[1] * zoom / depart[largeur]![1] * 100, lu[2] > 0)
    // Le mur peut grandir un peu plus : sa taille va par demi-pixels, et ne doit pas rétrécir.
    if abs(texte - attendue) < 1, mur > attendue - 1, mur < attendue * 1.08 + 1, !sort { break }
    attendre(0.2)
  }
  let bon = abs(texte - attendue) < 1 && mur > attendue - 1 && mur < attendue * 1.08 + 1 && !sort
  if bon { bons += 1 } else { echecs += 1 }
  print("\(bon ? "OK" : "::error::ÉCHEC") : \(Int(largeur)) points de large, \(Int(attendue)) %, \(quand) : texte \(Int(texte.rounded())) %, mur \(Int(mur.rounded())) %\(sort ? ", et la page déborde" : "")")
}

let TAILLES = [NSSize(width: 1024, height: 660), NSSize(width: 1440, height: 860), NSSize(width: 1920, height: 1040)]
for taille in TAILLES { depart[taille.width] = mesurer(ouvrir(taille, 1)) }
guard depart.values.allSatisfy({ $0[0] > 5 && $0[1] > 5 }) else {
  print("::error::ÉCHEC : la page ne se mesure pas : \(depart)")
  exit(1)
}
for taille in TAILLES {
  let vue = ouvrir(taille, 1)
  for zoom in [1, 1.5, 2, 1] {
    regler(vue, zoom)
    attendre(0.2)
    verifier("agrandie en place", vue, zoom)
  }
  for zoom in [1.5, 2] { verifier("ouverte ainsi", ouvrir(taille, zoom), zoom) }
}
let vue = ouvrir(TAILLES[2], 2)
for taille in [TAILLES[0], TAILLES[1], TAILLES[2]] {
  placer(vue, taille)
  attendre(0.2)
  verifier("la fenêtre vient de changer", vue, 2)
}
print("=== Bilan : \(bons) bons, \(echecs) en échec")
exit(echecs == 0 ? 0 : 1)
