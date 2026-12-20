import type { Translation } from "./api";

export type Status =
  | { phase: "empty" | "composing" | "waiting" | "paused" | "running" }
  | { phase: "error"; message: string; retryable: boolean }
  | { phase: "done"; result: Translation; rev: number };

export function keyAction(
  e: KeyboardEvent,
  composing: boolean,
  inEditor: boolean,
) {
  if (composing || e.isComposing || e.keyCode === 229 || e.defaultPrevented)
    return;
  if (e.key === "Escape") return "close";
  if (e.key !== "Enter" || e.altKey || e.shiftKey || e.metaKey) return;
  if (e.ctrlKey) return "copy";
  if (inEditor) return "translate";
}

export function draftQueue(
  delay: number,
  request: (
    rev: number,
    source: string,
    target: string,
  ) => Promise<Translation>,
  cancel: (rev: number) => void,
  update: (s: Status) => void,
) {
  let revision = 0;
  let pending = false;
  let focused = true;
  let waiting: (() => Promise<void>) | undefined;
  let timer: ReturnType<typeof setTimeout> | undefined;
  let active: { source: string; target: string; settled?: Status } | undefined;
  function interrupt() {
    clearTimeout(timer);
    waiting = undefined;
    if (pending) cancel(revision);
    pending = false;
    revision++;
  }
  function focus(value: boolean) {
    if (focused === value) return;
    focused = value;
    if (!waiting) return;
    clearTimeout(timer);
    update({ phase: focused ? "waiting" : "paused" });
    if (focused) timer = setTimeout(waiting, delay);
  }
  function stop() {
    interrupt();
    active = undefined;
  }
  function edit(
    source: string,
    target: string,
    composing: boolean,
    immediate = false,
  ) {
    if (composing) {
      interrupt();
      // Escape can end composition with the previous, unchanged draft.
      if (!active?.settled) active = undefined;
      return update({ phase: "composing" });
    }
    if (
      active?.source === source &&
      active.target === target &&
      (!immediate || pending || active.settled?.phase === "done")
    ) {
      if (active.settled) update(active.settled);
      return;
    }
    stop();
    if (!source.trim()) return update({ phase: "empty" });
    if (
      Array.from(source).length > 500 ||
      /[\x00-\x1f\x7f-\x9f\u2028\u2029]/.test(source)
    )
      return update({
        phase: "error",
        retryable: false,
        message: "请移除换行或控制字符，并保留最多 500 个字符。",
      });
    const draft: NonNullable<typeof active> = { source, target };
    active = draft;
    const rev = revision;
    async function run() {
      if (rev !== revision || !focused) return;
      waiting = undefined;
      pending = true;
      update({ phase: "running" });
      try {
        const result = await request(rev, source, target);
        if (rev === revision) {
          draft.settled = { phase: "done", result, rev };
          update(draft.settled);
        }
      } catch (e) {
        if (rev !== revision) return;
        const message =
          typeof e === "object" && e !== null && "message" in e
            ? String(e.message)
            : "翻译失败，请重试";
        draft.settled = { phase: "error", message, retryable: true };
        update(draft.settled);
      } finally {
        if (rev === revision) pending = false;
      }
    }
    if (immediate && focused) void run();
    else {
      waiting = run;
      update({ phase: focused ? "waiting" : "paused" });
      if (focused) timer = setTimeout(run, delay);
    }
  }
  return { stop, edit, focus };
}
