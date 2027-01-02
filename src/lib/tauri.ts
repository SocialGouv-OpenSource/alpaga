// Moteur réel : appels au code Rust (matrix-rust-sdk) via Tauri.

import { convertFileSrc, invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { asciiJson } from "./uploads";
import type {
  Account,
  AvailableUpdate,
  Backend,
  BrowseItem,
  CreatedChannel,
  DigestEntry,
  DigestModels,
  DigestState,
  DoNotDisturb,
  DirectDraft,
  Draft,
  Engine,
  EngineProgress,
  ErrorReports,
  FoundMessages,
  MediaVerdict,
  Members,
  NotificationPrefs,
  PagePreview,
  ParticipatedUpdate,
  Person,
  PinsUpdate,
  PusherInfo,
  Reminder,
  Scheduled,
  RoomMeta,
  RoomFiles,
  RoomRights,
  RoomSettings,
  RoomsUpdate,
  SharedRooms,
  SavedMessage,
  SearchIndex,
  SendOutcome,
  SessionState,
  SoundCue,
  SyncResuming,
  ThreadFollow,
  TimelineUpdate,
  TypingUpdate,
  UpdateMode,
  UpdateProgress,
  UploadProgress,
  VerificationUpdate,
} from "./types";
import type { PageErrorReport } from "./pageErrors";

// Essai de démarrage (#816, #817) : l’app est lancée par la CI pour vérifier qu’elle s’ouvre.
export const startupProbe = () => invoke<boolean>("startup_probe");
/** La démo est affichée : le moteur écrit le résultat et ferme l’app. */
export const startupProbeDone = (channels: number, messages: number) =>
  invoke<void>("startup_probe_done", { channels, messages });

// Mise à jour de l’app de bureau (#10) : dans le contrat `Backend` (#913), et gardée ici pour la
// démo lancée dans l’app (voir `store.ts`).
/** Rapports d’erreur (#1695) : hors de `Backend` aussi, pour la démo lancée dans l’app. */
export const errorReports = () => invoke<ErrorReports>("error_reports");
export const setErrorReports = (send: boolean) => invoke<ErrorReports>("set_error_reports", { send });
export const updateCheck = () => invoke<AvailableUpdate | null>("update_check");
/** Mac et Linux : Alpaga redémarre et la promesse ne se résout jamais. Windows : l’installateur le ferme. */
export const updateInstall = () => invoke<void>("update_install");
/** Cette installation se met-elle à jour seule (#918) ? Pas le paquet `.deb`, ni en développement. */
export const updateMode = () => invoke<UpdateMode>("update_mode");
// Ouvrir Alpaga à l’ouverture de session (#778) : ce que le système a enregistré. Dans le
// contrat `Backend` (#895), et gardé ici pour la démo lancée dans l’app (voir `store.ts`).
export const autostartEnabled = () => invoke<boolean>("autostart_enabled");
export const setAutostart = (enabled: boolean) => invoke<void>("set_autostart", { enabled });
/** Une erreur de la page (#1694, `pageErrors.ts`) ; vrai si le moteur la garde. */
export const reportPageError = (error: PageErrorReport) => invoke<boolean>("report_page_error", { error });
export const onUpdateProgress = (handler: (progress: UpdateProgress) => void) =>
  listen<UpdateProgress>("update-progress", (e) => handler(e.payload));

export function createTauriBackend(): Backend {
  return {
    mode: "tauri",
    // Vignette servie par le moteur (protocole `alpaga-media`, voir media.rs).
    avatarSrc: (mxc) => {
      const match = /^mxc:\/\/([^/]+)\/([^/?#]+)$/.exec(mxc);
      return match ? convertFileSrc(`${match[1]}/${match[2]}`, "alpaga-media") : null;
    },
    // Même protocole : l’identifiant de l’événement commence par « $ », ce
    // qu’un nom de serveur ne fait jamais.
    mediaSrc: (eventId, full) =>
      eventId.startsWith("$") ? convertFileSrc(eventId, "alpaga-media") + (full ? "?full" : "") : null,
    previewSrc: (eventId, index) =>
      eventId.startsWith("$") ? `${convertFileSrc(eventId, "alpaga-media")}?apercu=${index}` : null,
    mediaScan: (eventId) => invoke<MediaVerdict>("media_scan", { eventId }),
    mediaAccept: (eventId) => invoke<MediaVerdict>("media_accept", { eventId }),
    mediaImage: (eventId) => invoke<ArrayBuffer>("media_image", { eventId }),
    mediaPlay: (eventId) => invoke<ArrayBuffer>("media_play", { eventId }),
    mediaSave: (eventId) => invoke<string>("media_save", { eventId }),
    mediaReveal: (eventId) => invoke<void>("media_reveal", { eventId }),
    uploadLimit: () => invoke<number>("media_upload_limit"),
    // Les octets tels quels dans le corps de la requête ; la description dans un en-tête.
    allowMicrophone: () => invoke("allow_microphone_once"),
    microphoneDone: () => invoke("microphone_done"),
    sendFile: (file, bytes) => invoke<SendOutcome>("media_send", bytes, { headers: { "alpaga-upload": asciiJson(file) } }),
    mediaExport: (eventId) => invoke<string>("media_export", { eventId }),
    mediaShare: (eventId) => invoke<void>("media_share", { eventId }),
    sessionState: () => invoke<SessionState>("session_state"),
    roomsSnapshot: () => invoke<RoomsUpdate>("rooms_snapshot"),
    login: (homeserver) => invoke("login", { homeserver }),
    otherServer: () => invoke<{ adresse: string } | null>("other_server"),
    loginPassword: (address, user, password) => invoke("login_password", { address, user, password }),
    loginBrowser: (address) => invoke("login_browser", { address }),
    cancelLogin: () => invoke("cancel_login"),
    recover: (key) => invoke("recover", { key }),
    skipRecovery: () => invoke("skip_recovery"),
    openAnyway: () => invoke("session_open_anyway"),
    verificationStart: () => invoke("verification_start"),
    verificationAccept: () => invoke("verification_accept"),
    verificationConfirm: () => invoke("verification_confirm"),
    verificationMismatch: () => invoke("verification_mismatch"),
    verificationCancel: () => invoke("verification_cancel"),
    logout: () => invoke("logout"),
    quit: () => invoke("quit"),
    timelineOpen: (roomId, threadRoot) => invoke("timeline_open", { roomId, threadRoot }),
    timelineClose: (roomId, threadRoot) => invoke("timeline_close", { roomId, threadRoot }),
    timelinePaginate: (roomId, threadRoot) => invoke<boolean>("timeline_paginate", { roomId, threadRoot }),
    timelineFocus: (roomId, eventId) => invoke("timeline_focus", { roomId, eventId }),
    eventAt: (roomId, ts) => invoke<string>("event_at", { roomId, ts }),
    threadOf: (roomId, eventId) => invoke<string | null>("thread_of", { roomId, eventId }),
    timelinePaginateForward: (roomId) => invoke<boolean>("timeline_paginate_forward", { roomId }),
    sendEmote: (roomId, threadRoot, body, mentions) => invoke("send_emote", { roomId, threadRoot, body, mentions }),
    sendMessage: (roomId, threadRoot, body, mentions, linkPreviews, replyTo) =>
      invoke("send_message", {
        roomId,
        threadRoot,
        body,
        mentions: mentions ?? null,
        linkPreviews: linkPreviews ?? null,
        replyTo: replyTo ?? null,
      }),
    linkPreview: (url) => invoke<PagePreview | null>("link_preview", { url }),
    toggleReaction: (roomId, threadRoot, eventId, key) =>
      invoke("toggle_reaction", { roomId, threadRoot, eventId, key }),
    editMessage: (roomId, threadRoot, eventId, body, mentions) =>
      invoke("message_edit", { roomId, threadRoot, eventId, body, mentions: mentions ?? null }),
    redactMessage: (roomId, threadRoot, eventId) => invoke("message_redact", { roomId, threadRoot, eventId }),
    resendMessage: (roomId, threadRoot, id) => invoke("message_resend", { roomId, threadRoot, id }),
    discardMessage: (roomId, threadRoot, id) => invoke("message_discard", { roomId, threadRoot, id }),
    reportMessage: (roomId, eventId, reason) => invoke("report_message", { roomId, eventId, reason }),
    messageVersions: (roomId, eventId) => invoke("message_versions", { roomId, eventId }),
    linkedMessage: (roomId, eventId) => invoke("linked_message", { roomId, eventId }),
    forwardMessage: (roomId, threadRoot, eventId, toRoomId) =>
      invoke("forward_message", { roomId, threadRoot, eventId, toRoomId }),
    pollVote: (roomId, threadRoot, pollId, answers) => invoke("poll_vote", { roomId, threadRoot, pollId, answers }),
    pollCreate: (roomId, poll) => invoke("poll_create", { roomId, ...poll }),
    pollEnd: (roomId, threadRoot, pollId) => invoke("poll_end", { roomId, threadRoot, pollId }),
    roomRights: (roomId) => invoke<RoomRights>("room_rights", { roomId }),
    roomFiles: (roomId, more) => invoke<RoomFiles>("room_files", { roomId, more }),
    savedList: () => invoke<SavedMessage[]>("saved_list"),
    mentionsList: () => invoke<SavedMessage[]>("mentions_list"),
    searchMessages: (text, roomId, files) => invoke<FoundMessages>("search_messages", { text, roomId, files }),
    searchIndexState: () => invoke<SearchIndex>("search_index_state"),
    remindersList: () => invoke<Reminder[]>("reminders_list"),
    reminderAdd: (reminder) => invoke<Reminder[]>("reminder_add", { reminder }),
    reminderRemove: (key) => invoke<Reminder[]>("reminder_remove", { key }),
    scheduledList: () => invoke<Scheduled[]>("scheduled_list"),
    scheduledAdd: (message) => invoke<Scheduled[]>("scheduled_add", { message }),
    scheduledRemove: (key) => invoke<Scheduled[]>("scheduled_remove", { key }),
    scheduledSendNow: (key, resend, notifyRoom) => invoke<Scheduled[]>("scheduled_send_now", { key, resend, notifyRoom }),
    digestState: () => invoke<DigestState>("digest_state"),
    digestSeen: (ts) => invoke<DigestState>("digest_seen", { ts }),
    digestRunNow: () => invoke<DigestState>("digest_run_now"),
    // Aucune commande de la Synthèse ne reçoit la clé : elle se saisit dans la fenêtre de confirmation.
    digestConfigure: (config) => invoke<DigestState>("digest_configure", { config }),
    digestRequestKey: () => invoke<DigestState>("digest_request_key"),
    digestDisable: () => invoke<DigestState>("digest_disable"),
    digestRoomInclude: (roomId) => invoke<DigestState>("digest_room_include", { roomId }),
    digestRoomDismiss: (roomId) => invoke<DigestState>("digest_room_dismiss", { roomId }),
    digestModels: (baseUrl, model) => invoke<DigestModels>("digest_models", { baseUrl, model }),
    digestPreview: (config) => invoke<DigestEntry | null>("digest_preview", { config }),
    iterionState: () => invoke<Engine>("iterion_state"),
    iterionInstall: () => invoke<Engine>("iterion_install"),
    savedAdd: (message) => invoke<SavedMessage[]>("saved_add", { message }),
    savedRemove: (key) => invoke<SavedMessage[]>("saved_remove", { key }),
    savedImport: (legacy) => invoke<SavedMessage[]>("saved_import", { legacy }),
    pinLink: (roomId, url, title, replace) => invoke<string>("pin_link", { roomId, url, title, replace }),
    setPinned: (roomId, eventId, pinned) => invoke("set_pinned", { roomId, eventId, pinned }),
    markRead: (roomId, threadRoot) => invoke("mark_read", { roomId, threadRoot: threadRoot ?? null }),
    browse: (spaceId) => invoke<BrowseItem[]>("browse", { spaceId }),
    join: (roomId, via) => invoke("join", { roomId, via }),
    setMarkedUnread: (roomId, unread) => invoke("set_marked_unread", { roomId, unread }),
    leave: (roomId) => invoke("leave", { roomId }),
    ignoredUsers: () => invoke<string[]>("ignored_users"),
    setUserIgnored: (userId, ignored) => invoke<string[]>("set_user_ignored", { userId, ignored }),
    typing: (roomId, typing) => invoke("typing", { roomId, typing }),
    createChannel: (input) => invoke<CreatedChannel>("create_channel", { input }),
    directRoom: (userId) => invoke<string | null>("direct_room", { userId }),
    groupRoom: (userIds) => invoke<string | null>("group_room", { userIds }),
    markGroup: (roomId, userIds) => invoke("mark_group", { roomId, userIds }),
    startDirect: (userId, body) => invoke<string>("start_direct", { userId, body }),
    createSection: (name, teamId, roomIds) => invoke<string>("create_section", { name, teamId, roomIds }),
    renameSection: (id, name) => invoke("rename_section", { id, name }),
    deleteSection: (id) => invoke("delete_section", { id }),
    setSectionOrder: (order) => invoke("set_section_order", { order }),
    setTeamOrder: (teamIds) => invoke("set_team_order", { teamIds }),
    setChannelSection: (roomId, target) => invoke("set_channel_section", { roomId, target }),
    setConversationHidden: (roomId, hidden) => invoke("set_conversation_hidden", { roomId, hidden }),
    setNotifyMode: (roomId, mode) => invoke("set_notify_mode", { roomId, mode }),
    setRoomMentionIgnored: (roomId, ignored) => invoke("set_room_mention_ignored", { roomId, ignored }),
    members: (roomId) => invoke<Members>("members", { roomId }),
    searchPeople: (term) => invoke<Person[]>("search_people", { term }),
    knownPeople: (roomIds) => invoke<Person[]>("known_people", { roomIds }),
    sharedRooms: (userId, roomIds, ask) => invoke<SharedRooms>("shared_rooms", { userId, roomIds, ask }),
    knownIgnored: () => invoke<string[]>("known_ignored"),
    personEmail: (userId) => invoke<string | null>("person_email", { userId }),
    invite: (roomId, person) =>
      invoke("invite", { roomId, userId: person.userId, email: person.userId ? null : person.email }),
    openToExternals: (roomId) => invoke("open_to_externals", { roomId }),
    setRole: (roomId, userId, role) => invoke("set_role", { roomId, userId, role }),
    removeMember: (roomId, userId) => invoke("remove_member", { roomId, userId }),
    roomSettings: (roomId) => invoke<RoomSettings>("room_settings", { roomId }),
    updateRoomSettings: (roomId, name, topic) => invoke("update_room_settings", { roomId, name, topic }),
    notificationPrefs: () => invoke<NotificationPrefs>("notification_prefs"),
    pushers: () => invoke<PusherInfo[]>("pushers_list"),
    errorReports,
    setErrorReports,
    setNotificationPrefs: (prefs) => invoke("set_notification_prefs", { prefs }),
    notificationSound: () => invoke<ArrayBuffer>("notification_sound"),
    notificationSoundFailed: (reason) => invoke("notification_sound_failed", { reason }),
    // Les octets tels quels dans le corps de la requête ; le nom et le type dans un en-tête.
    setNotificationSound: (bytes, sound) =>
      invoke<NotificationPrefs>("set_notification_sound", bytes, { headers: { "alpaga-sound": asciiJson(sound) } }),
    resetNotificationSound: () => invoke<NotificationPrefs>("reset_notification_sound"),
    autostartEnabled,
    setAutostart,
    updateCheck,
    updateInstall,
    onUpdateProgress,
    updateMode,
    notifyKeywords: () => invoke<string[]>("notify_keywords"),
    addNotifyKeyword: (keyword) => invoke<string[]>("add_notify_keyword", { keyword }),
    removeNotifyKeyword: (keyword) => invoke<string[]>("remove_notify_keyword", { keyword }),
    doNotDisturb: () => invoke<DoNotDisturb | null>("do_not_disturb"),
    setDoNotDisturb: (quiet) => invoke<DoNotDisturb | null>("set_do_not_disturb", { quiet }),
    testNotification: () => invoke("test_notification"),
    account: () => invoke<Account>("account"),
    // Tableau d’octets : le moteur le reçoit en `Vec<u8>`.
    setAvatar: (data, mime) => invoke<string>("set_avatar", { data: Array.from(data), mime }),
    removeAvatar: () => invoke("remove_avatar"),
    setRedList: (hidden) => invoke("set_red_list", { hidden }),
    setActiveRoom: (roomId, thread) => invoke("set_active_room", { roomId, thread }),
    threadsParticipated: () => invoke<ParticipatedUpdate>("threads_participated"),
    threadsAll: (roomIds) => invoke<ParticipatedUpdate>("threads_all", { roomIds }),
    threadFollows: () => invoke<ThreadFollow[]>("thread_follows"),
    threadFollow: (roomId, rootId, followed) => invoke<ThreadFollow[]>("thread_follow", { roomId, rootId, followed }),
    threadsRefresh: (roomId) => invoke("threads_refresh", { roomId }),
    draftLoad: (roomId, threadRoot) => invoke<Draft | null>("draft_load", { roomId, threadRoot }),
    draftSave: (roomId, threadRoot, draft) => invoke("draft_save", { roomId, threadRoot, draft }),
    directDrafts: () => invoke<DirectDraft[]>("direct_drafts"),
    directDraftSave: (person, text) => invoke("direct_draft_save", { person, text }),
    async on(handlers) {
      const unlisten = await Promise.all([
        listen<SessionState>("session", (e) => handlers.session(e.payload)),
        listen<RoomsUpdate>("rooms", (e) => handlers.rooms(e.payload)),
        listen<TimelineUpdate>("timeline", (e) => handlers.timeline(e.payload)),
        listen<PinsUpdate>("pins", (e) => handlers.pins(e.payload)),
        listen<string>("room-rights", (e) => handlers.rightsChanged(e.payload)),
        listen<RoomMeta>("room-meta", (e) => handlers.roomMeta(e.payload)),
        listen<VerificationUpdate>("verification", (e) => handlers.verification(e.payload)),
        listen<{ roomId: string; threadRoot: string | null }>("open-room", (e) =>
          handlers.openRoom(e.payload.roomId, e.payload.threadRoot),
        ),
        listen<ParticipatedUpdate>("participated-threads", (e) => handlers.participatedThreads(e.payload)),
        listen<ThreadFollow[]>("thread-follows", (e) => handlers.threadFollows(e.payload)),
        listen<ParticipatedUpdate>("all-threads", (e) => handlers.allThreads(e.payload)),
        listen<SavedMessage[]>("saved-messages", (e) => handlers.savedMessages(e.payload)),
        listen<SavedMessage[]>("recent-mentions", (e) => handlers.recentMentions(e.payload)),
        listen<SearchIndex>("search-index", (e) => handlers.searchIndex(e.payload)),
        listen<Reminder[]>("reminders", (e) => handlers.reminders(e.payload)),
        listen<Scheduled[]>("scheduled-messages", (e) => handlers.scheduledMessages(e.payload)),
        listen<Reminder>("reminder-due", (e) => handlers.reminderDue(e.payload)),
        listen<SoundCue>("notification-sound", (e) => handlers.notificationSound(e.payload)),
        listen<DigestState>("digest", (e) => handlers.digest(e.payload)),
        listen<EngineProgress>("iterion-progress", (e) => handlers.iterionProgress(e.payload)),
        listen<string>("notice", (e) => handlers.notice(e.payload)),
        listen<UploadProgress>("upload-progress", (e) => handlers.uploadProgress(e.payload)),
        listen<boolean>("sync-status", (e) => handlers.syncStatus(e.payload)),
        listen<SyncResuming | null>("sync-resuming", (e) => handlers.syncResuming(e.payload)),
        listen<string>("menu", (e) => handlers.menu(e.payload)),
        listen<TypingUpdate>("typing", (e) => handlers.typing(e.payload)),
      ]);
      return () => unlisten.forEach((stop) => stop());
    },
  };
}
