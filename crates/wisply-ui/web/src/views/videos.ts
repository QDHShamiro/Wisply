import { ago, go, h, mount } from "../dom";
import { call, far } from "../api";
import { enc } from "../dom";
import { heading } from "../guide";
import { T } from "../text";

type Video = { path: string; name: string; folder: string; at: number };

async function video(...args: string[]): Promise<string> {
  const r = await call(["video", ...args]);
  if (r.code) throw new Error(r.out.replace(/^err: /, ""));
  return r.out;
}

export async function videos(view: HTMLElement, path?: string): Promise<void> {
  if (far()) return mount(view, h("div", { class: "page" }, heading("videos"), h("div", { class: "empty" }, T.videos.phone)));
  if (path) {
    const url = await video("open", path);
    return mount(view, h("iframe", { class: "editor", src: url, title: T.videos.editor, allow: "autoplay; fullscreen" }));
  }
  const rows = JSON.parse(await video("list")) as Video[];
  const note = h("div", { class: "error", role: "alert", hidden: true });
  const name = h("input", { type: "text", placeholder: T.videos.name, "aria-label": T.videos.name });
  const make = async (e: Event) => {
    e.preventDefault();
    note.hidden = true;
    try {
      await video("new", name.value);
      const first = (JSON.parse(await video("list")) as Video[])[0];
      if (first) go(`#/videos/${enc(first.path)}`);
    } catch (err) {
      note.textContent = (err as Error).message;
      note.hidden = false;
    }
  };
  mount(
    view,
    h(
      "div",
      { class: "page" },
      heading("videos"),
      h("form", { class: "row", onsubmit: make }, name, h("button", { class: "primary", type: "submit" }, T.videos.make)),
      note,
      rows.length
        ? h("div", { class: "list" }, ...rows.map((v) => h("a", { class: "item", href: `#/videos/${enc(v.path)}` }, h("b", {}, v.name), h("span", { class: "body grow" }, v.folder), h("span", { class: "when" }, ago(v.at)))))
        : h("div", { class: "empty" }, T.videos.none),
    ),
  );
}
