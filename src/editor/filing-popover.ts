import { bindLabel, localized, t, type Label } from "../i18n";
import { button, element } from "../ui/dom";
import { hoverPopover } from "../ui/help-tip";
import "./filing-popover.css";
import "../ui/progress-sweep.css";

export function filingPopover(start: (focus: boolean) => Promise<void>, onDismiss: () => void) {
  let available = true;
  const trigger = button(localized("AI 智能归档"), event => {
    if (available) return start(event.detail === 0);
    close(true);
  }, "workspace-move jot-filing-trigger jot-progress-sweep");
  const panel = element("div", "jot-help-popover jot-filing-popover");

  const idle = localized("点击获取归档建议。");
  const title = element("p", "jot-filing-title", idle);
  title.setAttribute("aria-live", "polite");
  const detail = element("p", "muted jot-filing-detail");
  const actions = element("div", "jot-filing-actions");
  detail.hidden = actions.hidden = true;
  panel.append(title, detail, actions);
  const popup = hoverPopover(trigger, panel, localized("AI 智能归档"), {
    placement: "above",
    onClose(dismissed) {
      trigger.hidden = !available;
      if (dismissed) {
        onDismiss();
        show(idle);
      }
    },
  });

  function show(label: Label, options: { detail?: Label; actions?: HTMLElement[]; analyzing?: boolean } = {}) {
    const focusWithin = panel.contains(document.activeElement);
    bindLabel(title, "text", label);
    detail.hidden = !options.detail;
    bindLabel(detail, "text", options.detail ?? "");
    actions.replaceChildren(...(options.actions ?? []));
    actions.hidden = !options.actions?.length;
    trigger.toggleAttribute("data-progress", options.analyzing === true);
    if (focusWithin) panel.focus({ preventScroll: true });
    popup.place();
  }

  function close(restoreFocus = false) {
    const open = popup.open();
    popup.hide();
    if (!open) show(idle);
    if (restoreFocus && !trigger.hidden) trigger.focus({ preventScroll: true });
  }

  function confirm(folder: string, reason: string | null | undefined, signal: AbortSignal) {
    return new Promise<boolean>(resolve => {
      const cancel = () => resolve(false);
      if (signal.aborted) { cancel(); return; }
      signal.addEventListener("abort", cancel, { once: true });
      show(() => t("AI 建议归入「{folder}」", { folder }), {
        detail: reason || undefined,
        actions: [
          button(localized("取消"), () => close(true)),
          button(localized("确认移动"), () => {
            signal.removeEventListener("abort", cancel);
            resolve(true);
          }, "primary"),
        ],
      });
    });
  }

  return {
    trigger, show, close, confirm,
    open(focus: boolean) { popup.show(true, focus); },
    setAvailable(value: boolean) {
      available = value;
      trigger.hidden = !value && !popup.open();
    },
    dispose() { close(); trigger.remove(); },
  };
}
