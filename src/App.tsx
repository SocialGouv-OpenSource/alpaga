import { useEffect } from "react";
import { Announcer } from "./components/Announcer";
import { Modals } from "./components/Dialogs";
import { Main } from "./components/Main";
import { Sidebar, TeamRail } from "./components/Navigation";
import { RightPanel } from "./components/RightPanel";
import { LoadingScreen, LoginScreen, RecoveryDialog, RecoveryScreen, WaitingBrowser } from "./components/Welcome";
import { boot, closeModal, closeRhs, getState, markCurrentRead, openModal, useStore } from "./lib/store";

function useShortcuts() {
  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      const s = getState();
      if (s.session.kind !== "ready") return;
      if ((e.metaKey || e.ctrlKey) && !e.altKey && e.key.toLowerCase() === "k") {
        e.preventDefault();
        if (s.modal === "switcher") closeModal();
        else openModal("switcher");
      } else if (e.key === "Escape" && !e.defaultPrevented) {
        if (s.modal) closeModal();
        else if (s.rhs) closeRhs();
      }
    };
    window.addEventListener("keydown", onKey);
    window.addEventListener("focus", markCurrentRead);
    return () => {
      window.removeEventListener("keydown", onKey);
      window.removeEventListener("focus", markCurrentRead);
    };
  }, []);
}

function Toast() {
  const toast = useStore((s) => s.toast);
  // La région reste en place : un lecteur d’écran ne lit que ce qui s’y ajoute.
  return (
    <div className="live-region" role="status">
      {toast && <div className="toast">{toast}</div>}
    </div>
  );
}

export default function App() {
  const session = useStore((s) => s.session);
  useShortcuts();
  useEffect(() => {
    void boot();
  }, []);

  switch (session.kind) {
    case "loading":
      return <LoadingScreen />;
    case "loggedOut":
      return <LoginScreen error={session.error} />;
    case "loggingIn":
      return <WaitingBrowser homeserver={session.homeserver} />;
    case "syncing":
      return <LoadingScreen text="Synchronisation de vos salons…" />;
    case "needsRecovery":
      return <RecoveryScreen error={session.error} />;
    case "ready":
      return (
        <div className="app">
          <TeamRail />
          <Sidebar />
          <Main />
          <RightPanel />
          <Modals />
          <RecoveryDialog />
          <Toast />
          <Announcer />
        </div>
      );
  }
}
