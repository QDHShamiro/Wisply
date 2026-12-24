import { h, mount } from "../dom";
import { T } from "../text";
import { get, post } from "./phone-net";
import { mic } from "./phone-voice";

type Project = { dir: string; name: string; recent: boolean };

const MODELS = ["", "opus", "sonnet", "haiku"];

/// A new Claude session in one of the projects of the PC.
export function starter(): HTMLElement {
  const note = h("div", { class: "ag-note", role: "status" });
  const project = h("select", { "aria-label": T.phone.start.project }) as HTMLSelectElement;
  const model = h("select", { "aria-label": T.phone.start.model }, ...MODELS.map((m) => h("option", { value: m }, m || T.phone.start.usual))) as HTMLSelectElement;
  const text = h("textarea", { rows: "4", maxlength: "4000", placeholder: T.phone.start.text }) as HTMLTextAreaElement;
  const go = h("button", { type: "button", class: "primary" }, T.phone.start.go) as HTMLButtonElement;
  const form = h("div", { class: "ph-card", hidden: true }, h("div", { class: "ph-extras" }, project, model), text, h("div", { class: "ph-extras" }, mic(text, note), h("div", { class: "grow" }), go));
  const toggle = h("button", { type: "button" }, T.phone.start.open);
  toggle.addEventListener("click", async () => {
    form.hidden = !form.hidden;
    toggle.textContent = form.hidden ? T.phone.start.open : T.phone.start.close;
    note.textContent = "";
    if (form.hidden || project.options.length) return;
    const all = await get<Project[]>("/v1/projects");
    mount(project, ...(all ?? []).map((p) => h("option", { value: p.dir }, p.name)));
    if (!all?.length) note.textContent = all ? T.phone.start.none : T.phone.offline;
  });
  go.addEventListener("click", async () => {
    const words = text.value.trim();
    if (!words || !project.value) return;
    go.disabled = true;
    const r = await post("/v1/agents", { dir: project.value, text: words, model: model.value });
    go.disabled = false;
    note.textContent = r.ok ? T.phone.start.done : r.status === 0 ? T.phone.offline : T.phone.failed;
    if (!r.ok) return;
    text.value = "";
    form.hidden = true;
    toggle.textContent = T.phone.start.open;
  });
  return h("div", { class: "ph-start" }, toggle, form, note);
}
