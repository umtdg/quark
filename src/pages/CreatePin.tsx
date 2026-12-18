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
import useWindowFocus from "../hooks/useWindowFocus";

type Step = "create" | "confirm";

export default function CreatePin() {
  const [step, setStep] = useState<Step>("create");
  const [creating, setCreating] = useState(false);
  const [message, setMessage] = useState<{ kind: AlertKind; text: string } | undefined>(undefined);

  const firstPin = useRef("");
  const pinRef = useRef<PinInputHandle>(null);

  function startOver() {
    firstPin.current = "";
    setStep("create");
  }

  useWindowFocus(startOver);

  function fail(text: string) {
    setMessage({ kind: "error", text });
    startOver();
    pinRef.current?.reset({ shake: true });
  }

  async function handleComplete(pin: string) {
    setMessage(undefined);

    if (step === "create") {
      firstPin.current = pin;
      setStep("confirm");
      pinRef.current?.reset();
      return;
    }

    if (pin !== firstPin.current) {
      fail("The PINs don't match, try again");
      return;
    }

    setCreating(true);

    try {
      await invoke("create_pin", { pin });
      log.info("Created the PIN");
    } catch (reason) {
      log.error(`Error when creating the PIN: ${reason}`);
      fail(typeof reason === "string" ? reason : "Failed to create the PIN");
    } finally {
      setCreating(false);
    }
  }

  return (
    <div className="w-80 flex flex-col items-center justify-center gap-4">
      <Icon className="w-24 h-24" />

      <div className="flex flex-col items-center gap-1">
        <h1 className="font-bold">{step === "create" ? "Create a PIN" : "Confirm your PIN"}</h1>
        <p className="text-xs text-text/60">
          {step === "create" ? "You'll use it to unlock Quark" : "Enter the same PIN again"}
        </p>
      </div>

      <PinInput
        ref={pinRef}
        disabled={creating}
        onComplete={handleComplete}
        onInvalidPaste={() => setMessage({ kind: "info", text: "Paste a 6-digit PIN" })}
      />

      <Refresh className={`w-5 h-5 fill-primary animate-spin ${creating ? "" : "invisible"}`} />

      <SignOutLink label="Sign out" />

      {message && (
        <Alert kind={message.kind} text={message.text} onExpire={() => setMessage(undefined)} />
      )}
    </div>
  );
}
