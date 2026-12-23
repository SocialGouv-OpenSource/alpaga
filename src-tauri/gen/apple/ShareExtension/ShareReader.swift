import Foundation
import UniformTypeIdentifiers

/// Lit ce que l'app d'en face propose : fichiers, liens et textes, un par un.
struct ShareReader: @unchecked Sendable {
  let items: [NSExtensionItem]
  let store: ShareStore

  /// Texte à placer dans la zone de saisie, et nombre de fichiers laissés de côté.
  func read() async -> (text: String, skipped: Int) {
    var texts: [String] = []
    var files = 0
    for provider in items.flatMap({ $0.attachments ?? [] }) {
      if Task.isCancelled { break }
      switch Self.kind(of: provider) {
      case .link:
        if let link = await load(provider, .url) as? URL { texts.append(link.absoluteString) }
      case .text:
        // Un fichier de texte a le même type qu'un texte sélectionné : seule la valeur les distingue.
        if files >= ShareStore.maxFiles {
          files += 1
        } else if let text = await text(provider) {
          texts.append(text)
        } else {
          files += 1
        }
      case .file(let type):
        files += 1
        if files <= ShareStore.maxFiles { await file(provider, type) }
      }
    }
    if texts.isEmpty, files == 0 {
      texts = items.compactMap { $0.attributedContentText?.string }.filter { !$0.isEmpty }
    }
    return (texts.joined(separator: "\n"), max(files - ShareStore.maxFiles, 0))
  }

  private enum Kind {
    case link
    case text
    case file(UTType?)
  }

  private static func kind(of provider: NSItemProvider) -> Kind {
    let types = provider.registeredTypeIdentifiers.compactMap(UTType.init)
    let media = types.first { type in [UTType.image, .audiovisualContent, .pdf].contains { type.conforms(to: $0) } }
    if let media { return .file(media) }
    if types.contains(where: { $0.conforms(to: .url) && !$0.conforms(to: .fileURL) }) { return .link }
    if types.contains(where: { $0.conforms(to: .plainText) }) { return .text }
    // Un dossier n'est pas un fichier : iOS en ferait une archive.
    if types.contains(where: { $0.conforms(to: .folder) }) { return .file(nil) }
    return .file(types.first { $0.conforms(to: .data) && !$0.conforms(to: .url) })
  }

  private func load(_ provider: NSItemProvider, _ type: UTType) async -> NSSecureCoding? {
    await withCheckedContinuation { done in
      provider.loadItem(forTypeIdentifier: type.identifier, options: nil) { value, _ in done.resume(returning: value) }
    }
  }

  /// Le texte partagé, ou `nil` si c'était un fichier, alors copié.
  private func text(_ provider: NSItemProvider) async -> String? {
    let type = provider.registeredTypeIdentifiers.compactMap(UTType.init).first { $0.conforms(to: .plainText) } ?? .plainText
    return await withCheckedContinuation { done in
      provider.loadItem(forTypeIdentifier: type.identifier, options: nil) { value, _ in
        switch value {
        case let text as String: done.resume(returning: text)
        case let text as NSAttributedString: done.resume(returning: text.string)
        case let data as Data: done.resume(returning: String(decoding: data, as: UTF8.self))
        default:
          store.add(value as? URL, type: type)
          done.resume(returning: nil)
        }
      }
    }
  }

  /// L'adresse n'est valable que pendant l'appel : la copie s'y fait.
  private func file(_ provider: NSItemProvider, _ type: UTType?) async {
    guard let type else { return store.add(nil, type: nil) }
    await withCheckedContinuation { (done: CheckedContinuation<Void, Never>) in
      // « En place » : iOS ne fait pas d'autre copie, s'il le peut, et la taille se lit avant.
      _ = provider.loadInPlaceFileRepresentation(forTypeIdentifier: type.identifier) { url, _, _ in
        store.add(url, type: type)
        done.resume()
      }
    }
  }
}
