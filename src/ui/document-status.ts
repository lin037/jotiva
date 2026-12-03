import { localized } from "../i18n";
import { element } from "./dom";
import "./document-status.css";

export function documentStatus(action?: HTMLElement) {
  const footer = element("footer", "workspace-footer jot-statusbar");
  const metadata = element("div", "workspace-metadata");
  const stats = element("div", "workspace-stats");
  const counter = element("span", "workspace-count");
  const status = element("span", "muted", localized("正在打开…"));
  status.setAttribute("role", "status");
  stats.append(counter, status);
  if (action) {
    action.dataset.statusAction = "";
    status.before(action);
  }
  footer.append(metadata, stats);
  return { footer, metadata, counter, status };
}
