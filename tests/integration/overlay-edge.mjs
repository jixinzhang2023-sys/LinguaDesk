import { testWindow } from "./edge.mjs";

function harness() {
  let receive;
  const sentence = {
    id: "1:a",
    speaker: 1,
    sourceFinal: false,
    translationFinal: false,
    source:
      "We continued the conversation without pausing for several minutes. ".repeat(
        300,
      ) + "SourceEnd",
    translation: "说话人持续发言，没有停顿。".repeat(900) + "译文尾部",
  };
  const overlay = {
    mode: "bilingual",
    fontSize: 26,
    lineHeight: 1.5,
    fontFamily: "Segoe UI",
    opacity: 0.85,
    locked: false,
  };
  const state = {
    theme: "light",
    overlay,
    live: { phase: "streaming", segments: [sentence] },
  };
  window.__TAURI_INTERNALS__ = {
    transformCallback(fn) {
      receive = fn;
      return 1;
    },
    async invoke(cmd) {
      if (cmd === "plugin:event|listen") return 1;
      if (cmd === "get_state") return structuredClone(state);
      throw Error(cmd);
    },
  };
  const wait = (ms = 80) => new Promise((resolve) => setTimeout(resolve, ms));
  const check = (ok, label) => {
    if (!ok) throw Error(label);
  };
  const get = (selector) => document.querySelector(selector);
  async function render(segments, options = {}) {
    state.live.segments = segments;
    Object.assign(overlay, options);
    receive({ payload: structuredClone(state) });
    await wait();
  }
  function visible(kind, suffix) {
    const lane = get(".caption-" + kind);
    const p = lane?.querySelector("p");
    check(p?.textContent.endsWith(suffix), kind + " tail " + suffix);
    const bounds = lane.getBoundingClientRect();
    const slice = p.parentElement.getBoundingClientRect();
    const viewport = get(".subtitle-overlay").getBoundingClientRect();
    const range = document.createRange();
    range.setStart(p.firstChild, p.textContent.length - 1);
    range.setEnd(p.firstChild, p.textContent.length);
    const last = range.getBoundingClientRect();
    const line = parseFloat(getComputedStyle(p).lineHeight);
    const rows = slice.height / line;
    check(
      bounds.bottom <= viewport.bottom &&
        bounds.top >= viewport.top &&
        slice.bottom <= bounds.bottom + 0.1 &&
        slice.top >= bounds.top - 0.1,
      kind + " outside lane " + [viewport.height,bounds.top,bounds.bottom,slice.top,slice.bottom,line],
    );
    check(
      last.height > 0 &&
        last.bottom <= slice.bottom + 1 &&
        last.top >= slice.top - 1 &&
        last.right <= slice.right + 1,
      kind +
        " clipped last character " +
        [last.top, last.bottom, slice.top, slice.bottom],
    );
    check(
      rows >= 1 &&
        Math.abs(rows - Math.round(rows)) < 0.02 &&
        rows <= (overlay.mode === "bilingual" ? 3 : 5),
      kind + " partial row " + rows,
    );
    return rows;
  }
  window.onload = async () => {
    try {
      await wait(180);
      const main = get(".subtitle-overlay");
      check(main && get(".speaker-label"), "overlay mount");
      for (const [width, height, fontSize, lineHeight] of [
        [760, 180, 26, 1.5],
        [720, 254, 16, 1.25],
        [815, 410, 16, 1.25],
        [360, 100, 48, 2],
        [500, 150, 20, 1],
        [760, 180, 26, 1.5],
      ]) {
        main.style.width = width + "px";
        main.style.height = height + "px";
        await render([sentence], { fontSize, lineHeight });
        const sourceLines = visible("source", "SourceEnd");
        const targetLines = visible("translation", "译文尾部");
        if (height === 180)
          check(
            sourceLines === 2 && targetLines === 2,
            "two lines per language",
          );
        check(
          get(".caption-source").getBoundingClientRect().bottom <=
            get(".caption-translation").getBoundingClientRect().top,
          "overlap",
        );
      }
      for (let i = 0; i < 12; i++) {
        sentence.source += " New words " + i;
        sentence.translation += " 新的译文" + i;
        await render([sentence]);
        visible("source", "words " + i);
        visible("translation", "译文" + i);
      }
      await render([{ ...sentence, translation: "" }]);
      visible("source", "words 11");
      visible("translation", "等待译文…");
      await render([{ ...sentence, translation: "刚刚返回" }]);
      visible("translation", "刚刚返回");
      await render([{ ...sentence, source: "Short" }]);
      visible("source", "Short");
      visible("translation", "译文11");
      const next = {
        ...sentence,
        id: "1:b",
        source: "Next utterance",
        translation: "",
      };
      await render([sentence, next]);
      check(
        !get(".speaker-label") && get(".caption-previous"),
        "same speaker carry",
      );
      visible("translation", "译文11");
      await render([sentence, { ...next, translation: "新译文" }]);
      check(!get(".caption-previous"), "replacement");
      visible("translation", "新译文");
      for (const different of [{ speaker: 2 }, { id: "2:b" }]) {
        await render([sentence, { ...next, ...different }]);
        check(
          get(".speaker-label") && !get(".caption-previous"),
          "no stale translation",
        );
        visible("translation", "等待译文…");
      }
      state.live.budgetNotice = "本场翻译已用去至少 80% 的 Token 额度";
      await render([sentence], { mode: "translation", locked: true });
      check(
        !get(".caption-source") &&
          !get(".resize-handle") &&
          get("[role=status]"),
        "translation mode",
      );
      visible("translation", "译文11");
      await render([sentence], { mode: "source" });
      check(!get(".caption-translation"), "source mode");
      visible("source", "words 11");
      await render([]);
      check(main.innerText.includes("尚无字幕"), "no rows");
      document.body.dataset.verdict = "pass";
    } catch (e) {
      document.body.dataset.verdict = String(e);
    }
  };
}
testWindow(harness, "overlay", 1024, 600);
console.log(
  "Overlay long speech, live updates, speaker changes, resizing and language modes passed",
);
