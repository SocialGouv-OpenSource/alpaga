import Foundation
import UniformTypeIdentifiers

/// Pourquoi un fichier n'est pas gardé. Les mêmes mots que sur Android : `incoming.ts` les lit.
enum Refusal: String, Error {
  case unreadable = "illisible"
  case size = "taille"
  case total = "total"
}

/// Un partage reçu d'une autre app (#962), rangé dans le dossier du groupe d'apps, où Alpaga le
/// reprend à son ouverture (`src-tauri/src/incoming.rs`). Même description et mêmes contrôles
/// que `IncomingShares.kt` sur Android.
///
/// Rien de ce qui arrive n'est digne de confiance. Le nom ne sert qu'à l'affichage : sur le
/// disque, chaque fichier s'appelle par son numéro. La taille est contrôlée avant la copie, puis
/// pendant.
///
/// Un dossier par partage : `recu/<identifiant>/`. Sa description, `partage.json`, s'écrit en
/// dernier et d'un coup : sans elle, la copie est en cours, ou coupée. `vivant`, touché toutes
/// les deux secondes, fait la différence. Aucun verrou : iOS arrête une app suspendue qui en
/// tient un dans un dossier de groupe.
///
/// Les fichiers s'ajoutent un par un (`ShareReader`) : seul `discard` peut venir d'un autre fil,
/// et il ne touche qu'au disque.
final class ShareStore: @unchecked Sendable {
  static let maxFiles = 20
  /// Place que peut prendre un partage entier, et donc un fichier.
  private static let maxTotal: Int64 = 200 * 1024 * 1024
  /// Limite d'un fichier tant qu'Alpaga n'a pas rangé celle du serveur (`FALLBACK_UPLOAD_LIMIT`).
  private static let defaultLimit: Int64 = 100 * 1024 * 1024
  private static let maxText = 30_000
  private static let maxName = 1_000

  private static let group = "group.fr.gouv.social.alpaga"
  private static let manifest = "partage.json"
  private static let alive = "vivant"
  private static let limitFile = "limite"

  /// Illisible une fois l'iPhone verrouillé ; une copie commencée peut se finir.
  private static let protection: [FileAttributeKey: Any] = [.protectionKey: FileProtectionType.completeUnlessOpen]

  private let files = FileManager.default
  private let id = UUID().uuidString.lowercased()
  private let root: URL
  private let dir: URL
  /// Le dossier du groupe, sous le chemin que donne le noyau.
  private let own: String
  private let limit: Int64
  private var left = ShareStore.maxTotal
  private var described: [[String: Any]] = []
  private var heartbeat: DispatchSourceTimer?

  init() throws {
    guard let container = FileManager.default.containerURL(forSecurityApplicationGroupIdentifier: Self.group),
      let own = Self.realPath(of: container)
    else { throw Refusal.unreadable }
    self.own = own
    var root = container.appendingPathComponent("recu", isDirectory: true)
    self.root = root
    dir = root.appendingPathComponent(id, isDirectory: true)
    try files.createDirectory(at: dir, withIntermediateDirectories: true, attributes: Self.protection)
    // Hors des sauvegardes, comme la base locale.
    var values = URLResourceValues()
    values.isExcludedFromBackup = true
    try? root.setResourceValues(values)
    let kept = (try? String(contentsOf: root.appendingPathComponent(Self.limitFile), encoding: .utf8)).flatMap(Int64.init)
    limit = min(max(kept ?? Self.defaultLimit, 1), Self.maxTotal)

    let alive = dir.appendingPathComponent(Self.alive)
    files.createFile(atPath: alive.path, contents: nil)
    let timer = DispatchSource.makeTimerSource(queue: .global(qos: .utility))
    timer.schedule(deadline: .now() + 2, repeating: 2)
    timer.setEventHandler {
      try? FileManager.default.setAttributes([.modificationDate: Date()], ofItemAtPath: alive.path)
    }
    timer.resume()
    heartbeat = timer
  }

  deinit { heartbeat?.cancel() }

  /// Au moins un fichier est gardé.
  var hasFiles: Bool { described.contains { $0["refused"] == nil } }

  /// Le premier refus, pour le dire quand rien d'autre n'est gardé.
  var refusal: Refusal? { described.lazy.compactMap { ($0["refused"] as? String).flatMap(Refusal.init) }.first }

  var limitText: String { "\(limit / (1024 * 1024)) Mio" }

  /// Copie ce fichier, ou note pourquoi il est refusé. À appeler tant que l'adresse est valable.
  func add(_ url: URL?, type: UTType?) {
    let index = described.count
    let name = url?.lastPathComponent ?? ""
    let mime = (type ?? UTType(filenameExtension: url?.pathExtension ?? ""))?.preferredMIMEType ?? ""
    var file: [String: Any] = ["name": String(name.prefix(Self.maxName)), "type": mime, "size": 0]
    let copy = dir.appendingPathComponent(String(index))
    do {
      guard let url, url.isFileURL else { throw Refusal.unreadable }
      let copied = try coordinated(url) { try self.copy($0, to: copy) }
      left -= copied
      file["size"] = copied
    } catch {
      try? files.removeItem(at: copy)
      file["refused"] = ((error as? Refusal) ?? .unreadable).rawValue
    }
    described.append(file)
  }

  /// Un fichier rangé en ligne se télécharge d'abord : c'est le rôle du coordinateur.
  private func coordinated(_ url: URL, _ read: (URL) throws -> Int64) throws -> Int64 {
    let scoped = url.startAccessingSecurityScopedResource()
    defer { if scoped { url.stopAccessingSecurityScopedResource() } }
    // Le coordinateur ouvre lui-même le fichier : un tube le ferait attendre sans fin.
    var before = stat()
    guard stat(url.path, &before) != 0 || before.st_mode & S_IFMT == S_IFREG else { throw Refusal.unreadable }
    var fault: NSError?
    var result: Result<Int64, Error> = .failure(Refusal.unreadable)
    NSFileCoordinator().coordinate(readingItemAt: url, options: .withoutChanges, error: &fault) { ready in
      result = Result { try read(ready) }
    }
    return try result.get()
  }

  /// Tout est contrôlé sur le fichier ouvert, pas sur son chemin, qui peut changer entre-temps.
  private func copy(_ url: URL, to copy: URL) throws -> Int64 {
    let source = open(url.path, O_RDONLY | O_NONBLOCK | O_CLOEXEC)
    guard source >= 0 else { throw Refusal.unreadable }
    let input = FileHandle(fileDescriptor: source, closeOnDealloc: true)
    var info = stat()
    // Ni dossier, ni lien vers un tube ou un périphérique.
    guard fstat(source, &info) == 0, info.st_mode & S_IFMT == S_IFREG else { throw Refusal.unreadable }
    // Un chemin choisi par l'app d'en face ferait lire à Alpaga sa propre base locale.
    guard let path = Self.path(of: source), path != own, !path.hasPrefix(own + "/") else { throw Refusal.unreadable }
    if info.st_size > limit { throw Refusal.size }
    if info.st_size > left { throw Refusal.total }

    guard files.createFile(atPath: copy.path, contents: nil, attributes: Self.protection) else { throw Refusal.unreadable }
    let output = try FileHandle(forWritingTo: copy)
    defer { try? output.close() }
    var copied: Int64 = 0
    while let chunk = try autoreleasepool(invoking: { try input.read(upToCount: 256 * 1024) }), !chunk.isEmpty {
      copied += Int64(chunk.count)
      if copied > limit { throw Refusal.size }
      if copied > left { throw Refusal.total }
      try output.write(contentsOf: chunk)
    }
    return copied
  }

  /// Range la description : le partage attend. Il remplace celui qui attendait ; vrai s'il y en avait un.
  func finish(text: String, skipped: Int) throws -> Bool {
    let others = waiting()
    let kept = String(String.UnicodeScalarView(text.unicodeScalars.prefix(Self.maxText)))
    let share: [String: Any] = [
      "id": id,
      "at": Int64(Date().timeIntervalSince1970 * 1000),
      "text": kept,
      "cut": kept.unicodeScalars.count < text.unicodeScalars.count,
      "files": described,
      "skipped": skipped,
      "limit": limit,
      "replaced": !others.isEmpty,
    ]
    // Alpaga a pu effacer le dossier, s'il a cru la copie coupée : l'écriture échoue alors.
    try JSONSerialization.data(withJSONObject: share)
      .write(to: dir.appendingPathComponent(Self.manifest), options: [.atomic, .completeFileProtectionUnlessOpen])
    heartbeat?.cancel()
    others.forEach { try? files.removeItem(at: $0) }
    return !others.isEmpty
  }

  /// Les partages complets qui attendent encore. Une copie coupée reste : Alpaga le dira à l'agent.
  private func waiting() -> [URL] {
    let all = (try? files.contentsOfDirectory(at: root, includingPropertiesForKeys: nil)) ?? []
    return all.filter { $0.lastPathComponent != id && files.fileExists(atPath: $0.appendingPathComponent(Self.manifest).path) }
  }

  /// Annulé, ou rien à garder : il n'en reste rien.
  func discard() {
    heartbeat?.cancel()
    try? files.removeItem(at: dir)
  }

  private static func realPath(of url: URL) -> String? {
    let folder = open(url.path, O_RDONLY | O_CLOEXEC)
    guard folder >= 0 else { return nil }
    defer { close(folder) }
    return path(of: folder)
  }

  /// Le chemin d'un fichier ouvert, liens symboliques résolus.
  private static func path(of descriptor: Int32) -> String? {
    var buffer = [CChar](repeating: 0, count: Int(MAXPATHLEN))
    guard fcntl(descriptor, F_GETPATH, &buffer) == 0 else { return nil }
    return String(cString: buffer)
  }
}
