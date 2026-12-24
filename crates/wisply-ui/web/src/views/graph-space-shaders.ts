export const POINT_VS = `
attribute vec3 aPos, aColor;
attribute float aSize, aPhase, aShow, aHub, aOrbit;
uniform float uTime, uScale;
uniform vec3 uPos, uRight, uUp, uFwd;
uniform vec2 uLens;
varying float vA, vHub;
varying vec3 vColor;
void main(){
  vec3 wp = aPos;
  if (aOrbit > 0.5){
    float ang = aPos.z + uTime * 0.55 * pow(10.5 / aPos.x, 1.5);
    wp = vec3(cos(ang) * aPos.x, aPos.y, sin(ang) * aPos.x);
  }
  vec3 v = wp - uPos;
  float depth = dot(v, uFwd);
  gl_Position = vec4(dot(v, uRight) / uLens.x, dot(v, uUp) / uLens.y, 0.0, depth);
  gl_PointSize = aSize * uScale / max(depth, 0.1);
  float L = length(v);
  vec3 d = v / L;
  float tc = dot(-uPos, d);
  float seen = 1.0;
  if (tc > 0.0 && tc < L) seen = smoothstep(2.4, 4.5, length(uPos + d * tc));
  vA = aShow * seen * (0.7 + 0.3 * sin(uTime * (0.6 + aPhase * 1.8) + aPhase * 40.0));
  vHub = aHub;
  vColor = aColor;
}
`;

export const POINT_FS = `
precision highp float;
uniform float uGlow;
varying float vA, vHub;
varying vec3 vColor;
void main(){
  vec2 uv = gl_PointCoord * 2.0 - 1.0;
  float d = length(uv);
  float core = exp(-d * d * 22.0);
  float halo = exp(-d * d * 5.0) * 0.16 * uGlow;
  float spikes = vHub * (exp(-abs(uv.x) * 45.0) + exp(-abs(uv.y) * 45.0)) * max(1.0 - d, 0.0) * 0.8;
  float a = (core + halo + spikes) * vA;
  if (a < 0.004) discard;
  gl_FragColor = vec4(vColor, a);
}
`;

export const LINE_VS = `
attribute vec3 aPos;
attribute vec4 aTint;
attribute float aU;
uniform float uHead, uLen, uDim;
uniform vec3 uPos, uRight, uUp, uFwd;
uniform vec2 uLens;
varying vec4 vTint;
void main(){
  vec3 v = aPos - uPos;
  gl_Position = vec4(dot(v, uRight) / uLens.x, dot(v, uUp) / uLens.y, 0.0, dot(v, uFwd));
  float L = length(v);
  vec3 d = v / L;
  float tc = dot(-uPos, d);
  float a = aTint.a * uDim;
  if (tc > 0.0 && tc < L) a *= smoothstep(2.4, 4.5, length(uPos + d * tc));
  if (uLen > 0.0){
    float behind = fract(uHead - aU);
    a *= behind < uLen ? pow(1.0 - behind / uLen, 2.4) : 0.0;
  }
  vTint = vec4(aTint.rgb, a);
}
`;

export const LINE_FS = `
precision mediump float;
varying vec4 vTint;
void main(){ gl_FragColor = vTint; }
`;
