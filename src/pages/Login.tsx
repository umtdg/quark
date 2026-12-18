import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import * as log from "@tauri-apps/plugin-log";
import { openUrl } from "@tauri-apps/plugin-opener";
import React, { useEffect, useRef, useState } from "react";

import { Alert, Icon, Refresh } from "../components";
import useWindowFocus from "../hooks/useWindowFocus";

type Step = "start" | "browser" | "extra-password";

interface ExtraPasswordRequest {
  incorrect: boolean;
}

interface LoginProps {
  /** Why the user was signed out, shown until they sign in again */
  notice?: string;
  onDismissNotice?: () => void;
}

export default function Login({ notice, onDismissNotice }: LoginProps) {
  const [step, setStep] = useState<Step>("start");
  const [loginUrl, setLoginUrl] = useState<string | undefined>(undefined);
  const [extraPassword, setExtraPassword] = useState("");
  const [submitting, setSubmitting] = useState(false);
  const [error, setError] = useState<string | undefined>(undefined);

  const cancelled = useRef(false);

  function onHide() {
    setExtraPassword("");
  }

  const passwordRef = useWindowFocus<HTMLInputElement>(onHide);

  useEffect(() => {
    const unlistenUrl = listen<string>("login-url", (event) => setLoginUrl(event.payload));

    const unlistenExtraPassword = listen<ExtraPasswordRequest>("login-extra-password", (event) => {
      setStep("extra-password");
      setSubmitting(false);
      setExtraPassword("");

      if (event.payload.incorrect) {
        setError("Incorrect extra password");
      }
    });

    return () => {
      unlistenUrl.then((fn) => fn());
      unlistenExtraPassword.then((fn) => fn());
    };
  }, []);

  async function login() {
    onDismissNotice?.();
    setError(undefined);
    setLoginUrl(undefined);
    setStep("browser");
    cancelled.current = false;

    log.info("Logging in");

    try {
      await invoke("login");
      log.info("Logged in");
    } catch (reason) {
      if (!cancelled.current) {
        log.error(`Error when logging in: ${reason}`);
        setError(typeof reason === "string" ? reason : "Failed to log in");
      }
    }

    setStep("start");
    setSubmitting(false);
    setExtraPassword("");
  }

  function cancel() {
    cancelled.current = true;

    invoke("cancel_login").catch((reason) => {
      log.error(`Error when cancelling the login: ${reason}`);
    });
  }

  function openLoginUrl(url: string) {
    openUrl(url).catch((reason) => {
      log.error(`Error when opening the sign-in page: ${reason}`);
      setError("Failed to open the sign-in page");
    });
  }

  async function submitExtraPassword(e: React.SubmitEvent<HTMLFormElement>) {
    e.preventDefault();
    setError(undefined);

    if (extraPassword.length === 0) {
      setError("Extra password cannot be empty");
      return;
    }

    try {
      setSubmitting(true);
      await invoke("submit_extra_password", { password: extraPassword });
    } catch (reason) {
      log.error(`Error when submitting the extra password: ${reason}`);
      setError(typeof reason === "string" ? reason : "Failed to submit the extra password");
      setSubmitting(false);
    }

    setExtraPassword("");
  }

  const buttonClassName =
    "w-40 p-2 bg-button text-primary inline-flex items-center justify-center active:border-primary active:ring-primary rounded-lg cursor-pointer hover:bg-button-hover";

  const linkClassName = "text-xs text-text/60 hover:text-text cursor-pointer";

  return (
    <div className="w-80 flex flex-col items-center justify-center gap-4">
      <Icon className="w-24 h-24" />

      {step === "start" && (
        <>
          <h1 className="font-bold">Sign in with your Proton account</h1>

          {notice && <p className="text-xs text-alert text-center">{notice}</p>}

          <button autoFocus onClick={login} className={buttonClassName}>
            Sign in
          </button>
        </>
      )}

      {step === "browser" && (
        <>
          <h1 className="font-bold">Continue in your browser</h1>

          <Refresh className="w-5 h-5 fill-primary animate-spin" />

          {loginUrl && (
            <button onClick={() => openLoginUrl(loginUrl)} className={linkClassName}>
              Open the sign-in page again
            </button>
          )}

          <button onClick={cancel} className={buttonClassName}>
            Cancel
          </button>
        </>
      )}

      {step === "extra-password" && (
        <form onSubmit={submitExtraPassword} className="flex flex-col items-center gap-4">
          <h1 className="font-bold">Enter your Proton Pass extra password</h1>

          <input
            autoFocus
            ref={passwordRef}
            type="password"
            placeholder="Extra password"
            value={extraPassword}
            onChange={(e) => setExtraPassword(e.target.value)}
            aria-busy={submitting}
            disabled={submitting}
            className="px-4 py-2 border border-text/20 rounded-lg focus-within:ring-2 focus-within:ring-text/30 placeholder-text/50 focus:outline-none"
          />

          <button
            type="submit"
            aria-busy={submitting}
            disabled={submitting}
            className={buttonClassName}
          >
            {submitting ? <Refresh className="w-5 h-5 fill-primary animate-spin" /> : "Continue"}
          </button>

          <button type="button" onClick={cancel} className={linkClassName}>
            Cancel
          </button>
        </form>
      )}

      {error && <Alert kind="error" text={error} onExpire={() => setError(undefined)} />}
    </div>
  );
}
