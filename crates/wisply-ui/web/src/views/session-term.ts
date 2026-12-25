import { FitAddon } from "@xterm/addon-fit";
import { Terminal } from "@xterm/xterm";
import { fit as shade, load, PRESETS } from "../accent";
import { debounce, h } from "../dom";
import { T } from "../text";
import { agentsDo, agentsGet } from "./session-data";
import { join, place } from "./session-files";

/** `id`: a session gets another one when it moves to where it has a terminal. */
type Out = { out: string; to: number; ended?: boolean; id?: string };

const FIT_MS = 150;
const STYLE = "xterm.css";

function style(): Promise<void> {
  if (document.querySelector(`link[href="${STYLE}"]`)) return Promise.resolve();
  return new Promise((done) => document.head.append(h("link", { rel: "stylesheet", href: STYLE, onload: () => done(), onerror: () => done() })));
}

/** The terminal stays dark in every theme, so its colours come from the dark shade. */
function tones() {
  const chosen = load();
  const accent = chosen ? shade(chosen, "dark") : PRESETS[0].hex;
  return { background: "#0f1015", foreground: "#f4f5fb", cursor: accent, selectionBackground: `${accent}59` };
}

export type Shown = { close: () => Promise<unknown>; add: (files: File[]) => void };

export async function terminal(box: HTMLElement, start: string, onEnd: (why: string) => void, onMove: (id: string) => void): Promise<Shown> {
  await style();
  let id = start;
  const css = getComputedStyle(document.documentElement);
  const color = (name: string) => css.getPropertyValue(name).trim();
  const term = new Terminal({
    fontFamily: color("--mono"),
    fontSize: 13,
    cursorBlink: true,
    scrollback: 5000,
    theme: tones(),
  });
  const fit = new FitAddon();
  term.loadAddon(fit);
  term.open(box);
  fit.fit();
  let alive = true;
  let keys: Promise<unknown> = Promise.resolve();
  const size = () => `${term.cols}x${term.rows}`;
  const over = (why: string) => {
    if (!alive) return;
    alive = false;
    onEnd(why);
  };
  const send = (text: string) => {
    keys = keys.then(() => (alive ? agentsDo(["keys", id], text) : "")).catch((e: Error) => over(e.message));
  };
  term.attachCustomKeyEventHandler((e) => {
    const copy = e.ctrlKey && e.key.toLowerCase() === "c" && term.hasSelection();
    if (copy && e.type === "keydown") {
      void navigator.clipboard.writeText(term.getSelection());
      term.clearSelection();
    }
    return !copy && !(e.ctrlKey && e.key.toLowerCase() === "v");
  });
  term.onData(send);
  const add = (files: File[]) =>
    void place(files).then(
      (paths) => {
        term.paste(`${join("", paths).replaceAll("\n", " ")} `);
        term.focus();
      },
      (e: Error) => term.write(`\r\n${e.message}\r\n`),
    );
  const paste = (e: ClipboardEvent) => {
    const files = [...(e.clipboardData?.files ?? [])];
    if (!files.length || e.clipboardData?.getData("text/plain")) return;
    e.preventDefault();
    e.stopPropagation();
    add(files);
  };
  box.addEventListener("paste", paste, true);
  const refit = debounce(() => {
    if (!alive) return;
    fit.fit();
    void agentsDo(["size", id, `--size=${size()}`]).catch(() => "");
  }, FIT_MS);
  const watch = new ResizeObserver(refit);
  watch.observe(box);
  const recolor = () => {
    term.options.theme = tones();
  };
  window.addEventListener("accent", recolor);

  const opened = agentsGet<Out>("term", id, `--size=${size()}`).then((first) => {
    if (first.id && first.id !== id) onMove((id = first.id));
    return first.to;
  });
  const run = async () => {
    let at = await opened;
    while (alive) {
      const next = await agentsGet<Out>("term", id, `--from=${at}`);
      if (!alive) return;
      if (next.out) term.write(next.out);
      at = next.to;
      if (next.ended) return over(T.sessions.termOver);
    }
  };
  void run().catch((e: Error) => over(e.message));
  term.focus();
  return {
    add,
    close() {
      alive = false;
      watch.disconnect();
      window.removeEventListener("accent", recolor);
      box.removeEventListener("paste", paste, true);
      term.dispose();
      // Opening can still give the session another id.
      return opened.then(() => agentsDo(["close", id, "--panel"])).catch(() => "");
    },
  };
}
