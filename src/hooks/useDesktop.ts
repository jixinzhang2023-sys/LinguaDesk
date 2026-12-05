import { useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import type { DesktopState } from "../types/desktop";
import { errorText } from "../stores/desktop";
export function useDesktop() {
  const [state, setState] = useState<DesktopState>();
  const [error, setError] = useState("");
  useEffect(() => {
    let active = true;
    let eventReceived = false;
    let unlisten: (() => void) | undefined;
    void (async () => {
      unlisten = await listen<DesktopState>("desktop-state", (e) => {
        eventReceived = true;
        if (active) setState(e.payload);
      });
      if (!active) {
        unlisten();
        return;
      }
      const initial = await invoke<DesktopState>("get_state");
      if (active && !eventReceived) setState(initial);
    })().catch((e) => {
      if (active) setError(errorText(e));
    });
    return () => {
      active = false;
      unlisten?.();
    };
  }, []);
  async function run(action: () => Promise<void>) {
    setError("");
    try {
      await action();
    } catch (e) {
      setError(errorText(e));
    }
  }
  return { state, error, run };
}
