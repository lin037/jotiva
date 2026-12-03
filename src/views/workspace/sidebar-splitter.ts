import { bindLabel, type Label, localized } from "../../i18n";
import { element } from "../../ui/dom";

export function sidebarSplitter(container: HTMLElement, options: {
  label: Label;
  controls: string;
  storageKey: string;
  defaultShare: number;
  prepare?: (delta: number) => boolean;
}) {
  const handle = element("div", "sidebar-splitter");
  handle.tabIndex = 0;
  handle.setAttribute("role", "separator");
  handle.setAttribute("aria-orientation", "horizontal");
  handle.setAttribute("aria-controls", options.controls);
  handle.setAttribute("aria-valuemin", "15");
  handle.setAttribute("aria-valuemax", "85");
  bindLabel(handle, "aria-label", options.label);
  bindLabel(handle, "title", localized("上下拖动调整高度"));

  let share = options.defaultShare;
  function setShare(value: number) {
    share = Math.min(85, Math.max(15, Math.round(value)));
    container.style.setProperty("--split-before", String(share));
    container.style.setProperty("--split-after", String(100 - share));
    handle.setAttribute("aria-valuenow", String(share));
  }
  setShare(Number(localStorage.getItem(options.storageKey)) || options.defaultShare);
  const save = () => localStorage.setItem(options.storageKey, String(share));

  function measure() {
    const before = handle.previousElementSibling?.getBoundingClientRect().height ?? 0;
    const after = handle.nextElementSibling?.getBoundingClientRect().height ?? 0;
    const height = before + after;
    return { height, startShare: height ? before * 100 / height : share };
  }

  let drag: { pointer: number; y: number; height: number; startShare: number; moved: boolean } | undefined;
  handle.addEventListener("pointerdown", event => {
    if (!event.isPrimary || event.button !== 0) return;
    event.preventDefault();
    handle.focus({ preventScroll: true });
    const bounds = measure();
    if (!bounds.height) return;
    drag = { pointer: event.pointerId, y: event.clientY, ...bounds, moved: false };
    handle.setPointerCapture(event.pointerId);
  });
  handle.addEventListener("pointermove", event => {
    if (drag?.pointer !== event.pointerId) return;
    const delta = event.clientY - drag.y;
    if (!drag.moved && (Math.abs(delta) < 3 || options.prepare?.(delta) === false)) return;
    drag.moved = true;
    setShare(drag.startShare + delta * 100 / drag.height);
  });
  handle.addEventListener("lostpointercapture", () => {
    if (drag?.moved) save();
    drag = undefined;
  });
  handle.addEventListener("keydown", event => {
    if (!["ArrowUp", "ArrowDown", "Home"].includes(event.key)) return;
    event.preventDefault();
    if (event.key === "Home") {
      setShare(options.defaultShare);
    } else {
      const delta = event.key === "ArrowDown" ? 5 : -5;
      const { startShare } = measure();
      if (options.prepare?.(delta) === false) return;
      setShare(startShare + delta);
    }
    save();
  });
  return handle;
}
