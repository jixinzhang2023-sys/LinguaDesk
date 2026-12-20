import { useState, useEffect } from "react";
import { Keyboard, ArrowUpRight, ShieldCheck, Languages } from "lucide-react";
import { typing, languages, type Preferences } from "./api";
import { errorText } from "../../stores/desktop";
import "./typing.css";

export function TypingPage({
  shortcut,
  settings,
}: {
  shortcut: string;
  settings: (hotkey: boolean) => void;
}) {
  const [prefs, setPrefs] = useState<Preferences>();
  const [busy, setBusy] = useState(false);
  const [dirty, setDirty] = useState(false);
  const [error, setError] = useState("");
  const [message, setMessage] = useState("");
  useEffect(() => {
    let active = true;
    typing
      .settings()
      .then((p) => {
        if (active) setPrefs(p);
      })
      .catch((e) => {
        if (active) setError(errorText(e));
      });
    return () => {
      active = false;
    };
  }, []);
  if (!prefs) return <p role="status">{error || "正在读取打字翻译设置…"}</p>;
  const change = (patch: Partial<Preferences>) => {
    setPrefs({ ...prefs, ...patch });
    setDirty(true);
    setMessage("");
    setError("");
  };
  async function perform(action: () => Promise<string>) {
    setBusy(true);
    setError("");
    setMessage("");
    try {
      setMessage(await action());
    } catch (e) {
      setError(errorText(e));
    } finally {
      setBusy(false);
    }
  }
  const ready = prefs.host && prefs.hasKey;
  return (
    <div className="settings-stack typing-page">
      <section className="hero">
        <div className="eyebrow">QWEN-MT FLASH</div>
        <h2>打字翻译</h2>
        <p>
          停顿后自动翻译，也可按 Enter 立即翻译，Ctrl+Enter 复制并收起，Esc
          清空退出。
        </p>
        <div className="button-row">
          <button
            type="button"
            className="primary"
            disabled={busy || dirty}
            onClick={() =>
              void perform(async () => {
                await typing.open();
                return "";
              })
            }
          >
            <Keyboard size={17} />
            打开输入窗{shortcut && " · " + shortcut}
          </button>
          <button
            type="button"
            onClick={() => settings(true)}
            disabled={dirty || busy}
          >
            {shortcut ? "更改快捷键" : "设置快捷键"}
            <ArrowUpRight size={15} />
          </button>
        </div>
        <div className="hero-orb">
          <Languages size={86} strokeWidth={1} />
        </div>
      </section>
      <section className="card">
        <h3>翻译偏好</h3>
        <fieldset disabled={busy}>
          <div className="grid two">
            <label>
              默认目标语言
              <select
                value={prefs.target}
                onChange={(e) => change({ target: e.target.value })}
              >
                {Object.entries(languages).map(([k, v]) => (
                  <option key={k} value={k}>
                    {v}
                  </option>
                ))}
              </select>
            </label>
            <label>
              固定停顿<strong>{(prefs.delayMs / 1000).toFixed(1)} 秒</strong>
              <input
                type="range"
                min={500}
                max={3000}
                step={100}
                value={prefs.delayMs}
                onChange={(e) => change({ delayMs: e.target.valueAsNumber })}
              />
              <span className="typing-scale">
                <span>0.5 秒</span>
                <span>3 秒</span>
              </span>
            </label>
          </div>
          <div className="typing-policy">
            <div>
              <Keyboard size={17} />
              输入窗行为
            </div>
            <label className="inline-check">
              <input
                type="checkbox"
                checked={prefs.keepDraft}
                onChange={(e) => change({ keepDraft: e.target.checked })}
              />
              切换窗口或收起时保留草稿
            </label>
            <p className="muted">
              {prefs.keepDraft
                ? "仅在内存中保留。切回后重新计时，复制成功或按 Esc 清空。"
                : "切换窗口或收起时立即清空原文和译文。"}
            </p>
            <label className="inline-check">
              <input
                type="checkbox"
                checked={prefs.autoPaste}
                onChange={(e) => change({ autoPaste: e.target.checked })}
              />
              复制并收起时，尝试粘贴回原输入框
            </label>
            <p className="muted">
              仅适用于从部分 Windows
              原生文本框用全局快捷键新开的输入窗。检查控件类型及光标位置，不读取正文。中途切窗、选中文字或无法确认目标时仅复制。请检查粘贴结果。
            </p>
          </div>
          <div className="typing-policy">
            <div>
              <ShieldCheck size={17} />
              文字云处理
            </div>
            <p>
              只发送输入窗中的文字。选词结束后开始计时，停顿时可能提交尚未写完的句子。调用百炼会产生用量，取消无法撤回已发出的请求。
            </p>
            <p>
              不读取其他应用正文或剪贴板，不保存文字历史。请勿输入敏感信息。
            </p>
            <p className="muted">工作空间 · {prefs.host || "尚未配置"}</p>
            {!ready && (
              <button onClick={() => settings(false)} disabled={dirty}>
                前往设置配置百炼 Host 和 Key <ArrowUpRight size={14} />
              </button>
            )}
            <label className="inline-check">
              <input
                type="checkbox"
                checked={prefs.allowed}
                disabled={!ready && !prefs.allowed}
                onChange={(e) => change({ allowed: e.target.checked })}
              />
              我同意将输入窗中的文字发送到上述百炼工作空间
            </label>
          </div>
          <div className="button-row">
            <button
              className="primary"
              disabled={!dirty}
              onClick={() =>
                void perform(async () => {
                  await typing.save(prefs);
                  setDirty(false);
                  return "打字翻译设置已保存";
                })
              }
            >
              保存设置
            </button>
            <button
              disabled={dirty || !ready || !prefs.allowed}
              onClick={() =>
                void perform(async () => {
                  const r = await typing.test(prefs.host);
                  return (
                    "测试成功 · " +
                    r.text +
                    (r.totalTokens === null
                      ? ""
                      : " · " + r.totalTokens + " Tokens")
                  );
                })
              }
            >
              {busy ? "处理中…" : "测试文字翻译"}
            </button>
          </div>
          <p className="muted">
            测试仅发送固定例句“明天见。”，翻译为英语，可能产生费用。
          </p>
        </fieldset>
        {error ? (
          <p className="typing-error" role="alert">
            {error}
          </p>
        ) : (
          <p role="status">
            {dirty
              ? "新建输入窗时生效。更改授权或关闭草稿保留会清空当前输入窗。"
              : message}
          </p>
        )}
      </section>
    </div>
  );
}
