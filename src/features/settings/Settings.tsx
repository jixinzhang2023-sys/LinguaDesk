import { CloudSettings } from "./CloudSettings";
import { Glossary } from "./Glossary";
import { useEffect, useState } from "react";
import {
  OverlayControls,
  type ControlsProps,
} from "../../components/OverlayControls";
import { desktop } from "../../stores/desktop";
import type { Shortcuts } from "../../types/desktop";
export function Settings(props: ControlsProps) {
  const { state, run } = props;
  const [keys, setKeys] = useState(state.shortcuts);
  const [saved, setSaved] = useState(false);
  useEffect(() => {
    setKeys(state.shortcuts);
  }, [
    state.shortcuts.toggle,
    state.shortcuts.overlay,
    state.shortcuts.lock,
    state.shortcuts.dashboard,
    state.shortcuts.pause,
    state.shortcuts.typing,
  ]);
  const labels: Record<keyof Shortcuts, string> = {
    toggle: "开始 / 停止翻译",
    pause: "暂停 / 继续翻译（可选）",
    overlay: "显示 / 隐藏字幕",
    lock: "锁定 / 解锁字幕",
    dashboard: "打开主窗口",
    typing: "显示 / 关闭打字翻译（可选）",
  };
  return (
    <div className="settings-stack">
      <CloudSettings />
      <Glossary />
      <section className="card">
        <h3>General · 外观</h3>
        <label>
          主题
          <select
            value={state.theme}
            onChange={(e) => void run(() => desktop.theme(e.target.value))}
          >
            <option value="system">跟随系统</option>
            <option value="light">浅色</option>
            <option value="dark">深色</option>
          </select>
        </label>
        <p className="muted">
          关闭主窗口后留在托盘。使用托盘菜单“退出”完全结束应用。
        </p>
      </section>
      <section className="card">
        <h3>Shortcuts · 全局快捷键</h3>
        <p className="muted">
          格式示例：Alt+H、Control+Shift+L。保存时检测冲突。
        </p>
        <div className="grid two">
          {(Object.keys(labels) as (keyof Shortcuts)[]).map((k) => (
            <label key={k}>
              {labels[k]}
              <input
                id={k === "typing" ? "typing-shortcut" : undefined}
                value={keys[k]}
                onChange={(e) => {
                  setSaved(false);
                  setKeys({ ...keys, [k]: e.target.value });
                }}
              />
            </label>
          ))}
        </div>
        <button
          className="primary"
          onClick={() =>
            void run(async () => {
              await desktop.shortcuts(keys);
              setSaved(true);
            })
          }
        >
          保存快捷键
        </button>
        {saved && <span role="status"> 已保存</span>}
      </section>
      <OverlayControls {...props} />

      <div className="grid two">
        <section className="card">
          <h3>Language / Audio</h3>
          <p className="muted">
            在百炼配置中选择目标语言，在实时字幕页选择播放设备、指定应用或麦克风，并设置静音门限。
          </p>
        </section>
        <section className="card">
          <h3>Privacy</h3>
          <p className="muted">
            SQLite 保存桌面与百炼配置。API Key 由 Windows 凭据管理器保管。
          </p>
        </section>
      </div>
    </div>
  );
}
