import type { Segment } from "../types/desktop";
export const phaseLabel: Record<string, string> = {
  "": "未开始",
  idle: "已停止",
  monitor: "本地电平测试",
  connecting: "连接中",
  reconnecting: "正在重连",
  waiting: "等待音频输入",
  streaming: "正在翻译",
  paused: "已暂停",
  stopping: "正在收尾",
};
export function Transcript({ rows, mode }: { rows: Segment[]; mode: string }) {
  return (
    <>
      {rows.map((row) => (
        <div className="subtitle-row" key={row.id}>
          {mode !== "translation" && row.source && (
            <p lang="auto" className={row.sourceFinal ? "" : "partial"}>
              {row.source}
            </p>
          )}
          {mode !== "source" && row.translation && (
            <p className={row.translationFinal ? "" : "partial"}>
              {row.translation}
            </p>
          )}
        </div>
      ))}
    </>
  );
}
