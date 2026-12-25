import { h } from "./dom";
import { T } from "./text";

export type Edge = {
  key: string;
  label: string;
  min: number;
  max: number;
  /** What has to stay free for the page beside it. */
  rest: number;
  /** The width with icons only. Nothing stands between it and `min`. */
  icons?: number;
};

const STEP = 16;

/** The width a column gets when it is pulled to `want`. */
export function fit(e: Edge, want: number, room: number): number {
  if (e.icons !== undefined && want < (e.icons + e.min) / 2) return e.icons;
  return Math.round(Math.max(e.min, Math.min(want, e.max, room - e.rest)));
}

/** The width after an arrow key. */
export function next(e: Edge, width: number, by: number, room: number): number {
  if (e.icons !== undefined && by < 0 && width <= e.min) return e.icons;
  if (by > 0 && width < e.min) return e.min;
  return fit(e, Math.max(width + by, e.min), room);
}

const variable = (key: string) => `--${key}-w`;
const root = document.documentElement;

function put(e: Edge, width: number | null): void {
  if (width === null) {
    root.style.removeProperty(variable(e.key));
    localStorage.removeItem(`wisply.width.${e.key}`);
  } else {
    root.style.setProperty(variable(e.key), `${width}px`);
    localStorage.setItem(`wisply.width.${e.key}`, String(width));
  }
}

/** The handle on the right edge of a column: drag it or use the arrow keys, a double click gives the usual width. */
export function grip(column: HTMLElement, e: Edge): HTMLElement {
  const saved = Number(localStorage.getItem(`wisply.width.${e.key}`));
  if (saved > 0) put(e, saved);
  const width = () => column.getBoundingClientRect().width;
  const room = () => column.parentElement?.clientWidth ?? window.innerWidth;
  const told = () => bar.setAttribute("aria-valuenow", String(Math.round(width())));
  const bar = h("div", {
    class: "grip",
    role: "separator",
    tabindex: "0",
    title: T.grip,
    "aria-label": e.label,
    "aria-orientation": "vertical",
    "aria-valuemin": e.icons ?? e.min,
    "aria-valuemax": e.max,
    ondblclick: () => (put(e, null), told()),
    onfocus: told,
  });
  bar.addEventListener("pointerdown", (down) => {
    if (down.button !== 0) return;
    down.preventDefault();
    bar.setPointerCapture(down.pointerId);
    const from = width() - down.clientX;
    root.classList.add("gripped");
    const move = (m: PointerEvent) => put(e, fit(e, from + m.clientX, room()));
    const end = () => {
      bar.removeEventListener("pointermove", move);
      root.classList.remove("gripped");
      told();
    };
    bar.addEventListener("pointermove", move);
    bar.addEventListener("lostpointercapture", end, { once: true });
  });
  bar.addEventListener("keydown", (k) => {
    const by = k.key === "ArrowLeft" ? -STEP : k.key === "ArrowRight" ? STEP : 0;
    if (!by || k.altKey || k.ctrlKey) return;
    k.preventDefault();
    put(e, next(e, width(), by, room()));
    told();
  });
  return bar;
}
