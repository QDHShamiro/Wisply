import { far } from "../api";
import { h, icon, mount } from "../dom";
import { T } from "../text";
import { agentsDo, agentsGet } from "./session-data";

type Heard = { rev: number; state: "open" | "hear" | "tidy" | "done" | "failed" | "gone"; note: string; text: string };
type Ready = { words: boolean; live: boolean; mb: number; busy: boolean; percent: number; error: string };
type Talk = { id: number; before: string; after: string; ending: boolean; send: boolean };
type Options = { changed: () => void; send: () => void; onError: (text: string) => void };

const HOLD_MS = 250;
const NOTE_MS = 6000;
const LOAD_LOOK_MS = 700;
/** Set once the user does not want the words while talking. */
const NO_LIVE = "wisply-mic-no-live";

/** What stands under the input once a talk is over. */
export function ended(got: { note: string; text: string }): string {
  const W = T.sessions.mic;
  if (got.text) return got.note === "game" ? W.game : got.note ? W.rough : "";
  return got.note === "down" ? W.down : got.note === "game" ? W.paused : W.nothing;
}

/** The microphone of an input: what is said stands in it while one talks, sending stays with the user. */
export function mic(area: HTMLTextAreaElement, o: Options) {
  const W = T.sessions.mic;
  let talk: Talk | null = null;
  let holding = 0;
  let held = false;
  let fading = 0;
  let loading = false;

  const line = h("div", { class: "ses-hear", role: "status", hidden: true });
  const button = h("button", { type: "button", class: "ses-plus ses-mic", title: W.help, "aria-label": W.name, "aria-pressed": "false", onclick: () => (talk ? end() : void start()) }, icon("mic"));
  button.hidden = !!far() || !navigator.userAgent.includes("Windows");

  const tell = (state: string, text = "") => {
    clearTimeout(fading);
    line.hidden = !text;
    line.dataset.state = state;
    mount(line, h("i", {}), text);
    button.setAttribute("aria-pressed", String(state === "hear"));
    button.dataset.state = state;
    if (state === "note") fading = window.setTimeout(() => tell(""), NOTE_MS);
  };
  const write = (t: Talk, text: string) => {
    const gap = text && t.before && !/\s$/.test(t.before) ? " " : "";
    const front = t.before + gap + text;
    const after = text && t.after && !/^\s/.test(t.after) ? ` ${t.after}` : t.after;
    if (area.value === front + after) return;
    area.value = front + after;
    area.setSelectionRange(front.length, front.length);
    o.changed();
  };
  const close = (state = "", text = "") => {
    talk = null;
    held = false;
    tell(state, text);
  };
  const offer = (text: string, no: () => void) => {
    tell("offer", text);
    const yes = h("button", { type: "button", onclick: () => void load() }, W.get);
    line.append(yes, h("button", { type: "button", class: "ghost", onclick: () => (no(), tell(""), area.focus()) }, W.later));
  };
  const load = async () => {
    if (loading) return;
    loading = true;
    try {
      for (let now = await agentsGet<Ready>("hear", "get"); ; now = await agentsGet<Ready>("hear", "ready")) {
        if (!now.busy) {
          if (now.error) throw new Error(now.error);
          tell("note", W.loaded);
          return;
        }
        tell("load", W.loads(now.percent));
        line.append(h("progress", { max: 100, value: now.percent, "aria-label": W.loads(now.percent) }));
        await new Promise((go) => setTimeout(go, LOAD_LOOK_MS));
        if (!line.isConnected) return;
      }
    } catch (e) {
      tell("");
      o.onError((e as Error).message);
    } finally {
      loading = false;
    }
  };
  /** True when the speech model is missing and the line now offers it. */
  const lacks = async () => {
    const now = await agentsGet<Ready>("hear", "ready").catch(() => null);
    if (!now || now.words || now.live) return false;
    if (now.busy) void load();
    else offer(W.need(now.mb), () => {});
    return true;
  };
  const offerLive = async () => {
    if (localStorage.getItem(NO_LIVE)) return;
    const now = await agentsGet<Ready>("hear", "ready").catch(() => null);
    if (now && !now.live && !now.busy && now.mb && !talk) offer(W.needLive(now.mb), () => localStorage.setItem(NO_LIVE, "1"));
  };
  const forget = (t: Talk) => t.id && void agentsDo(["hear", "drop", String(t.id)]).catch(() => "");

  const start = async () => {
    if (loading) return;
    const [from, to] = [area.selectionStart, area.selectionEnd];
    const t: Talk = { id: 0, before: area.value.slice(0, from), after: area.value.slice(to), ending: false, send: false };
    talk = t;
    area.focus();
    tell("open", W.opens);
    try {
      const begun = await agentsGet<{ id: number; live: boolean }>("hear", "start");
      t.id = begun.id;
      if (talk !== t) return void forget(t);
      if (t.ending) stop(t);
      for (let rev = 0; talk === t; ) {
        const got = await agentsGet<Heard>("hear", "next", String(t.id), String(rev));
        if (talk !== t) return;
        rev = got.rev;
        if (got.state === "failed") throw new Error(W.failed);
        if (got.state === "gone") return close();
        write(t, got.text);
        if (got.state === "done") {
          forget(t);
          close("note", ended(got));
          if (t.send && got.text) o.send();
          if (begun.live === false && got.text && !got.note) void offerLive();
          return;
        }
        if (got.state === "tidy" || t.ending) tell("tidy", t.send ? W.sends : W.tidy);
        else if (got.state === "hear") tell("hear", held ? W.hearsHeld : begun.live === false ? W.hearsLater : W.hears);
      }
    } catch (e) {
      if (talk !== t) return;
      close();
      if (!t.id && (await lacks())) return;
      o.onError((e as Error).message);
    }
  };
  const stop = (t: Talk) => void agentsDo(["hear", "stop", String(t.id)]).catch(() => "");
  const end = () => {
    if (!talk || talk.ending) return;
    talk.ending = true;
    tell("tidy", W.tidy);
    if (talk.id) stop(talk);
  };
  /** Ends without the last words. What stands in the input stays, or goes with `undo`. */
  const drop = (undo = false) => {
    const t = talk;
    if (!t) return;
    close();
    forget(t);
    if (undo) write(t, "");
  };

  area.addEventListener("input", () => drop());
  area.addEventListener("keydown", (e) => {
    if (talk && e.key === "Escape") {
      e.preventDefault();
      e.stopImmediatePropagation();
      return drop(true);
    }
    if (e.key !== " " || button.hidden || e.ctrlKey || e.altKey || e.shiftKey || e.metaKey || e.isComposing) return;
    if (held || holding) return e.preventDefault();
    if (area.value || talk || e.repeat) return;
    e.preventDefault();
    holding = window.setTimeout(() => {
      holding = 0;
      held = true;
      void start();
    }, HOLD_MS);
  });
  const up = () => {
    if (held) end();
    held = false;
  };
  area.addEventListener("keyup", (e) => {
    if (e.key !== " ") return;
    if (holding) {
      clearTimeout(holding);
      holding = 0;
      area.setRangeText(" ", area.selectionStart, area.selectionEnd, "end");
      o.changed();
    }
    up();
  });
  area.addEventListener("blur", () => {
    clearTimeout(holding);
    holding = 0;
    up();
  });

  return {
    button,
    line,
    /** Whether Enter belongs to the talk: it ends it, and sends the text once it is ready only when pressed again. */
    enter(): boolean {
      if (!talk) return false;
      if (!talk.ending) end();
      else {
        talk.send = true;
        tell("tidy", W.sends);
      }
      return true;
    },
    drop,
  };
}
