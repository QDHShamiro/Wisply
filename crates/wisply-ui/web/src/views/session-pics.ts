import { h } from "../dom";
import { T } from "../text";
import { agentsDo } from "./session-data";

/** A picture of a talk by the place `agents read` gave it, or a file. */
export type Pic = { sid: string; at: string } | { path: string };

const PICTURE = /\.(png|jpe?g|gif|webp|bmp|svg)$/i;
const ENDS = "\\.(?:png|jpe?g|gif|webp|bmp|svg)";
/** Between signs a path may hold spaces and need no folder; in a sentence only a whole path counts. */
const NAMED = new RegExp(`[\`"(]((?![a-z]+://)[^\`"()\\n]*?${ENDS})[\`")]|(?<![\\w/\\\\:.])((?:[A-Za-z]:[\\\\/]|/(?=[A-Za-z]))[^\\s"'\`<>|*?()\\[\\]]*?${ENDS})(?!\\.?[\\w/\\\\])`, "gi");
const KEEP = 60;
const AHEAD = "400px";
const loaded = new Map<string, Promise<string>>();

export const isPicture = (path: string): boolean => PICTURE.test(path);

/** The pictures on the disk a text names. */
export function picturesIn(text: string, dir: string): string[] {
  const found = [...text.matchAll(NAMED)].map((m) => {
    const path = (m[1] ?? m[2]).trim().replaceAll("\\", "/");
    const drive = /^[A-Za-z]:/.test(dir) ? path.replace(/^\/([A-Za-z])\//, (_, d: string) => `${d.toUpperCase()}:/`) : path;
    return /^([A-Za-z]:)?\//.test(drive) ? drive : `${dir.replaceAll("\\", "/")}/${drive.replace(/^\.\//, "")}`;
  });
  return [...new Set(found)];
}

export function load(pic: Pic, full = false): Promise<string> {
  const argv = "path" in pic ? ["picture", pic.path, ...(full ? ["--full"] : [])] : ["picture", pic.sid, `--at=${pic.at}`];
  const key = argv.join("\n");
  const src = loaded.get(key) ?? agentsDo(argv);
  loaded.delete(key);
  loaded.set(key, src);
  src.catch(() => loaded.delete(key));
  for (const old of loaded.keys()) {
    if (loaded.size <= KEEP) break;
    loaded.delete(old);
  }
  return src;
}

export function whenSeen(el: HTMLElement, run: () => void): void {
  const look = new IntersectionObserver(
    (all) => {
      if (!all.some((e) => e.isIntersecting)) return;
      look.disconnect();
      run();
    },
    { rootMargin: AHEAD },
  );
  look.observe(el);
}

function enlarge(from: HTMLElement, pic: Pic, name: string): void {
  const img = h("img", { alt: name });
  const box = h("dialog", { class: "ses-big", "aria-label": name, onclick: () => box.close(), onclose: () => box.remove() }, img, h("small", {}, name)) as HTMLDialogElement;
  box.addEventListener("keydown", (e) => {
    const step = e.key === "ArrowRight" ? 1 : e.key === "ArrowLeft" ? -1 : 0;
    if (!step) return;
    const all = [...document.querySelectorAll<HTMLElement>(".ses-photo")];
    const next = all[all.indexOf(from) + step];
    if (!next) return;
    box.close();
    next.scrollIntoView({ block: "center" });
    next.click();
  });
  load(pic, true).then(
    (src) => (img.src = src),
    (e: Error) => box.append(h("p", {}, e.message)),
  );
  document.body.append(box);
  box.showModal();
}

/** A small picture that opens large. One that is gone makes room for `gone`. */
export function photo(pic: Pic, name: string, gone?: HTMLElement): HTMLElement {
  const img = h("img", { alt: name });
  const el = h("button", { type: "button", class: "ses-photo", title: T.sessions.enlarge(name), onclick: () => enlarge(el, pic, name) }, img);
  const miss = () => (gone ? el.replaceWith(gone) : el.remove());
  img.addEventListener("load", () => el.classList.add("on"));
  img.addEventListener("error", miss);
  whenSeen(el, () => void load(pic).then((src) => (img.src = src), miss));
  return el;
}
