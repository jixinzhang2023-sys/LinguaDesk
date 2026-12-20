import test from "node:test";
import assert from "node:assert/strict";
import { draftQueue, keyAction } from "../../src/features/typing/draft.ts";

test("keyboard actions leave IME, native controls and modifier combinations alone", () => {
  const enter = { key: "Enter" };
  assert.equal(keyAction(enter, false, true), "translate");
  assert.equal(keyAction(enter, false, false), undefined);
  assert.equal(keyAction({ ...enter, ctrlKey: true }, false, false), "copy");
  assert.equal(keyAction({ key: "Escape" }, false, false), "close");
  for (const e of [enter, { ...enter, ctrlKey: true }, { key: "Escape" }]) {
    assert.equal(keyAction(e, true, true), undefined);
    for (const extra of [
      { isComposing: true },
      { keyCode: 229 },
      { defaultPrevented: true },
    ]) {
      assert.equal(keyAction({ ...e, ...extra }, false, true), undefined);
    }
  }
  for (const modifier of ["altKey", "shiftKey", "metaKey"]) {
    assert.equal(
      keyAction({ ...enter, [modifier]: true }, false, true),
      undefined,
    );
  }
});

test("Enter bypasses the timer and repeated Enter reuses running and settled work", async (t) => {
  const { queue, requests, tick, current, cancelled } = fixture(t);
  queue.edit("立刻", "en", false);
  tick(50);
  for (let n = 0; n < 3; n++) queue.edit("立刻", "en", false, true);
  assert.equal(requests.length, 1);
  tick(3000);
  requests[0].resolve({ text: "Now" });
  await Promise.resolve();
  queue.edit("立刻", "en", false, true);
  assert.equal(requests.length, 1);
  assert.deepEqual(cancelled, []);
  assert.equal(current().rev, requests[0].rev);
});

test("switching away pauses waiting, resumes a full delay and retains settled output", async (t) => {
  const { queue, requests, tick, current } = fixture(t);
  queue.edit("找词", "en", false);
  tick(1199);
  queue.focus(false);
  tick(10000);
  assert.equal(current().phase, "paused");
  queue.focus(true);
  tick(1199);
  assert.equal(requests.length, 0);
  tick(1);
  queue.focus(false);
  requests[0].resolve({ text: "Look up a word" });
  await Promise.resolve();
  queue.focus(true);
  tick(4000);
  assert.equal(current().result.text, "Look up a word");
  assert.equal(requests.length, 1);
});

test("composition end after blur never starts a background request or survives stop", (t) => {
  const { queue, requests, tick } = fixture(t);
  queue.edit("ni", "en", true);
  queue.focus(false);
  queue.edit("你", "en", false);
  tick(3000);
  queue.stop();
  queue.focus(true);
  tick(3000);
  assert.equal(requests.length, 0);
});

function fixture(t, delay = 1200) {
  t.mock.timers.enable({ apis: ["setTimeout"] });
  const requests = [],
    cancelled = [],
    states = [];
  const queue = draftQueue(
    delay,
    (rev, source, target) =>
      new Promise((resolve, reject) => {
        requests.push({ source, target, rev, resolve, reject });
      }),
    (rev) => cancelled.push(rev),
    (state) => states.push(state),
  );
  return {
    queue,
    requests,
    cancelled,
    current: () => states.at(-1),
    tick: (ms) => t.mock.timers.tick(ms),
  };
}

test("cancelled composition restores only the unchanged draft until cleared", async (t) => {
  const { queue, requests, tick, current, cancelled } = fixture(t);
  queue.edit("你好", "en", false);
  tick(1200);
  queue.edit("你好", "en", false);
  assert.deepEqual(cancelled, []);
  requests[0].resolve({ text: "Hello" });
  await Promise.resolve();
  queue.edit("你好ma", "en", true);
  tick(4000);
  queue.edit("你好", "en", false);
  tick(4000);
  assert.equal(current().result.text, "Hello");
  assert.equal(requests.length, 1);
  queue.edit("你好", "ja", false);
  tick(1200);
  assert.equal(requests[1].target, "ja");
  requests[1].resolve({ text: "こんにちは" });
  await Promise.resolve();
  queue.edit("", "ja", false);
  queue.edit("你好", "ja", false);
  tick(1200);
  assert.equal(requests.length, 3);
});

test("IME cancellation after failure requires explicit retry", async (t) => {
  const { queue, requests, tick, current } = fixture(t);
  queue.edit("好", "en", false);
  tick(1200);
  requests[0].reject({ message: "超时" });
  await Promise.resolve();
  queue.edit("好a", "en", true);
  queue.edit("好", "en", false);
  tick(9000);
  assert.equal(requests.length, 1);
  assert.equal(current().retryable, true);
  queue.edit("好", "en", false, true);
  assert.equal(requests.length, 2);
});

for (const delay of [500, 3000]) {
  test(`rapid edits at ${delay} ms only submit the final draft and discard it on close`, async (t) => {
    const { queue, requests, tick, current, cancelled } = fixture(t, delay);
    for (let i = 0; i < 1000; i++) {
      queue.edit(String(i) + "次", "en", false);
      tick(delay - 1);
    }
    assert.equal(requests.length, 0);
    tick(1);
    assert.equal(requests.length, 1);
    assert.equal(requests[0].source, "999次");
    queue.stop();
    assert.deepEqual(cancelled, [requests[0].rev]);
    requests[0].resolve({ text: "late" });
    await Promise.resolve();
    assert.notEqual(current().phase, "done");
  });
}

test("single paragraph validation counts Unicode code points", (t) => {
  const { queue, requests, tick, current } = fixture(t);
  for (const separator of ["\t", "\u2028", "\u2029", "\x00", "\x85"]) {
    queue.edit("一" + separator + "二", "en", false);
    tick(1500);
    assert.equal(current().retryable, false);
  }
  queue.edit("🚀".repeat(500), "en", false);
  tick(1200);
  assert.equal(requests.length, 1);
  assert.equal(requests[0].source, "🚀".repeat(500));
});

test("IME candidate, Escape and duplicate composition end / input events", (t) => {
  const { queue, requests, tick } = fixture(t);
  queue.edit("ni", "en", true);
  tick(5000);
  queue.edit("", "en", false);
  tick(2000);
  assert.equal(requests.length, 0);
  queue.edit("ni'hao", "en", true);
  tick(5000);
  queue.edit("你好", "en", false);
  queue.edit("你好", "en", false);
  tick(1199);
  assert.equal(requests.length, 0);
  tick(1);
  assert.deepEqual(
    requests.map((r) => r.source),
    ["你好"],
  );
});

test("punctuation never shortens the pause, changes restart it", (t) => {
  const { queue, requests, tick } = fixture(t);
  queue.edit("好的。", "en", false);
  tick(1199);
  queue.edit("好的。明天见", "ja", false);
  tick(1199);
  assert.equal(requests.length, 0);
  tick(1);
  assert.equal(requests[0].target, "ja");
});

test("a new composition invalidates a pending request even before onChange", async (t) => {
  const { queue, requests, tick, current, cancelled } = fixture(t);
  queue.edit("你", "en", false);
  tick(1200);
  queue.edit("你", "en", true);
  assert.deepEqual(cancelled, [requests[0].rev]);
  requests[0].resolve({ text: "stale" });
  await Promise.resolve();
  assert.equal(current().phase, "composing");
});

test("out-of-order completion and stale errors cannot restore a previous translation", async (t) => {
  const { queue, requests, tick, current } = fixture(t);
  for (const target of ["en", "ja", "en"]) {
    queue.edit("你好", target, false);
    tick(1200);
  }
  requests[2].resolve({ text: "Hello" });
  requests[0].resolve({ text: "old" });
  requests[1].reject({ message: "old error" });
  await Promise.resolve();
  assert.equal(current().result.text, "Hello");
  queue.edit("你好呀", "en", false);
  assert.equal(current().phase, "waiting");
  queue.stop();
  tick(15000);
  assert.equal(requests.length, 3);
});

test("reject multiline and overlong input, retry only after explicit action", async (t) => {
  const { queue, requests, tick, current } = fixture(t);
  for (const invalid of ["一\n二", "🚀".repeat(501)]) {
    queue.edit(invalid, "en", false);
    tick(7000);
    assert.equal(current().phase, "error");
  }
  assert.equal(requests.length, 0);
  queue.edit("hello", "zh", false);
  tick(1200);
  requests[0].reject({ message: "网络错误" });
  await Promise.resolve();
  assert.equal(current().message, "网络错误");
  tick(5000);
  assert.equal(requests.length, 1);
  queue.edit("hello", "zh", false, true);
  assert.equal(requests.length, 2);
});
