const EASE = "cubic-bezier(0.25, 1, 0.5, 1)";

/** Lets something that just appeared come in softly, from `y` pixels below. It is there and can be used from the first moment. */
export function enter(el: Element, y = 0, ms = 180): void {
  if (document.hidden || matchMedia("(prefers-reduced-motion: reduce)").matches) return;
  el.animate([{ opacity: 0, transform: `translateY(${y}px)` }, { opacity: 1, transform: "none" }], { duration: ms, easing: EASE });
}

/** Puts new content into `el` and keeps what is the same, so that only new blocks come in and a marked text stays marked. */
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
    else if (old.innerHTML !== block.innerHTML) old.innerHTML = block.innerHTML;
  });
  for (const old of had.slice(want.length)) old.remove();
}
