// The brand mark: the smith's half of the name — a commit graph (hollow
// parent node, bend, filled child node) being forged, a hammer striking the
// filled node with sparks flying. One geometry for the top bar and the
// favicon; colours come from the theme tokens, so the mark follows light and
// dark.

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
      d: "M14 45 H22 a8 8 0 0 0 8 -8 V33 a8 8 0 0 1 8 -8 H38",
      fill: "none",
      stroke: "var(--accent)",
      "stroke-width": "4.5",
      "stroke-linecap": "round",
      "stroke-linejoin": "round",
    }),
    svg("circle", { cx: "14", cy: "45", r: "6.5", fill: "none", stroke: "var(--accent)", "stroke-width": "3.6" }),
    svg("circle", { cx: "43", cy: "24", r: "7", fill: "var(--accent)" }),
    svg("path", {
      d: "M34 17 l-3.5 -3.5 M36 13.5 l-1.5 -4",
      fill: "none",
      stroke: "var(--warn)",
      "stroke-width": "2.4",
      "stroke-linecap": "round",
    }),
  );

  const hammer = svg("g", { transform: "translate(44 12) rotate(-28)" });
  hammer.append(
    svg("rect", { x: "-12", y: "-5", width: "24", height: "10", rx: "3", fill: "var(--text)" }),
    svg("rect", { x: "-2.5", y: "5", width: "5", height: "27", rx: "2.5", fill: "var(--warn)" }),
  );
  root.append(hammer);

  box.append(root);
  return box;
}
