import { OverlayTranscript } from "../components/OverlayTranscript";
import { phaseLabel } from "../components/Transcript";
import { useEffect, useState } from "react";
import {
  LayoutDashboard,
  Captions,
  History as HistoryIcon,
  Settings as SettingsIcon,
  AudioLines,
  Keyboard,
} from "lucide-react";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { useDesktop } from "../hooks/useDesktop";
import { Dashboard } from "../features/dashboard/Dashboard";
import { LiveSubtitles } from "../features/live-subtitles/LiveSubtitles";
import { History } from "../features/history/History";
import { Settings } from "../features/settings/Settings";
import { TypingPage } from "../features/typing/TypingPage";
import { Composer } from "../features/typing/Composer";
const isOverlay =
  new URLSearchParams(location.search).get("window") === "overlay";
const navigation = [
  { name: "Dashboard", label: "总览", icon: LayoutDashboard },
  { name: "Live Subtitles", label: "实时字幕", icon: Captions },
  { name: "Typing", label: "打字翻译", icon: Keyboard },
  { name: "History", label: "历史记录", icon: HistoryIcon },
  { name: "Settings", label: "设置", icon: SettingsIcon },
];
export function App() {
  const params = new URLSearchParams(location.search);
  if (params.get("window") === "composer")
    return <Composer id={Number(params.get("id"))} />;
  return <DesktopApp />;
}
function DesktopApp() {
  const { state, error, run } = useDesktop();
  const [page, setPage] = useState("Dashboard");
  useEffect(() => {
    document.documentElement.dataset.theme = state?.theme ?? "system";
    document.documentElement.classList.toggle("overlay-root", isOverlay);
  }, [state?.theme]);
  if (isOverlay)
    return (
      <main
        className="subtitle-overlay"
        style={{
          background: `rgba(16, 22, 33, ${state?.overlay.opacity ?? 0.85})`,
          fontFamily: state?.overlay.fontFamily,
        }}
        onPointerDown={(e) => {
          if (e.button === 0 && state && !state.overlay.locked)
            void run(() => getCurrentWindow().startDragging());
        }}
      >
        <OverlayTranscript state={state} error={error} />
        {state && !state.overlay.locked && (
          <span
            className="resize-handle"
            role="button"
            aria-label="调整窗口大小"
            onPointerDown={(e) => {
              e.stopPropagation();
              void run(() =>
                getCurrentWindow().startResizeDragging("SouthEast"),
              );
            }}
          >
            ◢
          </span>
        )}
      </main>
    );
  return (
    <div className="shell">
      <aside>
        <div className="brand">
          <div className="brand-mark">
            <AudioLines size={24} />
          </div>
          <div>
            LinguaDesk<small>桌面语音与打字翻译</small>
          </div>
        </div>
        <nav>
          {navigation.map(({ name, label, icon: Icon }) => (
            <button
              key={name}
              className={page === name ? "nav-item active" : "nav-item"}
              onClick={() => setPage(name)}
            >
              <Icon size={19} />
              <span>
                {name}
                <small>{label}</small>
              </span>
            </button>
          ))}
        </nav>
        <div className="sidebar-footer">
          <span className="status-dot" /> 桌面就绪
          <small>实时字幕 · 打字翻译</small>
        </div>
      </aside>
      <main className="main-content">
        <header>
          <div>
            <span className="eyebrow">LINGUADESK WORKSPACE</span>
            <h1>{page}</h1>
          </div>
          <span className="connection">
            <span className="status-dot neutral" />
            字幕 · {phaseLabel[state?.live.phase ?? ""]}
          </span>
        </header>
        {error && (
          <div className="notice error" role="alert">
            {error}
          </div>
        )}
        {state?.live.budgetNotice && (
          <div className="notice" role="status">
            {state.live.budgetNotice}
          </div>
        )}
        {state?.notice && (
          <div className="notice" role="status">
            {state.notice}
          </div>
        )}
        {!state ? (
          <section className="card">
            <h3>正在读取桌面设置</h3>
            <p>请通过 Tauri 桌面窗口运行；浏览器预览无法使用系统功能。</p>
          </section>
        ) : page === "Dashboard" ? (
          <Dashboard navigate={setPage} live={state.live} />
        ) : page === "Live Subtitles" ? (
          <LiveSubtitles state={state} run={run} />
        ) : page === "History" ? (
          <History />
        ) : page === "Typing" ? (
          <TypingPage
            shortcut={state.shortcuts.typing}
            settings={(hotkey) => {
              setPage("Settings");
              requestAnimationFrame(() => {
                if (hotkey) document.getElementById("typing-shortcut")?.focus();
                else window.scrollTo(0, 0);
              });
            }}
          />
        ) : (
          <Settings state={state} run={run} />
        )}
      </main>
    </div>
  );
}
