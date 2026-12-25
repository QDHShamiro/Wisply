import { h, icon, mount } from "./dom";
import { T } from "./text";
import { TOKEN_KEY, pair } from "./views/agent-data";
import type { Extras } from "./views/agent-detail";
import { agents } from "./views/agents";
import { asks } from "./views/phone-asks";
import { files, sender } from "./views/phone-files";
import { joined } from "./views/phone-logic";
import { screen } from "./views/phone-screen";
import { starter } from "./views/phone-start";
import { aloud, mic } from "./views/phone-voice";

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

const extras: Extras = (input, note, text) => {
  const add = (path: string) => (input.value = joined(input.value, path));
  return [mic(input, note), sender(T.phone.files.attach, () => "", note, add), aloud(text)].filter((el) => el !== null);
};

async function start(): Promise<void> {
  const code = new URLSearchParams(location.hash.slice(1)).get("pair");
  if (code) {
    history.replaceState(null, "", location.pathname);
    if (!(await pair(code))) return gate(true);
  }
  if (!localStorage.getItem(TOKEN_KEY)) return gate(false);

  const badge = h("i", { class: "badge", hidden: true });
  const count = (n: number) => {
    if (n > Number(badge.textContent || 0)) navigator.vibrate?.(60);
    badge.textContent = String(n);
    badge.hidden = !n;
    document.title = n ? `(${n}) Wisply` : "Wisply";
  };
  const sessions = h("div", {});
  const remote = screen();
  const shelf = files();
  const pages: Record<Tab, { el: HTMLElement; show?: (on: boolean) => void }> = { agents: { el: sessions }, asks: { el: asks(count) }, screen: remote, files: shelf };
  const buttons = new Map<Tab, HTMLElement>();
  const go = (tab: Tab) => {
    for (const t of TABS) {
      pages[t].el.hidden = t !== tab;
      pages[t].show?.(t === tab);
      buttons.get(t)!.classList.toggle("on", t === tab);
      buttons.get(t)!.setAttribute("aria-current", t === tab ? "page" : "false");
    }
    history.replaceState(null, "", `${location.pathname}#${tab}`);
    view.scrollTop = 0;
  };
  for (const t of TABS) buttons.set(t, h("button", { type: "button", onclick: () => go(t) }, icon(t) as unknown as Node, h("span", {}, T.phone.tabs[t]), t === "asks" ? badge : null));
  mount(view, ...TABS.map((t) => pages[t].el));
  document.body.append(h("nav", { class: "ph-tabs" }, ...buttons.values()));
  const wanted = location.hash.slice(1) as Tab;
  go(TABS.includes(wanted) ? wanted : "agents");
  await agents(sessions, undefined, extras, starter());
}

void start();
