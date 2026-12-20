import { useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { errorText } from "../../stores/desktop";

interface Config {
  host: string;
  region: string;
  model: string;
  targetLanguage: string;
}
interface Saved {
  config: Config;
  hasKey: boolean;
}
export function CloudSettings() {
  const [config, setConfig] = useState<Config>();
  const [hasKey, setHasKey] = useState(false);
  const [busy, setBusy] = useState("");
  const [message, setMessage] = useState("");
  useEffect(() => {
    let active = true;
    invoke<Saved>("cloud_settings")
      .then((s) => {
        if (active) {
          setConfig(s.config);
          setHasKey(s.hasKey);
        }
      })
      .catch((e) => {
        if (active) setMessage(errorText(e));
      });
    return () => {
      active = false;
    };
  }, []);
  async function action(name: string, fn: () => Promise<string>) {
    setBusy(name);
    setMessage("");
    try {
      setMessage(await fn());
    } catch (e) {
      setMessage(errorText(e));
    } finally {
      setBusy("");
    }
  }
  if (!config)
    return (
      <section className="card">
        <h3>阿里云百炼</h3>
        <p role="status">{message || "正在读取配置…"}</p>
      </section>
    );
  function update<K extends keyof Config>(k: K, value: Config[K]) {
    setConfig((old) => old && { ...old, [k]: value });
    setMessage("");
  }
  return (
    <section className="card">
      <h3>阿里云百炼</h3>
      <fieldset disabled={!!busy}>
        <div className="grid two">
          <label>
            地域
            <select
              value={config.region}
              onChange={(e) => update("region", e.target.value)}
            >
              <option value="">选择控制台地域</option>
              <option value="cn-beijing">北京</option>
              <option value="ap-southeast-1">新加坡</option>
            </select>
          </label>
          <label>
            字幕目标语言
            <select
              value={config.targetLanguage}
              onChange={(e) => update("targetLanguage", e.target.value)}
            >
              {Object.entries({
                zh: "简体中文",
                en: "英语",
                ja: "日语",
                ko: "韩语",
                de: "德语",
                fr: "法语",
                es: "西班牙语",
              }).map(([k, v]) => (
                <option key={k} value={k}>
                  {v}
                </option>
              ))}
            </select>
          </label>
        </div>
        <label>
          工作空间 API Host
          <input
            value={config.host}
            onChange={(e) => update("host", e.target.value.trim())}
            placeholder="复制控制台 API Host"
          />
        </label>
        <label>
            语音模型
          <input
            value={config.model}
            onChange={(e) => update("model", e.target.value.trim())}
          />
        </label>
        <p>Windows 凭据管理器 · {hasKey ? "已保存 Key" : "待设置 Key"}</p>
        <div className="button-row">
          <button
            onClick={() =>
              void action("key", async () => {
                await invoke("edit_cloud_key");
                const s = await invoke<Saved>("cloud_settings");
                setHasKey(s.hasKey);
                return s.hasKey ? "凭据可用" : "尚未保存凭据";
              })
            }
          >
            设置 API Key
          </button>
          <button
            onClick={() =>
              void action("save", async () => {
                await invoke("save_cloud", { config });
                return "配置已保存";
              })
            }
          >
            保存配置
          </button>
          <button
            className="primary"
            onClick={() =>
              void action("probe", async () => {
                await invoke("test_cloud", { config });
                return "会话配置验证通过，连接已关闭";
              })
            }
          >
            测试语音连接
          </button>
        </div>
      </fieldset>
      <p className="muted">
        测试连接会验证当前表单与百炼授权，音频采集保持关闭。
      </p>
      {busy === "probe" && (
        <button
          onClick={() =>
            void invoke("cancel_probe").catch((e) => setMessage(errorText(e)))
          }
        >
          取消测试
        </button>
      )}
      <span role="status">
        {message || (busy === "probe" ? "正在验证会话…" : "")}
      </span>
    </section>
  );
}
