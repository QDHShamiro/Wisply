import type { Choice } from "../dom";
import { T } from "../text";
import type { Ai } from "./session-ais";
import type { Plan, Session } from "./session-data";
import { at, partName } from "./session-usage";

const W = T.sessions.accounts;
const MAIN = "claude";
/** Not an account: opens the page where one is added. */
export const MORE = "more";

export const accountOf = (s: Pick<Session, "account_id">): string => s.account_id || MAIN;

/** What an account has used, each limit with the time it starts anew. */
export function usedOf(plan?: Plan): string {
  if (!plan?.at) return T.sessions.usage.nothing;
  return plan.parts.map((p) => W.part(partName(p), p.used, at(p.reset))).join(" · ") || W.unused;
}

/** The accounts of Claude a session can go on with, each with what is left of it. */
export function accountChoices(ais: Ai[], plans: Plan[], now: string): Choice[] {
  const mine = ais.filter((a) => a.of === MAIN && (a.state !== "missing" || a.id === now));
  const hint = (a: Ai) => (a.state === "signin" ? T.sessions.programs.states.signin : usedOf(plans.find((p) => p.ai === a.id)));
  return [...mine.map((a) => ({ value: a.id, label: a.account || W.main, hint: hint(a) })), { value: MORE, label: W.more, hint: W.moreHint }];
}
