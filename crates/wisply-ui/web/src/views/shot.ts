import { h, icon, mount } from "../dom";
import { T } from "../text";
import { tips } from "../tips";

export type Point = [number, number];
export type Tool = "pen" | "arrow" | "box" | "text" | "area";
export type Mark = { tool: Tool; color: string; at: Point[]; text?: string };
export type Rect = { x: number; y: number; w: number; h: number };

const KEY = "wisply.shot";
const TOOLS: Record<Tool, string> = { pen: "p", arrow: "a", box: "b", text: "t", area: "c" };
const COLORS = { red: "#ff3b30", yellow: "#ffd60a", green: "#2fe38b", blue: "#3d8bff", white: "#ffffff" } as const;
const LINE = 4;
const HEAD = 20;
const TEXT = 22;
const SHADE = "rgb(0 0 0 / 0.55)";
/** Shorter is a click by accident, not a mark. */
const LEAST = 6;
const W = T.overlay.shot;

/** The part between two corners, no matter which was first, and never beyond the picture. */
export function rectOf([a, b]: Point[], w: number, h: number): Rect {
  const in_ = (n: number, most: number) => Math.max(0, Math.min(most, n));
  const [x, y] = [in_(Math.min(a[0], b[0]), w), in_(Math.min(a[1], b[1]), h)];
  return { x, y, w: in_(Math.max(a[0], b[0]), w) - x, h: in_(Math.max(a[1], b[1]), h) - y };
}

/** What is kept of the picture: the last area that was drawn, or all of it. */
export function cut(marks: Mark[], w: number, h: number): Rect {
  const area = marks.filter((m) => m.tool === "area").at(-1);
  if (!area) return { x: 0, y: 0, w, h };
  const r = rectOf(area.at, w, h);
  return { x: Math.round(r.x), y: Math.round(r.y), w: Math.max(1, Math.round(r.w)), h: Math.max(1, Math.round(r.h)) };
}

/** If a mark is more than a slip of the mouse. The pen may leave a dot. */
export function counts(m: Mark, k: number): boolean {
  if (m.tool === "text") return !!m.text?.trim();
  if (m.tool === "pen") return true;
  const [a, b] = [m.at[0], m.at[m.at.length - 1]];
  const [w, t] = [Math.abs(a[0] - b[0]), Math.abs(a[1] - b[1])];
  return (m.tool === "area" ? Math.min(w, t) : Math.max(w, t)) >= LEAST * k;
}

/** Draws one mark, `k` pixels of the picture are one of the page. */
function paint(c: CanvasRenderingContext2D, m: Mark, k: number): void {
  const [a, b] = [m.at[0], m.at[m.at.length - 1]];
  c.save();
  c.strokeStyle = c.fillStyle = m.color;
  c.lineWidth = LINE * k;
  c.lineCap = c.lineJoin = "round";
  // Seen on a ground of the same colour too.
  c.shadowColor = SHADE;
  c.shadowBlur = 3 * k;
  c.beginPath();
  if (m.tool === "pen") {
    c.moveTo(...a);
    for (let i = 1; i < m.at.length - 1; i++) c.quadraticCurveTo(...m.at[i], (m.at[i][0] + m.at[i + 1][0]) / 2, (m.at[i][1] + m.at[i + 1][1]) / 2);
    c.lineTo(...b);
    c.stroke();
  } else if (m.tool === "arrow") {
    const turn = Math.atan2(b[1] - a[1], b[0] - a[0]);
    const size = Math.min(HEAD * k, Math.hypot(b[0] - a[0], b[1] - a[1]));
    const wing = (by: number): Point => [b[0] - size * Math.cos(turn + by), b[1] - size * Math.sin(turn + by)];
    c.moveTo(...a);
    c.lineTo(...b);
    c.moveTo(...wing(0.5));
    c.lineTo(...b);
    c.lineTo(...wing(-0.5));
    c.stroke();
  } else if (m.tool === "box") {
    c.roundRect(Math.min(a[0], b[0]), Math.min(a[1], b[1]), Math.abs(a[0] - b[0]), Math.abs(a[1] - b[1]), 4 * k);
    c.stroke();
  } else if (m.tool === "text") {
    c.font = `600 ${TEXT * k}px "Segoe UI", system-ui, sans-serif`;
    c.textBaseline = "middle";
    c.lineWidth = 4 * k;
    c.strokeStyle = SHADE;
    c.strokeText(m.text ?? "", ...a);
    c.shadowBlur = 0;
    c.fillText(m.text ?? "", ...a);
  }
  c.restore();
}

function stored(): { tool: Tool; color: string } {
  try {
    const got = JSON.parse(localStorage.getItem(KEY) ?? "{}");
    return { tool: got.tool in TOOLS && got.tool !== "area" ? got.tool : "pen", color: Object.values(COLORS).includes(got.color) ? got.color : COLORS.red };
  } catch {
    return { tool: "pen", color: COLORS.red };
  }
}

let layer: HTMLElement | null = null;
/** Made once, so that its tooltips are not added again with every picture. */
function ground(): HTMLElement {
  if (!layer) {
    layer = h("div", { class: "shot", role: "dialog", "aria-modal": "true", "aria-label": W.title });
    tips(layer);
  }
  return layer;
}

async function load(src: string): Promise<HTMLImageElement> {
  const img = h("img", { alt: "", draggable: "false" }) as HTMLImageElement;
  img.src = src;
  await img.decode().catch(() => {
    throw new Error(W.failed);
  });
  return img;
}

/** Lays the picture over the whole page to draw on it. Gives what became of it, `null` when it was given up, "next" for the other screen. */
export async function markup(src: string, screens: number): Promise<File | "next" | null> {
  const img = await load(src);
  const [w, t] = [img.naturalWidth, img.naturalHeight];
  const root = ground();
  const sheet = h("canvas", { width: w, height: t }) as HTMLCanvasElement;
  const c = sheet.getContext("2d") as CanvasRenderingContext2D;
  const marks: Mark[] = [];
  let { tool, color } = stored();
  let now: Mark | null = null;
  let typing: HTMLInputElement | null = null;
  let due = 0;
  const k = () => w / (sheet.clientWidth || w);
  const spot = (e: PointerEvent): Point => [e.clientX * k(), e.clientY * k()];
  const undo = h("button", { type: "button", title: `${W.undo} (Ctrl+Z)`, "aria-label": W.undo }, icon("undo")) as HTMLButtonElement;

  const draw = () => {
    due = 0;
    c.clearRect(0, 0, w, t);
    const all = now ? [...marks, now] : marks;
    for (const m of all) paint(c, m, k());
    if (all.some((m) => m.tool === "area")) {
      const r = cut(all, w, t);
      c.fillStyle = SHADE;
      c.beginPath();
      c.rect(0, 0, w, t);
      c.rect(r.x, r.y, r.w, r.h);
      c.fill("evenodd");
      c.strokeStyle = COLORS.white;
      c.lineWidth = k();
      c.strokeRect(r.x, r.y, r.w, r.h);
    }
    undo.disabled = !marks.length;
  };
  const later = () => (due ||= requestAnimationFrame(draw));

  return new Promise((done, failed) => {
    const close = () => {
      window.removeEventListener("keydown", keys, true);
      cancelAnimationFrame(due);
      root.remove();
      mount(root);
    };
    const end = (what: File | "next" | null) => {
      close();
      done(what);
    };
    const keep = () => {
      const m = typing && { tool: "text" as const, color: typing.dataset.color ?? color, at: [[Number(typing.dataset.x), Number(typing.dataset.y)] as Point], text: typing.value.trim() };
      const el = typing;
      typing = null;
      el?.remove();
      if (m && counts(m, k())) marks.push(m);
      later();
    };
    const finish = () => {
      keep();
      const r = cut(marks, w, t);
      const out = h("canvas", { width: r.w, height: r.h }) as HTMLCanvasElement;
      const o = out.getContext("2d") as CanvasRenderingContext2D;
      o.translate(-r.x, -r.y);
      o.drawImage(img, 0, 0);
      for (const m of marks) paint(o, m, k());
      out.toBlob((b) => (b ? end(new File([b], "screenshot.png", { type: "image/png" })) : (close(), failed(new Error(W.failed)))), "image/png");
    };
    const take = (to: Partial<{ tool: Tool; color: string }>) => {
      ({ tool, color } = { tool, color, ...to });
      localStorage.setItem(KEY, JSON.stringify({ tool, color }));
      if (typing && to.color) {
        typing.dataset.color = typing.style.color = color;
        typing.focus();
      } else if (typing) keep();
      sheet.dataset.tool = tool;
      for (const b of root.querySelectorAll<HTMLElement>("[data-tool-of]")) b.setAttribute("aria-pressed", String(b.dataset.toolOf === tool));
      for (const b of root.querySelectorAll<HTMLElement>("[data-color-of]")) b.setAttribute("aria-pressed", String(b.dataset.colorOf === color));
    };
    const back = () => {
      if (typing) keep();
      marks.pop();
      later();
    };
    const write = (e: PointerEvent) => {
      const [x, y] = spot(e);
      const el = h("input", { type: "text", class: "shot-text", maxlength: "200", spellcheck: "false", "aria-label": W.tools.text, "data-x": x, "data-y": y, "data-color": color, style: `left:${e.clientX}px;top:${e.clientY}px;width:${Math.max(40, sheet.clientWidth - e.clientX - 8)}px;color:${color}` }) as HTMLInputElement;
      typing = el;
      root.append(el);
      el.focus();
    };
    function keys(e: KeyboardEvent): void {
      if (e.isComposing) return;
      const ctrl = e.ctrlKey || e.metaKey;
      const button = (e.target as Element | null)?.closest?.("button");
      if (e.key === "Escape") {
        if (typing) {
          typing.remove();
          typing = null;
        } else end(null);
      } else if (e.key === "Enter") {
        if (typing) keep();
        else if (button) return e.stopPropagation();
        else finish();
      } else if (typing || e.altKey) return e.stopPropagation();
      else if (ctrl && e.key.toLowerCase() === "z") back();
      else {
        const to = !ctrl && (Object.keys(TOOLS) as Tool[]).find((x) => TOOLS[x] === e.key.toLowerCase());
        if (!to) return e.stopPropagation();
        take({ tool: to });
      }
      e.preventDefault();
      e.stopPropagation();
    }

    sheet.addEventListener("pointerdown", (e) => {
      if (e.button) return;
      e.preventDefault();
      if (typing) return keep();
      if (tool === "text") return write(e);
      sheet.setPointerCapture(e.pointerId);
      root.classList.add("busy");
      now = { tool, color, at: [spot(e), spot(e)] };
      later();
    });
    sheet.addEventListener("pointermove", (e) => {
      if (!now) return;
      if (now.tool === "pen") now.at.push(...e.getCoalescedEvents().map(spot));
      else now.at[1] = spot(e);
      later();
    });
    const up = () => {
      root.classList.remove("busy");
      if (now && counts(now, k())) marks.push(now);
      now = null;
      later();
    };
    sheet.addEventListener("pointerup", up);
    sheet.addEventListener("pointercancel", up);
    sheet.addEventListener("contextmenu", (e) => e.preventDefault());

    undo.onclick = back;
    const bar = h(
      "div",
      { class: "shot-bar", role: "toolbar", "aria-label": W.title },
      ...(Object.keys(TOOLS) as Tool[]).map((x) => h("button", { type: "button", "data-tool-of": x, title: `${W.tools[x]} (${TOOLS[x].toUpperCase()})`, "aria-label": W.tools[x], onclick: () => take({ tool: x }) }, icon(`shot-${x}`))),
      h("i"),
      ...(Object.entries(COLORS) as [keyof typeof COLORS, string][]).map(([name, hex]) => h("button", { type: "button", class: "shot-color", "data-color-of": hex, style: `--c:${hex}`, title: W.colors[name], "aria-label": W.colors[name], onclick: () => take({ color: hex }) })),
      h("i"),
      undo,
      screens > 1 ? h("button", { type: "button", title: W.nextHelp, "aria-label": W.next, onclick: () => end("next") }, icon("screen")) : null,
      h("i"),
      h("button", { type: "button", class: "wide", title: W.cancelHelp, onclick: () => end(null) }, W.cancel),
      h("button", { type: "button", class: "wide primary", title: W.addHelp, onclick: finish }, W.add),
    );
    // A click leaves the keys to the picture: Enter adds it and does not press the button again.
    bar.addEventListener("mousedown", (e) => e.preventDefault());
    mount(root, img, sheet, bar);
    document.body.append(root);
    window.addEventListener("keydown", keys, true);
    take({});
    draw();
  });
}
