// Branche jetable (#1489) : une app qui ne fait que montrer une page dans WKWebView, comme Alpaga, y joue
// un geste et relève l'empreinte de chaque processus (`phys_footprint`, celle du Moniteur d'activité).
// Usage : mesurer <url> <geste> <répétitions> <échelle 1|2> <secondes après> <gestes.js>
import AppKit
import WebKit
@_silgen_name("responsibility_get_pid_responsible_for_pid") func responsable(_ pid: pid_t) -> pid_t

let a = CommandLine.arguments
let (adresse, geste, fois, echelle, apres) = (a[1], a[2], Int(a[3])!, Double(a[4])!, Double(a[5])!)
let script = try! String(contentsOfFile: a[6], encoding: .utf8)

func empreinte(_ pid: pid_t) -> Double {
  var u = rusage_info_v2()
  let r = withUnsafeMutablePointer(to: &u) { p in p.withMemoryRebound(to: rusage_info_t?.self, capacity: 1) { proc_pid_rusage(pid, RUSAGE_INFO_V2, $0) } }
  return r == 0 ? Double(u.ri_phys_footprint) / 1_048_576 : 0
}
func processus() -> [(String, pid_t)] {
  var pids = [pid_t](repeating: 0, count: 8192)
  let n = proc_listallpids(&pids, Int32(pids.count * 4))
  return pids.prefix(Int(n)).compactMap { pid in
    guard pid > 0, pid != getpid(), [getpid(), responsable(getpid())].contains(responsable(pid)) else { return nil }
    var nom = [CChar](repeating: 0, count: 256)
    guard proc_name(pid, &nom, 256) > 0 else { return nil }
    let s = String(cString: nom)
    if s.hasSuffix("WebContent") { return ("page", pid) }
    if s.hasSuffix("GPU") { return ("graphismes", pid) }
    if s.hasSuffix("Networking") { return ("réseau", pid) }
    return nil
  }
}
func lancer(_ outil: String, _ args: [String]) -> String {
  let p = Process(), t = Pipe()
  p.executableURL = URL(fileURLWithPath: outil); p.arguments = args; p.standardOutput = t; p.standardError = FileHandle.nullDevice
  try? p.run(); let d = t.fileHandleForReading.readDataToEndOfFile(); p.waitUntilExit()
  return String(data: d, encoding: .utf8) ?? ""
}

final class Mesure: NSObject, WKScriptMessageHandler {
  let debut = Date()
  var suite: [(Double, Double, Double, Double)] = []
  func t() -> Double { Date().timeIntervalSince(debut) }
  func relever() -> (Double, Double, Double, Double) {
    var s = ["page": 0.0, "graphismes": 0.0, "réseau": 0.0]
    for (role, pid) in processus() { s[role]! += empreinte(pid) }
    let r = (t(), s["page"]!, s["graphismes"]!, s["réseau"]!)
    suite.append(r); return r
  }
  func dire(_ quoi: String) {
    let r = relever()
    print(String(format: "  %6.0f s  page %4.0f  graphismes %4.0f  réseau %3.0f  | %@", r.0, r.1, r.2, r.3, quoi)); fflush(stdout)
  }
  /// Ce que la page garde, par nature : tas de JavaScript, DOM, images décodées…
  func detail(_ quoi: String) {
    guard let (_, pid) = processus().first(where: { $0.0 == "page" }) else { return }
    print("  -- détail, \(quoi)")
    let lignes = lancer("/usr/bin/sudo", ["-n", "/usr/bin/footprint", "\(pid)"]).split(separator: "\n")
    for l in lignes where l.contains("MB") { print("     " + l) }
    fflush(stdout)
  }
  var retour = 0
  func userContentController(_ c: WKUserContentController, didReceive m: WKScriptMessage) {
    let quoi = "\(m.body)"
    if quoi == "RETOUR" { retour = suite.count }
    dire(quoi)
    if quoi.hasPrefix("FIN RETOUR") { print(String(format: "  RETOUR au plus haut : page %.0f", suite[retour...].map { $0.1 }.max() ?? 0)); fflush(stdout) }
  }
}

let app = NSApplication.shared
app.setActivationPolicy(.regular)
let mesure = Mesure()
let reglages = WKWebViewConfiguration()
reglages.websiteDataStore = .nonPersistent()
reglages.userContentController.add(mesure, name: "marque")
// Échelle 2 : autant de pixels qu'une fenêtre de 1280 x 800 sur un écran Retina.
let cadre = NSRect(x: 0, y: 0, width: 1280 * echelle, height: 800 * echelle)
let fenetre = NSWindow(contentRect: cadre, styleMask: [.borderless], backing: .buffered, defer: false)
let vue = WKWebView(frame: cadre, configuration: reglages)
vue.pageZoom = echelle
fenetre.contentView = vue
fenetre.makeKeyAndOrderFront(nil)
app.activate(ignoringOtherApps: true)

func pause(_ s: Double) async { try? await Task.sleep(nanoseconds: UInt64(s * 1e9)) }
Task { @MainActor in
  print("== \(adresse.components(separatedBy: "images=").last!) \(geste), \(fois) fois, échelle \(Int(echelle)), écran \(NSScreen.main.map { "\($0.frame.size) x\($0.backingScaleFactor)" } ?? "aucun")")
  vue.load(URLRequest(url: URL(string: adresse)!))
  await pause(5)
  if geste != "vide" {
    _ = try? await vue.evaluateJavaScript(script + ";0")
    for _ in 0..<60 { if (try? await vue.evaluateJavaScript("window.__prete()")) as? Bool == true { break }; await pause(0.5) }
  }
  await pause(40)
  mesure.dire("au repos, avant")
  if mesure.suite.last!.1 == 0 { print("  ÉCHEC : aucun processus de page trouvé"); exit(1) }
  mesure.detail("avant")
  if geste != "vide" && geste != "repos" {
    let releve = Task { @MainActor in while !Task.isCancelled { _ = mesure.relever(); await pause(0.25) } }
    do {
      let dit = try await vue.callAsyncJavaScript("return await window.__jouer(geste, fois, (m) => webkit.messageHandlers.marque.postMessage(m))",
        arguments: ["geste": geste, "fois": fois], contentWorld: .page)
      mesure.dire("geste fini : \(dit ?? "")")
    } catch { print("  ÉCHEC \(error)"); exit(1) }
    releve.cancel()
    if let haut = mesure.suite.max(by: { $0.1 + $0.2 < $1.1 + $1.2 }) { print(String(format: "  plus haut : page %.0f, graphismes %.0f, à %.0f s", haut.1, haut.2, haut.0)) }
    mesure.detail("geste fini")
  }
  let depart = mesure.t()
  for s in [15.0, 30, 60, 120, 180, 240, 300, 450, 600] where s <= apres {
    while mesure.t() - depart < s { await pause(0.5) }
    mesure.dire("\(Int(s)) s après")
  }
  mesure.detail("après l'attente")
  // Le système manque de mémoire : ce que WebKit rend alors n'était qu'un cache.
  _ = lancer("/usr/bin/perl", ["-e", "alarm 15; exec @ARGV", "/usr/bin/sudo", "-n", "/usr/bin/memory_pressure", "-S", "-l", "critical"])
  await pause(20)
  mesure.dire("après un manque de mémoire simulé")
  exit(0)
}
app.run()
