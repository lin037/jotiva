import { bindLabel, type Label } from "../i18n";
import { button, element } from "./dom";

export function tabs<T extends string>(id: string, label: Label,
  entries: readonly (readonly [T, Label, HTMLElement])[], initial: T,
  change: (value: T) => unknown, className?: string) {
  const list = element("div", className);
  list.id = id;
  list.setAttribute("role", "tablist");
  bindLabel(list, "aria-label", label);
  let active = initial;
  const panels = new Set(entries.map(([, , panel]) => panel));
  const controls = entries.map(([value, name, panel]) => {
    const tab = button(name, () => {
      if (value === active) return;
      select(value);
      return change(value);
    });
    tab.id = `${id}-${value}`;
    tab.setAttribute("role", "tab");
    panel.id ||= `${id}-panel-${value}`;
    panel.setAttribute("role", "tabpanel");
    tab.setAttribute("aria-controls", panel.id);
    return tab;
  });
  function select(value: T) {
    const current = entries.findIndex(([key]) => key === value);
    if (current < 0) return;
    active = value;
    for (const [index, tab] of controls.entries()) {
      tab.setAttribute("aria-selected", String(index === current));
      tab.tabIndex = index === current ? 0 : -1;
    }
    const panel = entries[current][2];
    for (const item of panels) item.hidden = item !== panel;
    panel.setAttribute("aria-labelledby", controls[current].id);
  }
  list.append(...controls);
  list.addEventListener("keydown", event => {
    if (event.isComposing || event.metaKey || event.ctrlKey || event.altKey || event.shiftKey) return;
    const index = controls.indexOf(event.target as HTMLButtonElement);
    if (index < 0 || !["ArrowLeft", "ArrowRight", "Home", "End"].includes(event.key)) return;
    event.preventDefault();
    const next = event.key === "Home" ? 0 : event.key === "End" ? controls.length - 1
      : (index + (event.key === "ArrowRight" ? 1 : -1) + controls.length) % controls.length;
    controls[next].focus();
    controls[next].click();
  });
  select(initial);
  return { list, controls, select };
}
