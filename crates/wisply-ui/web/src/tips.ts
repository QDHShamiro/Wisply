import { h, mount } from "./dom";

const WAIT_MS = 350;
const GAP = 6;

/** Shows the titles below this element as tooltips of the page. Those of the system lie below a window that is always on top. */
export function tips(root: HTMLElement): void {
  const tip = h("div", { class: "ov-tip", role: "tooltip" });
  document.body.append(tip);
  let at: HTMLElement | null = null;
  let timer = 0;
  const hide = () => {
    window.clearTimeout(timer);
    at = null;
    tip.classList.remove("on");
  };
  const show = (el: HTMLElement) => {
    if (!el.isConnected || !el.dataset.tip) return hide();
    mount(tip, ...el.dataset.tip.split("\n").map((l) => h("div", {}, l)));
    const zoom = Number(root.style.getPropertyValue("zoom")) || 1;
    const { width: wide, height: high } = root.getBoundingClientRect();
    // Measured from the left edge, else the last place would narrow it.
    tip.style.cssText = `zoom:${zoom};left:0;max-width:${(wide - 2 * GAP) / zoom}px`;
    tip.classList.add("on");
    const by = el.getBoundingClientRect();
    const under = by.bottom + GAP;
    let own = tip.getBoundingClientRect();
    const fits = () => under + own.height <= high - GAP || by.top - GAP - own.height >= GAP;
    // A small card has no room for every line, and the tip must not cover what it explains.
    while (!fits() && tip.childElementCount > 1) {
      tip.lastElementChild?.remove();
      own = tip.getBoundingClientRect();
    }
    const top = under + own.height <= high - GAP ? under : by.top - GAP - own.height;
    tip.style.left = `${Math.max(GAP, Math.min(by.left + by.width / 2 - own.width / 2, wide - own.width - GAP)) / zoom}px`;
    tip.style.top = `${Math.max(GAP, top) / zoom}px`;
  };
  const over = (e: Event) => {
    const el = (e.target as Element).closest<HTMLElement>("[title], [data-tip]");
    if (el === at) return;
    hide();
    if (!el || !root.contains(el)) return;
    if (el.title) el.dataset.tip = el.title;
    el.removeAttribute("title");
    at = el;
    timer = window.setTimeout(() => show(el), WAIT_MS);
  };
  root.addEventListener("pointerover", over);
  root.addEventListener("focusin", (e) => document.documentElement.dataset.by === "keys" && over(e));
  root.addEventListener("pointerleave", hide);
  for (const e of ["pointerdown", "keydown", "wheel", "blur"]) window.addEventListener(e, hide, { capture: true, passive: true });
  // The list is drawn anew under the mouse.
  new MutationObserver(() => at && !at.isConnected && hide()).observe(root, { childList: true, subtree: true });
}
