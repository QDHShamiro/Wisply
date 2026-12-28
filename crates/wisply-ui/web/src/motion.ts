const EASE = "cubic-bezier(0.25, 1, 0.5, 1)";
/** Of rows that come in together, so many follow one another. The rest is there at once. */
const TRAIN_MAX = 12;
const TRAIN_MS = 22;
const GLIDE_MS = 280;
const WORDS_MS = 320;

const calm = () => document.hidden || matchMedia("(prefers-reduced-motion: reduce)").matches;

/** What a key does is there at once, only the mouse gets a soft change. */
const keys = () => document.documentElement.dataset.by === "keys";

/** Lets something that just appeared come in softly, from `y` pixels below. It is there and can be used from the first moment. */
export function enter(el: Element, y = 0, ms = 180, delay = 0): void {
  if (calm()) return;
  el.animate([{ opacity: 0, transform: `translateY(${y}px)` }, { opacity: 1, transform: "none" }], { duration: ms, delay, easing: EASE, fill: "backwards" });
}

/** Another part of the same place comes to the front. */
export function surface(el: Element): void {
  if (calm() || keys()) return;
  el.animate([{ opacity: 0, transform: "scale(0.985)" }, { opacity: 1, transform: "none" }], { duration: 240, easing: EASE });
}

/** The mark behind a chosen button comes from the button that was chosen before. */
export function slide(from: DOMRect, to: Element): void {
  const at = to.getBoundingClientRect();
  if (calm() || keys() || !from.width || !at.width) return;
  const start = `translateX(${from.left - at.left}px) scaleX(${from.width / at.width})`;
  to.animate([{ transform: start }, { transform: "none" }], { duration: 260, easing: EASE, pseudoElement: "::before" });
}

/** Draws a list anew. Rows known by their `data-key` glide to their new place, new ones come in, and a dot whose `data-state` changed pops. */
export function glide(list: HTMLElement, draw: () => void): void {
  if (calm()) return draw();
  const rows = () => [...list.querySelectorAll<HTMLElement>("[data-key]")];
  const was = new Map(rows().map((el) => [el.dataset.key, { top: el.getBoundingClientRect().top, state: el.dataset.state }]));
  draw();
  const now = rows().map((el) => ({ el, top: el.getBoundingClientRect().top, old: was.get(el.dataset.key) }));
  let train = 0;
  for (const { el, top, old } of now) {
    if (!old) {
      if (train < TRAIN_MAX) enter(el, 8, 240, train * TRAIN_MS);
      train += 1;
      continue;
    }
    const by = old.top - top;
    if (Math.abs(by) >= 1) el.animate([{ transform: `translateY(${by}px)` }, { transform: "none" }], { duration: GLIDE_MS, easing: EASE });
    if (old.state !== el.dataset.state) el.querySelector(".ses-dot")?.animate([{ transform: "scale(2.2)" }, { transform: "none" }], { duration: 420, easing: EASE });
  }
}

/** What each block was made of, before its newest words got their own spans. */
const made = new WeakMap<Element, string>();

/** Lets the text of `el` after its first `from` letters come in softly. */
function flow(el: Element, from: number): void {
  const texts = document.createTreeWalker(el, NodeFilter.SHOW_TEXT);
  const fresh: Text[] = [];
  let at = 0;
  for (let node = texts.nextNode() as Text | null; node; node = texts.nextNode() as Text | null) {
    const end = at + node.length;
    if (end > from && node.data.trim()) fresh.push(node);
    at = end;
  }
  let left = at - from;
  for (const node of fresh.reverse()) {
    const part = node.length > left ? node.splitText(node.length - left) : node;
    left -= part.length;
    const span = document.createElement("span");
    part.replaceWith(span);
    span.append(part);
    span.animate([{ opacity: 0 }, { opacity: 1 }], { duration: WORDS_MS, easing: "ease-out" });
    if (left <= 0) break;
  }
}

/** Puts new content into `el` and keeps what is the same, so that only new blocks and new words come in and a marked text stays marked. */
export function follow(el: HTMLElement, html: string): void {
  const next = document.createElement("template");
  next.innerHTML = html;
  const [had, want] = [[...el.children], [...next.content.children]];
  want.forEach((block, i) => {
    const old = had[i];
    if (!old) {
      el.append(block);
      enter(block, 4);
    } else if (old.tagName !== block.tagName) old.replaceWith(block);
    else if ((made.get(old) ?? old.innerHTML) !== block.innerHTML) {
      const before = old.textContent ?? "";
      made.set(old, block.innerHTML);
      old.innerHTML = block.innerHTML;
      if (!calm() && old.textContent?.startsWith(before)) flow(old, before.length);
    }
  });
  for (const old of had.slice(want.length)) old.remove();
}
