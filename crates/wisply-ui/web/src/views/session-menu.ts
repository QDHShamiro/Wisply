import { T, type Words } from "../text";
import { agentsGet } from "./session-data";

export type Model = { value: string; name: string; about: string; efforts: string[]; more: boolean };
export type Command = { name: string; about: string; args: string; from: string; alias: string[]; shell?: boolean; put?: string };
/** How far an AI may go without asking, in its own words. Claude's stand in the texts. */
export type Mode = { value: string; name: string; about: string };
export type Offer = { commands: Command[]; models: Model[]; modes?: Mode[]; usual?: { model: string; effort: string; mode: string }; asking?: boolean; error?: string };

const WISPLY = "plugin wisply";
const FIRST = ["claude", "you", "project", WISPLY];
const LAST = ["account", "screen"];
const ASK_MS = 1500;
const TRIES = 60;
const ABOUT_FROM = 3;
const kept = new Map<string, Offer>();

const own: Command[] = T.sessions.wisply.map(([name, args, about]) => ({ name, args, about, from: WISPLY, alias: [`wisply ${name}`], shell: true }));

function order(c: Command): number {
  const at = FIRST.indexOf(c.from);
  if (at >= 0) return at;
  return LAST.includes(c.from) ? 90 + LAST.indexOf(c.from) : 50;
}

export function group(from: string, W: Words = T.sessions): string {
  if (from === WISPLY) return "Wisply";
  return W.from[from] ?? T.sessions.fromPlugin(from.replace(/^plugin /, ""));
}

const models = new Map<string, Pick<Offer, "models" | "modes" | "usual">>();

/** The commands and models of a folder: what is known at once, then what the AI answers. `again` asks anew after a failure. */
export function offer(dir: string, show: (o: Offer) => void, again = false, ai = ""): () => void {
  let alive = true;
  const other = ai !== "" && ai !== "claude";
  const key = `${other ? ai : ""}\n${dir}`;
  const extra = other ? [] : own;
  // Another folder has other commands, but the AI has the same models there.
  const near = models.get(ai);
  const known = kept.get(key) ?? (near && { commands: extra, ...near, asking: true });
  // Later, because the caller is still being built.
  if (known && !again) queueMicrotask(() => alive && show(known));
  const run = async () => {
    for (let i = 0; alive && i < TRIES; i++) {
      const got = await agentsGet<Offer>("commands", `--dir=${dir}`, ...(other ? [`--ai=${ai}`] : []), ...(again && !i ? ["--fresh"] : []));
      got.commands = [...got.commands, ...extra].sort((a, b) => order(a) - order(b) || a.from.localeCompare(b.from));
      if (got.models.length) models.set(ai, { models: got.models, modes: got.modes, usual: got.usual });
      else if (got.asking && near) Object.assign(got, near);
      kept.set(key, got);
      if (alive) show(got);
      if (!got.asking) return;
      await new Promise((r) => setTimeout(r, ASK_MS));
    }
    throw new Error(T.sessions.slash.failed);
  };
  void run().catch((e: Error) => {
    const last = kept.get(key) ?? { commands: extra, models: [], ...(other ? { modes: [] } : {}) };
    if (alive) show({ ...last, asking: false, error: e.message });
  });
  return () => {
    alive = false;
  };
}

/** The `/` being typed: what stands before it and the letters after it. A path like `C:/x` is none. */
export function slash(before: string): { lead: string; query: string } | null {
  const m = /(?:^|\s)\/(\S*)$/.exec(before);
  return m && { lead: before.slice(0, before.length - m[1].length - 1), query: m[1] };
}

/** Claude Code runs its own commands only as the first word; a skill also works in the middle of a sentence. Of another AI only what has a text of its own does. */
export const inside = (c: Command) => !c.shell && (c.from !== "ai" || !!c.put) && c.from !== "claude" && c.from !== "screen";

/** The line above the list, "" for none. Without a line and a hit the menu closes. */
export function status(o: Offer | null, hits: number, middle: boolean): keyof typeof T.sessions.slash | "" {
  const whole = o?.commands.some((c) => !c.shell && c.from !== "screen");
  if (middle && !hits && whole) return "";
  if (!hits || !whole) {
    if (!o || o.asking) return "loading";
    if (o.error) return "failed";
  }
  if (middle) return hits ? "middle" : "";
  return hits ? "" : "none";
}

const NOT = 9;
/** How well a command fits what was typed: 0 is its name, 1 the name without the plugin, 2 a beginning, 3 a part, 4 only the description. */
export function fits(c: Command, query: string): number {
  const q = query.toLowerCase();
  const names = [c.name, ...c.alias].map((n) => n.toLowerCase());
  if (names.includes(q)) return 0;
  const short = names[0].slice(names[0].indexOf(":") + 1);
  if (short === q) return 1;
  if ([short, ...names].some((n) => n.startsWith(q))) return 2;
  if (names.some((n) => n.includes(q))) return 3;
  return q.length >= ABOUT_FROM && c.about.toLowerCase().includes(q) ? 4 : NOT;
}

export function find(all: Command[], query: string): Command[] {
  if (!query) return all;
  const rated = all.map((c) => ({ c, at: fits(c, query) })).filter((r) => r.at < NOT);
  // `/status` is Claude Code's, not `wisply status`.
  return rated.sort((a, b) => a.at - b.at || Number(!!a.c.shell) - Number(!!b.c.shell)).map((r) => r.c);
}

const plain = (model: string) =>
  model
    .toLowerCase()
    .replace(/^claude-/, "")
    .replace(/-\d{8}$/, "")
    .replace(/[-.]/g, " ")
    .trim();

/** `haiku-4-5-20251001` as people write it: Haiku 4.5. Names of another form stay. */
export const modelName = (model: string) =>
  model.replace(/^(?:claude-)?([a-z])([a-z]+)-(\d+)(?:-(\d{1,2}))?(?:-\d{8})?$/, (_, first: string, rest: string, major: string, minor?: string) => `${first.toUpperCase()}${rest} ${minor ? `${major}.${minor}` : major}`);

/** One model goes by many names: `opus`, `claude-opus-5-6`, `Opus 5.6`. */
export const modelOf = (all: Model[], name: string) => (name ? all.find((m) => m.value === name || plain(m.value) === plain(name) || plain(m.name) === plain(name)) : undefined);
