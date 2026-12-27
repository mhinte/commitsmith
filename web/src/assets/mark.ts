// The brand mark: a commit graph — the parent node (hollow), a bend up to the
// child node (filled, like a made commit) and a small diamond spark on top.
// One geometry for the top bar, the empty-state card and the sidebar; colours
// come from the theme tokens, so the mark follows light and dark.

const SVG_NS = "http://www.w3.org/2000/svg";

function svg(tag: string, attrs: Record<string, string>): SVGElement {
  const element = document.createElementNS(SVG_NS, tag);
  for (const [name, value] of Object.entries(attrs)) {
    element.setAttribute(name, value);
  }
  return element;
}

/**
 * The mark as an element, `size` px square. Built node by node — no markup
 * string and no innerHTML, so it stays inside the CSP rules.
 */
export function logoMark(size: number, className = "logo-mark"): HTMLElement {
  const box = document.createElement("span");
  box.className = className;
  box.setAttribute("aria-hidden", "true");
  box.style.setProperty("--mark-size", `${size}px`);

  const root = svg("svg", { viewBox: "0 0 64 64", width: "100%", height: "100%", focusable: "false" });
  root.append(
    svg("path", {
      d: "M17 42 H27 a8 8 0 0 0 8 -8 V30 a8 8 0 0 1 8 -8 H47",
      fill: "none",
      stroke: "var(--accent)",
      "stroke-width": "4.5",
      "stroke-linecap": "round",
      "stroke-linejoin": "round",
    }),
    svg("circle", { cx: "17", cy: "42", r: "6.5", fill: "none", stroke: "var(--accent)", "stroke-width": "4" }),
    svg("circle", { cx: "47", cy: "22", r: "7", fill: "var(--accent)" }),
    svg("path", { d: "M32 8 l4 4 l-4 4 l-4 -4 z", fill: "var(--warn)" }),
  );
  box.append(root);
  return box;
}
