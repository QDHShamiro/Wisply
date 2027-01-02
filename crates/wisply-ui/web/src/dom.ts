type Child = Node | string | number | null | undefined | false;
type Attrs = Record<string, string | number | boolean | ((e: Event) => void) | undefined>;

export function h<K extends keyof HTMLElementTagNameMap>(tag: K, attrs: Attrs = {}, ...kids: (Child | Child[])[]): HTMLElementTagNameMap[K] {
  const el = document.createElement(tag);
  for (const [k, v] of Object.entries(attrs)) {
    if (v === undefined || v === false) continue;
    if (typeof v === "function") el.addEventListener(k.replace(/^on/, ""), v as EventListener);
    else if (v === true) el.setAttribute(k, "");
    else el.setAttribute(k, String(v));
  }
  for (const kid of kids.flat()) {
    if (kid === null || kid === undefined || kid === false) continue;
    el.append(kid instanceof Node ? kid : String(kid));
  }
  return el;
}

const ICONS: Record<string, string> = {
  start: "M4 11l8-7 8 7M6 9.5V20h4.5v-5h3v5H18V9.5",
  todos: "M10 6h10M10 12h10M10 18h10M4 6l1.5 1.5L8 5M4 12l1.5 1.5L8 11M4 18l1.5 1.5L8 17",
  memory: "M4 6c0-1.7 3.6-3 8-3s8 1.3 8 3-3.6 3-8 3-8-1.3-8-3zM4 6v12c0 1.7 3.6 3 8 3s8-1.3 8-3V6M4 12c0 1.7 3.6 3 8 3s8-1.3 8-3",
  intelligence: "M3 20h18M5 16l4-5 4 3 6-8M15 6h4v4",
  projects: "M3 7a2 2 0 0 1 2-2h4l2 2h8a2 2 0 0 1 2 2v8a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2z",
  graph: "M4 7a2 2 0 1 0 4 0a2 2 0 1 0-4 0M16 6a2 2 0 1 0 4 0a2 2 0 1 0-4 0M10 18a2 2 0 1 0 4 0a2 2 0 1 0-4 0M8 7l8-1M7 9l4 7M17 8l-4 8",
  live: "M3 12h4l3-7 4 14 3-7h4",
  videos: "M4 5h16v14H4zM10 9v6l5-3zM4 5",
  agents: "M4 5h16v4H4zM4 11h16v4H4zM4 17h10v2H4z",
  tokens: "M5 20V10M12 20V4M19 20v-7",
  headroom: "M4 14h6v6M20 10h-6V4M14 10l7-7M3 21l7-7",
  pin: "M9 4h6M10 4v6l-3 4h10l-3-4V4M12 14v6",
  improve: "M12 3l2.2 5.3L20 9l-4.2 3.8L17 18.5 12 15.7 7 18.5l1.2-5.7L4 9l5.8-.7zM12 21v0",
  speed: "M4 18a8 8 0 1 1 16 0M12 18l4-6M7 18h10",
  learned: "M4 5.5A2.5 2.5 0 0 1 6.5 3H20v14H6.5A2.5 2.5 0 0 0 4 19.5zM4 19.5A2.5 2.5 0 0 0 6.5 22H20v-5",
  news: "M4 5h12v14H6a2 2 0 0 1-2-2zM16 9h4v8a2 2 0 0 1-2 2h-2M7 9h6M7 12.5h6M7 16h4",
  changelog: "M4.5 5v4.5H9M4.9 9.5A8 8 0 1 1 4 13M12 8.5V13l3 2",
  blind: "M4 4h16v16H4zM12 4v16",
  settings: "M8.5 5.9Q9.1 5.5 9.4 3.9L9.4 3.9Q9.8 2.3 12 2.3L12 2.3Q14.2 2.3 14.6 3.9L14.6 3.9Q14.9 5.5 15.5 5.9L15.5 5.9Q16.2 6.3 17.7 5.7L17.7 5.7Q19.3 5.2 20.4 7.1L20.4 7.1Q21.6 9.1 20.3 10.2L20.3 10.2Q19.1 11.3 19.1 12L19.1 12Q19.1 12.7 20.3 13.8L20.3 13.8Q21.6 14.9 20.4 16.9L20.4 16.9Q19.3 18.8 17.7 18.3L17.7 18.3Q16.2 17.7 15.5 18.1L15.5 18.1Q14.9 18.5 14.6 20.1L14.6 20.1Q14.2 21.7 12 21.7L12 21.7Q9.8 21.7 9.4 20.1L9.4 20.1Q9.1 18.5 8.5 18.1L8.5 18.1Q7.8 17.7 6.3 18.3L6.3 18.3Q4.7 18.8 3.6 16.9L3.6 16.9Q2.4 14.9 3.7 13.8L3.7 13.8Q4.9 12.7 4.9 12L4.9 12Q4.9 11.3 3.7 10.2L3.7 10.2Q2.4 9.1 3.6 7.1L3.6 7.1Q4.7 5.2 6.3 5.7L6.3 5.7Q7.8 6.3 8.5 5.9zM12 9a3 3 0 1 0 0 6a3 3 0 0 0 0-6z",
  search: "M11 4a7 7 0 1 0 0 14a7 7 0 0 0 0-14zM20 20l-4-4",
  dark: "M20 14.5A8 8 0 0 1 9.5 4a8 8 0 1 0 10.5 10.5z",
  light: "M12 8a4 4 0 1 0 0 8a4 4 0 0 0 0-8zM12 2v2M12 20v2M4.9 4.9l1.4 1.4M17.7 17.7l1.4 1.4M2 12h2M20 12h2M4.9 19.1l1.4-1.4M17.7 6.3l1.4-1.4",
  asks: "M4 5h16v11H9l-5 4zM12 8v3M12 13.2v.1",
  screen: "M3 5h18v11H3zM8 20h8M12 16v4",
  files: "M6 3h8l4 4v14H6zM14 3v4h4",
  plus: "M12 5.5v13M5.5 12h13",
  edit: "M4 20l1-4L16 5l3 3L8 19zM14 7l3 3",
  close: "M6.5 6.5l11 11M17.5 6.5l-11 11",
  less: "M6 12h12",
  send: "M12 19V5.5M6 11.5l6-6 6 6",
  halt: "M8 8h8v8H8z",
  phone: "M8 3h8a1 1 0 0 1 1 1v16a1 1 0 0 1-1 1H8a1 1 0 0 1-1-1V4a1 1 0 0 1 1-1zM11 18h2",
  back: "M14.5 5.5L8 12l6.5 6.5",
  out: "M13 5h6v6M19 5l-8.5 8.5M17 14v5H5V7h5",
  mic: "M12 3a3 3 0 0 0-3 3v5a3 3 0 0 0 6 0V6a3 3 0 0 0-3-3zM6 11a6 6 0 0 0 12 0M12 17v4",
  shot: "M3.5 8h4L9 5.5h6L16.5 8h4v11h-17zM12 10a3.2 3.2 0 1 0 0 6.4a3.2 3.2 0 0 0 0-6.4z",
  undo: "M8.5 5L4 9.5L8.5 14M4 9.5h10a5 5 0 0 1 0 10h-3",
  "shot-pen": "M4 20l1-4L16 5l3 3L8 19zM14 7l3 3",
  "shot-arrow": "M5 19L19 5M10 5h9v9",
  "shot-box": "M4 6h16v12H4z",
  "shot-text": "M5 7V5h14v2M12 5v14M9.5 19h5",
  "shot-area": "M7 2.5V17h14.5M2.5 7H17v14.5",
  glass: "M12 3c4 4.5 6 7.5 6 11a6 6 0 0 1-12 0c0-3.5 2-6.5 6-11z",
};

export function icon(name: string): SVGElement {
  const ns = "http://www.w3.org/2000/svg";
  const svg = document.createElementNS(ns, "svg");
  svg.setAttribute("viewBox", "0 0 24 24");
  svg.setAttribute("fill", "none");
  svg.setAttribute("stroke", "currentColor");
  svg.setAttribute("stroke-linecap", "round");
  svg.setAttribute("stroke-linejoin", "round");
  svg.setAttribute("aria-hidden", "true");
  const path = document.createElementNS(ns, "path");
  path.setAttribute("d", ICONS[name] ?? "");
  svg.append(path);
  return svg;
}

export type Choice = { value: string; label: string; hint?: string };

const LIST_GAP = 14;
const LIST_MIN = 180;
const LIST_SIDE = 28;

export function pick(choices: Choice[], value: string, onPick: (value: string) => void): HTMLElement {
  let current = value;
  let active = Math.max(0, choices.findIndex((c) => c.value === value));
  const label = () => choices.find((c) => c.value === current)?.label ?? current;
  const text = h("span", {}, label());
  const list = h("ul", { role: "listbox", tabindex: "-1" });
  const root = h("div", { class: "pick" });
  const button = h("button", { type: "button", "aria-haspopup": "listbox", "aria-expanded": "false" }, text);
  const outside = (e: Event) => {
    if (!root.contains(e.target as Node)) close();
  };
  const draw = () =>
    mount(
      list,
      ...choices.map((c, i) =>
        h(
          "li",
          {
            role: "option",
            "aria-selected": String(c.value === current),
            class: i === active ? "active" : "",
            onmousemove: () => {
              if (active !== i) {
                active = i;
                draw();
              }
            },
            onmousedown: (e: Event) => {
              e.preventDefault();
              choose(i);
            },
          },
          c.label,
          c.hint ? h("span", { class: "hint" }, c.hint) : null,
        ),
      ),
    );
  /** Near the bottom of the window the list gets shorter, or opens to the top when there is more room. */
  const fit = () => {
    list.removeAttribute("style");
    const at = button.getBoundingClientRect();
    const over = list.getBoundingClientRect().right - (window.innerWidth - LIST_SIDE);
    if (over > 0) list.style.translate = `${-Math.ceil(over)}px`;
    const below = window.innerHeight - at.bottom - LIST_GAP;
    if (list.offsetTop < 0 || list.offsetHeight <= below) return;
    const up = below < LIST_MIN && at.top > below;
    if (up) Object.assign(list.style, { top: "auto", bottom: "calc(100% + 6px)" });
    Object.assign(list.style, { maxHeight: `${up ? at.top - LIST_GAP : below}px`, overflowY: "auto" });
  };
  const open = () => {
    if (root.classList.contains("open")) return;
    active = Math.max(0, choices.findIndex((c) => c.value === current));
    draw();
    root.append(list);
    fit();
    list.children[active]?.scrollIntoView({ block: "nearest" });
    root.classList.add("open");
    button.setAttribute("aria-expanded", "true");
    document.addEventListener("mousedown", outside);
  };
  function close(): void {
    list.remove();
    root.classList.remove("open");
    button.setAttribute("aria-expanded", "false");
    document.removeEventListener("mousedown", outside);
  }
  function choose(i: number): void {
    const c = choices[i];
    close();
    button.focus();
    if (!c || c.value === current) return;
    current = c.value;
    text.textContent = label();
    onPick(current);
  }
  button.addEventListener("click", () => (root.classList.contains("open") ? close() : open()));
  button.addEventListener("keydown", (e) => {
    const k = e.key;
    const isOpen = root.classList.contains("open");
    if (k === "ArrowDown" || k === "ArrowUp") {
      e.preventDefault();
      if (!isOpen) return open();
      active = (active + (k === "ArrowDown" ? 1 : choices.length - 1)) % choices.length;
      draw();
      list.children[active]?.scrollIntoView({ block: "nearest" });
    } else if ((k === "Enter" || k === " ") && isOpen) {
      e.preventDefault();
      choose(active);
    } else if (k === "Escape" && isOpen) {
      e.preventDefault();
      close();
    } else if (k === "Tab" && isOpen) close();
  });
  root.append(button);
  return root;
}

/** A small menu where the mouse is. Esc or a click beside it closes it. */
export function menu(e: MouseEvent, deeds: { label: string; run: () => void }[]): void {
  e.preventDefault();
  if (!deeds.length) return;
  const box = h("div", { class: "menu", role: "menu", popover: "auto" }, deeds.map((d) => h("button", { type: "button", role: "menuitem", onclick: () => (box.hidePopover(), d.run()) }, d.label)));
  box.addEventListener("toggle", (t) => (t as ToggleEvent).newState === "closed" && box.remove());
  box.addEventListener("keydown", (k) => {
    const by = k.key === "ArrowDown" ? 1 : k.key === "ArrowUp" ? -1 : 0;
    if (!by) return;
    k.preventDefault();
    const all = [...box.children] as HTMLElement[];
    all[(all.indexOf(document.activeElement as HTMLElement) + by + all.length) % all.length].focus();
  });
  document.body.append(box);
  box.showPopover();
  // The key for this menu has no place of its own.
  const by = (e.target as HTMLElement).getBoundingClientRect();
  const [x, y] = e.clientX || e.clientY ? [e.clientX, e.clientY] : [by.left + 20, by.bottom];
  box.style.left = `${Math.min(x, innerWidth - box.offsetWidth - 8)}px`;
  box.style.top = `${Math.min(y, innerHeight - box.offsetHeight - 8)}px`;
  (box.firstElementChild as HTMLElement).focus();
}

export function mount(parent: HTMLElement, ...kids: Child[]): void {
  parent.replaceChildren(...kids.filter((k): k is Node | string => k !== null && k !== undefined && k !== false).map((k) => (typeof k === "number" ? String(k) : k)));
}

export function ago(t: number): number {
  return Math.max(0, Date.now() / 1000 - t);
}

export function go(hash: string): void {
  if (location.hash !== hash) location.hash = hash;
}

export function enc(s: string): string {
  return encodeURIComponent(s);
}

export function debounce<A extends unknown[]>(f: (...a: A) => void, ms: number): (...a: A) => void {
  let timer = 0;
  return (...a: A) => {
    clearTimeout(timer);
    timer = window.setTimeout(() => f(...a), ms);
  };
}

export function every(run: () => unknown, ms: number): () => void {
  const awake = () => {
    if (!document.hidden) void run();
  };
  const timer = window.setInterval(awake, ms);
  document.addEventListener("visibilitychange", awake);
  return () => {
    clearInterval(timer);
    document.removeEventListener("visibilitychange", awake);
  };
}
