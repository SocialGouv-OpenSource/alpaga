// Parcours d'essai (branche jetable), sur une machine jetable : une fenêtre unie qui couvre l'écran et
// demande à macOS de masquer ou de retirer le Dock, comme le fait la coque. Sans l'app : elle dit si
// c'est le passage de l'un à l'autre qui laisse le Dock à moitié sorti.
//
// Un ordre par ligne sur l'entrée : « couvrir », la fenêtre passe par-dessus le Dock ; « 0 », « 5,6 »,
// « 6 », elle revient à sa place et demande ces options, l'une après l'autre, dans le même geste. À la
// fin de l'entrée, ou après une minute, elle rend les options et se ferme.

import AppKit

final class Unie: NSWindow {
  override var canBecomeKey: Bool { true }
  override var canBecomeMain: Bool { true }
}

let app = NSApplication.shared
app.setActivationPolicy(.regular)
guard let ecran = NSScreen.screens.first else { exit(1) }
let fenetre = Unie(contentRect: ecran.frame, styleMask: .borderless, backing: .buffered, defer: false)
fenetre.backgroundColor = NSColor(srgbRed: 0.1, green: 0.3, blue: 0.2, alpha: 1)
fenetre.level = .screenSaver
fenetre.makeKeyAndOrderFront(nil)
app.activate(ignoringOtherApps: true)

@MainActor func finir() -> Never {
  app.presentationOptions = []
  exit(0)
}

Thread.detachNewThread {
  while let ordre = readLine() {
    DispatchQueue.main.async {
      if ordre == "couvrir" {
        fenetre.level = .screenSaver
        return
      }
      fenetre.level = .normal
      // Les deux combinaisons admises que la coque emploie, et aucune autre.
      for option in ordre.split(separator: ",").compactMap({ UInt($0) }) where [0, 5, 6].contains(option) {
        app.presentationOptions = NSApplication.PresentationOptions(rawValue: option)
      }
    }
  }
  DispatchQueue.main.async { finir() }
}
DispatchQueue.main.asyncAfter(deadline: .now() + 60) { finir() }
app.run()
