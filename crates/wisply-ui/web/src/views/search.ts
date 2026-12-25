import { board, type Hit } from "../api";
import { ago, h, icon, mount } from "../dom";
import { about, areaOf, findPages, hrefOf } from "../guide";
import { T } from "../text";

const PAGES_MAX = 4;

export async function search(view: HTMLElement, q: string): Promise<void> {
  const { hits, said } = await board<{ hits: Hit[]; said?: string }>("search", `--words=${q}`);
  const pages = findPages(q).slice(0, PAGES_MAX);
  mount(
    view,
    h(
      "div",
      { class: "page" },
      h("h1", {}, T.search.title),
      h("div", { class: "sub" }, T.search.sub(q)),
      said ? h("div", { class: "state" }, said) : null,
      pages.length ? h("h2", {}, T.search.pages) : null,
      pages.length ? h("div", { class: "find-pages" }, pages.map((n) => h("a", { href: hrefOf(n), "data-area": areaOf(n) }, icon(n), h("b", {}, T.nav[n]), h("span", {}, about(n).what)))) : null,
      pages.length ? h("h2", {}, T.search.notes) : null,
      h(
        "div",
        { class: "list" },
        hits.length
          ? hits.map((n) =>
              h(
                "a",
                { class: "item", href: `#/n/${n.id}`, style: "flex-direction:column;align-items:stretch;gap:2px" },
                h("div", { class: "row" }, h("span", { class: "grow ellipsis" }, n.title), (n.groups ?? []).map((g) => h("span", { class: "tag group" }, g)), h("span", { class: "kind" }, n.project), h("span", { class: "when" }, T.ago(ago(n.updated)))),
                n.snippet ? h("div", { class: "body ellipsis" }, n.snippet) : null,
              ),
            )
          : h("div", { class: "empty" }, pages.length ? T.search.noNotes : T.search.none),
      ),
    ),
  );
}
