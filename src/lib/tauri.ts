// Moteur réel : appels au code Rust (matrix-rust-sdk) via Tauri.

import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { getCurrentWindow } from "@tauri-apps/api/window";
import type {
  Backend,
  BrowseItem,
  RoomMeta,
  RoomsUpdate,
  SessionState,
  TimelineUpdate,
  VerificationUpdate,
} from "./types";

export function createTauriBackend(): Backend {
  return {
    mode: "tauri",
    sessionState: () => invoke<SessionState>("session_state"),
    roomsSnapshot: () => invoke<RoomsUpdate>("rooms_snapshot"),
    login: (homeserver) => invoke("login", { homeserver }),
    cancelLogin: () => invoke("cancel_login"),
    recover: (key) => invoke("recover", { key }),
    skipRecovery: () => invoke("skip_recovery"),
    verificationStart: () => invoke("verification_start"),
    verificationConfirm: () => invoke("verification_confirm"),
    verificationMismatch: () => invoke("verification_mismatch"),
    verificationCancel: () => invoke("verification_cancel"),
    logout: () => invoke("logout"),
    timelineOpen: (roomId, threadRoot) => invoke("timeline_open", { roomId, threadRoot }),
    timelineClose: (roomId, threadRoot) => invoke("timeline_close", { roomId, threadRoot }),
    timelinePaginate: (roomId, threadRoot) => invoke<boolean>("timeline_paginate", { roomId, threadRoot }),
    sendMessage: (roomId, threadRoot, body) => invoke("send_message", { roomId, threadRoot, body }),
    toggleReaction: (roomId, threadRoot, eventId, key) =>
      invoke("toggle_reaction", { roomId, threadRoot, eventId, key }),
    markRead: (roomId) => invoke("mark_read", { roomId }),
    browse: (spaceId) => invoke<BrowseItem[]>("browse", { spaceId }),
    join: (roomId, via) => invoke("join", { roomId, via }),
    leave: (roomId) => invoke("leave", { roomId }),
    createChannel: (input) => invoke<string>("create_channel", { input }),
    setBadge: (count) => getCurrentWindow().setBadgeCount(count > 0 ? count : undefined),
    async on(handlers) {
      const unlisten = await Promise.all([
        listen<SessionState>("session", (e) => handlers.session(e.payload)),
        listen<RoomsUpdate>("rooms", (e) => handlers.rooms(e.payload)),
        listen<TimelineUpdate>("timeline", (e) => handlers.timeline(e.payload)),
        listen<RoomMeta>("room-meta", (e) => handlers.roomMeta(e.payload)),
        listen<VerificationUpdate>("verification", (e) => handlers.verification(e.payload)),
      ]);
      return () => unlisten.forEach((stop) => stop());
    },
  };
}
