const GOLDEN = Math.PI * (3 - Math.sqrt(5));
const BIG = 14;
const FLAT = 0.55;
const SPREAD = 0.75;
const SPREAD_MAX = 7.5;
const PULL = 0.25;
const ROUNDS = 2;
const REACH = 8;
const RAYS = 30;
const SEED = 20261203;

export const HOLE = 14;

export type Pose = { pos: number[]; right: number[]; up: number[]; fwd: number[]; lens: [number, number] };

export function dice(seed = SEED): () => number {
  let s = seed % 2147483647;
  return () => ((s = (s * 16807) % 2147483647) - 1) / 2147483646;
}

export function gauss(rand: () => number): number {
  return Math.sqrt(-2 * Math.log(rand() || 1e-9)) * Math.cos(2 * Math.PI * rand());
}

type Rand = () => number;

/** A point on a flat shell: `turn` around the axis, `y` from -1 to 1. */
function shell(r: number, y: number, turn: number): [number, number, number] {
  const ring = Math.sqrt(1 - y * y);
  return [r * ring * Math.cos(turn), r * y * FLAT, r * ring * Math.sin(turn)];
}

/** Centre and spread per group: the big ones close and even, the many small ones further out. */
function homes(group: string[], rand: Rand): Map<string, number[]> {
  const size = new Map<string, number>();
  for (const key of group) if (key) size.set(key, (size.get(key) ?? 0) + 1);
  const order = [...size].sort((a, b) => b[1] - a[1] || (a[0] < b[0] ? -1 : 1));
  const home = new Map<string, number[]>();
  order.forEach(([key, n], rank) => {
    const big = rank < BIG;
    const of = big ? Math.min(BIG, order.length) : order.length - BIG;
    const i = big ? rank : rank - BIG;
    const r = big ? 23 + rand() * 9 : 28 + Math.pow(rand(), 0.8) * 24;
    home.set(key, [...shell(r, 1 - (2 * (i + 0.5)) / of, i * GOLDEN), Math.min(SPREAD_MAX, SPREAD * Math.cbrt(n))]);
  });
  return home;
}

function scatter(group: string[], rand: Rand): Float32Array {
  const home = homes(group, rand);
  const at = new Float32Array(group.length * 3);
  group.forEach((key, i) => {
    const c = home.get(key);
    if (c) at.set([c[0] + gauss(rand) * c[3], c[1] + gauss(rand) * c[3] * 0.7, c[2] + gauss(rand) * c[3]], i * 3);
    else at.set(shell(15 + Math.pow(rand(), 0.8) * 42, rand() * 2 - 1, rand() * Math.PI * 2), i * 3);
  });
  return at;
}

/** Moves linked nodes of one group a bit towards each other. */
function pull(at: Float32Array, group: string[], links: [number, number][]): void {
  const sum = new Float32Array(at.length);
  const n = new Int32Array(group.length);
  const add = (from: number, to: number) => {
    for (let k = 0; k < 3; k++) sum[to * 3 + k] += at[from * 3 + k];
    n[to]++;
  };
  for (const [a, b] of links) {
    if (group[a] !== group[b]) continue;
    add(a, b);
    add(b, a);
  }
  for (let i = 0; i < at.length; i++) {
    const count = n[Math.floor(i / 3)];
    if (count) at[i] += (sum[i] / count - at[i]) * PULL;
  }
}

/** Pushes everything that landed inside the hole back out. */
function clear(at: Float32Array, rand: Rand): void {
  for (let i = 0; i < at.length; i += 3) {
    const d = Math.hypot(at[i], at[i + 1], at[i + 2]);
    if (d >= HOLE) continue;
    const far = HOLE + 0.01 + rand() * 5;
    if (d < 1e-3) at[i] = far;
    else for (let k = 0; k < 3; k++) at[i + k] *= far / d;
  }
}

/** Places every node in a cloud with its group, the groups on a flat shell around the hole. */
export function arrange(group: string[], links: [number, number][]): Float32Array {
  const rand = dice();
  const at = scatter(group, rand);
  for (let round = 0; round < ROUNDS; round++) pull(at, group, links);
  clear(at, rand);
  return at;
}

export type Thread = [number, number, number];

/** The website's net: every one of `among` joins its two or three nearest, plus a few long faint rays. */
export function net(at: Float32Array, among: number[]): Thread[] {
  const rand = dice(5);
  const gap = (a: number, b: number) => Math.hypot(at[a * 3] - at[b * 3], at[a * 3 + 1] - at[b * 3 + 1], at[a * 3 + 2] - at[b * 3 + 2]);
  const seen = new Set<string>();
  const out: Thread[] = [];
  for (const a of among) {
    const close: [number, number][] = [];
    for (const b of among) {
      if (a === b) continue;
      const d = gap(a, b);
      if (d <= REACH) close.push([d, b]);
    }
    close.sort((x, y) => x[0] - y[0]);
    for (const [d, b] of close.slice(0, rand() < 0.3 ? 3 : 2)) {
      const key = a < b ? `${a} ${b}` : `${b} ${a}`;
      if (seen.has(key)) continue;
      seen.add(key);
      out.push([a, b, 0.19 * (1 - d / REACH) + 0.04]);
    }
  }
  for (let i = 0; i < RAYS && among.length; i++) {
    const a = among[Math.floor(rand() * among.length)];
    const b = among[Math.floor(rand() * among.length)];
    const d = gap(a, b);
    if (d >= 10 && d <= 26) out.push([a, b, 0.06]);
  }
  return out;
}

/** The camera on a sphere around `target`, the same numbers the hole and the stars draw with. */
export function pose(azimuth: number, lift: number, dist: number, target: number[], fov: number, aspect: number): Pose {
  const [sa, ca, sl, cl] = [Math.sin(azimuth), Math.cos(azimuth), Math.sin(lift), Math.cos(lift)];
  const half = Math.tan((fov * Math.PI) / 360);
  return {
    pos: [target[0] + dist * cl * sa, target[1] + dist * sl, target[2] + dist * cl * ca],
    right: [ca, 0, -sa],
    up: [-sl * sa, cl, -sl * ca],
    fwd: [-cl * sa, -sl, -cl * ca],
    lens: [half * aspect, half],
  };
}

/** Screen position and depth of one point, or null behind the camera. */
export function project(p: Pose, at: Float32Array, i: number, wide: number, tall: number): [number, number, number] | null {
  const x = at[i * 3] - p.pos[0];
  const y = at[i * 3 + 1] - p.pos[1];
  const z = at[i * 3 + 2] - p.pos[2];
  const depth = x * p.fwd[0] + y * p.fwd[1] + z * p.fwd[2];
  if (depth < 0.1) return null;
  const sx = (x * p.right[0] + y * p.right[1] + z * p.right[2]) / (depth * p.lens[0]);
  const sy = (x * p.up[0] + y * p.up[1] + z * p.up[2]) / (depth * p.lens[1]);
  return [((sx + 1) / 2) * wide, ((1 - sy) / 2) * tall, depth];
}
