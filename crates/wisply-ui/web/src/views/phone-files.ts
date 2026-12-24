import { h, icon, mount } from "../dom";
import { T } from "../text";
import { lookOf, size } from "./phone-logic";
import { get, load, upload } from "./phone-net";

type Place = { name: string; dir: string; project: boolean };
type Item = { name: string; path: string; dir: boolean; size: number; at: number };
type Folder = { dir: string; up: string | null; items: Item[]; more: number };

const TEXT_MAX = 512 * 1024;

const day = (at: number) => new Date(at * 1000).toLocaleString(undefined, { dateStyle: "short", timeStyle: "short" });

/// Picks files on the phone and sends them; `onPath` gets each path on the PC.
export function sender(label: string, dir: () => string, note: HTMLElement, onPath: (path: string) => void): HTMLElement {
  const pick = h("input", { type: "file", multiple: true, hidden: true }) as HTMLInputElement;
  const button = h("button", { type: "button" }, label) as HTMLButtonElement;
  let ctl: AbortController | null = null;
  button.addEventListener("click", () => (ctl ? ctl.abort() : pick.click()));
  pick.addEventListener("change", async () => {
    const files = [...(pick.files ?? [])];
    pick.value = "";
    if (!files.length) return;
    const own = (ctl = new AbortController());
    const to = dir();
    button.textContent = T.phone.files.stop;
    note.textContent = "";
    for (const file of files) {
      const got = await upload(file, to, (pct) => (note.textContent = T.phone.files.sending(file.name, pct)), own.signal);
      if (got.path) {
        note.textContent = T.phone.files.arrived(got.path);
        onPath(got.path);
        continue;
      }
      note.textContent = got.error ? `${file.name}: ${got.error}` : "";
      break;
    }
    ctl = null;
    button.textContent = label;
  });
  return h("span", { class: "ph-micbox" }, button, pick);
}

export function files(): { el: HTMLElement; show: (on: boolean) => void } {
  const list = h("div", { class: "ph-files" });
  const head = h("div", { class: "ph-extras" });
  const note = h("div", { class: "ag-note", role: "status" });
  const sheet = h("div", { class: "ph-sheet", hidden: true });
  let folder: Folder | null = null;
  let started = false;
  let turn = 0;
  let shut = () => {};

  const row = (name: string, sign: string, small: string, open: () => void) =>
    h("button", { type: "button", class: "ph-file", onclick: open }, icon(sign) as unknown as Node, h("span", { class: "ellipsis" }, name), h("small", {}, small));

  const top = () => {
    folder = null;
    return turnTo(async () => {
      const got = await get<{ roots: Place[] }>("/v1/files");
      return got && (() => mount(list, ...got.roots.map((r) => row(r.name, "projects", r.project ? r.dir : "", () => void open(r.dir)))));
    });
  };
  const open = (dir: string) =>
    turnTo(async () => {
      const got = await get<Folder>(`/v1/files?dir=${encodeURIComponent(dir)}`);
      return (
        got &&
        (() => {
          folder = got;
          mount(
            list,
            ...got.items.map((i) => row(i.name, i.dir ? "projects" : "files", i.dir ? "" : `${size(i.size)} · ${day(i.at)}`, () => (i.dir ? void open(i.path) : show(i)))),
            got.items.length ? null : h("div", { class: "empty" }, T.phone.files.empty),
            got.more ? h("div", { class: "ag-note" }, T.phone.files.more(got.more)) : null,
          );
        })
      );
    });
  const turnTo = async (fetch: () => Promise<(() => void) | null>) => {
    const mine = ++turn;
    const draw = await fetch();
    if (mine !== turn) return;
    if (!draw) return void (note.textContent = T.phone.offline);
    draw();
    paintHead();
  };
  const paintHead = () => {
    const here = folder;
    mount(
      head,
      here ? h("button", { type: "button", onclick: () => void (here.up ? open(here.up) : top()) }, "← ", here.up ? T.phone.files.up : T.phone.files.top) : null,
      here ? h("b", { class: "ellipsis grow" }, here.dir.split("/").pop() ?? "") : h("div", { class: "grow" }),
      sender(here ? T.phone.files.here : T.phone.files.send, () => here?.dir ?? "", note, () => {
        if (here && folder?.dir === here.dir) void open(here.dir);
      }),
    );
  };

  const show = (item: Item) => {
    shut();
    const ctl = new AbortController();
    const look = lookOf(item.name);
    const body = h("div", { class: "ph-body" });
    const said = h("div", { class: "ag-note", role: "status" });
    let url = "";
    shut = () => {
      ctl.abort();
      if (url) URL.revokeObjectURL(url);
      sheet.hidden = true;
      sheet.replaceChildren();
      shut = () => {};
    };
    const whole = async (mime: string) => {
      const got = await load(item.path, mime, Math.max(item.size, 1), (pct) => (said.textContent = T.phone.files.loading(pct)), ctl.signal);
      if (ctl.signal.aborted) return null;
      said.textContent = got.blob ? "" : T.phone.offline;
      if (!got.blob) return null;
      if (url) URL.revokeObjectURL(url);
      return (url = URL.createObjectURL(got.blob));
    };
    const preview = async () => {
      if (look.kind === "text") {
        const got = await load(item.path, look.mime, TEXT_MAX, () => {}, ctl.signal);
        if (ctl.signal.aborted) return;
        mount(body, h("pre", {}, got.blob ? await got.blob.text() : T.phone.offline));
        if (got.size > TEXT_MAX) said.textContent = T.phone.files.cut;
        return;
      }
      const src = await whole(look.mime);
      if (!src) return;
      if (look.kind === "image") mount(body, h("img", { src, alt: item.name }));
      else if (look.kind === "video") mount(body, h("video", { src, controls: true, playsinline: true }));
      else mount(body, h("audio", { src, controls: true }));
    };
    const save = async () => {
      const href = url || (await whole("application/octet-stream"));
      if (href) h("a", { href, download: item.name }).click();
    };
    mount(
      sheet,
      h("div", { class: "ph-extras" }, h("b", { class: "ellipsis grow" }, item.name), h("button", { type: "button", onclick: () => shut() }, T.phone.files.close)),
      h("div", { class: "sub" }, `${size(item.size)} · ${day(item.at)}`),
      body,
      said,
      h("div", { class: "ph-extras" }, look.kind === "video" || look.kind === "audio" ? h("button", { type: "button", onclick: () => void preview() }, T.phone.files.show) : null, h("button", { type: "button", class: "primary", onclick: () => void save() }, T.phone.files.save)),
    );
    sheet.hidden = false;
    // Films are large: they load only when asked for, not over a phone's data plan by accident.
    if (look.kind === "image" || look.kind === "text") void preview();
  };

  const el = h("div", { class: "page ag-page" }, h("h1", {}, T.phone.files.title), h("div", { class: "sub" }, T.phone.files.sub), head, note, list, sheet);
  return {
    el,
    show: (on) => {
      if (!on || started) return;
      started = true;
      paintHead();
      void top();
    },
  };
}
