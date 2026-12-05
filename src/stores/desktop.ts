import { invoke } from "@tauri-apps/api/core";
import type { OverlaySettings, Shortcuts } from "../types/desktop";
export const desktop = {
  overlay: (overlay: OverlaySettings) =>
    invoke<void>("update_overlay", { overlay }),
  shortcuts: (shortcuts: Shortcuts) =>
    invoke<void>("save_shortcuts", { shortcuts }),
  theme: (theme: string) => invoke<void>("save_theme", { theme }),
};
export function errorText(error: unknown): string {
  if (typeof error === "object" && error !== null && "message" in error)
    return String(error.message);
  return String(error);
}
