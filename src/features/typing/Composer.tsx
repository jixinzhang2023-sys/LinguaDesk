import { useEffect, useEffectEvent, useState, useRef, useMemo } from "react";
import { getCurrentWindow } from "@tauri-apps/api/window";
import {
  ArrowRight,
  Languages,
  Copy,
  Clock3,
  RotateCw,
  X,
  Contrast,
  GripHorizontal,
  ChevronDown,
} from "lucide-react";
import { typing, languages, type Preferences } from "./api";
import { draftQueue, keyAction, type Status } from "./draft";
import { errorText } from "../../stores/desktop";
import "./typing.css";

const opacityKey = "linguadesk.composer.opacity";
function savedOpacity() {
  try {
    const value = Number(localStorage.getItem(opacityKey));
    if (value >= 60 && value <= 100) return value;
  } catch {
    /* In-memory adjustment still works when storage is unavailable. */
  }
  return 85;
}

function CloseButton({ keep }: { keep: boolean }) {
  const label = keep ? "收起并保留草稿" : "关闭并清空";
  return (
    <button
      className="composer-icon composer-close"
      title={label}
      aria-label={label}
      onClick={() => void getCurrentWindow().close()}
    >
      <X size={17} />
    </button>
  );
}

export function Composer({ id }: { id: number }) {
  const [prefs, setPrefs] = useState<Preferences>();
  const [error, setError] = useState("");
  useEffect(() => {
    let active = true;
    typing
      .settings()
      .then((p) => {
        if (!active) return;
        setPrefs(p);
      })
      .catch((e) => {
        if (active) setError(errorText(e));
      });
    return () => {
      active = false;
    };
  }, []);
  if (!prefs)
    return (
      <main className="composer-loading" role="status">
        {error || "正在打开打字翻译…"}
        <button
          className="composer-icon composer-close"
          aria-label="关闭"
          onClick={() => void typing.finish(id, null)}
        >
          <X size={17} />
        </button>
      </main>
    );
  return <Editor id={id} prefs={prefs} />;
}

function Editor({ id, prefs }: { id: number; prefs: Preferences }) {
  const [opacity, setOpacity] = useState(savedOpacity);
  const panel = useRef<HTMLDivElement>(null);
  const [target, setTarget] = useState(prefs.target);
  const [source, setSource] = useState("");
  const [status, setStatus] = useState<Status>({ phase: "empty" });
  const [copyHint, setCopyHint] = useState("");
  const [pasteReady, setPasteReady] = useState(
    prefs.autoPaste && prefs.pasteReady,
  );
  const [copyAfter, setCopyAfter] = useState(false);
  const copying = useRef(false);
  const input = useRef<HTMLTextAreaElement>(null);
  const composing = useRef(false);
  const editId = useRef(0);
  const ready = prefs.hasKey && prefs.allowed;
  const count = Array.from(source).length;
  const queue = useMemo(
    () =>
      draftQueue(
        prefs.delayMs,
        (rev, value, to) => typing.translate(id, rev, prefs.host, value, to),
        (rev) => {
          void typing.cancel(id, rev).catch(() => {});
        },
        (next) => {
          setCopyHint("");
          setStatus(next);
        },
      ),
    [id, prefs],
  );
  const handleKey = useEffectEvent((e: KeyboardEvent) => {
    if (panel.current?.matches(":popover-open")) return;
    const action = keyAction(e, composing.current, e.target === input.current);
    if (!action) return;
    e.preventDefault();
    if (e.repeat) return;
    if (action === "close") {
      editId.current++;
      setCopyAfter(false);
      queue.stop();
      void typing.finish(id, null).catch(() => setCopyHint("关闭失败，请重试"));
      return;
    }
    if (!ready || copying.current || !source.trim()) return;
    if (action === "copy" && status.phase === "done") {
      void copy(status);
      return;
    }
    if (status.phase === "error" && !status.retryable) return;
    if (action === "copy") setCopyAfter(true);
    queue.edit(source, target, false, true);
  });
  useEffect(() => {
    input.current?.focus();
    queue.focus(document.hasFocus());
    function keydown(e: KeyboardEvent) {
      handleKey(e);
    }
    function blur() {
      editId.current++;
      setCopyAfter(false);
      setPasteReady(false);
      queue.focus(false);
    }
    function focus() {
      queue.focus(true);
    }
    window.addEventListener("blur", blur);
    window.addEventListener("focus", focus);
    window.addEventListener("keydown", keydown);
    return () => {
      window.removeEventListener("blur", blur);
      window.removeEventListener("focus", focus);
      window.removeEventListener("keydown", keydown);
      queue.stop();
    };
  }, [queue]);
  function edit(value: string, to = target) {
    editId.current++;
    setCopyAfter(false);
    setSource(value);
    if (ready) queue.edit(value, to, composing.current);
  }
  async function copy(done: Extract<Status, { phase: "done" }>) {
    if (copying.current || !document.hasFocus() || composing.current) return;
    copying.current = true;
    const copied = editId.current;
    try {
      await navigator.clipboard.writeText(done.result.text);
      if (copied === editId.current && document.hasFocus()) {
        await typing
          .finish(id, done.rev, pasteReady)
          .catch(() => setCopyHint("已复制，请按 Esc 退出"));
      }
    } catch {
      if (copied === editId.current)
        setCopyHint("复制失败，请在译文区手动选中并复制");
    } finally {
      copying.current = false;
    }
  }
  useEffect(() => {
    if (!copyAfter || (status.phase !== "done" && status.phase !== "error"))
      return;
    setCopyAfter(false);
    if (status.phase === "done") void copy(status);
  }, [copyAfter, status]);
  const waiting =
    status.phase === "composing"
      ? "正在选词…"
      : status.phase === "paused"
        ? "已暂停，切回后继续计时"
        : status.phase === "waiting"
          ? "等待停顿…"
          : status.phase === "running"
            ? copyAfter
              ? "翻译中，完成后复制并收起…"
              : "翻译中…"
            : "译文将在这里显示";
  const warning =
    !prefs.host || !prefs.hasKey
      ? "请在主窗口的设置页配置百炼工作空间和 Key"
      : !prefs.allowed
        ? "请在主窗口的打字翻译页确认文字云处理并保存设置"
        : "";
  return (
    <main
      className="composer"
      style={{ backgroundColor: `rgba(16, 22, 33, ${opacity / 100})` }}
    >
      <div
        className="composer-bar"
        onPointerDown={(e) => {
          if (
            e.button !== 0 ||
            (e.target as Element).closest("button,select,[popover]")
          )
            return;
          e.preventDefault();
          void getCurrentWindow().startDragging();
        }}
      >
        <Languages size={18} className="typing-accent" />
        <span>自动检测</span>
        <ArrowRight size={15} />
        <div className="composer-language">
          <select
            aria-label="本次目标语言"
            value={target}
            onChange={(e) => {
              const to = e.target.value;
              setTarget(to);
              edit(source, to);
              input.current?.focus();
            }}
          >
            {Object.entries(languages).map(([k, v]) => (
              <option key={k} value={k}>
                {v}
              </option>
            ))}
          </select>
          <ChevronDown size={14} />
        </div>
        <span className="composer-grip" title="拖动窗口">
          <GripHorizontal size={18} />
        </span>
        <span className="typing-clock">
          <Clock3 size={14} />
          {(prefs.delayMs / 1000).toFixed(1)} 秒
        </span>
        <button
          className="composer-icon"
          aria-label="调整背景透明度"
          title="调整背景透明度"
          popoverTarget="composer-opacity"
        >
          <Contrast size={16} />
        </button>
        <div
          id="composer-opacity"
          className="composer-opacity"
          popover="auto"
          ref={panel}
        >
          <label htmlFor="composer-alpha">
            背景不透明度 <strong>{opacity}%</strong>
          </label>
          <input
            id="composer-alpha"
            type="range"
            min="60"
            max="100"
            value={opacity}
            onChange={(e) => {
              const value = e.currentTarget.valueAsNumber;
              setOpacity(value);
              try {
                localStorage.setItem(opacityKey, String(value));
              } catch {
                /* Session only. */
              }
            }}
          />
        </div>
        <CloseButton keep={prefs.keepDraft} />
      </div>
      <div className="composer-input">
        <textarea
          ref={input}
          aria-label="待翻译文字"
          rows={2}
          spellCheck={false}
          autoComplete="off"
          autoCorrect="off"
          value={source}
          placeholder="在这里输入，停顿后自动翻译…"
          onCompositionStart={(e) => {
            composing.current = true;
            edit(e.currentTarget.value);
          }}
          onCompositionEnd={(e) => {
            composing.current = false;
            edit(e.currentTarget.value);
          }}
          onChange={(e) => {
            if ((e.nativeEvent as InputEvent).isComposing)
              composing.current = true;
            edit(e.currentTarget.value);
          }}
        />
        <div className="composer-meta">
          <span>
            {status.phase === "done" && status.result.totalTokens !== null
              ? status.result.totalTokens + " Tokens"
              : ""}
          </span>
          {source && (
            <button
              aria-label="清空原文"
              onClick={() => {
                composing.current = false;
                edit("");
                input.current?.focus();
              }}
            >
              <X size={15} />
              清空
            </button>
          )}
          <span className={count > 500 ? "typing-error" : ""}>
            {count} / 500
          </span>
        </div>
      </div>
      <section
        className="composer-result"
        aria-live="polite"
        aria-label="翻译结果"
      >
        {warning ? (
          <p className="typing-error">{warning}</p>
        ) : status.phase === "done" ? (
          <p dir="auto">{status.result.text}</p>
        ) : status.phase === "error" ? (
          <p className="typing-error">{status.message}</p>
        ) : (
          <span className="muted">{waiting}</span>
        )}
      </section>
      <div className="composer-actions">
        <div
          role="status"
          className={copyHint ? "typing-error" : "composer-keys muted"}
        >
          {copyHint ||
            (!prefs.keepDraft ? (
              "切窗清空草稿"
            ) : (
              <>
                <span>
                  <kbd>Enter</kbd> 翻译
                </span>
                <span>
                  <kbd>Esc</kbd> 清空退出
                </span>
              </>
            ))}
        </div>
        {status.phase === "error" && status.retryable && (
          <button
            onClick={() => queue.edit(source, target, composing.current, true)}
          >
            <RotateCw size={15} />
            重试
          </button>
        )}
        <button
          className="primary"
          disabled={status.phase !== "done"}
          onClick={() => status.phase === "done" && void copy(status)}
        >
          <Copy size={15} />
          {pasteReady ? "复制并尝试粘贴" : "复制并收起"}
          <kbd>Ctrl+Enter</kbd>
        </button>
      </div>
      <span
        className="composer-resize"
        title="调整大小"
        onPointerDown={(e) => {
          if (e.button === 0)
            void getCurrentWindow().startResizeDragging("SouthEast");
        }}
      />
    </main>
  );
}
