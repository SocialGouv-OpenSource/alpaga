// Parcours d'essai de la source (branche jetable), sur Mac : regarder l'app et s'en servir comme une
// personne, par l'accessibilité du système. L'app n'a rien de spécial et n'en sait rien.
//
//   autorise                      l'accessibilité est-elle ouverte à cet outil ?
//   fenetres <pid>                combien de fenêtres ordinaires à l'écran
//   devant <pid> | quitter <pid>  la mettre devant ; la quitter, comme le Dock
//   textes <pid>                  ce qui se lit, une ligne par texte
//   voit <pid> <genre> <nom>      cet élément est-il là ? genre : commande, champ
//   cadre <pid> <nom>             sa place à l'écran, celle de sa page, et ce que porte le champ
//   presser <pid> <nom>           presser un bouton, un choix, une case, un onglet
//   tenir <pid>                   ramener sa fenêtre entre la barre des menus et le Dock
//   cliquer <pid> <nom> [libre]   cliquer dessus à la souris, comme une main ; « libre » : jamais sur
//                                 le Dock, ni sur la barre des menus, ni hors de l'écran
//   ecran                         toutes les fenêtres à l'écran, une par ligne, et qui les dessine
//   presentation                  ce que l'app devant demande au système : Dock et barre des menus
//   dock                          le Dock est-il à l'écran, et où
//   dock-fenetres                 les fenêtres du Dock, selon le serveur de fenêtres
//   souris <bas|milieu> <façon>   mener la souris au bord bas de l'écran, ou l'en retirer ; dit où elle est
//   touche <pid> <nom>            une touche, l'app devant : echap, ctrl-w, agrandir, reduire, reel, x
//   saisir <pid> <nom>            taper au clavier dans un champ le texte reçu sur l'entrée
//
// <nom> : le nom exact, ou une expression régulière précédée de « ~ ».

import AppKit
import ApplicationServices

func finir(_ message: String) -> Never {
  FileHandle.standardError.write((message + "\n").data(using: .utf8)!)
  exit(1)
}

let args = CommandLine.arguments
guard args.count > 1 else { finir("il faut un geste") }

func lire(_ element: AXUIElement, _ nom: String) -> CFTypeRef? {
  var valeur: CFTypeRef?
  return AXUIElementCopyAttributeValue(element, nom as CFString, &valeur) == .success ? valeur : nil
}
func texte(_ element: AXUIElement, _ nom: String) -> String { lire(element, nom) as? String ?? "" }
func enfants(_ element: AXUIElement) -> [AXUIElement] { lire(element, kAXChildrenAttribute) as? [AXUIElement] ?? [] }

/// Les éléments des fenêtres de l'app, dans l'ordre. Sans sa barre des menus. Borné : un arbre qui
/// se mordrait la queue ne bloque pas le parcours.
func elements(_ pid: pid_t) -> [AXUIElement] {
  let app = AXUIElementCreateApplication(pid)
  AXUIElementSetMessagingTimeout(app, 5)
  var reste = Array((lire(app, kAXWindowsAttribute) as? [AXUIElement] ?? []).reversed())
  var vus: [AXUIElement] = []
  while let element = reste.popLast(), vus.count < 20_000 {
    vus.append(element)
    reste.append(contentsOf: enfants(element).reversed())
  }
  return vus
}

func propre(_ texte: String) -> String {
  texte.replacingOccurrences(of: "\u{a0}", with: " ").replacingOccurrences(of: "\u{202f}", with: " ")
    .split(whereSeparator: \.isWhitespace).joined(separator: " ")
}

/// Le texte écrit sous un élément.
func dedans(_ element: AXUIElement, _ fond: Int = 6) -> String {
  if texte(element, kAXRoleAttribute) == kAXStaticTextRole { return texte(element, kAXValueAttribute) }
  return fond == 0 ? "" : enfants(element).map { dedans($0, fond - 1) }.joined(separator: " ")
}

/// Les noms sous lesquels WebKit présente un élément : son titre, sa description, son étiquette.
func noms(_ element: AXUIElement) -> [String] {
  var tous = [texte(element, kAXTitleAttribute), texte(element, kAXDescriptionAttribute)]
  if let etiquette = lire(element, kAXTitleUIElementAttribute), CFGetTypeID(etiquette) == AXUIElementGetTypeID() {
    let element = etiquette as! AXUIElement
    tous += [dedans(element), texte(element, kAXTitleAttribute)]
  }
  if tous.allSatisfy(\.isEmpty) { tous.append(dedans(element)) }
  return tous.map(propre).filter { !$0.isEmpty }
}

let COMMANDES: Set = ["AXButton", "AXPopUpButton", "AXMenuButton", "AXMenuItem", "AXCheckBox", "AXRadioButton", "AXLink"]
let CHAMPS: Set = ["AXTextField", "AXTextArea", "AXComboBox"]

func correspond(_ nom: String, _ voulu: String) -> Bool {
  guard voulu.hasPrefix("~") else { return nom == propre(voulu) }
  return nom.range(of: String(voulu.dropFirst()), options: .regularExpression) != nil
}
func trouver(_ pid: pid_t, _ roles: Set<String>, _ voulu: String) -> AXUIElement? {
  elements(pid).first { element in
    roles.contains(texte(element, kAXRoleAttribute)) && noms(element).contains { correspond($0, voulu) }
  }
}

/// Sa place à l'écran.
func cadre(_ element: AXUIElement) -> CGRect? {
  var (place, taille) = (CGPoint.zero, CGSize.zero)
  guard let lieu = lire(element, kAXPositionAttribute), let etendue = lire(element, kAXSizeAttribute),
    AXValueGetValue(lieu as! AXValue, .cgPoint, &place), AXValueGetValue(etendue as! AXValue, .cgSize, &taille)
  else { return nil }
  return CGRect(origin: place, size: taille)
}

/// La partie de la fenêtre où se montre la page de cet élément : ce qui la fait défiler, ou elle.
func cadreDeSaPage(_ element: AXUIElement) -> CGRect? {
  var (ici, page): (AXUIElement, AXUIElement?) = (element, nil)
  for _ in 0..<60 {
    guard let parent = lire(ici, kAXParentAttribute), CFGetTypeID(parent) == AXUIElementGetTypeID() else { break }
    ici = parent as! AXUIElement
    let role = texte(ici, kAXRoleAttribute)
    if page != nil, role == kAXScrollAreaRole { return cadre(ici) }
    if role == "AXWebArea" { page = ici }
  }
  return page.flatMap(cadre)
}

/// La place libre de l'écran, comptée du haut, comme le font l'accessibilité et la souris.
func placeLibre() -> CGRect {
  guard let ecran = NSScreen.screens.first else { finir("pas d'écran") }
  let libre = ecran.visibleFrame
  return CGRect(x: libre.minX, y: ecran.frame.maxY - libre.maxY, width: libre.width, height: libre.height)
}

func fenetres() -> [[String: Any]] {
  CGWindowListCopyWindowInfo([.optionOnScreenOnly], kCGNullWindowID) as? [[String: Any]] ?? []
}
/// Un geste du clavier ou de la souris, avec ces touches de commande et aucune autre. Sans le dire, il
/// prend celles du geste d'avant : après ⌘ 0, un texte tapé devient une suite de raccourcis.
func envoyer(_ geste: CGEvent, avec commandes: CGEventFlags = []) {
  geste.flags = commandes
  geste.post(tap: .cghidEventTap)
}
func pid() -> pid_t {
  guard args.count > 2, let lu = pid_t(args[2]) else { finir("il faut un numéro de processus") }
  return lu
}
func nom(_ rang: Int) -> String {
  guard args.count > rang else { finir("il faut un nom") }
  return args[rang]
}

switch args[1] {
case "autorise":
  print(AXIsProcessTrusted() ? "oui" : "non")
case "fenetres":
  let lui = Int(pid())
  print(fenetres().filter { $0[kCGWindowOwnerPID as String] as? Int == lui && $0[kCGWindowLayer as String] as? Int == 0 }.count)
case "devant":
  guard let app = NSRunningApplication(processIdentifier: pid()) else { finir("app introuvable") }
  app.activate()
case "quitter":
  guard let app = NSRunningApplication(processIdentifier: pid()), app.terminate() else { finir("la demande n'est pas partie") }
case "textes":
  for element in elements(pid()) {
    let role = texte(element, kAXRoleAttribute)
    let lignes = role == kAXStaticTextRole ? [propre(texte(element, kAXValueAttribute))] : COMMANDES.contains(role) ? noms(element) : []
    for ligne in lignes where !ligne.isEmpty { print(ligne) }
  }
case "voit":
  print(trouver(pid(), nom(3) == "champ" ? CHAMPS : COMMANDES, nom(4)) == nil ? "non" : "oui")
case "cadre":
  guard let element = trouver(pid(), COMMANDES.union(CHAMPS), nom(3)) else { finir("introuvable : \(nom(3))") }
  guard let sien = cadre(element), let page = cadreDeSaPage(element) else { finir("sans place à l'écran : \(nom(3))") }
  for place in [sien, page] { print([place.minX, place.minY, place.width, place.height].map { "\($0)" }.joined(separator: "|")) }
  print(texte(element, kAXValueAttribute))
case "presser":
  guard let element = trouver(pid(), COMMANDES, nom(3)) else { finir("introuvable : \(nom(3))") }
  let rendu = AXUIElementPerformAction(element, kAXPressAction as CFString)
  // Le geste peut fermer ce qu'il presse : l'élément n'est alors plus là pour répondre.
  guard [.success, .cannotComplete, .invalidUIElement].contains(rendu) else { finir("geste refusé (\(rendu.rawValue)) : \(nom(3))") }
case "tenir":
  let app = AXUIElementCreateApplication(pid())
  let siennes = lire(app, kAXWindowsAttribute) as? [AXUIElement] ?? []
  guard let fenetre = siennes.first(where: { texte($0, kAXSubroleAttribute) == kAXStandardWindowSubrole }), let avant = cadre(fenetre) else {
    finir("l'app n'a pas de fenêtre")
  }
  let libre = placeLibre()
  var (coin, taille) = (libre.origin, CGSize(width: min(avant.width, libre.width), height: min(avant.height, libre.height)))
  for _ in 0..<2 {
    if let lieu = AXValueCreate(.cgPoint, &coin) { AXUIElementSetAttributeValue(fenetre, kAXPositionAttribute as CFString, lieu) }
    if let etendue = AXValueCreate(.cgSize, &taille) { AXUIElementSetAttributeValue(fenetre, kAXSizeAttribute as CFString, etendue) }
    usleep(500_000)
  }
  guard let apres = cadre(fenetre), libre.insetBy(dx: -1, dy: -1).contains(apres) else {
    finir("la fenêtre ne tient pas dans la place libre de l'écran : \(cadre(fenetre) ?? .null), pour \(libre)")
  }
  print("\(Int(apres.width)) x \(Int(apres.height)), dans \(Int(libre.width)) x \(Int(libre.height))")
case "cliquer":
  let app = NSRunningApplication(processIdentifier: pid())
  app?.activate()
  usleep(700_000)
  guard let element = trouver(pid(), COMMANDES.union(CHAMPS), nom(3)) else { finir("introuvable : \(nom(3))") }
  guard let place = cadre(element) else { finir("sans place à l'écran : \(nom(3))") }
  let milieu = CGPoint(x: place.midX, y: place.midY)
  if args.contains("libre"), !placeLibre().contains(milieu) { finir("le point est hors de la place libre de l'écran (\(milieu), pour \(placeLibre())) : rien n'est cliqué") }
  for genre in [CGEventType.mouseMoved, .leftMouseDown, .leftMouseUp] {
    guard let geste = CGEvent(mouseEventSource: nil, mouseType: genre, mouseCursorPosition: milieu, mouseButton: .left) else { finir("clic impossible") }
    envoyer(geste)
    usleep(80_000)
  }
case "presentation":
  print(NSApplication.shared.currentSystemPresentationOptions.rawValue)
case "dock":
  guard let lui = NSRunningApplication.runningApplications(withBundleIdentifier: "com.apple.dock").first else { finir("pas de Dock") }
  guard let liste = enfants(AXUIElementCreateApplication(lui.processIdentifier)).first(where: { texte($0, kAXRoleAttribute) == kAXListRole }),
    let place = cadre(liste)
  else { finir("le Dock ne dit pas où il est") }
  let ecran = CGDisplayBounds(CGMainDisplayID())
  let vu = ecran.intersection(place)
  // Masqué, il garde parfois un filet au bord.
  print("\(!vu.isNull && vu.width >= 20 && vu.height >= 20 ? "oui" : "non")|\(place) dans \(ecran)")
case "dock-fenetres":
  // Toutes, même hors de l'écran : le serveur dit lesquelles y sont. Calque 20 : celui du Dock.
  let toutes = CGWindowListCopyWindowInfo([.optionAll], kCGNullWindowID) as? [[String: Any]] ?? []
  for fenetre in toutes where fenetre[kCGWindowOwnerName as String] as? String == "Dock" {
    let la = fenetre[kCGWindowIsOnscreen as String] as? Bool ?? false
    let calque = fenetre[kCGWindowLayer as String] as? Int ?? 0
    guard la || calque == 20 else { continue }
    let cadre = fenetre[kCGWindowBounds as String] as? [String: Double] ?? [:]
    let (x, y, l, h) = (cadre["X"] ?? 0, cadre["Y"] ?? 0, cadre["Width"] ?? 0, cadre["Height"] ?? 0)
    let opacite = fenetre[kCGWindowAlpha as String] as? Double ?? 0
    print("calque \(calque), \(Int(l))x\(Int(h)) en \(Int(x)),\(Int(y)), \(la ? "à l'écran" : "hors de l'écran"), opacité \(opacite)")
  }
case "souris":
  // Façons de pousser contre le bord : « pousser » suffit sur puce Apple. « insister » dure trois
  // secondes et bouge un peu de côté. « materiel » fait de même, au nom d'une vraie souris.
  let ecran = CGDisplayBounds(CGMainDisplayID())
  let (bas, facon) = (nom(2) == "bas", nom(3))
  let but = CGPoint(x: ecran.midX, y: bas ? ecran.maxY - 1 : ecran.midY)
  let source = facon == "materiel" ? CGEventSource(stateID: .hidSystemState) : nil
  func bouger(_ x: Double, _ y: Double, _ pousse: Int64) {
    guard let geste = CGEvent(mouseEventSource: source, mouseType: .mouseMoved, mouseCursorPosition: CGPoint(x: x, y: y), mouseButton: .left) else { finir("geste impossible") }
    geste.setIntegerValueField(.mouseEventDeltaY, value: pousse)
    envoyer(geste)
    usleep(25_000)
  }
  // Comme une main : elle descend, puis pousse contre le bord. Un saut d'un coup ne réveille pas le Dock.
  for pas in 1...40 {
    bouger(but.x, bas ? min(but.y, ecran.midY + ecran.height / 2 * Double(pas) / 20) : but.y, bas ? 12 : 0)
  }
  if bas, facon != "pousser" {
    let fin = Date().addingTimeInterval(3)
    var pas = 0
    while Date() < fin {
      pas += 1
      bouger(but.x + Double(pas % 2), but.y, 40)
    }
  }
  print("\(CGEvent(source: nil)?.location ?? .zero) dans \(ecran)")
case "touche":
  // La place des lettres sur le clavier de cette machine, qui est américain.
  let touches: [String: (CGKeyCode, CGEventFlags)] = [
    "echap": (53, []), "ctrl-w": (13, .maskControl), "x": (7, []), "agrandir": (24, .maskCommand), "reduire": (27, .maskCommand), "reel": (29, .maskCommand),
  ]
  guard let (code, avec) = touches[nom(3)] else { finir("touche inconnue : \(nom(3))") }
  NSRunningApplication(processIdentifier: pid())?.activate()
  usleep(300_000)
  for enfoncee in [true, false] {
    guard let touche = CGEvent(keyboardEventSource: nil, virtualKey: code, keyDown: enfoncee) else { finir("touche impossible") }
    envoyer(touche, avec: avec)
    usleep(50_000)
  }
case "ecran":
  for fenetre in fenetres() {
    let qui = fenetre[kCGWindowOwnerName as String] as? String ?? "?"
    let cadre = fenetre[kCGWindowBounds as String] as? [String: Double] ?? [:]
    let taille = "\(Int(cadre["Width"] ?? 0))x\(Int(cadre["Height"] ?? 0))"
    print("\(fenetre[kCGWindowNumber as String] as? Int ?? 0)|\(qui)|\(fenetre[kCGWindowLayer as String] as? Int ?? 0)|\(taille)")
  }
case "saisir":
  let tape = String(data: FileHandle.standardInput.readDataToEndOfFile(), encoding: .utf8) ?? ""
  NSRunningApplication(processIdentifier: pid())?.activate()
  guard let champ = trouver(pid(), CHAMPS, nom(3)) else { finir("champ introuvable : \(nom(3))") }
  AXUIElementSetAttributeValue(champ, kAXFocusedAttribute as CFString, kCFBooleanTrue)
  usleep(500_000)
  guard lire(champ, kAXFocusedAttribute) as? Bool == true else { finir("le champ n'a pas pris le focus : \(nom(3))") }
  // De vraies touches, une par une : le champ les reçoit comme du clavier.
  for lettre in tape {
    let unites = Array(String(lettre).utf16)
    for enfoncee in [true, false] {
      guard let touche = CGEvent(keyboardEventSource: nil, virtualKey: 0, keyDown: enfoncee) else { finir("touche impossible") }
      touche.keyboardSetUnicodeString(stringLength: unites.count, unicodeString: unites)
      envoyer(touche)
    }
    usleep(15_000)
  }
  usleep(300_000)
  // Un champ de mot de passe rend des points, jamais sa valeur : autant que de caractères.
  let long = texte(champ, kAXValueAttribute).count
  guard long == tape.count else { finir("le champ a \(long) caractères, \(tape.count) attendus : \(nom(3))") }
default:
  finir("geste inconnu : \(args[1])")
}
