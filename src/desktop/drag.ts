import * as api from "../api";
import { report } from "../ui/dom";

export function dragOnMouseDown(region: HTMLElement) {
  region.addEventListener("mousedown", event => {
    if (event.button !== 0 || (event.target as Element).closest("button, input, select, [data-no-drag]")) return;
    event.preventDefault();
    event.stopPropagation();
    const start = {x:event.clientX, y:event.clientY};
    const stop = () => {
      window.removeEventListener("mousemove",move);
      window.removeEventListener("mouseup",stop);
    };
    const move = (next:MouseEvent) => {
      if (!next.buttons) return stop();
      if (Math.hypot(next.clientX-start.x,next.clientY-start.y) < 3) return;
      stop();
      void api.dragWindow().catch(report);
    };
    window.addEventListener("mousemove",move);
    window.addEventListener("mouseup",stop,{once:true});
  });
}
