import { getCurrentWindow } from "@tauri-apps/api/window";
import { useEffect, useEffectEvent, useRef } from "react";

export default function useWindowFocus<T extends HTMLElement>(
  onHide?: () => void,
  onShow?: () => void,
) {
  const ref = useRef<T>(null);

  const onFocusChanged = useEffectEvent((focused: boolean) => {
    if (focused) {
      ref.current?.focus();
      onShow?.();
    } else {
      onHide?.();
    }
  });

  useEffect(() => {
    const unlisten = getCurrentWindow().onFocusChanged(({ payload }) => onFocusChanged(payload));

    return () => {
      unlisten.then((fn) => fn());
    };
  }, []);

  return ref;
}
