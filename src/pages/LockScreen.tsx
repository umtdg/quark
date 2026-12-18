import { invoke } from "@tauri-apps/api/core";
import * as log from "@tauri-apps/plugin-log";
import { useRef, useState } from "react";

import {
  Alert,
  AlertKind,
  Icon,
  PinInput,
  PinInputHandle,
  Refresh,
  SignOutLink,
} from "../components";

export default function LockScreen() {
  const [unlocking, setUnlocking] = useState(false);
  const [message, setMessage] = useState<{ kind: AlertKind; text: string } | undefined>(undefined);

  const pinRef = useRef<PinInputHandle>(null);

  async function unlock(pin: string) {
    setMessage(undefined);
    setUnlocking(true);

    try {
      await invoke("unlock", { pin });
      log.debug("Unlocked successfully");
    } catch (reason) {
      log.error(`Error when unlocking: ${reason}`);
      setMessage({ kind: "error", text: typeof reason === "string" ? reason : "Failed to unlock" });
      pinRef.current?.reset({ shake: true });
    } finally {
      setUnlocking(false);
    }
  }

  return (
    <div className="w-80 flex flex-col items-center justify-center gap-4">
      <Icon className="w-24 h-24" />

      <h1 className="font-bold">Enter your PIN</h1>

      <PinInput
        ref={pinRef}
        disabled={unlocking}
        onComplete={unlock}
        onInvalidPaste={() => setMessage({ kind: "info", text: "Paste a 6-digit PIN" })}
      />

      <Refresh className={`w-5 h-5 fill-primary animate-spin ${unlocking ? "" : "invisible"}`} />

      <SignOutLink label="Forgot your PIN? Sign out" />

      {message && (
        <Alert kind={message.kind} text={message.text} onExpire={() => setMessage(undefined)} />
      )}
    </div>
  );
}
