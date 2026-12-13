// Fonctions de la bibliothèque Rust de l'extension (src-tauri/notifications/src/lib.rs).

/// Contenu de la notification d'un message, en JSON : « outcome », et « title »,
/// « body », « sound » s'il y a de quoi remplacer « Nouveau message ». Nul si la
/// réponse n'a pas pu être écrite. À libérer avec alpaga_notification_free.
char *alpaga_notification_content(const char *group, const char *room_id, const char *event_id);

/// Libère une réponse d'alpaga_notification_content.
void alpaga_notification_free(char *text);
