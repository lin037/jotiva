import { bindLabel, type Label } from "../i18n";
import { icon } from "./chrome";
import { element } from "./dom";
import "./help-tip.css";

type HelpEntry = readonly [Label, Label];
type HelpContent = Label | readonly HelpEntry[] | (() => readonly HelpEntry[]);

let nextId = 0;
let closeActive: (() => void) | undefined;

export function withHelp(title: HTMLElement, help: HTMLElement) {
  const heading = element("div", "jot-title-with-help");
  heading.append(title, help);
  return heading;
}

export function helpTip(label: Label, content: HelpContent) {
  const trigger = element("button", "icon-button jot-help-trigger");
  trigger.type = "button";
  trigger.append(icon("help"));
  bindLabel(trigger, "aria-label", label);
  const popover = element("div", "jot-help-popover");
  const popup = hoverPopover(trigger, popover, label, { prepare: () => {
    const value = typeof content === "function" ? content() : content;
    if (typeof value === "string") {
      popover.replaceChildren(element("p", undefined, typeof content === "function" ? content as () => string : value));
    } else {
      const list = element("dl", "jot-help-list");
      list.append(...value.flatMap(([term, detail]) => [
        element("dt", undefined, term), element("dd", undefined, detail),
      ]));
      popover.replaceChildren(list);
    }
  }});
  trigger.addEventListener("click", event => {
    event.preventDefault();
    event.stopPropagation();
    if (popup.pinned) popup.hide();
    else popup.show(true, event.detail === 0);
  });
  return trigger;
}

export function hoverPopover(trigger: HTMLButtonElement, popover: HTMLElement, label: Label, options: {
  placement?: "above" | "below";
  prepare?: () => void;
  onClose?: (dismissed: boolean) => void;
} = {}) {
  popover.popover = "manual";
  popover.setAttribute("role", "dialog");
  popover.id = "jot-help-" + ++nextId;
  popover.tabIndex = -1;
  trigger.dataset.hoverPopover = "";
  trigger.setAttribute("aria-expanded", "false");
  trigger.setAttribute("aria-haspopup", "dialog");
  trigger.setAttribute("aria-controls", popover.id);
  const anchorObserver = new ResizeObserver(place);
  const visibilityObserver = new IntersectionObserver(([entry]) => { if (!entry.isIntersecting) hide(); });
  const open = () => popover.matches(":popover-open");

  let pinned = false;
  let openTimer: number | undefined;
  let closeTimer: number | undefined;
  const clearTimers = () => {
    window.clearTimeout(openTimer);
    window.clearTimeout(closeTimer);
    openTimer = closeTimer = undefined;
  };

  function place() {
    if (!open()) return;
    if (!trigger.isConnected || trigger.getClientRects().length === 0) { hide(); return; }
    const anchor = trigger.getBoundingClientRect();
    const gap = 6;
    const below = anchor.bottom + gap;
    const above = options.placement === "above";
    if (options.placement) {
      const available = above ? anchor.top - gap : innerHeight - below;
      popover.style.maxBlockSize = Math.max(0, available - gap) + "px";
    }
    const box = popover.getBoundingClientRect();
    const left = above ? anchor.left + (anchor.width - box.width) / 2 : anchor.left;
    const x = Math.max(gap, Math.min(innerWidth - box.width - gap, left));
    const fitsBelow = below + box.height + gap <= innerHeight;
    const y = above || (!options.placement && !fitsBelow) ? anchor.top - box.height - gap : below;
    popover.style.left = x + "px";
    popover.style.top = Math.max(gap, Math.min(innerHeight - box.height - gap, y)) + "px";
  }

  function show(pin = false, focus = false) {
    clearTimers();
    if (!trigger.isConnected) { hide(); return; }
    if (closeActive !== hide) closeActive?.();
    closeActive = hide;
    pinned ||= pin;
    options.prepare?.();
    const host = trigger.closest("dialog[open], :popover-open") ?? document.body;
    if (popover.parentElement !== host) host.append(popover);
    if (!open()) {
      // Closed popovers are detached, so their labels miss live language updates.
      bindLabel(popover, "aria-label", label);
      popover.showPopover();
      document.addEventListener("pointerdown", onOutside, true);
      document.addEventListener("focusin", onFocus, true);
      document.addEventListener("keydown", onKeydown, true);
      window.addEventListener("resize", place);
      window.addEventListener("scroll", onScroll, true);
      anchorObserver.observe(trigger);
      anchorObserver.observe(popover);
      visibilityObserver.observe(trigger);
    }
    trigger.setAttribute("aria-expanded", "true");
    place();
    if (focus && open()) popover.focus({ preventScroll: true });
  }

  function hide(dismissed = true) {
    clearTimers();
    pinned = false;
    if (closeActive === hide) closeActive = undefined;
    anchorObserver.disconnect();
    visibilityObserver.disconnect();
    const wasOpen = open();
    if (wasOpen) popover.hidePopover();
    if (popover.isConnected) popover.remove();
    trigger.setAttribute("aria-expanded", "false");
    document.removeEventListener("pointerdown", onOutside, true);
    document.removeEventListener("focusin", onFocus, true);
    document.removeEventListener("keydown", onKeydown, true);
    window.removeEventListener("resize", place);
    window.removeEventListener("scroll", onScroll, true);
    if (wasOpen) options.onClose?.(dismissed);
  }

  function onScroll(event: Event) {
    if (!(event.target instanceof Node && popover.contains(event.target))) place();
  }

  function onOutside(event: PointerEvent) {
    const target = event.target as Node | null;
    if (!target || (!trigger.contains(target) && !popover.contains(target))) hide();
  }

  function onFocus(event: FocusEvent) {
    if (pinned && event.target instanceof Node && !trigger.contains(event.target) && !popover.contains(event.target)) hide();
  }

  function onKeydown(event: KeyboardEvent) {
    if (event.key === "Escape") {
      event.preventDefault();
      event.stopPropagation();
      const restoreFocus = pinned || popover.contains(document.activeElement);
      hide();
      if (restoreFocus) trigger.focus({ preventScroll: true });
    }
  }

  function scheduleClose() {
    if (pinned) return;
    clearTimers();
    closeTimer = window.setTimeout(() => hide(false), 150);
  }

  trigger.addEventListener("pointerenter", event => {
    if (event.pointerType === "touch") return;
    clearTimers();
    if (!open()) openTimer = window.setTimeout(show, 120);
  });
  trigger.addEventListener("pointerleave", scheduleClose);
  popover.addEventListener("pointerenter", clearTimers);
  popover.addEventListener("pointerleave", scheduleClose);

  return { open, show, hide, place, get pinned() { return pinned; } };
}
