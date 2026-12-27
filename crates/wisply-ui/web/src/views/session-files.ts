import { far, pathOf } from "../api";
import { h, icon } from "../dom";
import { T } from "../text";
import { agentsDo } from "./session-data";
import { isPicture, photo } from "./session-pics";

const TAIL = /(?:^|\s+)@"((?:[A-Za-z]:)?[\\/][^"\n]+)"\s*$/;
const MAX_MB = 32;

/** The name without the time Wisply puts before a file it keeps. */
export const nameOf = (path: string) => path.split(/[\\/]/).pop()?.replace(/^\d{13}-/, "") ?? path;

/** A message with its files below it, the way Claude Code reads them. A command keeps them in its own line. */
export function join(text: string, files: string[]): string {
  const t = text.trim();
  return [t, ...files.map((f) => `@"${f.replaceAll("\\", "/")}"`)].filter(Boolean).join(t.startsWith("/") ? " " : "\n");
}

export function split(text: string): { text: string; files: string[] } {
  const files: string[] = [];
  let rest = text;
  for (let m = TAIL.exec(rest); m; m = TAIL.exec(rest)) {
    files.unshift(m[1]);
    rest = rest.slice(0, m.index);
  }
  return { text: rest, files };
}

export function chip(path: string, onRemove?: () => void): HTMLElement {
  const name = nameOf(path);
  const el = h("span", { class: "ses-chip", title: path }, h("span", { class: "ellipsis" }, name));
  if (isPicture(name)) el.prepend(photo({ path }, name));
  if (onRemove) el.append(h("button", { type: "button", "aria-label": T.sessions.removeFile(name), title: T.sessions.removeFile(name), onclick: onRemove }, icon("close")));
  return el;
}

function data(file: File): Promise<string> {
  return new Promise((done, failed) => {
    const reader = new FileReader();
    reader.onload = () => done(String(reader.result).split(",")[1] ?? "");
    reader.onerror = () => failed(new Error(T.sessions.noFile(file.name)));
    reader.readAsDataURL(file);
  });
}

/** Where the files lie. One without a place, like a picture from the clipboard, gets a copy Wisply keeps. */
export async function place(files: File[]): Promise<string[]> {
  return Promise.all(
    files.map(async (f) => {
      const path = await (far()?.keep(f) ?? pathOf(f));
      if (path) return path;
      if (f.size > MAX_MB << 20) throw new Error(T.sessions.bigFile(f.name, MAX_MB));
      return agentsDo(["keep", f.name.replace(/^-+/, "") || "file"], await data(f));
    }),
  );
}
