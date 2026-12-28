import { isFar } from "./api";
import { h, icon, mount } from "./dom";
import { T } from "./text";
import { TOKEN_KEY, pair, paired } from "./views/agent-data";
import { asks } from "./views/phone-asks";
import { files } from "./views/phone-files";
import { startOf } from "./views/phone-logic";
import { get, keep, live } from "./views/phone-net";
import { screen } from "./views/phone-screen";
import { mic } from "./views/phone-voice";
import { sessions } from "./views/sessions";

const view = document.getElementById("view")!;
const TABS = ["agents", "asks", "screen", "files"] as const;
type Tab = (typeof TABS)[number];

function gate(failed: boolean): void {
  const input = h("input", { type: "text", placeholder: T.agents.pairCode, autocomplete: "off", autocapitalize: "off", spellcheck: false }) as HTMLInputElement;
  const note = h("div", { class: "ag-note" }, failed ? T.agents.pairFail : "");
  const go = async () => {
    const code = input.value.trim();
    if (!code) return;
    if (await pair(code)) location.reload();
    else note.textContent = T.agents.pairFail;
  };
  input.addEventListener("keydown", (e) => {
    if (e.key === "Enter") void go();
  });
  mount(
    view,
    h("div", { class: "page ag-page ag-pair" }, h("h1", {}, T.agents.pairTitle), h("div", { class: "sub" }, T.agents.pairHelp), h("div", { class: "row ag-send" }, input, h("button", { type: "button", class: "primary", onclick: () => void go() }, T.agents.pairGo)), note),
  );
}

const folders = async () => ((await get<{ dir: string }[]>("/v1/projects")) ?? []).map((p) => p.dir);

async function start(): Promise<void> {
  const { code, session, tab } = startOf(location.hash);
  if (code) {
    history.replaceState(null, "", `${location.pathname}${session ? `#/agents/${session}` : ""}`);
    if (!(await paired()) && !(await pair(code))) return gate(true);
  }
  if (!localStorage.getItem(TOKEN_KEY)) return gate(false);

  const badge = h("i", { class: "badge", hidden: true });
  const count = (n: number) => {
    if (n > Number(badge.textContent || 0)) navigator.vibrate?.(60);
    badge.textContent = String(n);
    badge.hidden = !n;
    document.title = n ? `(${n}) Wisply` : "Wisply";
  };
  isFar({ call: live, folders, mic, keep });
  const chats = h("div", { class: "ph-chats" });
  const remote = screen();
  const shelf = files();
  const pages: Record<Tab, { el: HTMLElement; show?: (on: boolean) => void }> = { agents: { el: chats }, asks: { el: asks(count) }, screen: remote, files: shelf };
  const buttons = new Map<Tab, HTMLElement>();
  const go = (tab: Tab) => {
    for (const t of TABS) {
      pages[t].el.hidden = t !== tab;
      pages[t].show?.(t === tab);
      buttons.get(t)!.classList.toggle("on", t === tab);
      buttons.get(t)!.setAttribute("aria-current", t === tab ? "page" : "false");
    }
    view.scrollTop = 0;
  };
  for (const t of TABS) buttons.set(t, h("button", { type: "button", onclick: () => go(t) }, icon(t) as unknown as Node, h("span", {}, T.phone.tabs[t]), t === "asks" ? badge : null));
  mount(view, ...TABS.map((t) => pages[t].el));
  document.body.append(h("nav", { class: "ph-tabs" }, ...buttons.values()));
  go(TABS.find((t) => t === tab) ?? "agents");
  await sessions(chats, session);
}

void start();
