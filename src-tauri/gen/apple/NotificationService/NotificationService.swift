import Foundation
import UserNotifications
import os

/// Extension de notification d'Alpaga. iOS la réveille pour chaque notification
/// push que la passerelle marque `mutable-content`. Celle-ci ne transmet que
/// l'identifiant du canal et celui du message : la notification dit « Nouveau
/// message ». La bibliothèque Rust (`src-tauri/notifications`) reprend la
/// session de l'app, récupère et déchiffre le message, puis rend le titre et le
/// texte à afficher. Si elle échoue, ou si iOS arrête l'attente, la notification
/// garde son texte d'origine.
///
/// Les journaux ne disent que l'issue (« message », « introuvable »…) : jamais
/// un identifiant ni un contenu.
final class NotificationService: UNNotificationServiceExtension {
    private static let log = Logger(subsystem: "fr.gouv.social.alpaga.notifications", category: "extension")
    /// Le groupe d'apps d'`alpaga_iOS.entitlements`, où l'app range sa base locale.
    private static let appGroup = "group.fr.gouv.social.alpaga"

    private let lock = NSLock()
    private var handler: ((UNNotificationContent) -> Void)?
    private var original: UNNotificationContent?

    override func didReceive(
        _ request: UNNotificationRequest,
        withContentHandler contentHandler: @escaping (UNNotificationContent) -> Void
    ) {
        let original = request.content
        lock.withLock {
            handler = contentHandler
            self.original = original
        }
        guard let roomId = original.userInfo["room_id"] as? String,
              let eventId = original.userInfo["event_id"] as? String,
              let group = FileManager.default.containerURL(forSecurityApplicationGroupIdentifier: Self.appGroup)
        else {
            Self.log.info("rien à chercher : texte d'origine")
            deliver(original)
            return
        }
        DispatchQueue.global(qos: .userInitiated).async {
            self.deliver(Self.content(of: original, group: group.path, roomId: roomId, eventId: eventId))
        }
    }

    override func serviceExtensionTimeWillExpire() {
        Self.log.info("délai écoulé : texte d'origine")
        if let original = lock.withLock({ original }) {
            deliver(original)
        }
    }

    /// iOS n'attend qu'une réponse : seule la première passe.
    private func deliver(_ content: UNNotificationContent) {
        let handler = lock.withLock {
            defer { self.handler = nil }
            return self.handler
        }
        handler?(content)
    }

    private static func content(
        of original: UNNotificationContent, group: String, roomId: String, eventId: String
    ) -> UNNotificationContent {
        guard let answer = alpaga_notification_content(group, roomId, eventId) else {
            log.error("pas de réponse de la bibliothèque : texte d'origine")
            return original
        }
        defer { alpaga_notification_free(answer) }
        guard let json = try? JSONSerialization.jsonObject(with: Data(String(cString: answer).utf8)) as? [String: Any]
        else {
            log.error("réponse illisible : texte d'origine")
            return original
        }
        let outcome = json["outcome"] as? String ?? "?"
        guard let title = json["title"] as? String,
              let body = json["body"] as? String,
              let content = original.mutableCopy() as? UNMutableNotificationContent
        else {
            log.info("texte d'origine (\(outcome, privacy: .public))")
            return original
        }
        content.title = title
        content.body = body
        // Mention dans un message chiffré : le serveur ne pouvait pas la voir.
        if json["sound"] as? Bool == true {
            content.sound = .default
        }
        log.info("notification complétée (\(outcome, privacy: .public))")
        return content
    }
}
