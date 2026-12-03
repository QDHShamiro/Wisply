import { frame } from "./graph-pace";
import type { Stage } from "./graph-style";

const SCALE = 0.5;
const MAX_WIDE = 880;
const GAP_S = 0.066;
const SPIN = 0.037;
const DIST = 50;
const LIFT = 0.215;
const FOV = 45;
const PAN_AZIMUTH = 0.6;
const PAN_LIFT = 0.35;
const LIFT_MIN = 0.06;
const LIFT_MAX = 0.6;
const ZOOM = 0.18;
const NEAR = 0.8;
const AWAY = 1.25;

export type Hole = { draw: (seconds?: number) => void; stop: () => void };

const VERTEX = `
attribute vec2 at;
varying vec2 vUv;
void main(){ vUv = at * 0.5 + 0.5; gl_Position = vec4(at, 0.0, 1.0); }
`;

const FRAGMENT = `
precision highp float;
varying vec2 vUv;
uniform float uTime;
uniform vec3 uPos, uRight, uUp, uFwd;
uniform vec2 uLens;

const float RS = 1.0;
const float DISK_IN = 2.3;
const float DISK_OUT = 10.0;
const float BOUND = 17.0;

float hash(vec3 p){
  p = fract(p * 0.3183099 + vec3(0.1, 0.2, 0.3));
  p *= 17.0;
  return fract(p.x * p.y * p.z * (p.x + p.y + p.z));
}
float noise(vec3 x){
  vec3 i = floor(x), f = fract(x);
  f = f * f * (3.0 - 2.0 * f);
  return mix(mix(mix(hash(i), hash(i + vec3(1,0,0)), f.x),
                 mix(hash(i + vec3(0,1,0)), hash(i + vec3(1,1,0)), f.x), f.y),
             mix(mix(hash(i + vec3(0,0,1)), hash(i + vec3(1,0,1)), f.x),
                 mix(hash(i + vec3(0,1,1)), hash(i + vec3(1,1,1)), f.x), f.y), f.z);
}
float fbm(vec3 p){
  float v = 0.0, a = 0.5;
  for (int i = 0; i < 5; i++){ v += a * noise(p); p = p * 2.03 + vec3(1.7, 9.2, 3.1); a *= 0.5; }
  return v;
}
vec3 background(vec3 d){
  vec3 q = d * 2.0 + vec3(0.0, 0.0, uTime * 0.003);
  float n = fbm(q + fbm(q * 1.6 + 4.0) * 0.9);
  float neb = smoothstep(0.38, 0.9, n);
  vec3 col = vec3(0.010, 0.010, 0.011);
  col += neb * neb * vec3(0.085, 0.083, 0.078);
  col += pow(neb, 3.0) * vec3(0.025, 0.03, 0.018);
  vec3 sp = d * 380.0;
  float hs = hash(floor(sp));
  if (hs > 0.988) col += smoothstep(0.32, 0.0, length(fract(sp) - 0.5)) * (hs - 0.988) / 0.012 * 0.55;
  return col;
}
vec4 disk(vec3 p, vec3 rd){
  float r = length(p.xz);
  if (r < DISK_IN || r > DISK_OUT) return vec4(0.0);
  float x = (r - DISK_IN) / (DISK_OUT - DISK_IN);
  float phi = atan(p.z, p.x);
  float a1 = phi + uTime * 0.32;
  float a2 = phi + uTime * 0.12;
  vec3 q1 = vec3(cos(a1) * r * 0.9, sin(a1) * r * 0.9, r * 1.6);
  vec3 q2 = vec3(cos(a2) * r * 1.1, sin(a2) * r * 1.1, r * 2.2 + 7.0);
  float n1 = fbm(q1 * 1.4 + fbm(q1 * 2.2) * 1.3);
  float n2 = fbm(q2 * 1.2 + fbm(q2 * 1.8 + 3.0) * 1.4);
  float n = mix(n1, n2, smoothstep(0.1, 0.7, x));
  float radial = smoothstep(0.0, 0.05, x) * pow(1.0 - x, 1.4);
  float dens = radial * (0.25 + 1.5 * n * n);
  vec3 tang = normalize(vec3(-p.z, 0.0, p.x));
  float v = sqrt(0.5 / r) * 0.9;
  float D = 1.0 / (inversesqrt(1.0 - v * v) * (1.0 - v * dot(tang, -rd)));
  float heat = pow(DISK_IN / r, 1.3);
  vec3 c = mix(vec3(0.45, 0.24, 0.10), vec3(0.95, 0.56, 0.24), smoothstep(0.0, 0.5, heat));
  c = mix(c, vec3(1.0, 0.94, 0.84), smoothstep(0.45, 1.0, heat * (0.7 + 0.6 * n)));
  c *= (0.6 + 2.6 * heat) * D * D * D * (0.5 + n);
  return vec4(c, clamp(dens * 1.1, 0.0, 0.96));
}
vec3 aces(vec3 x){
  return clamp((x * (2.51 * x + 0.03)) / (x * (2.43 * x + 0.59) + 0.14), 0.0, 1.0);
}
void main(){
  vec2 ndc = vUv * 2.0 - 1.0;
  vec3 rd = normalize(uFwd + uRight * ndc.x * uLens.x + uUp * ndc.y * uLens.y);
  vec3 ro = uPos;
  vec3 col;
  float b = dot(ro, rd);
  float c = dot(ro, ro) - BOUND * BOUND;
  float disc = b * b - c;
  if (disc < 0.0 || (c > 0.0 && -b < 0.0)){
    col = background(rd);
  } else {
    vec3 p = ro + rd * max(-b - sqrt(max(disc, 0.0)), 0.0);
    vec3 v = rd;
    vec3 hv = cross(p, v);
    float h2 = dot(hv, hv);
    vec3 acc = vec3(0.0);
    float alpha = 0.0, glow = 0.0, ring = 0.0;
    bool absorbed = false;
    for (int i = 0; i < 220; i++){
      float r = length(p);
      float dt = clamp(0.055 * r, 0.025, 0.7);
      vec3 prev = p;
      v += -1.5 * h2 * p / pow(r, 5.0) * dt;
      p += v * dt;
      if (prev.y * p.y < 0.0){
        vec4 d = disk(mix(prev, p, prev.y / (prev.y - p.y)), normalize(v));
        acc += (1.0 - alpha) * d.rgb * d.a;
        alpha += (1.0 - alpha) * d.a;
      }
      float rr = length(p);
      float rxz = length(p.xz);
      glow += (1.0 - alpha) * exp(-abs(p.y) * 2.2) * smoothstep(DISK_OUT + 4.0, DISK_IN, rxz) * smoothstep(1.8, DISK_IN + 0.4, rxz) * dt * 0.03;
      ring += (1.0 - alpha) * exp(-pow(abs(rr - 1.55) * 6.0, 2.0)) * dt * 0.05;
      if (rr < RS){ absorbed = true; break; }
      if (rr > BOUND && dot(p, v) > 0.0) break;
      if (alpha > 0.985) break;
    }
    vec3 bg = absorbed ? vec3(0.0) : background(normalize(v));
    if (absorbed){ glow *= 0.35; ring = 0.0; }
    col = acc + (1.0 - alpha) * bg + glow * vec3(1.0, 0.7, 0.4) + ring * vec3(1.0, 0.85, 0.65);
  }
  col = aces(col * 1.15);
  col *= mix(0.55, 1.0, smoothstep(1.55, 0.35, length(ndc * vec2(0.85, 1.0))));
  gl_FragColor = vec4(pow(col, vec3(0.4545)), 1.0);
}
`;

function build(gl: WebGLRenderingContext): WebGLProgram | null {
  const program = gl.createProgram();
  if (!program) return null;
  for (const [kind, source] of [[gl.VERTEX_SHADER, VERTEX], [gl.FRAGMENT_SHADER, FRAGMENT]] as const) {
    const shader = gl.createShader(kind);
    if (!shader) return null;
    gl.shaderSource(shader, source);
    gl.compileShader(shader);
    gl.attachShader(program, shader);
  }
  gl.linkProgram(program);
  return gl.getProgramParameter(program, gl.LINK_STATUS) ? program : null;
}

const clamp = (v: number, low: number, high: number) => Math.min(high, Math.max(low, v));

/** The black hole behind the graph. Without a real GPU it removes its canvas and the plain nebula stays. */
export function hole(canvas: HTMLCanvasElement, live: Stage): Hole | null {
  const gl = canvas.getContext("webgl", { antialias: false, depth: false, failIfMajorPerformanceCaveat: true, preserveDrawingBuffer: false });
  const program = gl && build(gl);
  if (!gl || !program) {
    canvas.remove();
    return null;
  }
  gl.useProgram(program);
  gl.bindBuffer(gl.ARRAY_BUFFER, gl.createBuffer());
  gl.bufferData(gl.ARRAY_BUFFER, new Float32Array([-1, -1, 3, -1, -1, 3]), gl.STATIC_DRAW);
  const at = gl.getAttribLocation(program, "at");
  gl.enableVertexAttribArray(at);
  gl.vertexAttribPointer(at, 2, gl.FLOAT, false, 0, 0);
  const [time, pos, right, up, fwd, lens] = ["uTime", "uPos", "uRight", "uUp", "uFwd", "uLens"].map((n) => gl.getUniformLocation(program, n));

  let now = performance.now() / 1000;
  let drawn = -1;
  let dead = false;
  const paint = () => {
    const wide = canvas.clientWidth;
    const tall = canvas.clientHeight;
    if (dead || !wide || !tall) return;
    const k = Math.min(SCALE, MAX_WIDE / wide);
    const w = Math.max(1, Math.round(wide * k));
    const h = Math.max(1, Math.round(tall * k));
    if (canvas.width !== w || canvas.height !== h) {
      canvas.width = w;
      canvas.height = h;
      gl.viewport(0, 0, w, h);
    }
    const cam = live.getCamera();
    const azimuth = now * SPIN + (cam.x - 0.5) * PAN_AZIMUTH;
    const lifted = clamp(LIFT + (cam.y - 0.5) * PAN_LIFT, LIFT_MIN, LIFT_MAX);
    const dist = DIST * clamp(cam.ratio ** ZOOM, NEAR, AWAY);
    const [sa, ca, sl, cl] = [Math.sin(azimuth), Math.cos(azimuth), Math.sin(lifted), Math.cos(lifted)];
    const half = Math.tan((FOV * Math.PI) / 360);
    gl.uniform1f(time, now);
    gl.uniform3f(pos, dist * cl * sa, dist * sl, dist * cl * ca);
    gl.uniform3f(right, ca, 0, -sa);
    gl.uniform3f(up, -sl * sa, cl, -sl * ca);
    gl.uniform3f(fwd, -cl * sa, -sl, -cl * ca);
    gl.uniform2f(lens, half * (wide / tall), half);
    gl.drawArrays(gl.TRIANGLES, 0, 3);
  };
  const queue = frame(paint);
  const resized = new ResizeObserver(queue);
  resized.observe(canvas);
  const lost = () => {
    dead = true;
    canvas.remove();
  };
  canvas.addEventListener("webglcontextlost", lost);
  return {
    draw: (seconds) => {
      if (seconds === undefined) return queue();
      if (seconds - drawn < GAP_S) return;
      now = drawn = seconds;
      queue();
    },
    stop: () => {
      dead = true;
      resized.disconnect();
      canvas.removeEventListener("webglcontextlost", lost);
      gl.getExtension("WEBGL_lose_context")?.loseContext();
    },
  };
}
