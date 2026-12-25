import { h } from "../dom";
import { T } from "../text";

export type Doing = keyof typeof T.sessions.keyNames;

const KEYS: Record<string, Doing> = {
  "Alt+N": "fresh",
  "Alt+ArrowUp": "before",
  "Alt+ArrowDown": "next",
  "Alt+C": "changes",
  "Alt+T": "term",
  "Alt+M": "model",
  "Alt+E": "effort",
  "Alt+U": "ultracode",
  "Ctrl+O": "steps",
  F1: "help",
};
const SHOWN: Record<string, string> = { ArrowUp: "↑", ArrowDown: "↓" };

/** What a key press means here. AltGr is Ctrl and Alt at once and writes signs, so it never counts. */
export function doing(e: Pick<KeyboardEvent, "ctrlKey" | "metaKey" | "altKey" | "shiftKey" | "code">): Doing | undefined {
  const ctrl = e.ctrlKey || e.metaKey;
  if ((ctrl && e.altKey) || e.shiftKey) return undefined;
  return KEYS[`${ctrl ? "Ctrl+" : e.altKey ? "Alt+" : ""}${e.code.replace(/^Key/, "")}`];
}

const table = (rows: (readonly [string[], string])[]) => h("dl", {}, rows.flatMap(([keys, what]) => [h("dt", {}, keys.map((k) => h("kbd", {}, k))), h("dd", {}, what)]));

export function help(): void {
  const rows = [
    ...Object.entries(KEYS)
      .filter(([, what]) => what !== "help")
      .map(([keys, what]) => [keys.split("+").map((k) => SHOWN[k] ?? k), T.sessions.keyNames[what]] as const),
    ...T.sessions.keyMore.map(([keys, what]) => [keys.split(" "), what] as const),
  ];
  const box = h(
    "dialog",
    { class: "ses-keys", "aria-label": T.sessions.shortcuts, onclick: (e: Event) => e.target === box && box.close(), onclose: () => box.remove() },
    h("div", {}, h("h2", {}, T.sessions.shortcuts), h("h3", {}, T.sessions.keyParts.all), table(T.sessions.keyAll.map(([keys, what]) => [keys.split(" "), what])), h("h3", {}, T.sessions.keyParts.agents), table(rows), h("button", { type: "button", onclick: () => box.close() }, T.sessions.close)),
  ) as HTMLDialogElement;
  document.body.append(box);
  box.showModal();
}

/** A button beside selected text that takes it into the message. */
export function quoter(areas: HTMLElement[], onQuote: (text: string) => void): () => void {
  const b = h("button", { type: "button", class: "ses-quote", hidden: true, onmousedown: (e: Event) => e.preventDefault() }, T.sessions.quote);
  const picked = () => {
    const sel = getSelection();
    const text = sel?.toString().trim() ?? "";
    return sel && text && areas.some((a) => a.contains(sel.anchorNode) && a.contains(sel.focusNode)) ? { sel, text } : null;
  };
  const look = () => {
    const now = picked();
    b.hidden = !now;
    if (!now) return;
    const at = now.sel.getRangeAt(0).getBoundingClientRect();
    b.style.left = `${Math.max(8, Math.min(innerWidth - b.offsetWidth - 8, at.left))}px`;
    b.style.top = `${Math.max(8, at.top - b.offsetHeight - 6)}px`;
  };
  b.addEventListener("click", () => {
    const now = picked();
    if (!now) return;
    now.sel.removeAllRanges();
    onQuote(now.text);
  });
  document.addEventListener("selectionchange", look);
  document.addEventListener("scroll", look, true);
  document.body.append(b);
  return () => {
    document.removeEventListener("selectionchange", look);
    document.removeEventListener("scroll", look, true);
    b.remove();
  };
}
