import { getName, getVersion } from "@tauri-apps/api/app";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import * as log from "@tauri-apps/plugin-log";
import React, { useEffect, useState } from "react";

import { CreatePin, LockScreen, Login, QuickAccess } from "./pages";

type AccessState = "logged_out" | "pin_required" | "locked" | "unlocked";

export default function App() {
  const [accessState, setAccessState] = useState<AccessState | undefined>(undefined);
  const [signOutNotice, setSignOutNotice] = useState<string | undefined>(undefined);
  const [version, setVersion] = useState<string | null>(null);
  const [name, setName] = useState<string | null>(null);

  function handleKeyDown<T>(e: React.KeyboardEvent<T>) {
    if (e.key === "Escape") {
      invoke("hide_window").catch((reason) => log.error(`Error when hiding the window: ${reason}`));
    }
  }

  function checkState() {
    invoke<AccessState>("get_access_state")
      .then(setAccessState)
      .catch((reason) => log.error(`Error when getting the access state: ${reason}`));
  }

  useEffect(checkState, []);

  useEffect(() => {
    const unlisten = listen("state-changed", checkState);

    return () => {
      unlisten.then((fn) => fn());
    };
  });

  useEffect(() => {
    const unlisten = listen<string>("signed-out", (event) => setSignOutNotice(event.payload));

    return () => {
      unlisten.then((fn) => fn());
    };
  }, []);

  useEffect(() => {
    getVersion().then(setVersion);
    getName().then(setName);
  }, []);

  function renderPage() {
    switch (accessState) {
      case undefined:
        return null;
      case "logged_out":
        return <Login notice={signOutNotice} onDismissNotice={() => setSignOutNotice(undefined)} />;
      case "pin_required":
        return <CreatePin />;
      case "locked":
        return <LockScreen />;
      case "unlocked":
        return <QuickAccess />;
    }
  }

  return (
    <div
      tabIndex={-1}
      onKeyDown={handleKeyDown}
      className="h-screen w-full flex flex-col items-center justify-center bg-bg text-text"
    >
      {renderPage()}

      <span className="fixed bottom-1 right-1 text-xs text-text/60">
        {name ?? "Unknown"} v{version ?? "0.0.0"}
      </span>
    </div>
  );
}
