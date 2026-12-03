import { board, type Savers } from "../api";
import { h, mount } from "../dom";
import { T } from "../text";
import { short } from "./side";

function span(seconds: number): string {
  if (seconds < 90) return `${seconds} s`;
  const min = Math.round(seconds / 60);
  return min < 90 ? `${min} min` : `${(min / 60).toFixed(1)} h`;
}

function rows(d: Savers): HTMLElement {
  const about = (exact: boolean) => (exact ? "" : T.savers.about);
  return h(
    "section",
    { class: "panel" },
    h("h2", { style: "margin-top:0" }, T.savers.title),
    h("div", { class: "srow head" }, h("span", {}, T.savers.saver), h("span", {}, T.savers.runs), h("span", {}, T.savers.saved)),
    d.rows.map((r) =>
      h(
        "div",
        { class: "srow" },
        h("span", { class: "name" }, T.savers.names[r.id] ?? r.id),
        h("span", {}, r.runs.toLocaleString("en-US")),
        h("span", { class: r.saved && r.saved > 0 ? "good" : "faint" }, r.saved === null ? "–" : `${about(r.exact)}${short(r.saved)}`),
        h("span", { class: "why" }, T.savers.notes[r.id]?.(d.bases.recall, d.bases.grep, d.bases.code) ?? ""),
      ),
    ),
    d.rows.some((r) => r.id === "rtk") ? null : h("p", { class: "faint" }, T.savers.noRtk),
    h(
      "div",
      { class: "srow" },
      h("span", { class: "name" }, T.savers.time),
      h("span", {}),
      h("span", { class: d.time?.seconds ? "good" : "faint" }, d.time ? `${T.savers.about}${span(d.time.seconds)}` : "–"),
      h("span", { class: "why" }, d.time ? T.savers.timeNote(d.time.turns, d.time.turn_s) : T.savers.noTime),
    ),
    h(
      "div",
      { class: "srow" },
      h("span", { class: "name" }, T.savers.advisor),
      h("span", {}),
      h("span", { class: d.advisor.on ? "good" : "faint" }, d.advisor.on ? T.savers.advisorOn(d.advisor.on) : T.savers.advisorOff),
      h("span", { class: "why" }, T.savers.advisorNote(d.advisor.calls, short(d.advisor.tokens))),
    ),
  );
}

function models(d: Savers): HTMLElement | null {
  if (!d.models.length) return null;
  const usd = Math.abs(d.cheaper_usd).toFixed(2);
  return h(
    "section",
    { class: "panel" },
    h("h2", { style: "margin-top:0" }, T.savers.models),
    h("div", { class: "mrow head" }, h("span", {}, T.savers.model), h("span", {}, T.savers.requests), h("span", {}, T.savers.tokens), h("span", {}, T.savers.cached), h("span", {}, T.savers.price)),
    d.models.map((m) =>
      h("div", { class: "mrow" }, h("code", {}, m.model), h("span", {}, m.requests.toLocaleString("en-US")), h("span", {}, short(m.tokens)), h("span", {}, short(m.cached)), h("span", {}, m.usd === null ? "–" : `$${m.usd.toFixed(2)}`)),
    ),
    Math.abs(d.cheaper_usd) >= 0.01 ? h("p", { class: "faint" }, d.cheaper_usd > 0 ? T.savers.cheaper(usd) : T.savers.dearer(usd)) : null,
  );
}

/** Filled after the page is up: reading transcripts is the slow part. */
export function savers(range: string): HTMLElement {
  const box = h("div", {}, h("div", { class: "faint", style: "padding:0 0 16px" }, T.savers.loading));
  board<Savers>("savers", range).then(
    (d) => mount(box, rows(d), models(d)),
    (e: Error) => mount(box, h("div", { class: "error" }, e.message)),
  );
  return box;
}
