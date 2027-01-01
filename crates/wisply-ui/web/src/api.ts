export type Done = { code: number; out: string };

declare global {
  interface Window {
    lt: { done(id: number, code: number, out: string): void };
    ipc: { postMessage(message: string): void };
    /** The version of the program around this page. After an update it is older than that of the daemon. */
    wisply?: string;
    chrome?: { webview?: { postMessageWithAdditionalObjects?(message: string, objects: File[]): void } };
  }
}

const waiting = new Map<number, (d: Done) => void>();
let next = 1;

window.lt = {
  done(id, code, out) {
    const resolve = waiting.get(id);
    if (resolve) {
      waiting.delete(id);
      resolve({ code, out });
    }
  },
};

/** What a phone brings along instead of the window around the page. */
export type Far = {
  call: (argv: string[], body?: string) => Promise<Done>;
  /** The folders a new session can start in. */
  folders: () => Promise<string[]>;
  mic: (field: HTMLTextAreaElement, note: HTMLElement) => HTMLElement;
  /** Puts a file on the PC and says where it lies, "" when it is small enough to go along with the command. */
  keep: (file: File) => Promise<string>;
};
let phone: Far | null = null;
export const far = (): Far | null => phone;
export const isFar = (f: Far): void => void (phone = f);

export function call(argv: string[], body?: string): Promise<Done> {
  if (phone) return phone.call(argv, body);
  const id = next++;
  return new Promise((resolve) => {
    waiting.set(id, resolve);
    window.ipc.postMessage(JSON.stringify({ id, argv, body }));
  });
}

/** Where a file from a drop, the clipboard or a file dialog lies on the disk, "" for one without a place. */
export function pathOf(file: File): Promise<string> {
  const view = window.chrome?.webview;
  const id = next++;
  return new Promise((resolve) => {
    waiting.set(id, (r) => resolve((JSON.parse(r.out) as string[])[0] ?? ""));
    try {
      if (view?.postMessageWithAdditionalObjects) return view.postMessageWithAdditionalObjects(`paths ${id}`, [file]);
    } catch {
      // WebView2 refuses a file that is not on the disk, like a picture that was just cut out of the screen.
    }
    waiting.delete(id);
    resolve("");
  });
}

function clean(out: string): string {
  return out.replace(/^err: /, "").split(" -> try:")[0];
}

export async function board<T>(...args: string[]): Promise<T> {
  const r = await call(["board", ...args]);
  if (r.code !== 0) throw new Error(clean(r.out));
  return JSON.parse(r.out) as T;
}

export async function save(path: string, body: string, mtime: number): Promise<{ ok?: boolean; conflict?: boolean; mtime: number }> {
  const r = await call(["board", "save", path, "--mtime", String(mtime)], body);
  if (r.code !== 0) throw new Error(clean(r.out));
  return JSON.parse(r.out);
}

export async function plain(...argv: string[]): Promise<string> {
  const r = await call(argv);
  if (r.code !== 0) throw new Error(clean(r.out));
  return r.out;
}

export async function boardWith<T>(body: string, ...args: string[]): Promise<T> {
  const r = await call(["board", ...args], body);
  if (r.code !== 0) throw new Error(clean(r.out));
  return JSON.parse(r.out) as T;
}

export type Entry = {
  id: number;
  task: string;
  kind: string;
  priority: string;
  status: string;
  wait: string;
  project: string;
  list: string;
  assignee: string;
  who: string;
  source: string;
  server: string;
  level: string;
  count: number;
  origin: string;
  first_seen: number;
  last_seen: number;
  created: number;
  updated: number;
  has_body: boolean;
  has_log: boolean;
  last_note: string;
};
export type Change = { id: number; at: number; who: string; field: string; old: string; new: string; batch: string; undone: boolean | number };
export type EntryFull = Entry & { body: string; excerpt: string; note: string; fingerprint: string; muted: boolean; history: Change[] };
export type ServerRow = { name: string; enabled: boolean; log: string; checked: number; ok: number; error: string; started: number; bugs: number; warns: number; usable: boolean };
export type Servers = { rows: ServerRow[]; problem: string; on: boolean };
export type Mute = { fingerprint: string; server: string; title: string; at: number };
export type ListRun = Run & { project: string };
export type ListData = {
  rows: Entry[];
  mutes: Mute[];
  sessions: ListRun[];
  servers: Servers;
  projects: string[];
  kinds: string[];
  prios: string[];
  statuses: string[];
  waits: string[];
  now: number;
  stamp: string;
};
export type MemoryRow = NoteRow & { snippet: string; hits: number };
export type MemoryData = {
  shelves: { source: string; count: number }[];
  sessions_total: number;
  projects: { name: string; count: number }[];
  groups: { name: string; count: number }[];
  page: number;
  offset: number;
  total: number;
  rows?: MemoryRow[];
  sessions?: ListRun[];
};
export type IntelData = {
  days: string[];
  daily: Record<string, number[]>;
  score: number[];
  gain: number[];
  knowledge: number[];
  points: [string, number][];
  weeks: Record<string, [number, number]>;
  totals: Record<string, number>;
  best: number;
  best_day: string | null;
  first: number;
  now: number;
};

/** `errors` and `again` per 100 steps, `stops` per 100 things the user asked for (null: nobody asked). `running`: the week we are in. */
export type SmartWeek = { week: string; score: number; sessions: number; calls: number; errors: number; again: number; stops: number | null; asked: number; running: boolean };
/** `help`: what to do instead. `told`: the AI hears about it at the start of a session. */
export type Mistake = { text: string; now: number; before: number; help: string | null; told: boolean };
export type SmartApp = { id: string; calls: number; weeks: SmartWeek[] };
export type Smart = { apps: SmartApp[]; often: Mistake[]; at: number; now: number; counting: boolean };
export type CompareRow = { task: string; ok: boolean; ms: number; tokens: number; steps: number; cost: number };
/** `version` is missing in runs from before 7.5.2. */
export type CompareRun = { at: number; version?: string; model: string; with: CompareRow[]; without: CompareRow[] };
export type Compare = { running: boolean; stopping: boolean; done: number; total: number; why: string; plan: { pct: number; age: number } | null; blocked: string | null; runs: CompareRun[] };

export type SetupItem = { key: string; area: string; level: "ok" | "warn" | "fail"; say: string; fix: string; act: "none" | "safe" | "ask" | "hand"; left: boolean };
/** `result` is null before the first check. `back`: null when it cannot be taken back. */
export type Setup = {
  at: number;
  running: boolean;
  why: string;
  on: boolean;
  result: { points: number; areas: { area: string; of: number; points: number | null }[]; items: SetupItem[] } | null;
  done: { at: number; key: string; say: string; back: string | null }[];
};

export type Card = { name: string; notes: number; todos: number; sessions: number; last: number; title: string };
export type Pulse = { pid: number; up: number; working: number; queued: number; drafts: number; notes: number; problem: string };
export type Home = Pulse & { projects: Card[] };
export type InsightCmd = { cmd: string; runs: number; err: number; err_pct: number; avg_ms: number; avg_tokens: number; tokens: number; snap_after: number | null; waits: boolean };
export type InsightFailure = { cmd: string; error: string; count: number };
export type InsightFinding = { kind: string; cmd: string; text: string; proof: string };
export type Light = { tone: "good" | "warn" | "bad"; err_pct: number; avg_ms: number; runs: number };
export type Insight = { commands: InsightCmd[]; failures: InsightFailure[]; findings: InsightFinding[]; light: Light };
/** `next`: the version that waits to be installed. `from`: the one before, if Wisply came here by an update. */
export type Version = { version: string; next: string | null; from: string | null };
export type Side = { light: Light; badges: { todos: number; insight: number; news?: number }; live: { cmd: string; age: number; project: string | null; title: string | null }[]; working: number; memory: boolean; game: boolean; wisply?: Version };
export type NoteRow = { id: number; title: string; project: string; kind: string; source: string; updated: number; path: string; groups?: string[] };
export type Todo = { id: number; task: string; status: string; list: string; note: string; updated: number };
export type Run = { id: string; title: string; summary: string; next: string; last: number; status: string };
export type Project = { name: string; about: string; notes: NoteRow[]; todos: Todo[]; sessions: Run[] };
export type Note = NoteRow & {
  body: string;
  mtime: number;
  editable: boolean;
  links: string[];
  tags: string[];
  backlinks: { id: number; title: string }[];
  seen?: Seen;
};
export type Origin = { session: string; title: string; project: string; cwd: string; ai: string; started: number; last: number };
export type Use = { session: string; how: string; n: number; t: number; title: string; project: string; cwd: string; ai: string };
export type Seen = {
  origin: Origin | null;
  session: string;
  via: string;
  source: string;
  kind: string;
  created: number;
  hits: number;
  files: string[];
  file: string;
  uses: Use[];
  counts: { how: string; sessions: number; times: number }[];
};
export type RoomRow = { name: string; n: number; in: number; out: number; saved: number; tokens: number };
export type Room = {
  span: string;
  rows: number;
  squeezed: number;
  in: number;
  out: number;
  saved: number;
  tokens: number;
  avg_ms: number;
  reloads: number;
  holdouts: number;
  errors: number;
  reload_pct: number;
  last_error: string;
  acts: RoomRow[];
  tools: RoomRow[];
  days: RoomRow[];
  top: { ref: string; tool: string; act: string; kind: string | null; in: number; out: number; saved: number; t: number }[];
};
export type Learning = {
  on: boolean;
  auto: boolean;
  queued: number;
  learned: number;
  last: string;
  error: string;
  now: { session: string; title: string; project: string; via: string; part: number; since: number } | null;
  done: { session: string; title: string; project: string; added: number; t: number }[];
  chain: string[];
  poll_ms: number;
};
export type Skill = {
  name: string;
  about: string;
  state: string;
  guide: string | null;
  params: string[];
  runs: number | null;
  ok: number | null;
  fail: number | null;
  ms: number | null;
  saved: number | null;
  before_ms: number | null;
  default: boolean;
  weak: boolean;
  hint: string | null;
  practice: { ok?: number; fail?: number } | null;
};
export type Hit = NoteRow & { score: number; snippet: string };
export type GraphData = { nodes: [string, string, string, string, number][]; edges: [number, number][] };
export type LiveRow = { sid: string; cmd: string; ref: string; ok: boolean; error?: string; t: string; age: number; count: number; project?: string; title?: string };
export type Live = { sessions: LiveRow[]; working_s: number; poll_ms: number };
export type TokenGroup = { name: string; runs: number; used: number; without: number | null; saved: number | null };
export type Savers = {
  title: string;
  rows: { id: string; runs: number; used: number | null; saved: number | null; exact: boolean }[];
  time: { turns: number; turn_s: number; seconds: number } | null;
  advisor: { on: string | null; calls: number; tokens: number };
  models: { model: string; requests: number; tokens: number; cached: number; usd: number | null }[];
  cheaper_usd: number;
  bases: { recall: number; grep: number; code: number };
  /** The ids of the savers, in the order of the numbers of a day. */
  savers: string[];
  days: SaverDay[];
  today: string;
  /** Dollars per million input tokens, null when no model of these days has a known price. */
  price: number | null;
};
/** `used`: fresh tokens of all Claude chats. `saved`: what each saver kept away from them. */
export type SaverDay = { date: string; used: number; saved: number[] };
/** `about`: a day from before Wisply counted this exactly. */
export type Best = { date: string; saved: number; about: boolean };
export type Limit = { key: string; name: string; used: number; reset: number };
export type TokenData = {
  title: string;
  by: "day" | "week" | "month";
  runs: number;
  used: number;
  without: number;
  saved: number;
  groups: TokenGroup[];
  series: { date: string; used: number; saved: number }[];
  top: { cmd: string; saved: number }[];
  cmds: { cmd: string; runs: number; used: number; without: number | null; saved: number | null }[];
  first: string | null;
  gap: string | null;
  /** The last day that was not counted exactly. */
  about: string | null;
  best: Best | null;
  scripts: { steps: number; kept: number } | null;
  routines: { runs: number; saved: number } | null;
  brain: { snaps: number; saved: number } | null;
  trimmed: { tokens: number; since: string | null } | null;
  page: number;
  screenshot: number;
  video: number;
};
