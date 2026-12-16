import { phaseLabel } from "../../components/Transcript";
import { audioSourceLabels, type LiveView } from "../../types/desktop";
import { ArrowUpRight, AudioLines, Monitor, ShieldCheck } from "lucide-react";
export function Dashboard({
  navigate,
  live,
}: {
  live: LiveView;
  navigate: (page: string) => void;
}) {
  return (
    <>
      <section className="hero">
        <span className="eyebrow">YOUR DESKTOP, IN YOUR LANGUAGE</span>
        <h2>让语言，不再成为距离。</h2>
        <p>为视频、会议与游戏打造的桌面双语字幕。</p>
        <button className="primary" onClick={() => navigate("Live Subtitles")}>
          <AudioLines size={18} />
          开始实时翻译
        </button>
        <p className="muted">可前往设置验证百炼连接</p>
        <div className="hero-orb">
          <AudioLines size={90} strokeWidth={1} />
        </div>
      </section>
      <div className="grid three">
        <section className="card metric">
          <Monitor />
          <span>音频来源</span>
          <strong>{live.activeInput ? audioSourceLabels[live.activeInput.source] : "未打开设备"}</strong>
          {live.activeInput && <small>{live.activeInput.device.name}{live.muted ? " · 已静音" : ""}</small>}
        </section>
        <section className="card metric">
          <AudioLines />
          <span>云端连接</span>
          <strong>{live.connected ? "已连接" : "未连接"}</strong>
          <small>Qwen LiveTranslate 3.8</small>
        </section>
        <section className="card metric">
          <ShieldCheck />
          <span>隐私状态</span>
          <strong>{phaseLabel[live.phase]}</strong>
          <small>原始音频仅在内存中处理</small>
        </section>
      </div>
      <div className="grid two">
        <section className="card">
          <h3>准备你的工作空间</h3>
          <p className="muted">调整字幕样式，设置顺手的快捷键。</p>
          <button onClick={() => navigate("Live Subtitles")}>
            设置悬浮字幕 <ArrowUpRight size={16} />
          </button>
        </section>
        <section className="card">
          <h3>最近会话</h3>
          <p className="muted">当前会话时长 {live.seconds} 秒</p>
          <button onClick={() => navigate("Settings")}>
            查看配置 <ArrowUpRight size={16} />
          </button>
        </section>
      </div>
    </>
  );
}
