// Parcours d'essai de la source (branche jetable), sur Mac : regarder l'app et s'en servir comme une
// personne, par l'accessibilité du système. L'app n'a rien de spécial et n'en sait rien.
//
//   autorise                      l'accessibilité est-elle ouverte à cet outil ?
//   fenetres <pid>                combien de fenêtres ordinaires à l'écran
//   trousseau                     les fenêtres du système qui demandent un mot de passe ou un accord
//   devant <pid> | quitter <pid>  la mettre devant ; la quitter, comme le Dock
//   textes <pid>                  ce qui se lit, une ligne par texte
//   voit <pid> <genre> <nom>      cet élément est-il là ? genre : commande, champ
//   presser <pid> <nom>           presser un bouton, un choix, une case, un onglet
//   cliquer <pid> <nom>           cliquer dessus à la souris, comme une main
//   ecran                         toutes les fenêtres à l'écran, une par ligne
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

func fenetres() -> [[String: Any]] {
  CGWindowListCopyWindowInfo([.optionOnScreenOnly], kCGNullWindowID) as? [[String: Any]] ?? []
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
case "trousseau":
  let siens = ["SecurityAgent", "coreauthd", "coreautha", "LocalAuthenticationRemoteService"]
  for fenetre in fenetres() {
    let nom = fenetre[kCGWindowOwnerName as String] as? String ?? ""
    if siens.contains(nom) { print(nom) }
  }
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
case "presser":
  guard let element = trouver(pid(), COMMANDES, nom(3)) else { finir("introuvable : \(nom(3))") }
  let rendu = AXUIElementPerformAction(element, kAXPressAction as CFString)
  // Le geste peut fermer ce qu'il presse : l'élément n'est alors plus là pour répondre.
  guard [.success, .cannotComplete, .invalidUIElement].contains(rendu) else { finir("geste refusé (\(rendu.rawValue)) : \(nom(3))") }
case "cliquer":
  let app = NSRunningApplication(processIdentifier: pid())
  app?.activate()
  usleep(700_000)
  guard let element = trouver(pid(), COMMANDES, nom(3)) else { finir("introuvable : \(nom(3))") }
  var (place, taille) = (CGPoint.zero, CGSize.zero)
  guard let lieu = lire(element, kAXPositionAttribute), let etendue = lire(element, kAXSizeAttribute),
    AXValueGetValue(lieu as! AXValue, .cgPoint, &place), AXValueGetValue(etendue as! AXValue, .cgSize, &taille)
  else { finir("sans place à l'écran : \(nom(3))") }
  let milieu = CGPoint(x: place.x + taille.width / 2, y: place.y + taille.height / 2)
  for genre in [CGEventType.mouseMoved, .leftMouseDown, .leftMouseUp] {
    guard let geste = CGEvent(mouseEventSource: nil, mouseType: genre, mouseCursorPosition: milieu, mouseButton: .left) else { finir("clic impossible") }
    geste.post(tap: .cghidEventTap)
    usleep(80_000)
  }
case "ecran":
  for fenetre in fenetres() {
    let qui = fenetre[kCGWindowOwnerName as String] as? String ?? "?"
    print("\(fenetre[kCGWindowNumber as String] as? Int ?? 0)|\(qui)")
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
      touche.post(tap: .cghidEventTap)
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
