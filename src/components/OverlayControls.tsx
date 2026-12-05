import type { DesktopState } from "../types/desktop";
import { desktop } from "../stores/desktop";
export type ControlsProps = {
  state: DesktopState;
  run: (action: () => Promise<void>) => Promise<void>;
};
export function OverlayControls({ state, run }: ControlsProps) {
  const o = state.overlay;
  const change = (patch: Partial<typeof o>) =>
    void run(() => desktop.overlay({ ...o, ...patch }));
  return (
    <section className="card">
      <div className="section-title">
        <h3>桌面字幕</h3>
        <span className="tag">独立悬浮窗</span>
      </div>
      <div className="button-row">
        <button
          className="primary"
          onClick={() => change({ visible: !o.visible })}
        >
          {o.visible ? "隐藏悬浮窗" : "显示悬浮窗"}
        </button>
        <button onClick={() => change({ locked: !o.locked })}>
          {o.locked ? "解锁窗口" : "锁定并鼠标穿透"}
        </button>
      </div>
      <p className="muted">
        锁定后可通过此处、托盘或 {state.shortcuts.lock} 解锁。
      </p>
      <label>
        背景透明度 <strong>{Math.round(o.opacity * 100)}%</strong>
        <input
          aria-label="背景透明度"
          type="range"
          min="0.2"
          max="1"
          step="0.05"
          value={o.opacity}
          onChange={(e) => change({ opacity: Number(e.target.value) })}
        />
      </label>
      <div className="grid two">
        <label>
          字号
          <select
            value={o.fontSize}
            onChange={(e) => change({ fontSize: Number(e.target.value) })}
          >
            {[16, 20, 26, 32, 40, 48].map((v) => (
              <option key={v}>{v}</option>
            ))}
          </select>
        </label>
        <label>
          行距
          <select
            value={o.lineHeight}
            onChange={(e) => change({ lineHeight: Number(e.target.value) })}
          >
            {[1, 1.25, 1.5, 1.75, 2].map((v) => (
              <option key={v}>{v}</option>
            ))}
          </select>
        </label>
      </div>
      <label>
        字体
        <select
          value={o.fontFamily}
          onChange={(e) => change({ fontFamily: e.target.value })}
        >
          {["Segoe UI", "Microsoft YaHei", "Arial"].map((v) => (
            <option key={v}>{v}</option>
          ))}
        </select>
      </label>
      <label>
        显示模式
        <select
          value={o.mode}
          onChange={(e) => change({ mode: e.target.value })}
        >
          <option value="bilingual">双语 · 原文在上 / 译文在下</option>
          <option value="translation">仅译文</option>
          <option value="source">仅原文</option>
        </select>
      </label>
    </section>
  );
}
