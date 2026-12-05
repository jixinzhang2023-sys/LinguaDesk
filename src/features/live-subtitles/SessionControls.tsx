import { useEffect, useRef, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import type { ControlsProps } from "../../components/OverlayControls";
import { Transcript, phaseLabel } from "../../components/Transcript";
import { errorText } from "../../stores/desktop";
interface Options {
  source: "system" | "microphone";
  device: string;
  threshold: number;
  gate: boolean;
}
export function SessionControls({ state, run }: ControlsProps) {
  const live = state.live;
  const active = !["", "idle", "paused"].includes(live.phase);
  const [options, setOptions] = useState<Options>();
  const [devices, setDevices] = useState<{ id: string; name: string }[]>([]);
  const [error, setError] = useState("");
  const consentDialog = useRef<HTMLDialogElement>(null);
  const [host, setHost] = useState("");
  const [busy, setBusy] = useState(false);
  const [target, setTarget] = useState("");
  const [refresh, setRefresh] = useState(0);
  const source = options?.source;
  const microphone = source === "microphone";
  useEffect(() => {
    void invoke<Options>("audio_options")
      .then(setOptions)
      .catch((e) => setError(errorText(e)));
    void invoke<{ config: { targetLanguage: string; host: string } }>("cloud_settings")
      .then((s) => { setTarget(s.config.targetLanguage); setHost(s.config.host); })
      .catch((e) => setError(errorText(e)));
  }, []);
  useEffect(() => {
    if (!source) return;
    let current = true;
    setDevices([]);
    setError("");
    void invoke<{ id: string; name: string }[]>("playback_devices", { source })
      .then((rows) => current && setDevices(rows))
      .catch((e) => current && setError(errorText(e)));
    return () => { current = false; };
  }, [source, refresh]);
  function action(action: string, consent = false) {
    void run(async () => {
      setBusy(true);
      try {
      if ((action === "start" || action === "monitor") && options)
        await invoke("save_audio", { options });
      if (action === "start" && !consent && !await invoke<boolean>("consent_status", { source })) {
        consentDialog.current?.showModal();
        return;
      }
      await invoke("live_action", { action, consent });
      } finally { setBusy(false); }
    });
  }
  return (
    <>
      <section className="card">
        <h3>音频输入</h3>
        <fieldset disabled={active || busy || !options}>
          <label>
            音频来源
            <select value={source ?? "system"} onChange={(e) => {
              if (!options) return;
              setOptions({ ...options, source: e.target.value as Options["source"], device: "" });
            }}>
              <option value="system">系统声音</option>
              <option value="microphone">麦克风</option>
            </select>
          </label>
          <label>
            {microphone ? "麦克风设备" : "播放设备"}
            <select
              value={options?.device ?? ""}
              onChange={(e) =>
                options && setOptions({ ...options, device: e.target.value })
              }
            >
              <option value="">Windows 默认{microphone ? "麦克风" : "播放设备"}</option>
              {options?.device && !devices.some((d) => d.id === options.device) && (
                <option value={options.device}>已选设备暂不可用</option>
              )}
              {devices.map((d) => (
                <option key={d.id} value={d.id}>
                  {d.name}
                </option>
              ))}
            </select>
          </label>
          <button onClick={() => setRefresh((value) => value + 1)}>刷新设备</button>
          <label>
            <input
              type="checkbox"
              style={{ display: "inline", width: "auto" }}
              checked={options?.gate ?? true}
              onChange={(e) =>
                options && setOptions({ ...options, gate: e.target.checked })
              }
            />{" "}
            过滤持续静音
          </label>
          <label>
            静音门限 RMS {options?.threshold.toFixed(3)}
            <input
              type="range"
              min=".001"
              max=".1"
              step=".001"
              value={options?.threshold ?? 0.008}
              onChange={(e) =>
                options &&
                setOptions({ ...options, threshold: Number(e.target.value) })
              }
            />
          </label>
        </fieldset>
        <p>自动识别 → {target || "…"}　·　16 kHz 单声道</p>
        <p>
          {phaseLabel[live.phase]}　·　WebSocket{" "}
          {live.connected ? "已连接" : "未连接"}　·　{live.seconds} 秒
        </p>
        <label>
          输入电平 <meter min="0" max="1" value={live.level} />
        </label>
        {active && live.microphone && live.phase !== "stopping" && (
          <button aria-pressed={live.muted} onClick={() => void run(() => invoke("mute_microphone", { muted: !live.muted }))}>
            {live.muted ? "取消麦克风静音" : "麦克风静音"}
          </button>
        )}
        {live.error && <p role="alert">{live.error}</p>}
        {live.status && <p role="status">{live.status}</p>}
        <p className="muted">
          {live.usage ? `百炼累计返回用量 · 输入 ${live.usage.inputTokens} · 输出 ${live.usage.outputTokens} · 合计 ${live.usage.totalTokens} tokens` : "等待百炼返回用量"}
          {live.connections > 0 && ` · 已建立 ${live.connections} 次连接`}
        </p>
        {error && <p role="alert">{error}</p>}
        <dialog ref={consentDialog} className="privacy-dialog" aria-labelledby="privacy-title">
          <h2 id="privacy-title">确认音频处理</h2>
          <p>开始后将{microphone ? "麦克风音频" : "系统声音"}发送至阿里云百炼进行实时翻译，可能产生费用。</p>
          <p className="muted">工作空间 {host || "尚未配置"}</p>
          <p>原始音频在内存中处理。字幕历史默认关闭，可在 History 开启。暂停或停止会结束音频发送。网络恢复时会自动重连，休眠恢复后需要手动开始。</p>
          <div className="button-row">
            <button onClick={() => consentDialog.current?.close()}>取消</button>
            <button className="primary" disabled={busy} onClick={() => {
              consentDialog.current?.close();
              action("start", true);
            }}>同意并开始</button>
          </div>
        </dialog>
        <div className="button-row">
          <button
            className="primary"
            disabled={active || busy || !options}
            onClick={() => action("start")}
          >
            {live.phase === "paused" ? "继续" : "开始"}
          </button>
          <button
            disabled={
              !active || live.phase === "monitor" || live.phase === "stopping"
            }
            onClick={() => action("pause")}
          >
            暂停
          </button>
          <button
            disabled={!active && live.phase !== "paused"}
            onClick={() => action("stop")}
          >
            停止
          </button>
          <button
            disabled={active || busy || !options}
            onClick={() => action("monitor")}
          >
            仅测试电平
          </button>
        </div>
      </section>
      <section className="card">
        <h3>当前字幕</h3>
        {live.segments.length ? (
          <Transcript rows={live.segments} mode={state.overlay.mode} />
        ) : (
          <p>尚无字幕</p>
        )}
        <div className="button-row">
          {["freeze", "clear"].map((action) => (
            <button
              key={action}
              onClick={() =>
                void run(() => invoke("display_action", { action }))
              }
            >
              {action === "clear"
                ? "清空字幕"
                : live.frozen
                  ? "恢复显示"
                  : "冻结显示"}
            </button>
          ))}
        </div>
      </section>
    </>
  );
}
