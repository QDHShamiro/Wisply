import type { Design } from "./graph-design";
import { build, hole, shade } from "./graph-hole";
import { dice, gauss, type Pose } from "./graph-space-layout";
import { LINE_FS, LINE_VS, POINT_FS, POINT_VS } from "./graph-space-shaders";

const DUST = 2600;
const COMETS = 6;
const SEGMENTS = 420;
const CAMERA = ["uPos", "uRight", "uUp", "uFwd", "uLens"];
const POINT_PARTS: [string, number][] = [["aPos", 3], ["aColor", 3], ["aSize", 1], ["aPhase", 1], ["aShow", 1], ["aHub", 1], ["aOrbit", 1]];
const LINE_PARTS: [string, number][] = [["aPos", 3], ["aTint", 4], ["aU", 1]];

/** Floats per star and the place of its visibility in them. */
export const POINT_STRIDE = 11;
export const SHOW = 8;

type Batch = { draw: (mode: number) => void; fill: (data: Float32Array) => void };
type Comet = { line: Float32Array; head: number; length: number; speed: number; radius: number; e1: number[]; e2: number[] };
type Uniforms = Record<string, WebGLUniformLocation | null>;

export type Scene = {
  stars: (data: Float32Array) => void;
  links: (data: Float32Array) => void;
  lit: (data: Float32Array) => void;
  draw: (camera: Pose, seconds: number, wide: number, tall: number, dimmed: boolean) => void;
  stop: () => void;
};

/** One buffer of interleaved float attributes for one program. */
function batch(gl: WebGLRenderingContext, program: WebGLProgram, parts: [string, number][]): Batch {
  const buffer = gl.createBuffer();
  const stride = parts.reduce((n, [, size]) => n + size, 0);
  const spots = parts.map(([name, size]) => [gl.getAttribLocation(program, name), size] as const);
  let rows = 0;
  return {
    fill: (data) => {
      rows = data.length / stride;
      gl.bindBuffer(gl.ARRAY_BUFFER, buffer);
      gl.bufferData(gl.ARRAY_BUFFER, data, gl.DYNAMIC_DRAW);
    },
    draw: (mode) => {
      if (!rows) return;
      gl.bindBuffer(gl.ARRAY_BUFFER, buffer);
      let offset = 0;
      for (const [spot, size] of spots) {
        gl.enableVertexAttribArray(spot);
        gl.vertexAttribPointer(spot, size, gl.FLOAT, false, stride * 4, offset * 4);
        offset += size;
      }
      gl.drawArrays(mode, 0, rows);
    },
  };
}

function dust(share: number): Float32Array {
  const rand = dice(7);
  const count = Math.round(DUST * share);
  const out = new Float32Array(count * POINT_STRIDE);
  for (let i = 0; i < count; i++) {
    const r = 10.5 + Math.pow(rand(), 1.4) * 10;
    const height = gauss(rand) * 0.6 * (r / 10.5);
    out.set([r, height, rand() * Math.PI * 2, 1, 0.97, 0.93, 0.18 + rand() * 0.32, rand(), 0.2 + rand() * 0.45, 0, 1], i * POINT_STRIDE);
  }
  return out;
}

const unit = (v: number[]) => v.map((x) => x / (Math.hypot(...v) || 1));
const cross = (a: number[], b: number[]) => [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]];
const orbit = (c: Comet, t: number) => [0, 1, 2].map((k) => (c.e1[k] * Math.cos(t) + c.e2[k] * Math.sin(t)) * c.radius);

function comets(): Comet[] {
  const rand = dice(11);
  return Array.from({ length: COMETS }, () => {
    const radius = 34 + rand() * 20;
    const normal = unit([gauss(rand), 0.4 + rand() * 0.6, gauss(rand) + 1.2]);
    const e1 = unit(cross([1, 0, 0], normal));
    const e2 = unit(cross(normal, e1));
    const c = { line: new Float32Array((SEGMENTS + 1) * 8), head: rand(), length: 0.22 + rand() * 0.16, speed: (0.006 + rand() * 0.01) * (rand() < 0.5 ? 1 : -1), radius, e1, e2 };
    for (let i = 0; i <= SEGMENTS; i++) c.line.set([...orbit(c, (i / SEGMENTS) * Math.PI * 2), 1, 0.98, 0.95, 0.9, i / SEGMENTS], i * 8);
    return c;
  });
}

function aim(gl: WebGLRenderingContext, u: Uniforms, camera: Pose): void {
  gl.uniform3fv(u.uPos, camera.pos);
  gl.uniform3fv(u.uRight, camera.right);
  gl.uniform3fv(u.uUp, camera.up);
  gl.uniform3fv(u.uFwd, camera.fwd);
  gl.uniform2fv(u.uLens, camera.lens);
}

/** Draws the hole, the stars, their links, the dust ring and the comets. Null without a real GPU. */
export function scene(canvas: HTMLCanvasElement, design: Design): Scene | null {
  const gl = canvas.getContext("webgl", { alpha: false, antialias: true, depth: false, powerPreference: "high-performance", failIfMajorPerformanceCaveat: true });
  const points = gl && build(gl, POINT_VS, POINT_FS);
  const lines = gl && build(gl, LINE_VS, LINE_FS);
  const behind = gl && hole(gl, shade(design.accent, design.background), design.glow);
  if (!gl || !points || !lines || !behind) return null;
  const uniforms = (program: WebGLProgram, names: string[]): Uniforms => Object.fromEntries(names.map((n) => [n, gl.getUniformLocation(program, n)]));
  const pu = uniforms(points, [...CAMERA, "uTime", "uScale", "uGlow"]);
  const lu = uniforms(lines, [...CAMERA, "uHead", "uLen", "uDim"]);
  const cloud = batch(gl, points, POINT_PARTS);
  const ring = batch(gl, points, POINT_PARTS);
  const heads = batch(gl, points, POINT_PARTS);
  const web = batch(gl, lines, LINE_PARTS);
  const bright = batch(gl, lines, LINE_PARTS);
  const trails = comets().map((c) => {
    const drawn = batch(gl, lines, LINE_PARTS);
    drawn.fill(c.line);
    return { ...c, drawn };
  });
  ring.fill(dust(design.dust));

  const threads = (camera: Pose, seconds: number, dimmed: boolean) => {
    gl.useProgram(lines);
    aim(gl, lu, camera);
    gl.uniform1f(lu.uLen, 0);
    gl.uniform1f(lu.uDim, dimmed ? 0.25 : 1);
    web.draw(gl.LINES);
    gl.uniform1f(lu.uDim, 1);
    bright.draw(gl.LINES);
    const tips = new Float32Array(trails.length * POINT_STRIDE);
    trails.forEach((c, i) => {
      const head = (((c.head + seconds * c.speed) % 1) + 1) % 1;
      gl.uniform1f(lu.uHead, head);
      gl.uniform1f(lu.uLen, c.length);
      c.drawn.draw(gl.LINE_STRIP);
      tips.set([...orbit(c, head * Math.PI * 2), 1, 0.97, 0.93, 2.4, 0.5, 1, 0, 0], i * POINT_STRIDE);
    });
    heads.fill(tips);
  };

  return {
    stars: cloud.fill,
    links: web.fill,
    lit: bright.fill,
    draw: (camera, seconds, wide, tall, dimmed) => {
      if (canvas.width !== wide || canvas.height !== tall) {
        canvas.width = wide;
        canvas.height = tall;
      }
      gl.viewport(0, 0, wide, tall);
      gl.disable(gl.BLEND);
      behind(seconds, camera);
      gl.enable(gl.BLEND);
      gl.blendFunc(gl.SRC_ALPHA, gl.ONE);
      threads(camera, seconds, dimmed);
      gl.useProgram(points);
      aim(gl, pu, camera);
      gl.uniform1f(pu.uTime, seconds);
      gl.uniform1f(pu.uGlow, design.glow);
      const scale = tall / (2 * camera.lens[1]);
      gl.uniform1f(pu.uScale, scale);
      ring.draw(gl.POINTS);
      gl.uniform1f(pu.uScale, scale * design.size);
      cloud.draw(gl.POINTS);
      gl.uniform1f(pu.uScale, scale);
      heads.draw(gl.POINTS);
    },
    stop: () => gl.getExtension("WEBGL_lose_context")?.loseContext(),
  };
}
