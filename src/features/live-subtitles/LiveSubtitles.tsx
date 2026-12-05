import { SessionControls } from "./SessionControls";
import {
  OverlayControls,
  type ControlsProps,
} from "../../components/OverlayControls";
export function LiveSubtitles(props: ControlsProps) {
  return (
    <div className="grid live-grid">
      <div>
        <SessionControls {...props} />
      </div>
      <OverlayControls {...props} />
    </div>
  );
}
