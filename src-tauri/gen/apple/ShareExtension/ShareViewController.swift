import UIKit

/// « Alpaga » dans la feuille de partage de l'iPhone (#962). L'extension garde une copie et dit
/// d'ouvrir Alpaga, où l'agent choisit le canal : ni session, ni liste des canaux, ni réseau ici.
/// Rien n'est envoyé.
final class ShareViewController: UIViewController {
  private let status = UILabel()
  private let button = UIButton(configuration: .filled())
  private let spinner = UIActivityIndicatorView(style: .medium)
  private var store: ShareStore?
  private var work: Task<Void, Never>?
  private var finished = false

  /// Le violet des boutons d'Alpaga (`--primary`, styles.css), clair et sombre.
  private static let accent = UIColor {
    $0.userInterfaceStyle == .dark
      ? UIColor(red: 122 / 255, green: 84 / 255, blue: 220 / 255, alpha: 1)
      : UIColor(red: 112 / 255, green: 68 / 255, blue: 200 / 255, alpha: 1)
  }

  override func viewDidLoad() {
    super.viewDidLoad()
    // Fermée d'un geste, elle laisserait une copie à moitié faite : « Annuler » l'efface.
    isModalInPresentation = true
    view.backgroundColor = .systemBackground

    let title = UILabel()
    title.text = "Partager vers Alpaga"
    title.font = .preferredFont(forTextStyle: .title2)
    title.accessibilityTraits = .header
    status.text = "Préparation du partage…"
    status.font = .preferredFont(forTextStyle: .body)
    for label in [title, status] {
      label.numberOfLines = 0
      label.adjustsFontForContentSizeCategory = true
    }
    spinner.startAnimating()
    spinner.hidesWhenStopped = true
    // La phrase dit déjà l'attente.
    spinner.isAccessibilityElement = false
    button.configuration?.title = "Annuler"
    button.configuration?.buttonSize = .large
    button.configuration?.baseBackgroundColor = Self.accent
    button.configuration?.baseForegroundColor = .white
    button.titleLabel?.adjustsFontForContentSizeCategory = true
    button.addAction(UIAction { [weak self] _ in self?.close() }, for: .touchUpInside)

    let stack = UIStackView(arrangedSubviews: [title, status, spinner, button])
    stack.axis = .vertical
    stack.spacing = 16
    stack.setCustomSpacing(24, after: spinner)
    stack.translatesAutoresizingMaskIntoConstraints = false
    // Au texte le plus grand, ou en paysage, le contenu défile.
    let scroll = UIScrollView()
    scroll.translatesAutoresizingMaskIntoConstraints = false
    scroll.addSubview(stack)
    view.addSubview(scroll)
    let content = scroll.contentLayoutGuide
    let safe = view.safeAreaLayoutGuide
    NSLayoutConstraint.activate([
      scroll.topAnchor.constraint(equalTo: safe.topAnchor),
      scroll.bottomAnchor.constraint(equalTo: safe.bottomAnchor),
      scroll.leadingAnchor.constraint(equalTo: safe.leadingAnchor),
      scroll.trailingAnchor.constraint(equalTo: safe.trailingAnchor),
      stack.topAnchor.constraint(equalTo: content.topAnchor, constant: 32),
      stack.bottomAnchor.constraint(equalTo: content.bottomAnchor, constant: -24),
      stack.leadingAnchor.constraint(equalTo: content.leadingAnchor, constant: 24),
      stack.trailingAnchor.constraint(equalTo: content.trailingAnchor, constant: -24),
      stack.widthAnchor.constraint(equalTo: scroll.frameLayoutGuide.widthAnchor, constant: -48),
    ])
  }

  override func viewDidAppear(_ animated: Bool) {
    super.viewDidAppear(animated)
    guard work == nil, !finished else { return }
    // Sur iPad, Alpaga garde l'interface du bureau, qui ne reprend pas les partages : la copie y
    // resterait sans que personne ne l'efface.
    guard UIDevice.current.userInterfaceIdiom == .phone else {
      show("Sur iPad, Alpaga ne reçoit pas encore les partages. Rien n’a été gardé.")
      return
    }
    let items = (extensionContext?.inputItems ?? []).compactMap { $0 as? NSExtensionItem }
    work = Task { [weak self] in
      guard let store = try? ShareStore() else {
        self?.show("Alpaga n’a pas pu garder ce partage. Il manque peut-être de la place sur l’iPhone.")
        return
      }
      self?.store = store
      // Une fonction `async` sans acteur : copies et lectures se font hors du fil de l'écran.
      let result = await ShareReader(items: items, store: store).read()
      guard let self, !Task.isCancelled else { return store.discard() }
      self.keep(store, text: result.text, skipped: result.skipped)
    }
  }

  private func keep(_ store: ShareStore, text: String, skipped: Int) {
    guard store.hasFiles || !text.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty else {
      let reason = store.refusal
      store.discard()
      switch reason {
      case .size: show("Trop volumineux\u{a0}: \(store.limitText) au plus. Rien n’a été gardé.")
      case .total: show("Ces fichiers sont trop lourds ensemble. Rien n’a été gardé.")
      case .unreadable, nil: show("Alpaga ne sait pas lire ce contenu. Rien n’a été gardé.")
      }
      return
    }
    do {
      let replaced = try store.finish(text: text, skipped: skipped)
      show(
        "Ouvrez Alpaga pour choisir le canal. Rien n’est envoyé avant."
          + (replaced ? "\n\nCe partage remplace le précédent, qui n’avait pas été placé dans un canal." : ""))
    } catch {
      store.discard()
      show("Le partage n’a pas pu être gardé. Partagez-le à nouveau.")
    }
  }

  /// Fini : la phrase s'affiche et se dit, et le bouton ferme.
  private func show(_ text: String) {
    finished = true
    spinner.stopAnimating()
    status.text = text
    button.configuration?.title = "OK"
    UIAccessibility.post(notification: .layoutChanged, argument: status)
  }

  private func close() {
    if finished {
      extensionContext?.completeRequest(returningItems: nil)
      return
    }
    work?.cancel()
    store?.discard()
    extensionContext?.cancelRequest(withError: CocoaError(.userCancelled))
  }
}
