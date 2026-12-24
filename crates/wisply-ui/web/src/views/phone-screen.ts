import { h, mount } from "../dom";
import { T } from "../text";
import { BASE, TOKEN_KEY } from "./agent-data";
import { type Input, type Point, type View, queue, settle, speed, spot, widthFor, zoomAt } from "./phone-logic";
import { get, post } from "./phone-net";
import { mic } from "./phone-voice";

type Shot = { same?: boolean; jpeg?: string; w?: number; h?: number; hash: string; at: [number, number] | null };
type Pc = { cpu: number | null; ram?: { used_gb: number; total_gb: number }; disks?: { mount: string; free_gb: number }[]; gpu: { load: number | null; temp: number | null } | null };
type Mode = "tap" | "drag" | "pad";

const HOLD_MS = 500;
const TWICE_MS = 350;
const SLIP = 8;
const TWICE_SLIP = 30;
/// The PC takes 20 requests a second from one phone, pictures included.
const PACE_MS = 70;
const FAST_MS = 120;
const CALM_MS = 900;
const PC_MS = 3000;
const ARM_MS = 4000;
const WHEEL = 5;
const KEYS: [string, string][] = [["Esc", "esc"], ["Tab", "tab"], ["Enter", "enter"], ["⌫", "backspace"], ["←", "left"], ["↑", "up"], ["↓", "down"], ["→", "right"], ["Win", "win"], ["Alt+Tab", "alt+tab"], ["Ctrl+C", "ctrl+c"], ["Ctrl+V", "ctrl+v"], ["Ctrl+Z", "ctrl+z"]];

const wait = (ms: number) => new Promise<void>((r) => setTimeout(r, ms));

export function screen(): { el: HTMLElement; show: (on: boolean) => void } {
  const img = h("img", { alt: "", draggable: "false" }) as HTMLImageElement;
  const pointer = h("i", { class: "ph-pointer", hidden: true });
  const frame = h("div", { class: "ph-screen" }, img, pointer);
  const note = h("div", { class: "ag-note", role: "status" }, T.phone.screen.wait);
  const help = h("div", { class: "sub" });
  const values = h("div", { class: "ag-chips" });
  const actions = h("div", { class: "ag-chips" });
  let view: View = { zoom: 1, x: 0, y: 0 };
  let mode: Mode = "tap";
  let on = false;
  let loops = 0;
  let touched = 0;
  let hash = "";
  let at: [number, number] | null = null;

  // --- picture
  const size = () => ({ w: frame.clientWidth, h: frame.clientHeight });
  const place = (next: View) => {
    view = settle(next, size());
    img.style.transform = `translate(${-view.x}px, ${-view.y}px) scale(${view.zoom})`;
    const s = size();
    pointer.hidden = !at;
    if (at) pointer.style.transform = `translate(${at[0] * s.w * view.zoom - view.x}px, ${at[1] * s.h * view.zoom - view.y}px)`;
  };
  const follow = () => {
    const s = size();
    if (mode === "pad" && at && view.zoom > 1) view = { ...view, x: at[0] * s.w * view.zoom - s.w / 2, y: at[1] * s.h * view.zoom - s.h / 2 };
    place(view);
  };
  const watch = async () => {
    const mine = ++loops;
    const live = () => on && mine === loops;
    while (live()) {
      if (document.hidden) {
        await wait(FAST_MS);
        continue;
      }
      const width = widthFor(frame.clientWidth || 360, view.zoom, window.devicePixelRatio);
      const res = await fetch(`${BASE}/v1/screen?w=${width}&seen=${hash}`, { headers: { Authorization: `Bearer ${localStorage.getItem(TOKEN_KEY) ?? ""}` } }).catch(() => null);
      if (!live()) return;
      if (!res?.ok) {
        note.textContent = res?.status === 503 ? T.phone.screen.none : T.phone.offline;
        await wait(PC_MS);
        continue;
      }
      const shot = (await res.json().catch(() => null)) as Shot | null;
      if (!shot || !live()) continue;
      hash = shot.hash;
      at = shot.at;
      if (shot.jpeg) {
        img.src = `data:image/jpeg;base64,${shot.jpeg}`;
        frame.style.aspectRatio = `${shot.w} / ${shot.h}`;
        note.textContent = "";
      }
      follow();
      const busy = Date.now() - touched < 3000;
      await wait(busy ? FAST_MS : shot.same ? CALM_MS : FAST_MS * 2);
    }
  };

  // --- input, one after the other
  let waiting: Input[] = [];
  let sending = false;
  const send = async (...inputs: Input[]) => {
    for (const i of inputs) waiting = queue(waiting, i);
    touched = Date.now();
    if (sending) return;
    sending = true;
    for (let next = waiting.shift(); next; next = waiting.shift()) {
      let r = await post("/v1/input", next);
      for (let again = 0; r.status === 429 && again < 3; again++) {
        await wait(300);
        r = await post("/v1/input", next);
      }
      if (!r.ok) note.textContent = r.status === 0 ? T.phone.offline : T.phone.failed;
      await wait(PACE_MS);
    }
    sending = false;
  };

  // --- fingers
  const fingers = new Map<number, Point>();
  let first: Point = { x: 0, y: 0 };
  let moved = false;
  let used = false;
  let held = false;
  let hold = 0;
  let gap = 0;
  let middle: Point = { x: 0, y: 0 };
  let last = { at: 0, x: 0, y: 0 };
  const local = (e: PointerEvent): Point => {
    const r = frame.getBoundingClientRect();
    return { x: e.clientX - r.left - frame.clientLeft, y: e.clientY - r.top - frame.clientTop };
  };
  const to = (p: Point): Input => ({ kind: "move", ...spot(view, size(), p) });
  const pair = () => {
    const [a, b] = [...fingers.values()];
    return { gap: Math.hypot(a.x - b.x, a.y - b.y), middle: { x: (a.x + b.x) / 2, y: (a.y + b.y) / 2 } };
  };
  const release = () => {
    if (held) void send({ kind: "up" });
    held = false;
  };
  frame.addEventListener("contextmenu", (e) => e.preventDefault());
  frame.addEventListener("pointerdown", (e) => {
    if (!img.src || e.button > 0) return;
    e.preventDefault();
    frame.setPointerCapture(e.pointerId);
    const p = local(e);
    fingers.set(e.pointerId, p);
    clearTimeout(hold);
    if (fingers.size === 2) {
      release();
      used = true;
      ({ gap, middle } = pair());
      return;
    }
    if (fingers.size > 2) return;
    first = p;
    moved = used = false;
    if (mode === "drag") {
      held = true;
      return void send(to(p), { kind: "down" });
    }
    hold = window.setTimeout(() => {
      used = true;
      navigator.vibrate?.(30);
      void send(...(mode === "tap" ? [to(p)] : []), { kind: "click", button: "right" });
    }, HOLD_MS);
  });
  frame.addEventListener("pointermove", (e) => {
    const before = fingers.get(e.pointerId);
    if (!before) return;
    const p = local(e);
    fingers.set(e.pointerId, p);
    if (fingers.size === 2) {
      const now = pair();
      if (mode === "pad") {
        const delta = Math.round((now.middle.y - middle.y) * WHEEL);
        if (delta) void send({ kind: "wheel", delta });
      } else if (gap > 0) {
        const moving = { ...view, x: view.x - (now.middle.x - middle.x), y: view.y - (now.middle.y - middle.y) };
        place(zoomAt(moving, size(), now.middle, view.zoom * (now.gap / gap)));
      }
      ({ gap, middle } = now);
      return;
    }
    if (fingers.size > 2 || used) return;
    if (!moved) {
      if (Math.hypot(p.x - first.x, p.y - first.y) < SLIP) return void fingers.set(e.pointerId, before);
      moved = true;
      clearTimeout(hold);
      if (mode === "tap") void send(to(first));
    }
    if (mode === "drag") return void send(to(p));
    const [dx, dy] = [p.x - before.x, p.y - before.y];
    if (mode === "pad") void send({ kind: "nudge", dx: speed(dx), dy: speed(dy) });
    else if (Math.round(dy * WHEEL)) void send({ kind: "wheel", delta: Math.round(dy * WHEEL) });
  });
  const lift = (e: PointerEvent) => {
    if (!fingers.delete(e.pointerId)) return;
    clearTimeout(hold);
    if (fingers.size) return;
    if (held) return release();
    if (moved || used || e.type === "pointercancel") return;
    // The PC makes a double click out of two quick clicks at one spot, so the pointer must not move in between.
    const twice = Date.now() - last.at < TWICE_MS && Math.hypot(first.x - last.x, first.y - last.y) < TWICE_SLIP;
    last = { at: Date.now(), ...first };
    void send(...(mode === "tap" && !twice ? [to(first)] : []), { kind: "click" });
  };
  frame.addEventListener("pointerup", lift);
  frame.addEventListener("pointercancel", lift);

  // --- buttons
  const modes = h("div", { class: "seg" });
  const choose = (next: Mode) => {
    mode = next;
    help.textContent = T.phone.screen.help[next];
    mount(modes, ...(["tap", "drag", "pad"] as Mode[]).map((m) => h("button", { type: "button", class: m === mode ? "on" : "", "aria-pressed": String(m === mode), onclick: () => choose(m) }, T.phone.screen.modes[m])));
    follow();
  };
  const zoom = (by: number) => {
    const s = size();
    place(zoomAt(view, s, { x: s.w / 2, y: s.h / 2 }, view.zoom * by));
  };
  const field = h("textarea", { rows: "2", maxlength: "2000", placeholder: T.phone.screen.type }) as HTMLTextAreaElement;
  const type = (enter: boolean) => {
    const text = field.value;
    if (!text && !enter) return;
    void send(...(text ? [{ kind: "type", text } as Input] : []), ...(enter ? [{ kind: "key", combo: "enter" } as Input] : []));
    field.value = "";
  };
  const keys = h("div", { class: "ph-keys" }, ...KEYS.map(([label, combo]) => h("button", { type: "button", onclick: () => void send({ kind: "key", combo }) }, label)));

  const run = async (name: string, sure: boolean) => {
    const r = await post(`/v1/actions/${encodeURIComponent(name)}`, sure ? { sure } : {});
    note.textContent = r.ok ? "" : r.status === 0 ? T.phone.offline : T.phone.failed;
  };
  const action = (name: string, risky: boolean) => {
    const label = T.phone.screen.actions[name] ?? name.replace(/^open-/, "");
    const button = h("button", { type: "button", class: risky ? "danger" : "" }, label);
    let armed = 0;
    button.addEventListener("click", () => {
      if (!risky || armed) {
        clearTimeout(armed);
        armed = 0;
        button.textContent = label;
        button.classList.remove("armed");
        return void run(name, risky);
      }
      button.textContent = T.phone.screen.sure;
      button.classList.add("armed");
      armed = window.setTimeout(() => {
        armed = 0;
        button.textContent = label;
        button.classList.remove("armed");
      }, ARM_MS);
    });
    return button;
  };
  const buttons = async () => {
    const all = await get<{ actions: string[]; risky: string[]; apps: string[] }>("/v1/actions");
    if (all) mount(actions, ...all.apps.map((a) => action(`open-${a}`, false)), ...all.actions.map((a) => action(a, all.risky.includes(a))));
  };
  const measure = async () => {
    if (!on || document.hidden) return;
    const pc = await get<Pc>("/v1/pc");
    if (!pc) return;
    const t = T.phone.screen;
    const words = [
      pc.cpu === null ? "" : `${t.cpu} ${pc.cpu}%`,
      pc.ram ? `${t.ram} ${pc.ram.used_gb} / ${pc.ram.total_gb} GB` : "",
      pc.gpu && pc.gpu.load !== null ? `${t.gpu} ${pc.gpu.load}%${pc.gpu.temp === null ? "" : `, ${pc.gpu.temp} °C`}` : "",
      ...(pc.disks ?? []).map((d) => `${d.mount} ${Math.round(d.free_gb)} GB ${t.free}`),
    ];
    mount(values, ...words.filter(Boolean).map((w) => h("span", { class: "ag-chip" }, w)));
  };

  choose("tap");
  window.setInterval(() => void measure(), PC_MS);
  window.addEventListener("resize", () => place(view));
  const el = h(
    "div",
    { class: "page ag-page ph-remote" },
    h("div", { class: "ph-extras" }, modes, h("div", { class: "grow" }), h("button", { type: "button", "aria-label": "−", onclick: () => zoom(1 / 1.5) }, "−"), h("button", { type: "button", "aria-label": "+", onclick: () => zoom(1.5) }, "+")),
    frame,
    help,
    note,
    field,
    h("div", { class: "ph-extras" }, mic(field, note), h("div", { class: "grow" }), h("button", { type: "button", onclick: () => type(false) }, T.phone.screen.send), h("button", { type: "button", class: "primary", onclick: () => type(true) }, T.phone.screen.enter)),
    keys,
    actions,
    values,
  );
  return {
    el,
    show: (next) => {
      if (next === on) return;
      on = next;
      if (!on) return release();
      void watch();
      void buttons();
      void measure();
    },
  };
}
