import { invoke } from "@tauri-apps/api/core";
export const languages = {
  en: "英语",
  zh: "简体中文",
  ja: "日语",
  ko: "韩语",
  fr: "法语",
  de: "德语",
  es: "西班牙语",
};
export interface Preferences {
  keepDraft: boolean;
  autoPaste: boolean;
  pasteReady: boolean;
  target: string;
  delayMs: number;
  allowed: boolean;
  host: string;
  hasKey: boolean;
  theme: string;
}
export interface Translation {
  text: string;
  totalTokens: number | null;
}
export const typing = {
  settings: () => invoke<Preferences>("typing_settings"),
  save: ({
    target,
    delayMs,
    host,
    allowed,
    keepDraft,
    autoPaste,
  }: Preferences) =>
    invoke<void>("save_typing", {
      options: { target, delayMs, host, allowed, keepDraft, autoPaste },
    }),
  finish: (id: number, rev: number | null, paste = false) =>
    invoke<void>("finish_composer", { id, rev, paste }),
  test: (host: string) => invoke<Translation>("test_typing", { host }),
  open: () => invoke<void>("open_composer"),
  translate: (
    id: number,
    rev: number,
    host: string,
    source: string,
    target: string,
  ) =>
    invoke<Translation>("translate_draft", {
      draft: { id, rev, host, source, target },
    }),
  cancel: (id: number, rev: number) =>
    invoke<void>("cancel_typing", { id, rev }),
};
