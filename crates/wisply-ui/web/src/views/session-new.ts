import { call, far } from "../api";
import { h, pick } from "../dom";
import { T, wordsOf } from "../text";
import { type Ais, creditLeft, isClaude, knownAis, programName, watchAis, works } from "./session-ais";
import { agentsDo, type Session } from "./session-data";
import { join } from "./session-files";
import { drafts } from "./session-drafts";
import { byThumb, composer, dropOn, type Kind, type Now, refill, setter, ultra } from "./session-input";
import type { Mode, Model } from "./session-menu";

const DIRS_MAX = 12;
const ELSE = "?";

/** One folder comes as `C:/x` and as `C:\\x\\`. */
const same = (dir: string) => dir.replaceAll("\\", "/").replace(/\/+$/, "").toLowerCase();
const last = (dir: string) => dir.split(/[\\/]/).filter(Boolean).pop() ?? dir;

export function starter(rows: Session[], under: Session | null, onDone: (id: string, text: string) => void, onClose: () => void, onPrograms: (id: string) => void): { el: HTMLElement; close: () => void } {
  const recent = [...rows].sort((a, b) => b.since - a.since).map((r) => r.dir);
  const dirs = [under?.dir ?? "", ...recent].filter((d, i, all) => d && all.findIndex((o) => same(o) === same(d)) === i).slice(0, DIRS_MAX);
  let dir = dirs[0] ?? "";
  let models: Model[] = [];
  let modes: Mode[] | undefined;
  let usual: Partial<Now> | undefined;
  let all: Ais | null = knownAis();
  /** Chosen by hand. A helper is always Claude. */
  let picked = "";
  const ai = () => (under ? "claude" : picked || all?.default || "claude");
  const words = () => wordsOf(programName(all?.ais.find((a) => a.id === ai())));
  const now: Now = { model: "", effort: "", mode: "" };
  let ultracode: "on" | "off" = "off";
  const ultraBox = h("div", {});
  const drawUltra = () =>
    ultraBox.replaceChildren(
      ultra(ultracode === "on", (v) => {
        ultracode = v;
        drawUltra();
        ultraBox.querySelector("button")?.focus();
      }),
    );
  drawUltra();
  const where = h("div", {});
  const drawWhere = () =>
    where.replaceChildren(
      pick([...(dir ? [] : [{ value: "", label: T.sessions.chooseDir }]), ...dirs.map((d) => ({ value: d, label: last(d), hint: d })), ...(far() ? [] : [{ value: ELSE, label: T.sessions.otherDir }])], dir, async (v) => {
        const before = dir;
        if (v === ELSE) {
          const r = await call(["pick-folder", dir]);
          if (r.code === 0 && r.out) {
            dir = r.out;
            if (!dirs.includes(dir)) dirs.unshift(dir);
          }
          drawWhere();
        } else dir = v;
        if (dir !== before) text.reload();
      }),
    );
  drawWhere();
  void far()?.folders().then((more) => {
    dirs.push(...more.filter((d) => !dirs.some((o) => same(o) === same(d))));
    if (where.querySelector(".open")) return;
    const none = !dir;
    dir ||= dirs[0] ?? "";
    drawWhere();
    if (none && dir) text.reload();
  });
  const error = h("div", { class: "error", role: "alert" });
  const place = under ? `new.${under.id}` : "new";
  const text = composer({
    dir: () => dir,
    ai: () => (isClaude(ai()) ? "claude" : ai()),
    words,
    rows: 5,
    placeholder: under ? T.sessions.taskAgent : T.sessions.taskNew,
    live: false,
    onSend: () => form.requestSubmit(),
    onError: (e) => (error.textContent = e),
    onChange: () => drafts.set(place, text.draft()),
    onOffer: (o) => {
      [models, modes, usual] = [o.models, o.modes, o.usual];
      for (const { el } of kinds) refill(el, drawSets);
    },
  });
  const name = h("input", { type: "text", maxlength: "60", placeholder: T.sessions.namePlaceholder, "aria-label": T.sessions.name });
  const start = h("button", { type: "submit", class: "primary" }, under ? T.sessions.startAgent : T.sessions.startNew);
  /** Set by the button that leads to a terminal, until the form is through. */
  let outside = false;
  const outsideButton = h("button", { type: "button", hidden: true, title: T.sessions.startTermHelp, onclick: () => ((outside = true), form.requestSubmit()) }, T.sessions.startTerm);
  const line = (label: string, help: string | HTMLElement, el: HTMLElement) => h("div", { class: "ses-field" }, h("div", {}, h("b", {}, label), typeof help === "string" ? h("small", {}, help) : help), el);
  const kinds = (["model", "effort", "mode"] as Kind[]).map((kind) => ({ kind, el: h("div", {}), help: h("small", {}) }));
  const lines = kinds.map(({ kind, el, help }) => line(T.sessions[kind], help, el));
  const ultraLine = line(T.sessions.ultra, T.sessions.ultraHelp, ultraBox);
  const nameHelp = h("small", {});
  const drawSets = () => {
    for (const [i, { kind, el, help }] of kinds.entries()) {
      if (el.querySelector(".open")) continue;
      const chosen = (v: string) => {
        now[kind] = v;
        drawSets();
      };
      const field = setter(kind, now, models, true, chosen, modes, words(), usual);
      help.textContent = words()[`${kind}Help`];
      lines[i].hidden = field.hidden;
      el.replaceChildren(field);
    }
  };
  const who = h("div", {});
  const drawWho = () => {
    const claude = isClaude(ai());
    ultraLine.hidden = !claude;
    if (!claude && ultracode === "on") {
      ultracode = "off";
      drawUltra();
    }
    outsideButton.hidden = !!under || !!far() || !all?.ais.find((a) => a.id === ai())?.can.window;
    nameHelp.textContent = words().nameHelp;
    text.say(under ? T.sessions.taskAgent : words().taskNew);
    // Before the first answer of this AI the choices of the one before must not stand here.
    if (!claude) modes ??= [];
    else modes = undefined;
    drawSets();
    if (under || !all) return;
    const P = T.sessions.programs;
    const here = all.ais.filter((a) => a.state !== "missing" || a.id === ai());
    const list = here.map((a) => ({ value: a.id, label: a.name, hint: a.credit && a.state !== "missing" ? creditLeft(a.credit) : a.state === "signin" || a.state === "missing" ? P.states[a.state] : "" }));
    refill(who, () => who.replaceChildren(pick(far() ? list.filter((l) => all?.ais.some((a) => a.id === l.value && works(a))) : [...list, { value: ELSE, label: T.sessions.aiMore, hint: T.sessions.aiMoreHint }], ai(), chooseAi)));
  };
  const chooseAi = (id: string) => {
    const a = all?.ais.find((x) => x.id === id);
    if (!a || !works(a)) return onPrograms(a ? id : "");
    picked = id;
    changedAi();
  };
  const changedAi = () => {
    [models, modes, usual] = [[], undefined, undefined];
    Object.assign(now, { model: "", effort: "", mode: "" });
    drawWho();
    text.reload();
  };
  drawWho();
  const stopAis = under
    ? () => {}
    : watchAis(
        (got) => {
          const before = ai();
          all = got;
          if (ai() === before) drawWho();
          else changedAi();
        },
        (e) => (error.textContent = e.message),
      );
  const form = h(
    "form",
    {
      class: "ses-new",
      onsubmit: async (e: Event) => {
        e.preventDefault();
        const there = outside;
        outside = false;
        if (start.disabled || text.talks()) return;
        error.textContent = "";
        await text.settled();
        const draft = text.draft();
        const first = join(draft.text, draft.files);
        if (under && !first) {
          error.textContent = T.sessions.needsTask;
          return text.area.focus();
        }
        if (!dir) {
          error.textContent = T.sessions.needsDir;
          return;
        }
        start.disabled = true;
        start.textContent = T.sessions.starting;
        const args = [`--dir=${dir}`, `--ai=${under || !all ? "" : ai()}`, ...Object.entries(now).map(([k, v]) => `--${k}=${v}`), `--ultracode=${ultracode}`, `--name=${name.value.trim()}`, `--under=${under?.id ?? ""}`];
        try {
          if (there) {
            await agentsDo(["window", ...args], first);
            drafts.set(place, { text: "", files: [] });
            return onClose();
          }
          const { id } = JSON.parse(await agentsDo(["open", ...args], first)) as { id: string };
          drafts.set(place, { text: "", files: [] });
          onDone(id, first);
        } catch (x) {
          error.textContent = (x as Error).message;
          start.disabled = false;
          start.textContent = under ? T.sessions.startAgent : T.sessions.startNew;
        }
      },
    },
    h("h2", {}, under ? T.sessions.newAgentFor(under.name || under.dir_short) : T.sessions.newSession),
    h("p", { class: "faint" }, under ? T.sessions.agentHelp : T.sessions.newHelp),
    h("div", {}, h("b", { onclick: () => text.area.focus() }, T.sessions.first), text.el, h("small", { class: "faint" }, T.sessions.keys)),
    under ? null : line(T.sessions.ai, T.sessions.aiHelp, who),
    line(T.sessions.dir, T.sessions.dirHelp, where),
    ...lines,
    ultraLine,
    line(T.sessions.name, nameHelp, name),
    h("div", { class: "ses-go" }, error, h("div", { class: "row" }, start, outsideButton, h("button", { type: "button", onclick: () => onClose() }, T.sessions.cancel))),
  );
  text.set(drafts.get(place));
  dropOn(form, text.add);
  queueMicrotask(() => byThumb() || text.area.focus());
  return { el: form, close: () => (stopAis(), text.close()) };
}
