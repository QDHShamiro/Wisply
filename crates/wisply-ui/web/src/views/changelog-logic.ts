/** The longest a short point may be. */
const LONG = 120;
/** A colon this early only ends a label, not what the point says. */
const LABEL = 25;
/** So many short points of each kind stand under a version, the rest is in the full text. */
export const POINTS = 3;

/** Text and code of a line, without the other marks of markdown. */
export type Bit = { text: string; code: boolean };

/** Where the first sentence ends: a point in code or in brackets does not count, nor one inside a word or a number. */
function sentence(line: string): number {
  let [code, deep] = [false, 0];
  for (let i = 0; i < line.length; i++) {
    const c = line[i];
    if (c === "`") code = !code;
    if (code) continue;
    if (c === "(") deep++;
    if (c === ")") deep = Math.max(0, deep - 1);
    const ends = i + 1 >= line.length || line[i + 1] === " ";
    if (deep || !ends || !".:!?".includes(c) || (c === ":" && i < LABEL)) continue;
    if (/\b(e\.g|i\.e|etc|vs|ca|no)$/i.test(line.slice(0, i))) continue;
    return i;
  }
  return line.length;
}

/** True when neither code nor a bracket is still open at the end. */
const closed = (part: string) => part.split("`").length % 2 === 1 && part.split("(").length === part.split(")").length;

/** Shortens at a comma or a bracket, else at a word, and never inside code or a bracket. */
function cut(line: string): string {
  if (line.length <= LONG) return line;
  const head = line.slice(0, LONG);
  const whole = (at: number) => at > LONG / 3 && closed(head.slice(0, at));
  const at = [", ", " (", "; "].map((s) => head.lastIndexOf(s)).filter(whole).sort((a, b) => b - a)[0];
  if (at) return head.slice(0, at);
  for (let space = head.lastIndexOf(" "); space > 0; space = head.lastIndexOf(" ", space - 1)) if (whole(space)) return `${head.slice(0, space)}…`;
  return `${head.replaceAll("`", "")}…`;
}

/** The first sentence of a point in short. */
export function brief(item: string): Bit[] {
  const line = item.split(/\n(?=\s*[-*] )|\n\n/)[0].replace(/\s+/g, " ").replace(/\[([^\]]+)\]\([^)]*\)/g, "$1").replace(/\*\*([^*]+)\*\*/g, "$1").trim();
  const short = cut(line.slice(0, sentence(line)));
  return short.split("`").map((text, i) => ({ text, code: i % 2 === 1 })).filter((b) => b.text);
}

/** The points of a version by kind. Text without a heading or a list is one point of no kind. */
export function partsOf(body: string): { kind: string; items: string[] }[] {
  return body
    .split(/^(?=### )/m)
    .map((part) => {
      const [, kind = "", text = part] = /^### (.+)\n([^]*)$/.exec(part) ?? [];
      return { kind: kind.trim(), items: text.split(/^- /m).map((i) => i.trim()).filter(Boolean) };
    })
    .filter((p) => p.items.length);
}
