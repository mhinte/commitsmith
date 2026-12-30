/**
 * One global tooltip for the whole page. Native `title` attributes are moved
 * to `data-tip` on first hover, so only this delayed, edge-aware bubble is
 * ever shown. Position is set with CSSOM properties (allowed by the CSP, which
 * forbids inline style attributes in markup).
 */
const DELAY_MS = 3000;
const GAP = 8;

let bubble: HTMLDivElement | null = null;
let timer = 0;
let target: Element | null = null;
let installed = false;

function ensureBubble(): HTMLDivElement {
  if (bubble === null) {
    bubble = document.createElement("div");
    bubble.className = "hub-tooltip";
    bubble.setAttribute("role", "tooltip");
    bubble.setAttribute("aria-hidden", "true");
    document.body.append(bubble);
  }
  return bubble;
}

function tipText(element: Element): string {
  const title = element.getAttribute("title");
  if (title) {
    // Move the native title into our bubble; keeping both would show twice.
    if (element.getAttribute("data-tip") !== title) {
      element.setAttribute("data-tip", title);
    }
    element.removeAttribute("title");
    return title;
  }
  return element.getAttribute("data-tip") ?? "";
}

function hide(): void {
  window.clearTimeout(timer);
  timer = 0;
  target = null;
  if (bubble !== null) {
    bubble.classList.remove("visible");
    bubble.setAttribute("aria-hidden", "true");
  }
}

function place(element: Element): void {
  const el = ensureBubble();
  const text = tipText(element);
  if (!text) {
    hide();
    return;
  }
  el.textContent = text;
  el.classList.add("visible");
  el.setAttribute("aria-hidden", "false");
  const box = element.getBoundingClientRect();
  const width = el.offsetWidth;
  const height = el.offsetHeight;
  let top = box.bottom + GAP;
  if (top + height > window.innerHeight - GAP) {
    top = box.top - height - GAP;
  }
  top = Math.max(GAP, Math.min(top, window.innerHeight - height - GAP));
  const left = Math.max(
    GAP,
    Math.min(box.left + box.width / 2 - width / 2, window.innerWidth - width - GAP),
  );
  el.style.left = `${Math.round(left)}px`;
  el.style.top = `${Math.round(top)}px`;
}

function schedule(element: Element, delay: number): void {
  if (target === element && timer !== 0) {
    return;
  }
  window.clearTimeout(timer);
  target = element;
  if (!tipText(element)) {
    target = null;
    return;
  }
  timer = window.setTimeout(() => {
    timer = 0;
    if (target === element && document.contains(element)) {
      place(element);
    }
  }, delay);
}

function closestTip(node: EventTarget | null): Element | null {
  if (!(node instanceof Element)) {
    return null;
  }
  return node.closest("[data-tip], [title]");
}

export function installTooltips(): () => void {
  if (installed) {
    return () => undefined;
  }
  installed = true;

  const onOver = (event: MouseEvent) => {
    const element = closestTip(event.target);
    if (element) {
      schedule(element, DELAY_MS);
    }
  };
  const onOut = (event: MouseEvent) => {
    const element = closestTip(event.target);
    if (!element) {
      return;
    }
    const next = event.relatedTarget;
    if (!(next instanceof Node) || !element.contains(next)) {
      hide();
    }
  };
  const onFocus = (event: FocusEvent) => {
    const element = closestTip(event.target);
    if (element) {
      schedule(element, 0);
    }
  };
  const onBlur = () => hide();
  const onScroll = () => hide();
  const onKey = (event: KeyboardEvent) => {
    if (event.key === "Escape") {
      hide();
    }
  };

  document.addEventListener("mouseover", onOver);
  document.addEventListener("mouseout", onOut);
  document.addEventListener("focusin", onFocus);
  document.addEventListener("focusout", onBlur);
  document.addEventListener("scroll", onScroll, true);
  document.addEventListener("keydown", onKey);

  return () => {
    installed = false;
    hide();
    document.removeEventListener("mouseover", onOver);
    document.removeEventListener("mouseout", onOut);
    document.removeEventListener("focusin", onFocus);
    document.removeEventListener("focusout", onBlur);
    document.removeEventListener("scroll", onScroll, true);
    document.removeEventListener("keydown", onKey);
    bubble?.remove();
    bubble = null;
  };
}
