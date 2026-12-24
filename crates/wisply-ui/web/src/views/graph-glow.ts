import type { FragmentLayer } from "sigma/rendering";
import { DEFAULT_NODE_PRIMITIVES } from "sigma/types";

export const TAU = Math.PI * 2;
export const HALO = 4;
const GLOW = 1.3;
const FALLOFF = 1.9;
const OCCLUDE = 0.4;
const HOT = 0.65;
const SOFT = 0.55;
const SWAY = 0.3;
const PICK = 1.4;
const FAR = 1000;
const PHASE = "u_phase";
const GLOW_PX = 5.5;
const REF_SIZE = 1.6;
const FIT = 0.9;
const REACH_MAX = 400;
const CROWD_FROM = 3000;
const CROWD_MIN = 0.3;

const PLAIN_KEY = "wisply.graph.plain";
const read = (area: "sessionStorage" | "localStorage") => {
  try {
    return globalThis[area]?.getItem(PLAIN_KEY) === "1";
  } catch {
    return false;
  }
};
const write = (area: "sessionStorage" | "localStorage", on = true) => {
  try {
    if (on) globalThis[area]?.setItem(PLAIN_KEY, "1");
    else globalThis[area]?.removeItem(PLAIN_KEY);
  } catch {
    return;
  }
};

export const clock = { phase: 0 };

export const guard = {
  plain: read("sessionStorage") || read("localStorage"),
  trip() {
    this.plain = true;
    write("sessionStorage");
  },
  pin() {
    this.trip();
    write("localStorage");
  },
  /** The user asks for the glow again. */
  reset() {
    this.plain = false;
    write("sessionStorage", false);
    write("localStorage", false);
  },
};

export function crowd(count: number): number {
  return count > CROWD_FROM ? Math.max(CROWD_MIN, Math.sqrt(CROWD_FROM / count)) : 1;
}

export function reach(extent: number, view: number, count = 0): number {
  const px = (FIT * Math.max(view, 1)) / Math.max(extent, 1);
  return Math.min(REACH_MAX, Math.max(HALO, (GLOW_PX * crowd(count)) / (px * REF_SIZE)));
}

const num = (n: number) => (Number.isInteger(n) ? n.toFixed(1) : String(n));

export function halo(glow = 1): FragmentLayer {
  const core = num(1 / HALO);
  const glsl = `
uniform float ${PHASE};
vec4 layer_halo(vec4 v_fillColor) {
  float d = length(context.uv);
  float own = fract(sin(dot(v_id.xyz, vec3(12.9898, 78.233, 37.719))) * 43758.5453);
  float sway = 1.0 + ${num(SWAY)} * sin(${PHASE} + own * ${num(TAU)});
  float body = 1.0 - smoothstep(${core} * ${num(SOFT)}, ${core}, d);
  float aura = pow(max(0.0, 1.0 - d), ${num(FALLOFF)}) * ${num(GLOW * glow)} * sway;
  vec3 base = v_fillColor.rgb;
  vec3 hot = mix(base, vec3(1.0), ${num(HOT)});
  vec3 lit = min(hot * body + base * aura * (1.0 - body), vec3(1.0));
  float a = max(body, aura * ${num(OCCLUDE)});
  #ifdef PICKING_MODE
  if (d > ${core} * ${num(PICK)}) context.sdf = ${num(FAR)};
  #endif
  return vec4(lit / max(a, 0.0001), a * v_fillColor.a);
}`;
  return {
    name: "halo",
    uniforms: [],
    attributes: [{ name: "fillColor", size: 4, type: WebGL2RenderingContext.UNSIGNED_BYTE, normalized: true, source: "color" }],
    glsl,
    lifecycle: (ctx) => {
      let at: WebGLUniformLocation | null = null;
      return {
        beforeRender() {
          at ??= ctx.getUniformLocation(PHASE);
          if (at) ctx.gl.uniform1f(at, clock.phase);
        },
      };
    },
  };
}

export function galaxy(glow = 1) {
  return { ...DEFAULT_NODE_PRIMITIVES, layers: [halo(glow)] };
}
