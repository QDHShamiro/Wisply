import type { Pose } from "./graph-space-layout";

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
uniform float uGlow;
uniform vec3 uSky, uMistA, uMistB, uOuter, uDisk, uHot, uHaze, uRing;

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
  vec3 col = uSky;
  col += neb * neb * uMistA;
  col += pow(neb, 3.0) * uMistB;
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
  vec3 c = mix(uOuter, uDisk, smoothstep(0.0, 0.5, heat));
  c = mix(c, uHot, smoothstep(0.45, 1.0, heat * (0.7 + 0.6 * n)));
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
    col = acc + (1.0 - alpha) * bg + uGlow * (glow * uHaze + ring * uRing);
  }
  col = aces(col * 1.15);
  col *= mix(0.55, 1.0, smoothstep(1.55, 0.35, length(ndc * vec2(0.85, 1.0))));
  gl_FragColor = vec4(pow(col, vec3(0.4545)), 1.0);
}
`;

export function build(gl: WebGLRenderingContext, vertex: string, fragment: string): WebGLProgram | null {
  const program = gl.createProgram();
  if (!program) return null;
  for (const [kind, source] of [[gl.VERTEX_SHADER, vertex], [gl.FRAGMENT_SHADER, fragment]] as const) {
    const shader = gl.createShader(kind);
    if (!shader) return null;
    gl.shaderSource(shader, source);
    gl.compileShader(shader);
    gl.attachShader(program, shader);
  }
  gl.linkProgram(program);
  return gl.getProgramParameter(program, gl.LINK_STATUS) ? program : null;
}

type Rgb = [number, number, number];
export type Shade = Record<"uSky" | "uMistA" | "uMistB" | "uOuter" | "uDisk" | "uHot" | "uHaze" | "uRing", Rgb>;

const SHADE: Shade = {
  uSky: [0.01, 0.01, 0.011],
  uMistA: [0.085, 0.083, 0.078],
  uMistB: [0.025, 0.03, 0.018],
  uOuter: [0.45, 0.24, 0.1],
  uDisk: [0.95, 0.56, 0.24],
  uHot: [1, 0.94, 0.84],
  uHaze: [1, 0.7, 0.4],
  uRing: [1, 0.85, 0.65],
};
const BRIGHTEST = 8;

/** The light that comes out of the shader's film curve as the screen value `v`. */
function unfilm(v: number): number {
  const want = v ** 2.2;
  let [low, high] = [0, BRIGHTEST];
  for (let i = 0; i < 30; i++) {
    const x = (low + high) / 2;
    const y = x * 1.15;
    if ((y * (2.51 * y + 0.03)) / (y * (2.43 * y + 0.59) + 0.14) < want) low = x;
    else high = x;
  }
  return low;
}

/** The colours of the hole: its own, or a disk in `accent` on a sky in `background`. */
export function shade(accent: string, background: string): Shade {
  const out = { ...SHADE };
  const screen = (color: string) => [1, 3, 5].map((i) => parseInt(color.slice(i, i + 2), 16) / 255);
  if (background) out.uSky = screen(background).map(unfilm) as Rgb;
  if (!accent) return out;
  const own = screen(accent).map((v) => v ** 2.2);
  const toWhite = (share: number) => own.map((v) => v + (1 - v) * share) as Rgb;
  const dark = (share: number) => own.map((v) => v * share) as Rgb;
  return { ...out, uMistA: dark(0.09), uMistB: dark(0.03), uOuter: dark(0.45), uDisk: toWhite(0.08), uHot: toWhite(0.8), uHaze: toWhite(0.2), uRing: toWhite(0.55) };
}

/** The black hole behind the stars, drawn as the first thing of each frame. */
export function hole(gl: WebGLRenderingContext, colors: Shade, glow: number): ((seconds: number, camera: Pose) => void) | null {
  const program = build(gl, VERTEX, FRAGMENT);
  if (!program) return null;
  const buffer = gl.createBuffer();
  gl.bindBuffer(gl.ARRAY_BUFFER, buffer);
  gl.bufferData(gl.ARRAY_BUFFER, new Float32Array([-1, -1, 3, -1, -1, 3]), gl.STATIC_DRAW);
  const at = gl.getAttribLocation(program, "at");
  const [time, pos, right, up, fwd, lens] = ["uTime", "uPos", "uRight", "uUp", "uFwd", "uLens"].map((n) => gl.getUniformLocation(program, n));
  gl.useProgram(program);
  gl.uniform1f(gl.getUniformLocation(program, "uGlow"), glow);
  for (const [name, color] of Object.entries(colors)) gl.uniform3fv(gl.getUniformLocation(program, name), color);
  return (seconds, camera) => {
    gl.useProgram(program);
    gl.bindBuffer(gl.ARRAY_BUFFER, buffer);
    gl.enableVertexAttribArray(at);
    gl.vertexAttribPointer(at, 2, gl.FLOAT, false, 0, 0);
    gl.uniform1f(time, seconds);
    gl.uniform3fv(pos, camera.pos);
    gl.uniform3fv(right, camera.right);
    gl.uniform3fv(up, camera.up);
    gl.uniform3fv(fwd, camera.fwd);
    gl.uniform2fv(lens, camera.lens);
    gl.drawArrays(gl.TRIANGLES, 0, 3);
  };
}
