import type { Draft } from "./session-input";

const HEAD = "wisply.draft.";
/** The answer in own words to a question of this session. */
const OWN = "own.";
const DAYS = 30;
const MOST = 60;

type Kept = Draft & { of?: string; at: number };

function read(key: string): Kept | null {
  try {
    const d = JSON.parse(localStorage.getItem(key) ?? "null") as Kept | null;
    return typeof d?.text === "string" && Array.isArray(d.files) ? d : null;
  } catch {
    return null;
  }
}

function write(key: string, text: string, files: string[], of?: string): void {
  try {
    const old = read(key);
    if (!text && !files.length) {
      if (old) localStorage.removeItem(key);
    } else if (old?.text !== text || old.of !== of || old.files.join("\n") !== files.join("\n")) localStorage.setItem(key, JSON.stringify({ text, files, of, at: Date.now() }));
  } catch {
    // A full storage must not stop the typing.
  }
}

/** Text that was typed and not sent, by session. It outlives the window, and the overlay and the big window have the same. */
export const drafts = {
  get: (id: string): Draft => {
    const d = read(HEAD + id);
    return { text: d?.text ?? "", files: d?.files ?? [] };
  },
  has: (id: string): boolean => read(HEAD + id) !== null,
  set: (id: string, d: Draft): void => write(HEAD + id, d.text, d.files),
  own: (id: string, of: string): string => {
    const d = read(HEAD + OWN + id);
    return d?.of === of ? d.text : "";
  },
  setOwn: (id: string, of: string, text: string): void => write(HEAD + OWN + id, text, [], of),
  /** The session goes on under another id. The other window may have moved it already. */
  move(id: string, to: string): void {
    const d = this.get(id);
    if (d.text || d.files.length) this.set(to, d);
    this.set(id, { text: "", files: [] });
    this.setOwn(id, "", "");
  },
  /** Calls when the other window typed something, but never while this one is typed in. */
  watch(then: (id: string) => void): () => void {
    const heard = (e: StorageEvent) => {
      if (e.key?.startsWith(HEAD) && !document.hasFocus()) then(e.key.slice(HEAD.length));
    };
    window.addEventListener("storage", heard);
    return () => window.removeEventListener("storage", heard);
  },
  /** Lets go of what nobody came back to. */
  tidy(now = Date.now()): void {
    const all = Object.keys(localStorage)
      .filter((k) => k.startsWith(HEAD))
      .map((k) => ({ k, at: read(k)?.at ?? 0 }))
      .sort((a, b) => b.at - a.at);
    for (const { k } of all.filter((d, i) => i >= MOST || now - d.at > DAYS * 86_400_000)) localStorage.removeItem(k);
  },
};
