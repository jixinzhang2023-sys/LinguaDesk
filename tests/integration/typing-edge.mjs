import { testWindow } from "./edge.mjs";

function harness() {
  let focused = true,
    failCopy = false;
  const requests = [],
    copies = [],
    windowActions = [],
    finished = [];
  document.hasFocus = () => focused;
  Object.defineProperty(navigator, "clipboard", {
    value: {
      writeText: async (value) => {
        if (failCopy) throw Error("no clipboard");
        copies.push(value);
      },
    },
  });
  window.__TAURI_INTERNALS__ = {
    metadata: { currentWindow: { label: "composer" } },
    invoke: async (cmd, args) => {
      if (cmd.startsWith("plugin:window|") && args.label === "composer")
        return windowActions.push(cmd.split("|")[1]);
      if (cmd === "typing_settings")
        return {
          theme: "light",
          allowed: true,
          hasKey: true,
          host: "offline",
          target: "en",
          delayMs: 1200,
          keepDraft: true,
          autoPaste: true,
          pasteReady: true,
        };
      if (cmd === "translate_draft")
        return new Promise((resolve) =>
          requests.push({ resolve, ...args.draft }),
        );
      if (cmd === "finish_composer") return finished.push(args);
      if (cmd !== "cancel_typing") throw Error(cmd);
    },
  };
  const wait = (ms = 60) => new Promise((r) => setTimeout(r, ms));
  const check = (ok, name) => {
    if (!ok) throw Error(name);
  };
  window.onload = async () => {
    try {
      await wait(150);
      const input = document.querySelector("textarea");
      check(input, "composer mount");
      const type = (value) => {
        Object.getOwnPropertyDescriptor(
          HTMLTextAreaElement.prototype,
          "value",
        ).set.call(input, value);
        input.dispatchEvent(new Event("input", { bubbles: true }));
      };
      const key = (key, ctrlKey = false) =>
        input.dispatchEvent(
          new KeyboardEvent("keydown", {
            key,
            ctrlKey,
            bubbles: true,
            cancelable: true,
          }),
        );
      const focus = (on) => {
        focused = on;
        window.dispatchEvent(new Event(on ? "focus" : "blur"));
      };
      const composer = document.querySelector(".composer");
      const bg = (el) => getComputedStyle(el).backgroundColor;
      check(
        [document.documentElement, document.body].every(
          (el) => bg(el) === "rgba(0, 0, 0, 0)",
        ),
        "transparent root",
      );
      check(
        bg(composer) === "rgba(16, 22, 33, 0.85)" &&
          getComputedStyle(composer).opacity === "1",
        "background only",
      );
      const down = (selector) =>
        document
          .querySelector(selector)
          .dispatchEvent(
            new PointerEvent("pointerdown", { button: 0, bubbles: true }),
          );
      down(".composer-grip");
      down(".composer-resize");
      down(".composer-bar select");
      down(".composer-close");
      document.querySelector(".composer-close").click();
      check(
        windowActions.join() === "start_dragging,start_resize_dragging,close" &&
          !finished.length,
        "drag, resize, keep draft on close",
      );
      document.querySelector("[popovertarget]").click();
      const slider = document.querySelector("#composer-alpha");
      Object.getOwnPropertyDescriptor(
        HTMLInputElement.prototype,
        "value",
      ).set.call(slider, "72");
      slider.dispatchEvent(new Event("input", { bubbles: true }));
      await wait();
      check(
        bg(composer) === "rgba(16, 22, 33, 0.72)" &&
          localStorage.getItem("linguadesk.composer.opacity") === "72",
        "opacity preference",
      );
      key("Escape");
      check(!finished.length, "Escape on opacity panel must not discard");
      document.querySelector("#composer-opacity").hidePopover();
      input.focus();
      for (const [width, height] of [
        [420, 270],
        [500, 310],
      ]) {
        composer.style.width = width + "px";
        composer.style.height = height + "px";
        check(
          composer.scrollWidth === composer.clientWidth &&
            composer.scrollHeight === composer.clientHeight,
          "composer overflow",
        );
      }
      type("你好");
      await wait();
      key("Enter");
      key("Enter");
      check(requests.length === 1, "Enter should bypass timer once");
      requests[0].resolve({ text: "Hello", totalTokens: 10 });
      await wait();
      check(
        document.querySelector(".composer-result").innerText.includes("Hello"),
        "translation",
      );
      failCopy = true;
      key("Enter", true);
      await wait();
      check(
        !finished.length && document.body.innerText.includes("复制失败"),
        "retain on failed copy",
      );
      failCopy = false;
      type("查词");
      await wait();
      focus(false);
      await wait(1400);
      check(input.value === "查词" && requests.length === 1, "paused");
      focus(true);
      await wait(1300);
      check(requests.length === 2, "resume");
      key("Enter", true);
      await wait();
      type("改写");
      await wait();
      requests[1].resolve({ text: "old" });
      await wait();
      check(!copies.length && !finished.length, "stale copy");
      key("Enter", true);
      await wait();
      check(requests.length === 3, "Ctrl+Enter should translate immediately");
      requests[2].resolve({ text: "Rewrite" });
      await wait(100);
      check(
        copies.join() === "Rewrite" &&
          finished.length === 1 &&
          !finished[0].paste &&
          finished[0].rev === requests[2].rev,
        "one copy, paste disabled after blur",
      );
      key("Escape");
      check(
        finished.length === 2 && finished[1].rev === null && !finished[1].paste,
        "Esc",
      );
      document.body.dataset.verdict = "pass";
    } catch (e) {
      document.body.dataset.verdict = String(e);
    }
  };
}
testWindow(harness, "composer&id=1", 520, 420);
console.log(
  "Composer keyboard, focus, clipboard and late response checks passed",
);
