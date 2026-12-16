import { useEffect, useRef, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import type { ControlsProps } from "../../components/OverlayControls";
import { Transcript, phaseLabel } from "../../components/Transcript";
import { errorText } from "../../stores/desktop";
import { audioSourceLabels, type AudioSource } from "../../types/desktop";
interface Options {
  source: AudioSource;
  device: string;
  threshold: number;
  gate: boolean;
}
interface AudioSettings extends Options {
  editing: boolean;
}
interface Consent {
  source: AudioSource;
  host: string;
  application: { id: string; name: string } | null;
}
interface Limits {
  maxMinutes: number;
  maxTokens: number;
}
export function SessionControls({ state, run }: ControlsProps) {
  const live = state.live;
  const active = !["", "idle", "paused"].includes(live.phase);
  const [options, setOptions] = useState<AudioSettings>();
  const [devices, setDevices] = useState<{ id: string; name: string }[]>([]);
  const [error, setError] = useState("");
  const consentDialog = useRef<HTMLDialogElement>(null);
  const [consent, setConsent] = useState<Consent>();
  const [busy, setBusy] = useState(false);
  const [target, setTarget] = useState("");
  const [refresh, setRefresh] = useState(0);
  const [limits, setLimits] = useState<Limits>();
  const [limitsSaved, setLimitsSaved] = useState(false);
  const paused = live.phase === "paused";
  const source = options?.source;
  const microphone = source === "microphone";
  const application = source === "application";
  const applicationListMode = application && (active ? "active" : options?.editing ? "edit" : "idle");
  const selectedAvailable = devices.some((device) => device.id === options?.device);
  const canStart = !active && !busy && options && !options.editing && (!application || selectedAvailable);
  useEffect(() => {
    void invoke<AudioSettings>("audio_options")
      .then(setOptions)
      .catch((e) => setError(errorText(e)));
    void invoke<{ config: { targetLanguage: string } }>("cloud_settings")
      .then((s) => setTarget(s.config.targetLanguage))
      .catch((e) => setError(errorText(e)));
    void invoke<Limits>("session_limits")
      .then(setLimits)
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
  }, [source, refresh, applicationListMode]);
  function changeAudioSettings(update: () => Promise<AudioSettings>) {
    void run(async () => {
      setBusy(true);
      try {
        setOptions(await update());
      } catch (e) {
        if (typeof e === "object" && e !== null && "code" in e && e.code === "Storage") {
          throw new Error("无法写入音频设置，请检查本机存储后重试。");
        }
        throw e;
      } finally { setBusy(false); }
    });
  }
  function updateAudio(editing: boolean) {
    changeAudioSettings(() => invoke<AudioSettings>("edit_audio", { editing }));
  }
  function saveAudio() {
    if (!options) return;
    changeAudioSettings(async () => {
      const { source, device, threshold, gate } = options;
      await invoke("save_audio", { options: { source, device, threshold, gate } });
      return { source, device, threshold, gate, editing: false };
    });
  }
  function action(action: string, confirmed?: Consent) {
    void run(async () => {
      setBusy(true);
      try {
        if (action === "start" && !confirmed) {
          const status = await invoke<{ scope: Consent; required: boolean }>("consent_status");
          if (status.required && consentDialog.current) {
            setConsent(status.scope);
            consentDialog.current.showModal();
            return;
          }
        }
        await invoke("live_action", { action, consent: confirmed });
      } finally { setBusy(false); }
    });
  }
  function saveLimits() {
    if (!limits) return;
    void run(async () => {
      setBusy(true);
      try {
        await invoke("save_session_limits", { limits });
        setLimitsSaved(true);
      } finally {
        setBusy(false);
      }
    });
  }
  return (
    <>
      <section className="card">
        <h3>音频输入</h3>
        <fieldset disabled={active || busy || !options?.editing}>
          <label>
            音频来源
            <select value={source ?? "system"} onChange={(e) => {
              if (!options) return;
              setOptions({ ...options, source: e.target.value as Options["source"], device: "" });
            }}>
              <option value="system">系统声音</option>
              <option value="application">系统声音 · 指定应用</option>
              <option value="microphone">麦克风</option>
            </select>
          </label>
          <label>
            {application ? "目标应用" : microphone ? "麦克风设备" : "播放设备"}
            <select
              value={options?.device ?? ""}
              onChange={(e) =>
                options && setOptions({ ...options, device: e.target.value })
              }
            >
              {application ? (
                <option value="" disabled>请选择运行中的应用</option>
              ) : (
                <option value="">Windows 默认{microphone ? "麦克风" : "播放设备"}</option>
              )}
              {options?.device && !selectedAvailable && (
                <option value={options.device} disabled>
                  {application ? "已选应用不在列表中，请刷新或重新选择" : "已选设备暂不可用"}
                </option>
              )}
              {devices.map((d) => (
                <option key={d.id} value={d.id}>
                  {d.name}
                </option>
              ))}
            </select>
          </label>
          <button onClick={() => setRefresh((value) => value + 1)}>
            {application ? "刷新应用" : "刷新设备"}
          </button>
          {application && (
            <p className="muted">
              采集所选进程和子进程的声音。同名时优先选择未标记「后台音频」的进程。
              浏览器可能包含多个标签页。应用重启后需重新选择。
            </p>
          )}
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
        <div className="button-row">
          {options?.editing ? (
            <>
              <button disabled={active || busy || (application && !selectedAvailable)} onClick={saveAudio}>保存音频设置</button>
              <button disabled={active || busy} onClick={() => updateAudio(false)}>放弃修改，使用上次设置</button>
            </>
          ) : (
            <button disabled={active || busy || !options} onClick={() => updateAudio(true)}>更改音频设置</button>
          )}
        </div>
        {options?.editing && <p role="status">音频设置待确认。保存或放弃修改后，才能从页面、托盘或快捷键启动。</p>}
        <p>自动识别 → {target || "…"}　·　16 kHz 单声道</p>
        <p>实际音频输入 {live.activeInput
          ? `${audioSourceLabels[live.activeInput.source]} · ${live.activeInput.device.name}`
          : "未打开设备"}</p>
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
          {live.phase === "monitor"
            ? "本地电平测试不计入云用量"
            : live.usage
              ? `百炼累计返回用量 · 输入 ${live.usage.inputTokens} · 输出 ${live.usage.outputTokens} · 合计 ${live.usage.totalTokens} tokens`
              : "等待百炼返回用量"}
          {live.phase !== "monitor" &&
            live.connections > 0 &&
            ` · 已建立 ${live.connections} 次连接`}
        </p>
        {error && <p role="alert">{error}</p>}
        <dialog ref={consentDialog} className="privacy-dialog" aria-labelledby="privacy-title">
          <h2 id="privacy-title">确认音频处理</h2>
          <p>开始后将{consent?.application
            ? `「${consent.application.name}」及其子进程的声音`
            : consent?.source === "microphone" ? "麦克风音频" : "系统声音"}发送至阿里云百炼进行实时翻译，可能产生费用。</p>
          <p className="muted">工作空间 {consent?.host}</p>
          <p>原始音频在内存中处理。字幕历史默认关闭，可在 History 开启。暂停或停止会结束音频发送。网络恢复时会自动重连，休眠恢复后需要手动开始。</p>
          <div className="button-row">
            <button onClick={() => consentDialog.current?.close()}>取消</button>
            <button className="primary" disabled={busy || !consent} onClick={() => {
              if (!consent) return;
              consentDialog.current?.close();
              action("start", consent);
            }}>同意并开始</button>
          </div>
        </dialog>
        <div className="button-row">
          <button
            className="primary"
            disabled={!canStart}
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
            disabled={!canStart || paused}
            onClick={() => action("monitor")}
          >
            仅测试电平
          </button>
        </div>
      </section>
      <section className="card">
        <h3>用量提醒与会话上限</h3>
        <form
          onSubmit={(event) => {
            event.preventDefault();
            saveLimits();
          }}
        >
          <fieldset disabled={active || paused || busy || !limits}>
            <label>
              时长上限（分钟）
              <input
                type="number"
                min="0"
                max="1440"
                step="1"
                value={limits?.maxMinutes ?? 0}
                onChange={(event) => {
                  if (!limits) return;
                  setLimits({ ...limits, maxMinutes: Number(event.target.value) });
                  setLimitsSaved(false);
                }}
              />
            </label>
            <label>
              Token 上限
              <input
                type="number"
                min="0"
                max="1000000000"
                step="1"
                value={limits?.maxTokens ?? 0}
                onChange={(event) => {
                  if (!limits) return;
                  setLimits({ ...limits, maxTokens: Number(event.target.value) });
                  setLimitsSaved(false);
                }}
              />
            </label>
            <button type="submit">保存会话上限</button>
          </fieldset>
        </form>
        <p className="muted">
          设为 0 即关闭对应上限。翻译运行期间计时，暂停不计时。Token 用量达到
          80% 时提醒。达到任一上限时停止发送音频。Token
          上限按百炼已返回的用量执行，最终用量可能超过设定值。
        </p>
        {limitsSaved && <p role="status">会话上限已保存，下次开始时生效。</p>}
      </section>
      <section className="card">
        <h3>当前字幕</h3>
        <Transcript rows={live.segments} mode={state.overlay.mode} />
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
