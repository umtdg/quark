import { invoke } from "@tauri-apps/api/core";
import * as log from "@tauri-apps/plugin-log";
import { useState } from "react";

import useWindowFocus from "../hooks/useWindowFocus";

const linkClassName = "text-xs text-text/60 hover:text-text cursor-pointer";

/** Signs out after confirming, which also removes the PIN */
export default function SignOutLink({ label }: { label: string }) {
  const [confirming, setConfirming] = useState(false);

  useWindowFocus(() => setConfirming(false));

  function signOut() {
    invoke("logout").catch((reason) => {
      log.error(`Error when signing out: ${reason}`);
    });
  }

  if (!confirming) {
    return (
      <button type="button" onClick={() => setConfirming(true)} className={linkClassName}>
        {label}
      </button>
    );
  }

  return (
    <div className="flex flex-col items-center gap-2 text-xs text-center">
      <span>Sign out of Quark? You&apos;ll sign in again and create a new PIN.</span>

      <div className="flex gap-4">
        <button
          type="button"
          onClick={signOut}
          className="text-alert hover:underline cursor-pointer"
        >
          Sign out
        </button>

        <button
          type="button"
          autoFocus
          onClick={() => setConfirming(false)}
          className={linkClassName}
        >
          Cancel
        </button>
      </div>
    </div>
  );
}
