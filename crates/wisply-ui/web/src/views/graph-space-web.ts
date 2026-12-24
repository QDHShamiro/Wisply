import type { Attrs, Net } from "./graph-data";
import { arrange, dice, net, project, type Pose } from "./graph-space-layout";
import { POINT_STRIDE, SHOW } from "./graph-space-scene";

const MAIN = 1700;
const HUBS = 24;
const PLATES = 24;
const DIM = 0.12;
const PICK_PX = 9;
const HUB_PX = 4;
const COLOR = 3;
const STAR = [1, 0.97, 0.93];
const PALE = 0.25;
const THREAD = [0.92, 0.92, 0.95];
const REAL = 0.03;
const FEW_REAL = 12;
const APART = 0.4;
const BRIGHT = 0.7;
const FEW_LINES = 30;
const FEW_STARS = 120;

/** Full strength for a few, softer the more there are, so a big hub does not turn white. */
const soft = (n: number, few: number, floor: number) => Math.max(floor, Math.min(1, Math.sqrt(few / n)));

function rgb(color: string): number[] {
  const n = parseInt(color.slice(1, 7), 16);
  return Number.isNaN(n) ? STAR : [(n >> 16) / 255, ((n >> 8) & 255) / 255, (n & 255) / 255];
}

/** The biggest note of every group, so the bright stars spread out instead of clumping. */
function leaders(ranked: number[], group: string[]): number[] {
  const taken = new Set<string>();
  return ranked.filter((i) => group[i] !== "" && !taken.has(group[i]) && taken.add(group[i]));
}

/** The graph in numbers: where each star sits, what is hidden and what is lit. */
export function web(g: Net, home: Map<string, string>, dyed = false) {
  const keys = g.nodes();
  const index = new Map(keys.map((n, i) => [n, i]));
  const attrs = keys.map((n) => g.getNodeAttributes(n));
  const links = g.mapEdges((_e, _a, s, t) => [index.get(s) as number, index.get(t) as number] as [number, number]);
  const group = keys.map((n) => home.get(n) ?? "");
  const at = arrange(group, links);
  const tint = attrs.map((a) => rgb(a.color));
  const rest = tint.map((c) => (dyed ? c.map((v, k) => v + (STAR[k] - v) * PALE) : STAR));
  const byDegree = (a: number, b: number) => attrs[b].deg - attrs[a].deg;
  const ranked = [...keys.keys()].sort(byDegree);
  const main = new Set(ranked.slice(0, MAIN));
  const hub = new Set(leaders(ranked, group).slice(0, HUBS));
  const threads = net(at, [...main]);

  const rand = dice(3);
  const stars = new Float32Array(keys.length * POINT_STRIDE);
  const glow = new Float32Array(keys.length);
  keys.forEach((_, i) => {
    const size = hub.has(i) ? 2.2 + rand() * 1.2 : main.has(i) ? 0.32 + Math.pow(rand(), 3) * 0.9 : 0.24 + rand() * 0.2;
    glow[i] = hub.has(i) ? 1 : main.has(i) ? 0.3 + rand() * 0.55 : 0.3 + rand() * 0.25;
    stars.set([at[i * 3], at[i * 3 + 1], at[i * 3 + 2], ...STAR, size, rand(), glow[i], hub.has(i) ? 1 : 0, 0], i * POINT_STRIDE);
  });

  const hidden = new Uint8Array(keys.length);
  let focused: number | null = null;
  let hovered: number | null = null;
  let lit: Set<number> | null = null;
  let near: number[] = [];
  let cut = 0;

  const edge = (out: number[], a: number, b: number, color: number[], alpha: number) => {
    if (hidden[a] || hidden[b]) return;
    for (const i of [a, b]) out.push(at[i * 3], at[i * 3 + 1], at[i * 3 + 2], ...color, alpha, 0);
  };
  const around = (i: number) => g.neighbors(keys[i]).map((m) => index.get(m) as number);

  return {
    keys,
    at,
    label: (i: number) => attrs[i].label,
    find: (n: string | null): number | null => (n === null ? null : (index.get(n) ?? null)),
    /** The middle of one group, where its name goes. */
    middle: (key: string): number[] => {
      const sum = [0, 0, 0];
      let n = 0;
      attrs.forEach((a, i) => {
        if (a.cluster !== key) return;
        for (let k = 0; k < 3; k++) sum[k] += at[i * 3 + k];
        n++;
      });
      return sum.map((v) => v / (n || 1));
    },
    focused: () => focused,
    hovered: () => hovered,
    dimmed: () => lit !== null,
    shown: () => [keys.length - hidden.reduce((n, off) => n + off, 0), links.length - cut] as [number, number],
    /** Hides what the filter drops; true when something changed. */
    sift: (keep: (a: Attrs) => boolean): boolean => {
      let changed = false;
      attrs.forEach((a, i) => {
        const off = keep(a) ? 0 : 1;
        if (hidden[i] === off) return;
        hidden[i] = off;
        changed = true;
      });
      return changed;
    },
    light: (focus: string | null, hover: string | null) => {
      focused = focus === null ? null : (index.get(focus) ?? null);
      hovered = hover === null ? null : (index.get(hover) ?? null);
      const from = focused ?? hovered;
      const next = from === null ? [] : around(from);
      lit = from === null ? null : new Set([from, hovered ?? from, ...next]);
      near = next.sort(byDegree).slice(0, PLATES);
    },
    /** White stars as on the website, or in the colours of the design; the chosen one and its links take their group colour. */
    stars: (): Float32Array => {
      for (let i = 0; i < keys.length; i++) {
        const on = lit?.has(i) ?? false;
        const show = hidden[i] ? 0 : !lit ? glow[i] : !on ? glow[i] * DIM : hub.has(i) ? 1 : soft(lit.size, FEW_STARS, 0.35);
        stars.set(on ? tint[i] : rest[i], i * POINT_STRIDE + COLOR);
        stars[i * POINT_STRIDE + SHOW] = show;
      }
      return stars;
    },
    /** The website's net of near neighbours; real links lie faintly under it, a big hub's fainter still. */
    links: (): Float32Array => {
      const out: number[] = [];
      for (const [a, b, alpha] of threads) edge(out, a, b, THREAD, alpha);
      cut = 0;
      for (const [a, b] of links) {
        if (hidden[a] || hidden[b]) cut++;
        else {
          const many = Math.min(1, FEW_REAL / Math.max(attrs[a].deg, attrs[b].deg, 1));
          edge(out, a, b, THREAD, (group[a] === group[b] ? REAL : REAL * APART) * many);
        }
      }
      return new Float32Array(out);
    },
    lit: (): Float32Array => {
      const out: number[] = [];
      const from = focused ?? hovered;
      if (from === null) return new Float32Array(out);
      const next = around(from);
      const alpha = BRIGHT * soft(next.length, FEW_LINES, 0.1);
      for (const to of next) edge(out, from, to, tint[to], alpha);
      return new Float32Array(out);
    },
    /** Which stars carry a name: the hovered and chosen ones, then what they link to. */
    wanted: (): [number[], number] => {
      const first = [hovered, focused].filter((i): i is number => i !== null);
      return [[...first, ...near].filter((i) => !hidden[i]), first.length];
    },
    under: (camera: Pose, x: number, y: number, wide: number, tall: number): number | null => {
      let best: number | null = null;
      let closest = PICK_PX;
      for (let i = 0; i < keys.length; i++) {
        if (hidden[i]) continue;
        const p = project(camera, at, i, wide, tall);
        if (!p) continue;
        const reach = Math.hypot(p[0] - x, p[1] - y) - (hub.has(i) ? HUB_PX : 0);
        if (reach >= closest) continue;
        closest = reach;
        best = i;
      }
      return best;
    },
  };
}
