import React, { useEffect, useImperativeHandle, useRef, useState } from "react";

import useWindowFocus from "../hooks/useWindowFocus";

export interface PinInputHandle {
  /** Clears the digits and focuses the first one */
  reset: (options?: { shake?: boolean }) => void;
}

interface PinInputProps {
  ref?: React.Ref<PinInputHandle>;
  length?: number;
  disabled?: boolean;
  onComplete: (pin: string) => void;
  onInvalidPaste?: () => void;
}

/** Characters dropped from a pasted PIN, as in "123 456" or "123-456" */
const SEPARATORS = /[\s-]/g;

function emptyDigits(length: number): string[] {
  return Array<string>(length).fill("");
}

/**
 * One masked box per digit. Calls `onComplete` once every box is filled, whether by typing or
 * pasting. Clears itself when the window hides.
 */
export default function PinInput({
  ref,
  length = 6,
  disabled = false,
  onComplete,
  onInvalidPaste,
}: PinInputProps) {
  const [digits, setDigits] = useState(() => emptyDigits(length));
  const [focusRequest, setFocusRequest] = useState({ index: 0 });
  const [shaking, setShaking] = useState(false);

  const inputs = useRef<(HTMLInputElement | null)[]>([]);

  function reset({ shake = false } = {}) {
    setDigits(emptyDigits(length));
    setFocusRequest({ index: 0 });

    if (shake) setShaking(true);
  }

  useImperativeHandle(ref, () => ({ reset }));

  useWindowFocus(reset, () => {
    const firstEmpty = digits.indexOf("");
    setFocusRequest({ index: firstEmpty === -1 ? length - 1 : firstEmpty });
  });

  // focuses after rendering, as the boxes may only be enabled by then
  useEffect(() => {
    if (!disabled) inputs.current[focusRequest.index]?.focus();
  }, [focusRequest, disabled]);

  function focusAt(index: number) {
    inputs.current[Math.min(Math.max(index, 0), length - 1)]?.focus();
  }

  function update(next: string[]) {
    setDigits(next);
    if (next.every((digit) => digit !== "")) onComplete(next.join(""));
  }

  function setDigit(index: number, digit: string) {
    update(digits.map((current, i) => (i === index ? digit : current)));
  }

  function handleKeyDown(index: number, e: React.KeyboardEvent<HTMLInputElement>) {
    // leaves shortcuts such as pasting to the browser
    if (e.ctrlKey || e.metaKey || e.altKey) return;

    if (/^[0-9]$/.test(e.key)) {
      e.preventDefault();
      setDigit(index, e.key);
      focusAt(index + 1);
      return;
    }

    switch (e.key) {
      case "Backspace":
        e.preventDefault();

        if (digits[index] !== "") {
          setDigit(index, "");
        } else if (index > 0) {
          setDigit(index - 1, "");
          focusAt(index - 1);
        }
        break;

      case "Delete":
        e.preventDefault();
        setDigit(index, "");
        break;

      case "ArrowLeft":
        e.preventDefault();
        focusAt(index - 1);
        break;

      case "ArrowRight":
        e.preventDefault();
        focusAt(index + 1);
        break;

      case "Home":
        e.preventDefault();
        focusAt(0);
        break;

      case "End":
        e.preventDefault();
        focusAt(length - 1);
        break;

      default:
        // ignores any other character, keeps keys like Tab and Escape working
        if (e.key.length === 1) e.preventDefault();
    }
  }

  /** For input that doesn't come from key presses, e.g. an input method */
  function handleChange(index: number, e: React.ChangeEvent<HTMLInputElement>) {
    const digit = e.target.value.slice(-1);
    if (!/^[0-9]$/.test(digit)) return;

    setDigit(index, digit);
    focusAt(index + 1);
  }

  function handlePaste(e: React.ClipboardEvent<HTMLDivElement>) {
    e.preventDefault();
    if (disabled) return;

    const pin = e.clipboardData.getData("text").replace(SEPARATORS, "");
    if (pin.length !== length || !/^[0-9]+$/.test(pin)) {
      onInvalidPaste?.();
      return;
    }

    update(pin.split(""));
    focusAt(length - 1);
  }

  return (
    <div
      onPaste={handlePaste}
      onAnimationEnd={() => setShaking(false)}
      className={`flex gap-2 ${shaking ? "animate-shake" : ""}`}
    >
      {digits.map((digit, index) => (
        <input
          key={index}
          ref={(element) => {
            inputs.current[index] = element;
          }}
          type="password"
          inputMode="numeric"
          autoComplete="off"
          aria-label={`PIN digit ${index + 1} of ${length}`}
          value={digit}
          disabled={disabled}
          onKeyDown={(e) => handleKeyDown(index, e)}
          onChange={(e) => handleChange(index, e)}
          className="w-10 h-12 text-center text-xl bg-transparent border border-text/20 rounded-lg caret-transparent focus:outline-none focus:ring-2 focus:ring-text/30 disabled:opacity-50"
        />
      ))}
    </div>
  );
}
