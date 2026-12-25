import { h, mount } from "../dom";
import { T } from "../text";
import { agentsDo, agentsGet, type Change, type Changes, type Repo, type Task } from "./session-data";
import { isPicture, photo } from "./session-pics";

const MARKS: Record<Task["state"], string> = { completed: "✓", in_progress: "▸", pending: "○" };

const last = (path: string) => path.split(/[\\/]/).filter(Boolean).pop() ?? path;
const count = (add: number | null, del: number | null) => [add ? h("span", { class: "add" }, `+${add}`) : null, del ? h("span", { class: "del" }, `−${del}`) : null];

/** The lines of a change without the head Git puts above them. */
export function lines(patch: string): { kind: "add" | "del" | "at" | ""; text: string }[] {
  const all = patch.replace(/\n$/, "").split("\n");
  const first = all.findIndex((l) => l.startsWith("@@"));
  const kinds = { "+": "add", "-": "del", "@": "at" } as const;
  return all.slice(Math.max(0, first)).map((text) => ({ kind: kinds[text[0] as "+"] ?? "", text }));
}

/** The AI's own list of tasks, one line until it is opened. */
export function taskList(tip: string) {
  const label = h("span", { class: "ellipsis" });
  const list = h("ul", {});
  const el = h("details", { class: "ses-tasks", hidden: true }, h("summary", { title: tip }, label), list);
  return {
    el,
    async load(sid: string): Promise<void> {
      const all = await agentsGet<Task[]>("tasks", sid).catch(() => []);
      const done = all.filter((t) => t.state === "completed").length;
      const now = all.find((t) => t.state === "in_progress") ?? all.find((t) => t.state === "pending");
      el.hidden = !now;
      if (!now) return;
      mount(label, h("b", {}, T.sessions.tasks(done, all.length)), ` ${now.name}`);
      mount(list, ...all.map((t) => h("li", { class: t.state, title: t.about }, h("i", { "aria-label": T.sessions.taskStates[t.state] }, MARKS[t.state]), t.name)));
    },
  };
}

/** What is not committed yet in the projects this session works in. */
export function changeView(onError: (e: unknown) => void) {
  const open = new Map<string, HTMLElement>();
  const list = h("div", {});
  const again = h("button", { type: "button" }, T.sessions.refresh);
  const el = h("div", { class: "ses-diffs", hidden: true }, h("div", { class: "ses-in" }, h("div", { class: "row" }, h("p", { class: "faint grow" }, T.sessions.changesHelp), again), list));
  let from: [string, string] = ["", ""];

  const draw = async (repo: Repo, file: Change, body: HTMLElement) => {
    const path = `${repo.root}/${file.path}`;
    if (isPicture(file.path)) return mount(body, file.state === "deleted" ? T.sessions.gonePicture : photo({ path }, file.path, h("span", { class: "faint" }, T.sessions.noText)));
    try {
      const patch = await agentsDo(["changes", from[0], file.path, `--root=${repo.root}`]);
      mount(body, patch ? h("pre", {}, lines(patch).map((l) => h("span", { class: l.kind }, `${l.text}\n`))) : h("span", { class: "faint" }, T.sessions.noText));
    } catch (e) {
      onError(e);
    }
  };
  const row = (repo: Repo, file: Change) => {
    const key = `${repo.root}\n${file.path}`;
    const body = h("div", { class: "ses-body" });
    const cut = file.path.lastIndexOf("/") + 1;
    const box = h(
      "details",
      { class: "ses-diff" },
      h("summary", { title: file.path }, h("span", { class: "ellipsis path" }, h("small", {}, file.path.slice(0, cut)), file.path.slice(cut)), file.state === "changed" ? null : h("small", { class: file.state }, T.sessions.fileStates[file.state]), h("span", { class: "count" }, count(file.add, file.del))),
      body,
    );
    box.addEventListener("toggle", () => {
      if (!box.open) open.delete(key);
      else if (!open.has(key)) {
        open.set(key, body);
        void draw(repo, file, body);
      }
    });
    if (open.has(key)) {
      open.set(key, body);
      box.open = true;
      void draw(repo, file, body);
    }
    return box;
  };
  const load = async (sid: string, dir: string) => {
    from = [sid, dir];
    again.disabled = true;
    if (!list.childElementCount) mount(list, h("p", { class: "faint" }, T.sessions.loading));
    try {
      const { git, repos } = await agentsGet<Changes>("changes", sid, `--dir=${dir}`);
      const busy = repos.filter((r) => r.files.length);
      const at = el.scrollTop;
      mount(
        list,
        busy.length ? null : h("p", {}, git ? T.sessions.noChanges : T.sessions.noGit),
        ...busy.map((r) => {
          const sum = (key: "add" | "del") => r.files.reduce((n, f) => n + (f[key] ?? 0), 0);
          return h("section", {}, h("h3", { title: r.root }, last(r.root), h("small", {}, r.branch, ` · ${T.sessions.fileCount(r.files.length + r.more)}`), h("span", { class: "count" }, count(sum("add"), sum("del")))), r.files.map((f) => row(r, f)), r.more ? h("p", { class: "faint" }, T.sessions.moreFiles(r.more)) : null);
        }),
      );
      el.scrollTop = at;
    } catch (e) {
      onError(e);
    }
    again.disabled = false;
  };
  again.addEventListener("click", () => void load(...from));
  return { el, load };
}
