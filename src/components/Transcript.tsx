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
export function Transcript({
  rows,
  mode,
  latestOnly = false,
}: {
  rows: Segment[];
  mode: string;
  latestOnly?: boolean;
}) {
  let previousConnection: string | undefined;
  let previousSpeaker: number | null = null;
  const visibleRows = rows.flatMap((row) => {
    const source = mode === "translation" ? "" : row.source;
    const translation = mode === "source" ? "" : row.translation;
    if (!source && !translation) return [];

    // The live backend prefixes each row ID with its cloud connection number.
    const connection = row.id.split(":", 1)[0];
    if (connection !== previousConnection) {
      previousConnection = connection;
      previousSpeaker = null;
    }
    const speaker = row.speaker;
    const showSpeaker = speaker != null && speaker !== previousSpeaker;
    if (speaker != null) previousSpeaker = speaker;
    return [{ row, source, translation, showSpeaker }];
  });

  if (!visibleRows.length) return <p>尚无字幕</p>;
  return (
    <>
      {(latestOnly ? visibleRows.slice(-1) : visibleRows).map(
        ({ row, source, translation, showSpeaker }) => {
          const label = showSpeaker && (
            <span className="speaker-label">说话人 {row.speaker}</span>
          );
          return (
            <div className="subtitle-row" key={row.id}>
              {source && (
                <p lang="auto" className={row.sourceFinal ? "" : "partial"}>
                  {label}
                  {source}
                </p>
              )}
              {translation && (
                <p className={row.translationFinal ? "" : "partial"}>
                  {!source && label}
                  {translation}
                </p>
              )}
            </div>
          );
        },
      )}
    </>
  );
}
