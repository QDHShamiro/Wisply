import { call } from "../api";
import type { Status } from "./agent-data";

export type Session = {
  id: string;
  sid: string;
  /** Which program answers here, missing in a list that was kept from before there was more than Claude. */
  ai?: string;
  ai_name?: string;
  /** What the user calls its account, "" for the main login. */
  account?: string;
  account_id?: string;
  can?: Record<Can, boolean>;
  name: string;
  dir: string;
  dir_short: string;
  status: Status;
  waits: string;
  agent: boolean;
  parent: string;
  hidden: boolean;
  background: boolean;
  /** It runs in a terminal of the user, and Wisply types there what is written here. */
  reach?: boolean;
  since: number;
  last_line: string;
  tokens: number;
  context: number;
  cost_est: number;
  model: string;
  effort: string;
  ultracode: boolean;
  reset_at?: number;
  /** It stands at the limit of its account, and this one has room. */
  offer?: { id: string; name: string; used: number | null };
  /** The agents Claude started itself in here. */
  helpers?: Helper[];
  /** This is such an agent, not a session: it can only be read. */
  helper?: boolean;
};
export type Helper = Pick<Session, "id" | "sid" | "name" | "status" | "since" | "model" | "effort"> & { kind: string };
/** What a session can do that not every AI program offers. */
export type Can = "term" | "window" | "fork" | "ultra" | "under";
/** How much of what the plan of an AI allows is used, in percent. */
export type Plan = { ai: string; name: string; at: number | null; asking: boolean; parts: { key: string; name: string; used: number; reset: number }[] };
/** `more`: a newer list is on its way. `partial`: Claude Code has not answered yet. `warn`: why it could not be asked. */
export type Sessions = { rows: Session[]; older: number; now: number; writes: boolean; more?: boolean; partial?: boolean; warn?: string; plans?: Plan[]; version?: string };
export type Task = { name: string; about: string; state: "pending" | "in_progress" | "completed" };
export type Change = { path: string; add: number | null; del: number | null; state: "changed" | "new" | "deleted" };
export type Repo = { root: string; branch: string; more: number; files: Change[] };
export type Changes = { git: boolean; repos: Repo[] };
export type Asked = { question: string; header?: string; multiSelect?: boolean; options?: { label: string; description?: string }[] };
export type Item = {
  k: "you" | "ai" | "think" | "note" | "bad" | "tool" | "out" | "queued" | "unqueued" | "turn";
  at?: string;
  text?: string;
  id?: string;
  name?: string;
  what?: string;
  more?: string;
  old?: string;
  new?: string;
  bad?: boolean;
  ask?: Asked[];
  /** Where its pictures stand in the talk. */
  pics?: string[];
  path?: string;
  files?: string[];
  secs?: number;
  /** The last words of a turn. */
  end?: boolean;
};
/** What a session with a direct line to Claude does right now. */
export type Turn = {
  rev: number;
  state: "off" | "starting" | "idle" | "working" | "waiting" | "stopping";
  since: number;
  text: string;
  /** The text says where Claude stands, it is not part of the answer. */
  aside: boolean;
  doing: string;
  error: string;
  /** Messages Claude reads after what it does now. */
  next: string[];
  /** Messages Claude never took, and which ones: the same words can come back twice. */
  lost: string[];
  lost_key: string;
  tasks: number;
  /** What helps against the error: install, login or update. */
  fix?: string;
};
export type Piece = { items: Item[]; from?: number; to: number; branch?: boolean; live?: Turn | null };
export type Question = {
  text: string;
  options: string[];
  many?: boolean;
  on?: number[];
  needs: string;
  waits: string;
  /** From here on only with a direct line to Claude. */
  key?: string;
  kind?: "question" | "plan" | "tool";
  title?: string;
  hints?: string[];
  own?: boolean;
  step?: [number, number];
  item?: Item;
};

const KEY = "wisply.sessions";

export const sessionsOn = (): boolean => localStorage.getItem(KEY) !== "off";

export function setSessions(on: boolean): void {
  if (on) localStorage.removeItem(KEY);
  else localStorage.setItem(KEY, "off");
}

/** If another program than Claude answers here. */
export const other = (s: Pick<Session, "ai">): boolean => !!s.ai && s.ai !== "claude";
/** Whose session it is, as far as that is worth a word. */
export const whose = (s: Pick<Session, "ai" | "ai_name" | "account">): string => [other(s) ? s.ai_name : "", s.account].filter(Boolean).join(" · ");
export const can = (s: Session, what: Can): boolean => s.can?.[what] ?? true;

/** So long a session stands in the list after its last turn. The answer of an agent went to its session: it goes sooner. */
const RECENT_S = 24 * 3600;
const AGENT_RECENT_S = 3600;
/** If the list shows it without being asked for older ones: it works, waits for the user or just finished. */
export const current = (s: Session, now: number): boolean => s.status === "running" || s.status === "waiting" || s.waits !== "" || now - s.since < (s.agent ? AGENT_RECENT_S : RECENT_S);

/** An agent that Claude started itself, as a row below its session. */
export const asRow = (a: Helper, of: Session): Session => ({ ...of, ...a, name: a.name || a.kind, helper: true, helpers: [], agent: true, parent: of.id, waits: "", hidden: false, background: false, reach: false, last_line: "", tokens: 0, context: 0, cost_est: 0, ultracode: false, can: { term: false, window: false, fork: false, ultra: false, under: false } });

export async function agentsDo(argv: string[], body?: string): Promise<string> {
  const r = await call(["agents", ...argv], body);
  if (r.code !== 0) throw new Error(r.out.replace(/^err: /, "").split(" -> try:")[0]);
  return r.out;
}

export async function agentsGet<T>(...argv: string[]): Promise<T> {
  return JSON.parse(await agentsDo(argv)) as T;
}
