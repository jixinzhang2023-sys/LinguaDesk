import type { CSSProperties } from "react";
import type { DesktopState, OverlaySettings } from "../types/desktop";
import { phaseLabel, transcriptRows } from "./Transcript";

// Keep line breaks stable between deltas. Advance the start in blocks rather
// than removing one character on every update to a long, unfinished segment.
function displayTail(text: string) {
  const start = Math.floor(text.length / 2048) * 2048 - 4096;
  if (start <= 0) return text;
  const code = text.charCodeAt(start);
  return text.slice(start + Number(code >= 0xdc00 && code <= 0xdfff));
}

function CaptionLane({
  kind,
  text,
  settings,
  previous = false,
}: {
  kind: "source" | "translation";
  text: string;
  settings: OverlaySettings;
  previous?: boolean;
}) {
  const style = {
    "--caption-size": settings.fontSize + "px",
    "--caption-spacing": settings.lineHeight,
    "--caption-limit": settings.mode === "bilingual" ? 3 : 5,
  } as CSSProperties;
  return (
    <div className={`caption-lane caption-${kind}`} style={style}>
      {previous && <span className="caption-previous">上段译文</span>}
      <div className="caption-slice">
        {text ? (
          <p dir="auto">{displayTail(text)}</p>
        ) : (
          <p className="caption-pending">
            {kind === "translation" ? "等待译文…" : "等待原文…"}
          </p>
        )}
      </div>
    </div>
  );
}

export function OverlayTranscript({
  state,
  error,
}: {
  state?: DesktopState;
  error: string;
}) {
  const settings = state?.overlay;
  const mode = settings?.mode ?? "bilingual";
  const rows = transcriptRows(state?.live.segments ?? [], mode);
  const latest = rows.at(-1);
  const previous = rows.at(-2);
  // A new source can arrive before the preceding translation finishes.
  // Clearly mark that translation, and never carry it across speakers or connections.
  const carry =
    mode === "bilingual" &&
    latest &&
    !latest.translation.trim() &&
    previous &&
    previous.connection === latest.connection &&
    previous.row.speaker === latest.row.speaker
      ? previous.translation.trim()
      : "";
  const notice = error || state?.live.budgetNotice;
  return (
    <>
      <div className="overlay-caption">
        {latest?.showSpeaker && (
          <span className="speaker-label">说话人 {latest.row.speaker}</span>
        )}
        {notice ? (
          <span role={error ? "alert" : "status"}>{notice}</span>
        ) : (
          <>
            <span>
              LINGUADESK · {settings?.locked ? "已锁定" : "拖动此处移动窗口"}
            </span>
            <span>{phaseLabel[state?.live.phase ?? ""]}</span>
          </>
        )}
      </div>
      {settings && latest ? (
        <div className="caption-body" data-mode={mode}>
          {mode !== "translation" && (
            <CaptionLane
              kind="source"
              text={latest.source.trim()}
              settings={settings}
            />
          )}
          {mode !== "source" && (
            <CaptionLane
              kind="translation"
              text={carry || latest.translation.trim()}
              previous={!!carry}
              settings={settings}
            />
          )}
        </div>
      ) : (
        <div className="caption-body">尚无字幕</div>
      )}
    </>
  );
}
