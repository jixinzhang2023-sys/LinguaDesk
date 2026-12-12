export interface OverlaySettings {
  visible: boolean;
  locked: boolean;
  opacity: number;
  fontSize: number;
  fontFamily: string;
  lineHeight: number;
  mode: string;
}
export interface Shortcuts {
  toggle: string;
  overlay: string;
  lock: string;
  dashboard: string;
  pause: string;
}
export interface Segment {
  id: string;
  speaker: number | null;
  source: string;
  translation: string;
  sourceFinal: boolean;
  translationFinal: boolean;
}
export type AudioSource = "system" | "microphone";

export interface LiveView {
  usage: { inputTokens: number; outputTokens: number; totalTokens: number } | null;
  budgetNotice: string;
  connections: number;
  status: string;
  phase: string;
  seconds: number;
  level: number;
  connected: boolean;
  microphone: boolean;
  activeInput: { source: AudioSource; device: { id: string; name: string } } | null;
  muted: boolean;
  error: string;
  segments: Segment[];
  frozen: boolean;
}
export interface DesktopState {
  live: LiveView;
  overlay: OverlaySettings;
  shortcuts: Shortcuts;
  theme: string;
  notice: string;
}
