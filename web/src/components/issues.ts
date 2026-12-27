import type { IssueDto } from "../api";
import { h } from "../dom";

/** The composer's lint findings. */
export function issueList(issues: IssueDto[]): HTMLElement {
  if (issues.length === 0) {
    return h("ul", { class: "issues" }, h("li", { class: "sev-info" }, "keine Befunde"));
  }
  return h(
    "ul",
    { class: "issues" },
    ...issues.map((issue) =>
      h(
        "li",
        { class: `sev-${issue.severity}` },
        `${issue.severity} · ${issue.field} · ${issue.message}`,
      ),
    ),
  );
}
