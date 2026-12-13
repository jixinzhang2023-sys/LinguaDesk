import { invoke } from "@tauri-apps/api/core";
import { useEffect, useState } from "react";
import { errorText } from "../../stores/desktop";
import { audioSourceLabels, type AudioSource } from "../../types/desktop";

interface Session {
  id: number;
  audioSource: AudioSource;
  targetLanguage: string;
  startedAt: number;
  segmentCount: number;
}
interface Segment {
  itemId: string;
  source: string;
  translation: string;
}
const segmentText = (segment: Segment) =>
  [segment.source, segment.translation].filter(Boolean).join("\n");

export function History() {
  const [enabled, setEnabled] = useState(false);
  const [query, setQuery] = useState("");
  const [sessions, setSessions] = useState<Session[]>([]);
  const [selected, setSelected] = useState<number>();
  const [segments, setSegments] = useState<Segment[]>([]);
  const [deleting, setDeleting] = useState<"all" | "one">();
  const [busy, setBusy] = useState(true);
  const [status, setStatus] = useState("");
  const [error, setError] = useState("");

  useEffect(() => {
    let current = true;
    void Promise.all([
      invoke<boolean>("history_enabled"),
      invoke<Session[]>("history_list", { query: "" }),
    ]).then(([save, rows]) => {
      if (current) {
        setEnabled(save);
        setSessions(rows);
      }
    }).catch((e) => current && setError(errorText(e)))
      .finally(() => current && setBusy(false));
    return () => { current = false; };
  }, []);

  async function run(action: () => Promise<void>) {
    setBusy(true);
    setStatus("");
    setError("");
    try {
      await action();
    } catch (e) {
      setError(errorText(e));
    } finally {
      setBusy(false);
    }
  }
  async function search() {
    setSessions(await invoke("history_list", { query }));
    setSelected(undefined);
    setSegments([]);
  }
  async function copy(text: string) {
    await navigator.clipboard.writeText(text);
    setStatus("已复制");
  }
  async function download(id: number) {
    const result = await invoke<{ srt: string; skipped: number }>("export_history", { id });
    const url = URL.createObjectURL(new Blob([result.srt], { type: "application/x-subrip;charset=utf-8" }));
    const link = document.createElement("a");
    link.href = url;
    link.download = `LinguaDesk-${id}.srt`;
    document.body.append(link);
    link.click();
    link.remove();
    setTimeout(() => URL.revokeObjectURL(url), 1000);
    setStatus(result.skipped ? `已请求下载，跳过 ${result.skipped} 条无可靠时间的字幕` : "已请求下载 SRT");
  }

  return (
    <div className="settings-stack">
      <section className="card">
        <h2>字幕历史</h2>
        <label className="inline-check">
          <input type="checkbox" disabled={busy} checked={enabled} onChange={(e) => {
            const wanted = e.target.checked;
            void run(async () => {
              await invoke("set_history", { enabled: wanted });
              setEnabled(wanted);
            });
          }} />
          保存字幕到此设备
        </label>
        <p className="muted">开启后从下一次连接开始保存最终字幕。关闭会立即停止保存。已保存字幕可在此删除。</p>
        <form className="button-row history-search" onSubmit={(e) => {
          e.preventDefault();
          if (!busy && !deleting) void run(search);
        }}>
          <input aria-label="搜索原文或译文" placeholder="搜索原文或译文" value={query} onChange={(e) => setQuery(e.target.value)} />
          <button disabled={busy || !!deleting}>搜索</button>
          <button type="button" disabled={busy} onClick={() => setDeleting("all")}>清除全部历史</button>
        </form>
        {deleting && (
          <div role="group" aria-label="确认删除">
            <p>{deleting === "all" ? "永久删除此设备上的全部字幕历史？" : "永久删除此会话的字幕？"}</p>
            <div className="button-row">
              <button disabled={busy} onClick={() => void run(async () => {
                if (deleting === "one" && selected === undefined) return;
                await invoke("delete_history", { id: deleting === "all" ? null : selected });
                setDeleting(undefined);
                await search();
                setStatus("已删除");
              })}>确认删除</button>
              <button onClick={() => setDeleting(undefined)}>取消</button>
            </div>
          </div>
        )}
        {status && <p role="status">{status}</p>}
        {error && <p role="alert">{error}</p>}
        {!sessions.length && !busy && <p>没有匹配的会话。</p>}
        <ul className="history-list">
          {sessions.map((session) => (
            <li key={session.id}>
              <button disabled={busy || !!deleting} aria-pressed={selected === session.id} onClick={() => void run(async () => {
                const rows = await invoke<Segment[]>("history_detail", { id: session.id });
                setSelected(session.id);
                setSegments(rows);
              })}>
                {new Date(session.startedAt * 1000).toLocaleString("zh-CN")} · {audioSourceLabels[session.audioSource]} · {session.targetLanguage} · {session.segmentCount} 段
              </button>
            </li>
          ))}
        </ul>
      </section>
      {selected !== undefined && (
        <section className="card">
          <h3>会话字幕</h3>
          <p className="muted">SRT 使用发送给百炼的音频流时间轴。过滤掉的静音不计入该时间轴。</p>
          <div className="button-row">
            <button disabled={busy || !segments.length} onClick={() => void run(() => copy(segments.map(segmentText).join("\n\n")))}>复制整段</button>
            <button disabled={busy || !segments.length} onClick={() => void run(() => download(selected))}>导出 SRT</button>
            <button disabled={busy || !!deleting} onClick={() => setDeleting("one")}>删除会话</button>
          </div>
          {segments.map((segment) => (
            <div key={segment.itemId} className="subtitle-row history-segment">
              {segment.source && <p>{segment.source}</p>}
              {segment.translation && <p>{segment.translation}</p>}
              <button disabled={busy} onClick={() => void run(() => copy(segmentText(segment)))}>复制此条</button>
            </div>
          ))}
        </section>
      )}
    </div>
  );
}
