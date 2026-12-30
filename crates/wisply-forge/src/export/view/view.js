'use strict';
// Wisply Forge viewer: one GLB in the page, drawn with plain WebGL2. No library, no request.
(() => {
const $ = (s) => document.querySelector(s);
const hash = new URLSearchParams(location.hash.slice(1));
const WORDS = {
  de: { parts: 'Teile', explode: 'Zerlegen', cut: 'Schnitt', measure: 'Messen', clips: 'Bewegung', all: 'Alle zeigen', off: 'Aus',
    flip: 'Seite wechseln', at: 'Bei', apart: 'Abstand', clear: 'Löschen', play: 'Abspielen', stop: 'Anhalten', time: 'Zeit',
    tap: 'Zwei Punkte am Modell antippen.', tap2: 'Noch einen Punkt antippen.', show: 'zeigen', tris: 'Dreiecke',
    view: '3D-Ansicht. Pfeiltasten drehen, Umschalt und Pfeile verschieben, Plus und Minus zoomen, 0 setzt zurück.',
    nogl: 'Dieser Browser zeigt kein WebGL 2.', bad: 'Das Modell in dieser Datei ist beschädigt.', wdh: ['B', 'T', 'H'] },
  en: { parts: 'Parts', explode: 'Explode', cut: 'Section', measure: 'Measure', clips: 'Motion', all: 'Show all', off: 'Off',
    flip: 'Other side', at: 'At', apart: 'Distance', clear: 'Clear', play: 'Play', stop: 'Pause', time: 'Time',
    tap: 'Tap two points on the model.', tap2: 'Tap one more point.', show: 'show', tris: 'triangles',
    view: '3D view. Arrow keys turn, shift and arrows move, plus and minus zoom, 0 resets.',
    nogl: 'This browser has no WebGL 2.', bad: 'The model in this file is damaged.', wdh: ['W', 'D', 'H'] },
};
const lang = WORDS[hash.get('lang')] ? hash.get('lang') : (navigator.language || 'en').startsWith('de') ? 'de' : 'en';
const W = WORDS[lang];
document.documentElement.lang = lang;
const num = (x, d) => x.toLocaleString(lang, { minimumFractionDigits: 0, maximumFractionDigits: d });
/** a length in metres as text */
const len = (m) => Math.abs(m) >= 10 ? num(m, 2) + ' m' : num(m * 1000, Math.abs(m) < 1 ? 1 : 0) + ' mm';
const box3 = (s) => { const big = Math.max(...s) >= 10, f = (m) => big ? num(m, 2) : num(m * 1000, Math.max(...s) < 1 ? 1 : 0);
  return `${f(s[0])} × ${f(s[2])} × ${f(s[1])} ${big ? 'm' : 'mm'}`; };
const say = (t) => { $('#say').textContent = t; };

// ---------------------------------------------------------------- vectors and matrices (column major)
const sub = (a, b) => [a[0] - b[0], a[1] - b[1], a[2] - b[2]], add = (a, b) => [a[0] + b[0], a[1] + b[1], a[2] + b[2]];
const mulS = (a, s) => [a[0] * s, a[1] * s, a[2] * s], dot = (a, b) => a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
const cross = (a, b) => [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]];
const norm = (a) => mulS(a, 1 / (Math.hypot(...a) || 1));
const ID = [1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1];
function mul(a, b) {
  const o = new Array(16);
  for (let c = 0; c < 4; c++) for (let r = 0; r < 4; r++) {
    o[c * 4 + r] = a[r] * b[c * 4] + a[4 + r] * b[c * 4 + 1] + a[8 + r] * b[c * 4 + 2] + a[12 + r] * b[c * 4 + 3];
  }
  return o;
}
const at = (m, p) => [0, 1, 2].map((r) => m[r] * p[0] + m[4 + r] * p[1] + m[8 + r] * p[2] + m[12 + r]);
function trs(t, q, s) {
  const [x, y, z, w] = q;
  return [(1 - 2 * (y * y + z * z)) * s[0], 2 * (x * y + z * w) * s[0], 2 * (x * z - y * w) * s[0], 0,
    2 * (x * y - z * w) * s[1], (1 - 2 * (x * x + z * z)) * s[1], 2 * (y * z + x * w) * s[1], 0,
    2 * (x * z + y * w) * s[2], 2 * (y * z - x * w) * s[2], (1 - 2 * (x * x + y * y)) * s[2], 0, t[0], t[1], t[2], 1];
}
function look(eye, to, up) {
  const f = norm(sub(eye, to)), r = norm(cross(up, f)), u = cross(f, r);
  return [r[0], u[0], f[0], 0, r[1], u[1], f[1], 0, r[2], u[2], f[2], 0, -dot(r, eye), -dot(u, eye), -dot(f, eye), 1];
}
function slerp(a, b, t) {
  let d = a[0] * b[0] + a[1] * b[1] + a[2] * b[2] + a[3] * b[3];
  const s = d < 0 ? -1 : 1; d *= s;
  let u = 1 - t, v = t;
  if (d < 0.9995) { const w = Math.acos(d), k = Math.sin(w); u = Math.sin(u * w) / k; v = Math.sin(v * w) / k; }
  const o = a.map((x, i) => x * u + b[i] * v * s), l = Math.hypot(...o);
  return o.map((x) => x / l);
}

// ---------------------------------------------------------------- reading the GLB
function parse() {
  const b = Uint8Array.from(atob($('#glb').textContent.trim()), (c) => c.charCodeAt(0));
  const v = new DataView(b.buffer), n = v.getUint32(12, true);
  const j = JSON.parse(new TextDecoder().decode(b.subarray(20, 20 + n)));
  const bin = 20 + n + 8;
  const kinds = { 5120: Int8Array, 5121: Uint8Array, 5122: Int16Array, 5123: Uint16Array, 5125: Uint32Array, 5126: Float32Array };
  const wide = { SCALAR: 1, VEC2: 2, VEC3: 3, VEC4: 4, MAT4: 16 };
  const read = (i) => {
    const a = j.accessors[i], bv = j.bufferViews[a.bufferView], k = kinds[a.componentType], w = wide[a.type];
    if (!bv) return new k(a.count * w); // an accessor without data is all zeros (a face shape that moves nothing here)
    const o = bin + (bv.byteOffset || 0) + (a.byteOffset || 0), step = bv.byteStride || 0, size = k.BYTES_PER_ELEMENT;
    let d;
    if (step && step !== w * size) {
      d = new k(a.count * w);
      for (let e = 0; e < a.count; e++) d.set(new k(b.slice(o + e * step, o + e * step + w * size).buffer), e * w);
    } else d = new k(b.slice(o, o + a.count * w * size).buffer);
    if (a.normalized) { const top = { 5120: 127, 5121: 255, 5122: 32767, 5123: 65535 }[a.componentType]; d = Float32Array.from(d, (x) => Math.max(x / top, -1)); }
    return d;
  };
  const image = (i) => {
    const im = j.images[i], bv = j.bufferViews[im.bufferView], o = bin + (bv.byteOffset || 0);
    return createImageBitmap(new Blob([b.subarray(o, o + bv.byteLength)], { type: im.mimeType }), { premultiplyAlpha: 'none', colorSpaceConversion: 'none' });
  };
  return { j, read, image };
}

// ---------------------------------------------------------------- shaders
const VERT = `#version 300 es
precision highp float; precision highp sampler2D;
layout(location=0) in vec3 p; layout(location=1) in vec3 n; layout(location=2) in vec2 uv; layout(location=3) in vec4 t;
layout(location=4) in uvec4 jo; layout(location=5) in vec4 we; layout(location=6) in vec2 uv2;
uniform mat4 M, VP, K, S; uniform vec3 off; uniform bool skin; uniform sampler2D J;
out vec3 P, N; out vec4 T, Lk, Ls; out vec2 U, U2;
mat4 bone(uint i){ int y=int(i); return mat4(texelFetch(J,ivec2(0,y),0),texelFetch(J,ivec2(1,y),0),texelFetch(J,ivec2(2,y),0),texelFetch(J,ivec2(3,y),0)); }
void main(){
  mat4 m = skin ? bone(jo.x)*we.x+bone(jo.y)*we.y+bone(jo.z)*we.z+bone(jo.w)*we.w : M;
  P = (m*vec4(p,1.)).xyz+off; mat3 m3=mat3(m);
  N = transpose(inverse(m3))*n; T = vec4(m3*t.xyz,t.w); U=uv; U2=uv2;
  Lk = K*vec4(P,1.); Ls = S*vec4(P,1.); gl_Position = VP*vec4(P,1.);
}`;
const DARK = `#version 300 es
precision highp float; in vec3 P; uniform vec4 cut; void main(){ if(dot(vec4(P,1.),cut)<0.) discard; }`;
// the studio: a dark room with a large soft box front left, a strip on the right, one overhead, one behind
const ROOM = `
float softbox(vec3 r, vec3 c, vec3 up, vec2 h, float s){
  c=normalize(c); vec3 u=normalize(cross(up,c)), v=cross(c,u); float d=dot(r,c); if(d<=.02) return 0.;
  vec2 q=abs(vec2(dot(r,u),dot(r,v))/d); vec2 e=smoothstep(h+s,max(h-s,-s),q);
  return e.x*e.y*(h.x*h.y)/((h.x+s*.6)*(h.y+s*.6));
}
vec3 room(vec3 r, float a){
  float s=mix(.03,1.5,a);
  vec3 c=mix(vec3(.05,.047,.045),vec3(.075,.085,.1),smoothstep(-.4,.9,r.y));
  c+=vec3(.34,.35,.37)*exp(-abs(r.y-.08)*mix(5.,1.3,a));
  c+=vec3(1.,.96,.9)*6.5*softbox(r,vec3(-.8,.6,.8),vec3(0,1,0),vec2(.62,.8),s);
  c+=vec3(.8,.89,1.)*5.*softbox(r,vec3(1.,.25,.3),vec3(0,1,0),vec2(.2,1.1),s);
  c+=vec3(1.,.98,.95)*3.6*softbox(r,vec3(.1,1.,-.1),vec3(0,0,1),vec2(.9,.4),s);
  c+=vec3(1.,.82,.66)*2.6*softbox(r,vec3(-.6,.35,-1.),vec3(0,1,0),vec2(.22,.8),s);
  return c;
}
vec3 aces(vec3 x){ return clamp((x*(2.51*x+.03))/(x*(2.43*x+.59)+.14),0.,1.); }
vec3 show(vec3 c){ c=aces(c); return mix(c*12.92,1.055*pow(max(c,1e-5),vec3(1./2.4))-.055,step(.0031308,c)); }
`;
const FRAG = `#version 300 es
precision highp float; precision highp sampler2DShadow;
in vec3 P, N; in vec4 T, Lk, Ls; in vec2 U, U2; out vec4 o;
uniform vec3 eye, key, sky, glow, tint; uniform vec4 base, cut; uniform float metal, rough, coat, coatR, glass, first, flipT; uniform int has; uniform bool ao2, capped, card;
uniform sampler2D tb, tm, tn, te, ta; uniform sampler2DShadow sk, ss;
${ROOM}
float shade(sampler2DShadow m, vec4 q, float wide){
  vec3 c=q.xyz/q.w*.5+.5; if(c.z>1.) return 1.; if(wide==0.) return texture(m,c);
  float s=0.; vec2 e=wide/vec2(textureSize(m,0)); for(int i=0;i<9;i++) s+=texture(m,vec3(c.xy+vec2(i%3-1,i/3-1)*e,c.z)); return s/9.;
}
float ggx(float nh,float nl,float nv,float a){ float a2=a*a, d=nh*nh*(a2-1.)+1.; float k=a*.5; return a2/(3.1416*d*d)*.25/((nl*(1.-k)+k)*(nv*(1.-k)+k)); }
void main(){
  if(dot(vec4(P,1.),cut)<0.) discard;
  if(capped&&!gl_FrontFacing&&!card){ float h=step(.5,fract((gl_FragCoord.x+gl_FragCoord.y)/11.)); o=vec4(mix(vec3(.86,.44,.24),vec3(.72,.34,.17),h),1.); return; }
  vec4 c=base; if((has&1)!=0) c*=texture(tb,U); if(c.a<.02) discard;
  vec3 n=normalize(N), v=normalize(eye-P); float me=metal, ro=rough, occ=1.;
  if((has&2)!=0){ vec3 m=texture(tm,U).rgb; ro*=m.g; me*=m.b; if(!ao2) occ=m.r; }
  if(ao2) occ=texture(ta,U2).r;
  vec3 g=n; if(!gl_FrontFacing) { n=-n; g=-g; }
  if((has&4)!=0){ vec3 q=texture(tn,U).xyz*2.-1.; vec3 t=T.xyz-n*dot(n,T.xyz); float l=length(t); if(l>1e-5){ t/=l; n=normalize(t*q.x+cross(n,t)*T.w*q.y*flipT+n*q.z); } }
  // no shimmer where the normal turns quickly
  vec3 dx=dFdx(n), dy=dFdy(n); ro=clamp(sqrt(ro*ro+min(.18,.35*(dot(dx,dx)+dot(dy,dy)))),.05,1.);
  float nv=max(dot(n,v),.02), nl=max(dot(n,key),0.), a=ro*ro; vec3 h=normalize(v+key), r=reflect(-v,n);
  float lit=shade(sk,Lk,first*1.3)*smoothstep(0.,.12,dot(g,key)), open=first>0.?.82:shade(ss,Ls,0.);
  // over many passes open becomes the share of the room this point sees
  float amb=first>0.?.8:open*max(dot(g,sky),0.)*2.;
  vec3 f0=mix(vec3(.04),c.rgb,me), dif=c.rgb*(1.-me);
  vec3 fk=f0+(1.-f0)*pow(1.-max(dot(h,v),0.),5.), fr=f0+(max(vec3(1.-ro),f0)-f0)*pow(1.-nv,5.);
  vec3 around=mix(vec3(.17,.155,.145),vec3(.5,.54,.6),n.y*.5+.5)+vec3(.34,.38,.44)*max(dot(n,normalize(vec3(1.,.28,.12))),0.)+vec3(.3,.24,.19)*max(dot(n,normalize(vec3(-.6,.35,-1.))),0.);
  float dim=mix(1.,occ,.9), rim=mix(.45,1.,first>0.?.8:clamp(open*1.25,0.,1.));
  vec3 col=dif*around*amb*dim + dif*(1.-fk)*vec3(2.5,2.42,2.3)*nl*lit + fk*min(ggx(max(dot(n,h),0.),nl,nv,max(a,.02)),24.)*2.2*nl*lit;
  vec3 ref=room(r,ro)*fr*rim*mix(1.,occ,.6);
  if(coat>0.){ vec3 rc=reflect(-v,g); float fc=.04+.96*pow(1.-max(dot(g,v),0.),5.); fc*=coat; col*=1.-fc; ref=ref*(1.-fc)+room(rc,coatR)*fc*rim+fc*min(ggx(max(dot(g,h),0.),nl,nv,.03),30.)*lit*nl; }
  vec3 e=glow; if((has&8)!=0) e*=texture(te,U).rgb;
  float al=c.a; if(glass>0.){ float f=.04+.96*pow(1.-nv,5.); al=clamp(max(c.a*(1.-glass),.06)+f,0.,1.); col*=1.-glass*.8; }
  col=col*mix(1.,al,step(al,.999))+ref+e; col=mix(col,col*.35+tint*.65,step(1e-4,dot(tint,tint)));
  o=vec4(show(col),al);
}`;
const FLOORV = `#version 300 es
precision highp float; uniform mat4 VP, K, S; uniform vec3 mid; uniform float ext; out vec3 P; out vec4 Lk, Ls;
void main(){ vec2 q=vec2(gl_VertexID&1,gl_VertexID>>1)*2.-1.; P=mid+vec3(q.x,0.,q.y)*ext; Lk=K*vec4(P,1.); Ls=S*vec4(P,1.); gl_Position=VP*vec4(P,1.); }`;
const FLOORF = `#version 300 es
precision highp float; precision highp sampler2DShadow; in vec3 P; in vec4 Lk, Ls; out vec4 o;
uniform vec3 eye, mid, key, sky; uniform float ext, first, seed; uniform vec2 res; uniform sampler2D mir; uniform sampler2DShadow sk, ss;
${ROOM}
float shade(sampler2DShadow m, vec4 q, float w){ vec3 c=q.xyz*.5+.5; if(any(greaterThan(abs(c-.5),vec3(.5)))) return 1.; if(w==0.) return texture(m,c);
  float s=0.; vec2 e=w/vec2(textureSize(m,0)); for(int i=0;i<9;i++) s+=texture(m,vec3(c.xy+vec2(i%3-1,i/3-1)*e,c.z)); return s/9.; }
float rnd(vec2 q){ return fract(sin(dot(q,vec2(12.9898,78.233))+seed*3.7)*43758.5453); }
void main(){
  float d=length(P.xz-mid.xz)/ext; vec3 v=normalize(eye-P);
  float lit=shade(sk,Lk,first*1.5), open=first>0.?.85:shade(ss,Ls,0.)*sky.y*2.;
  float pool=exp(-d*d*14.);
  vec3 c=vec3(.03,.0315,.034)*(vec3(2.5,2.42,2.3)*key.y*lit*pool+vec3(.5,.54,.6)*open*(.3+.7*pool));
  float f=.05+.75*pow(1.-max(v.y,0.),4.); vec2 uv=gl_FragCoord.xy/res, j=vec2(rnd(gl_FragCoord.xy),rnd(gl_FragCoord.yx+7.))-.5;
  vec4 m=vec4(0.); for(int i=0;i<4;i++){ vec2 w=vec2(i&1,i>>1)-.5; m+=textureLod(mir,uv+(w*.6+j)*vec2(.012,.03),2.)*.25; }
  c=show(c+room(reflect(-v,vec3(0,1,0)),.5)*f*.07*open); c=mix(c,m.rgb/max(m.a,1e-3),m.a*clamp(f*2.4+.1,0.,.55));
  o=vec4(c,1.-smoothstep(.45,1.,d));
}`;
const FULL = `#version 300 es
out vec2 U; void main(){ U=vec2((gl_VertexID<<1)&2,gl_VertexID&2); gl_Position=vec4(U*2.-1.,0.,1.); }`;
const BACK = `#version 300 es
precision highp float; in vec2 U; out vec4 o; void main(){ float d=length((U-vec2(.5,.56))*vec2(1.,.85)); o=vec4(mix(vec3(.145,.155,.162),vec3(.062,.067,.071),smoothstep(0.,.75,d)),1.); }`;
const COPY = `#version 300 es
precision highp float; in vec2 U; out vec4 o; uniform sampler2D t; uniform float a, grain;
void main(){ o=vec4(texture(t,U).rgb,a); if(grain>0.) o.rgb+=(fract(sin(dot(gl_FragCoord.xy,vec2(12.9898,78.233)))*43758.5453)-.5)/255.; }`;

// ---------------------------------------------------------------- drawing
const canvas = $('#view');
const gl = canvas.getContext('webgl2', { antialias: false, alpha: false, powerPreference: 'high-performance', preserveDrawingBuffer: true });
if (!gl) { say(W.nogl); return; }
function program(v, f) {
  const p = gl.createProgram();
  for (const [t, s] of [[gl.VERTEX_SHADER, v], [gl.FRAGMENT_SHADER, f]]) {
    const h = gl.createShader(t); gl.shaderSource(h, s); gl.compileShader(h); gl.attachShader(p, h);
    if (!gl.getShaderParameter(h, gl.COMPILE_STATUS)) throw Error(gl.getShaderInfoLog(h));
  }
  gl.linkProgram(p);
  if (!gl.getProgramParameter(p, gl.LINK_STATUS)) throw Error(gl.getProgramInfoLog(p));
  const u = {};
  for (let i = gl.getProgramParameter(p, gl.ACTIVE_UNIFORMS); i--;) { const n = gl.getActiveUniform(p, i).name; u[n] = gl.getUniformLocation(p, n); }
  return { p, u };
}
const soft = !!gl.getExtension('EXT_color_buffer_float');
const aniso = gl.getExtension('EXT_texture_filter_anisotropic');
const G = { main: program(VERT, FRAG), dark: program(VERT, DARK), floor: program(FLOORV, FLOORF), back: program(FULL, BACK), copy: program(FULL, COPY) };
const none = gl.createVertexArray();
gl.vertexAttribI4ui(4, 0, 0, 0, 0); // meshes without bones still need whole numbers here
function texture(w, h, inner, fmt, type, filter) {
  const t = gl.createTexture(); gl.bindTexture(gl.TEXTURE_2D, t);
  gl.texImage2D(gl.TEXTURE_2D, 0, inner, w, h, 0, fmt, type, null);
  gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MIN_FILTER, filter); gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MAG_FILTER, gl.LINEAR);
  gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_S, gl.CLAMP_TO_EDGE); gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_T, gl.CLAMP_TO_EDGE);
  return t;
}
function shadowMap(n) {
  const t = texture(n, n, gl.DEPTH_COMPONENT24, gl.DEPTH_COMPONENT, gl.UNSIGNED_INT, gl.LINEAR);
  gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_COMPARE_MODE, gl.COMPARE_REF_TO_TEXTURE);
  const f = gl.createFramebuffer(); gl.bindFramebuffer(gl.FRAMEBUFFER, f);
  gl.framebufferTexture2D(gl.FRAMEBUFFER, gl.DEPTH_ATTACHMENT, gl.TEXTURE_2D, t, 0);
  return { t, f, n };
}
const keyMap = shadowMap(2048), skyMap = shadowMap(1024);
let B = null;
function buffers(w, h) {
  if (B && B.w === w && B.h === h) return;
  if (B) { B.tex.forEach((t) => gl.deleteTexture(t)); B.rb.forEach((r) => gl.deleteRenderbuffer(r)); B.fb.forEach((f) => gl.deleteFramebuffer(f)); }
  const fb = () => { const f = gl.createFramebuffer(); gl.bindFramebuffer(gl.FRAMEBUFFER, f); return f; };
  const rb = (fmt, at, n, x, y) => { const r = gl.createRenderbuffer(); gl.bindRenderbuffer(gl.RENDERBUFFER, r);
    gl.renderbufferStorageMultisample(gl.RENDERBUFFER, n, fmt, x, y); gl.framebufferRenderbuffer(gl.FRAMEBUFFER, at, gl.RENDERBUFFER, r); return r; };
  const hang = (t) => gl.framebufferTexture2D(gl.FRAMEBUFFER, gl.COLOR_ATTACHMENT0, gl.TEXTURE_2D, t, 0);
  const n = Math.min(4, gl.getParameter(gl.MAX_SAMPLES)), mw = Math.max(1, w >> 1), mh = Math.max(1, h >> 1);
  const ms = fb(), r1 = rb(gl.RGBA8, gl.COLOR_ATTACHMENT0, n, w, h), r2 = rb(gl.DEPTH_COMPONENT24, gl.DEPTH_ATTACHMENT, n, w, h);
  const one = fb(), t1 = texture(w, h, gl.RGBA8, gl.RGBA, gl.UNSIGNED_BYTE, gl.LINEAR); hang(t1);
  const sum = fb(), t2 = soft ? texture(w, h, gl.RGBA16F, gl.RGBA, gl.HALF_FLOAT, gl.LINEAR) : texture(w, h, gl.RGBA8, gl.RGBA, gl.UNSIGNED_BYTE, gl.LINEAR); hang(t2);
  const mir = fb(), t3 = texture(mw, mh, gl.RGBA8, gl.RGBA, gl.UNSIGNED_BYTE, gl.LINEAR_MIPMAP_LINEAR); hang(t3);
  const r3 = rb(gl.DEPTH_COMPONENT24, gl.DEPTH_ATTACHMENT, 0, mw, mh);
  B = { w, h, mw, mh, ms, one, sum, mir, t1, t2, t3, tex: [t1, t2, t3], rb: [r1, r2, r3], fb: [ms, one, sum, mir] };
}

// ---------------------------------------------------------------- the model
const M = { nodes: [], parts: [], clips: [], roots: [], skins: [], mats: [], tris: 0 };
const white = gl.createTexture();
gl.bindTexture(gl.TEXTURE_2D, white); gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGBA, 1, 1, 0, gl.RGBA, gl.UNSIGNED_BYTE, new Uint8Array([255, 255, 255, 255]));
gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MIN_FILTER, gl.NEAREST);

async function load() {
  const { j, read, image } = parse();
  const made = new Map();
  const tex = async (ref, srgb) => {
    if (!ref) return null;
    const id = ref.index + (srgb ? 's' : 'l');
    if (!made.has(id)) made.set(id, (async () => {
      const td = j.textures[ref.index], im = await image(td.source), sm = (j.samplers || [])[td.sampler] || {};
      const t = gl.createTexture(); gl.bindTexture(gl.TEXTURE_2D, t);
      gl.texImage2D(gl.TEXTURE_2D, 0, srgb ? gl.SRGB8_ALPHA8 : gl.RGBA8, gl.RGBA, gl.UNSIGNED_BYTE, im); gl.generateMipmap(gl.TEXTURE_2D);
      gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_S, sm.wrapS || gl.REPEAT); gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_T, sm.wrapT || gl.REPEAT);
      if (aniso) gl.texParameteri(gl.TEXTURE_2D, aniso.TEXTURE_MAX_ANISOTROPY_EXT, 8);
      im.close(); return t;
    })());
    return made.get(id);
  };
  M.mats = await Promise.all((j.materials || []).map(async (m) => {
    const p = m.pbrMetallicRoughness || {}, x = m.extensions || {}, e = (x.KHR_materials_emissive_strength || {}).emissiveStrength ?? 1;
    const cc = x.KHR_materials_clearcoat || {}, tr = x.KHR_materials_transmission || {}, oc = m.occlusionTexture;
    const [tb, tm, tn, te, ta] = await Promise.all([tex(p.baseColorTexture, 1), tex(p.metallicRoughnessTexture), tex(m.normalTexture), tex(m.emissiveTexture, 1), oc && oc.texCoord === 1 ? tex(oc) : null]);
    return { base: p.baseColorFactor || [1, 1, 1, 1], metal: p.metallicFactor ?? 1, rough: p.roughnessFactor ?? 1, glow: (m.emissiveFactor || [0, 0, 0]).map((c) => c * e),
      coat: cc.clearcoatFactor || 0, coatR: cc.clearcoatRoughnessFactor || 0, glass: tr.transmissionFactor || 0, two: !!m.doubleSided,
      blend: m.alphaMode === 'BLEND' || !!tr.transmissionFactor, tb, tm, tn, te, ta, has: (tb ? 1 : 0) | (tm ? 2 : 0) | (tn ? 4 : 0) | (te ? 8 : 0) };
  }));
  M.mats.push({ base: [0.7, 0.7, 0.7, 1], metal: 0, rough: 0.6, glow: [0, 0, 0], coat: 0, coatR: 0, glass: 0, two: false, blend: false, has: 0 });
  const buf = (d, target) => { const b = gl.createBuffer(); gl.bindBuffer(target, b); gl.bufferData(target, d, gl.STATIC_DRAW); return b; };
  const meshes = (j.meshes || []).map((me) => me.primitives.map((pr) => {
    const vao = gl.createVertexArray(); gl.bindVertexArray(vao);
    const A = pr.attributes, pos = read(A.POSITION), put = (loc, name, w, type) => {
      if (A[name] === undefined) return null;
      const d = read(A[name]), b = buf(d, gl.ARRAY_BUFFER); gl.enableVertexAttribArray(loc);
      if (type) gl.vertexAttribIPointer(loc, w, d instanceof Uint8Array ? gl.UNSIGNED_BYTE : gl.UNSIGNED_SHORT, 0, 0); else gl.vertexAttribPointer(loc, w, gl.FLOAT, false, 0, 0);
      return { d, b };
    };
    const vb = buf(pos, gl.ARRAY_BUFFER); gl.enableVertexAttribArray(0); gl.vertexAttribPointer(0, 3, gl.FLOAT, false, 0, 0);
    put(1, 'NORMAL', 3); put(2, 'TEXCOORD_0', 2); put(3, 'TANGENT', 4); put(6, 'TEXCOORD_1', 2);
    const jo = put(4, 'JOINTS_0', 4, 1), we = put(5, 'WEIGHTS_0', 4);
    let idx = pr.indices === undefined ? Uint32Array.from({ length: pos.length / 3 }, (_, i) => i) : read(pr.indices);
    if (idx instanceof Uint8Array) idx = Uint16Array.from(idx);
    buf(idx, gl.ELEMENT_ARRAY_BUFFER); gl.bindVertexArray(null);
    const morph = (pr.targets || []).map((t) => t.POSITION === undefined ? null : read(t.POSITION));
    return { vao, vb, pos, idx, jo: jo && jo.d, we: we && we.d, n: idx.length, type: idx instanceof Uint32Array ? gl.UNSIGNED_INT : gl.UNSIGNED_SHORT,
      mat: M.mats[pr.material ?? M.mats.length - 1], morph, tangent: A.TANGENT !== undefined, ao2: A.TEXCOORD_1 !== undefined };
  }));
  M.nodes = (j.nodes || []).map((n) => ({ t: n.translation || [0, 0, 0], q: n.rotation || [0, 0, 0, 1], s: n.scale || [1, 1, 1], m: n.matrix, kids: n.children || [], w: n.weights || (n.mesh !== undefined && j.meshes[n.mesh].weights) || [] }));
  M.nodes.forEach((n) => { n.t0 = n.t; n.q0 = n.q; n.s0 = n.s; n.w0 = n.w; });
  M.roots = (j.scenes[j.scene || 0] || j.scenes[0]).nodes;
  M.skins = (j.skins || []).map((s) => {
    const inv = read(s.inverseBindMatrices), n = s.joints.length;
    const t = texture(4, n, gl.RGBA32F, gl.RGBA, gl.FLOAT, gl.NEAREST); gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MAG_FILTER, gl.NEAREST);
    return { joints: s.joints, inv: s.joints.map((_, i) => Array.from(inv.subarray(i * 16, i * 16 + 16))), t, d: new Float32Array(n * 16), n };
  });
  world();
  j.nodes.forEach((n, i) => {
    if (n.mesh === undefined) return;
    const gi = (n.extensions || {}).EXT_mesh_gpu_instancing, prims = meshes[n.mesh], skin = n.skin === undefined ? null : M.skins[n.skin];
    let copies = null;
    if (gi) {
      const a = gi.attributes, t = a.TRANSLATION !== undefined && read(a.TRANSLATION), q = a.ROTATION !== undefined && read(a.ROTATION), s = a.SCALE !== undefined && read(a.SCALE);
      copies = Array.from({ length: (t || q || s).length / (t || s ? 3 : 4) }, (_, k) => trs(t ? t.subarray(k * 3, k * 3 + 3) : [0, 0, 0], q ? q.subarray(k * 4, k * 4 + 4) : [0, 0, 0, 1], s ? s.subarray(k * 3, k * 3 + 3) : [1, 1, 1]));
    }
    const p = { node: i, name: n.name || `#${i + 1}`, prims, skin, copies, shown: true, off: [0, 0, 0] };
    const lo = [1e9, 1e9, 1e9], hi = [-1e9, -1e9, -1e9];
    for (const m of copies ? copies.map((c) => mul(M.nodes[i].w4, c)) : [skin ? ID : M.nodes[i].w4]) for (const pr of prims) {
      const near = copies ? 0 : 1; // copies: the corners of the box are enough
      const a = j.accessors[j.meshes[n.mesh].primitives[prims.indexOf(pr)].attributes.POSITION];
      const pts = near && pr.pos.length < 3e6 ? pr.pos : Array.from({ length: 24 }, (_, c) => { const k = c % 3, e = (c - k) / 3; return ((e >> k) & 1 ? a.max : a.min)[k]; });
      for (let v = 0; v < pts.length; v += 3) { const w = at(m, [pts[v], pts[v + 1], pts[v + 2]]); for (let k = 0; k < 3; k++) { if (w[k] < lo[k]) lo[k] = w[k]; if (w[k] > hi[k]) hi[k] = w[k]; } }
      M.tris += pr.n / 3 * (copies ? 1 / copies.length : 1) * (copies ? copies.length : 1);
    }
    p.lo = lo; p.hi = hi; p.size = sub(hi, lo); p.mid = mulS(add(lo, hi), 0.5); M.parts.push(p);
  });
  M.lo = [0, 1, 2].map((k) => Math.min(...M.parts.map((p) => p.lo[k]))); M.hi = [0, 1, 2].map((k) => Math.max(...M.parts.map((p) => p.hi[k])));
  M.size = sub(M.hi, M.lo); M.mid = mulS(add(M.lo, M.hi), 0.5); M.r = Math.hypot(...M.size) / 2 || 1;
  M.clips = (j.animations || []).map((a, i) => {
    const ch = a.channels.filter((c) => c.target.node !== undefined).map((c) => { const s = a.samplers[c.sampler]; return { n: c.target.node, path: c.target.path, t: read(s.input), v: read(s.output), how: s.interpolation || 'LINEAR' }; });
    return { name: a.name || `${i + 1}`, ch, len: Math.max(0.001, ...ch.map((c) => c.t[c.t.length - 1])) };
  });
}
function world() {
  const go = (i, up) => { const n = M.nodes[i]; n.w4 = mul(up, n.m && n.t === n.t0 && n.q === n.q0 && n.s === n.s0 ? n.m : trs(n.t, n.q, n.s)); n.kids.forEach((k) => go(k, n.w4)); };
  M.roots.forEach((r) => go(r, ID));
  for (const s of M.skins) {
    s.joints.forEach((n, i) => s.d.set(mul(M.nodes[n].w4, s.inv[i]), i * 16));
    gl.bindTexture(gl.TEXTURE_2D, s.t); gl.texSubImage2D(gl.TEXTURE_2D, 0, 0, 0, 4, s.n, gl.RGBA, gl.FLOAT, s.d);
  }
}
function pose() {
  for (const n of M.nodes) { n.t = n.t0; n.q = n.q0; n.s = n.s0; n.w = n.w0; }
  const c = M.clips[S.clip];
  if (c) for (const h of c.ch) {
    const n = M.nodes[h.n], w = h.path === 'rotation' ? 4 : h.path === 'weights' ? n.w0.length : 3, cube = h.how === 'CUBICSPLINE';
    let a = 0, b = h.t.length - 1;
    while (b - a > 1) { const m = (a + b) >> 1; if (h.t[m] <= S.time) a = m; else b = m; }
    const dt = h.t[b] - h.t[a], f = dt > 0 ? Math.min(1, Math.max(0, (S.time - h.t[a]) / dt)) : 0;
    const get = (i, o = 1) => Array.from(h.v.subarray((cube ? i * 3 + o : i) * w, (cube ? i * 3 + o : i) * w + w));
    let v;
    if (h.how === 'STEP') v = get(f >= 1 ? b : a);
    else if (cube) {
      const f2 = f * f, f3 = f2 * f, p0 = get(a), m0 = get(a, 2), p1 = get(b), m1 = get(b, 0);
      v = p0.map((x, i) => (2 * f3 - 3 * f2 + 1) * x + (f3 - 2 * f2 + f) * dt * m0[i] + (3 * f2 - 2 * f3) * p1[i] + (f3 - f2) * dt * m1[i]);
      if (w === 4 && h.path === 'rotation') { const l = Math.hypot(...v); v = v.map((x) => x / l); }
    } else if (h.path === 'rotation') v = slerp(get(a), get(b), f);
    else { const q = get(b); v = get(a).map((x, i) => x + (q[i] - x) * f); }
    n[{ translation: 't', rotation: 'q', scale: 's', weights: 'w' }[h.path]] = v;
  }
  world();
  for (const p of M.parts) for (const pr of p.prims) if (pr.morph.length) {
    const w = M.nodes[p.node].w, d = Float32Array.from(pr.pos);
    pr.morph.forEach((m, k) => { if (m && w[k]) for (let i = 0; i < d.length; i++) d[i] += m[i] * w[k]; });
    pr.now = d; gl.bindBuffer(gl.ARRAY_BUFFER, pr.vb); gl.bufferSubData(gl.ARRAY_BUFFER, 0, d);
  }
}

// ---------------------------------------------------------------- state and camera
const S = { yaw: 0.62, pitch: 0.3, dist: 3, to: [0, 0, 0], explode: 0, axis: -1, cut: 0.5, flip: false, clip: -1, time: 0, play: false, only: null, hover: null, measure: false, pts: [], open: null };
const FOV = 0.5;
let pass = 0, asked = 0, last = 0, posed = false;
const PASSES = soft ? 40 : 1;
const ask = () => { if (!asked) asked = requestAnimationFrame(frame); };
const redraw = () => { pass = 0; ask(); };
/** the free part of the picture (panels cover the rest), as a shift of the centre and a scale */
function free() {
  const w = innerWidth, h = innerHeight, phone = w <= 640, d = $('#dock').getBoundingClientRect(), side = !$('#p-parts').hidden && !phone ? 340 : 0;
  const top = 74, bottom = phone ? d.height : side ? 24 : d.height + 24;
  return { x: side / w, y: (bottom - top) / h, w: (w - side) / w, h: Math.max(0.3, (h - top - bottom) / h) };
}
function camera() {
  const e = [Math.sin(S.yaw) * Math.cos(S.pitch), Math.sin(S.pitch), Math.cos(S.yaw) * Math.cos(S.pitch)], eye = add(S.to, mulS(e, S.dist));
  const v = look(eye, S.to, [0, 1, 0]), a = canvas.width / canvas.height, f = 1 / Math.tan(FOV / 2), q = free();
  const far = S.dist + M.r * 14, near = Math.max(S.dist - M.r * 4, S.dist * 0.02);
  const p = [f / a, 0, 0, 0, 0, f, 0, 0, -q.x, -q.y, (far + near) / (near - far), -1, 0, 0, 2 * far * near / (near - far), 0];
  return { eye, v, p, vp: mul(p, v), a, f };
}
/** some points of the outside as it stands now, a moving model at four times of its clip */
function cloud() {
  const out = [], c = M.clips[S.clip], now = S.time, all = M.parts.reduce((n, p) => n + p.prims.reduce((k, x) => k + x.pos.length / 3, 0), 0);
  const take = () => { for (const p of M.parts) {
    if (!p.shown) continue;
    const o = p.skin ? [0, 0, 0] : mulS(sub(p.mid, M.mid), S.explode * 1.1), w4 = M.nodes[p.node].w4;
    if (p.copies) { for (let i = 0; i < 8; i++) out.push([0, 1, 2].map((k) => ((i >> k) & 1 ? p.hi : p.lo)[k] + o[k] - M.mid[k])); continue; }
    for (const x of p.prims) {
      const d = x.now || x.pos, n = d.length / 3, step = Math.max(1, Math.min(n >> 3, Math.ceil(all / 4000)));
      for (let i = 0; i < n; i += step) {
        const v = [d[i * 3], d[i * 3 + 1], d[i * 3 + 2]]; let w = [0, 0, 0];
        if (p.skin) for (let k = 0; k < 4; k++) { const g = x.we[i * 4 + k], b = x.jo[i * 4 + k] * 16; if (g) w = add(w, mulS(at(p.skin.d.subarray(b, b + 16), v), g)); }
        else w = at(w4, v);
        out.push([0, 1, 2].map((k) => w[k] + o[k] - M.mid[k]));
      }
    }
  } };
  if (c) { for (let k = 0; k < 4; k++) { S.time = c.len * k / 4; pose(); take(); } S.time = now; pose(); } else take();
  return out;
}
/** the closest place from which the model, seen from the current side, fills the free picture, outline in the middle */
function fit() {
  S.to = M.mid.slice(); S.dist = 1;
  const { v, f, a } = camera(), q = free(), kx = f / a / (q.w * 0.9), ky = f / (q.h * 0.94), m = [-1e9, -1e9, -1e9, -1e9];
  for (const p of cloud()) {
    const x = (v[0] * p[0] + v[4] * p[1] + v[8] * p[2]) * kx, y = (v[1] * p[0] + v[5] * p[1] + v[9] * p[2]) * ky, z = v[2] * p[0] + v[6] * p[1] + v[10] * p[2];
    m[0] = Math.max(m[0], z + x); m[1] = Math.max(m[1], z - x); m[2] = Math.max(m[2], z + y); m[3] = Math.max(m[3], z - y);
  }
  if (m[0] < -1e8) return void (S.dist = M.r * 4);
  const dx = (m[0] - m[1]) / 2 / kx, dy = (m[2] - m[3]) / 2 / ky;
  S.dist = Math.max(m[0] + m[1], m[2] + m[3], M.r * 0.1) / 2;
  S.to = add(S.to, [0, 1, 2].map((k) => v[k * 4] * dx + v[k * 4 + 1] * dy));
}
const plane = () => {
  if (S.axis < 0) return [0, 0, 0, 1];
  const n = [0, 0, 0], s = S.flip ? 1 : -1, x = M.lo[S.axis] + M.size[S.axis] * S.cut; n[S.axis] = s;
  return [...n, -s * x];
};
const seen = (p) => p.shown && (!S.only || S.only === p);

function light(dir, r) {
  const up = Math.abs(dir[1]) > 0.98 ? [0, 0, 1] : [0, 1, 0], v = look(add(S.mid, mulS(dir, r * 2)), S.mid, up);
  return mul([1 / r, 0, 0, 0, 0, 1 / r, 0, 0, 0, 0, -1 / (r * 2), 0, 0, 0, -1, 1], v);
}
function draw(P, vp, o) {
  const u = P.u; gl.useProgram(P.p); gl.uniformMatrix4fv(u.VP, false, vp); gl.uniform4fv(u.cut, o.cut);
  gl.activeTexture(gl.TEXTURE7); gl.uniform1i(u.J, 7);
  const list = [];
  for (const p of M.parts) if (seen(p)) for (const pr of p.prims) list.push([p, pr]);
  const go = ([p, pr]) => {
    const m = pr.mat;
    if (o.full) {
      gl.uniform4fv(u.base, m.base); gl.uniform1f(u.metal, m.metal); gl.uniform1f(u.rough, m.rough); gl.uniform3fv(u.glow, m.glow); gl.uniform1f(u.coat, m.coat); gl.uniform1f(u.coatR, m.coatR); gl.uniform1f(u.glass, m.glass);
      gl.uniform1i(u.has, pr.tangent ? m.has : m.has & ~4); gl.uniform1i(u.ao2, m.ta && pr.ao2 ? 1 : 0); gl.uniform1i(u.card, m.two ? 1 : 0);
      gl.uniform3fv(u.tint, S.hover === p ? [0.55, 0.2, 0.07] : [0, 0, 0]);
      [m.tb, m.tm, m.tn, m.te, m.ta].forEach((t, i) => { gl.activeTexture(gl.TEXTURE0 + i); gl.bindTexture(gl.TEXTURE_2D, t || white); });
      gl.activeTexture(gl.TEXTURE7);
      if (m.two || S.axis >= 0 || m.blend) gl.disable(gl.CULL_FACE); else gl.enable(gl.CULL_FACE);
    }
    gl.uniform1i(u.skin, p.skin ? 1 : 0); gl.uniform3fv(u.off, p.off); gl.bindTexture(gl.TEXTURE_2D, p.skin ? p.skin.t : white);
    gl.bindVertexArray(pr.vao);
    const w4 = M.nodes[p.node].w4;
    for (const c of p.copies || [null]) { gl.uniformMatrix4fv(u.M, false, c ? mul(w4, c) : w4); gl.drawElements(gl.TRIANGLES, pr.n, pr.type, 0); }
  };
  list.filter((x) => !x[1].mat.blend).forEach(go);
  if (!o.full) return;
  const far = (x) => { const c = add(x[0].mid, x[0].off); return -Math.hypot(...sub(c, o.eye)); };
  const thin = list.filter((x) => x[1].mat.blend).sort((a, b) => far(a) - far(b));
  if (!thin.length) return;
  gl.enable(gl.BLEND); gl.blendFuncSeparate(gl.ONE, gl.ONE_MINUS_SRC_ALPHA, gl.ONE, gl.ONE_MINUS_SRC_ALPHA); gl.depthMask(false);
  thin.forEach(go); gl.depthMask(true); gl.disable(gl.BLEND);
}
const halton = (i, b) => { let f = 1, r = 0; for (; i > 0; i = Math.floor(i / b)) { f /= b; r += f * (i % b); } return r; };
function render() {
  const k = pass, first = k === 0 ? 1 : 0, c = camera(), cut = plane(), grow = 1 + S.explode * 1.1 + (S.clip >= 0 ? 0.25 : 0), r = M.r * grow * 1.02;
  S.mid = M.mid;
  const ground = M.lo[1] - (S.explode > 0 ? S.explode * 0.55 * M.size[1] : 0) - M.r * 0.0015;
  const h1 = halton(k, 2), h2 = halton(k, 3), a = h1 * 6.2832, q = Math.sqrt(h2) * 0.16;
  const key = norm([-0.55 + (first ? 0 : Math.cos(a) * q), 0.95, 0.62 + (first ? 0 : Math.sin(a) * q)]);
  const y = first ? 1 : 0.06 + 0.94 * halton(k, 5), sr = Math.sqrt(1 - y * y), sky = [Math.cos(k * 2.39996) * sr, y, Math.sin(k * 2.39996) * sr];
  const K = light(key, r), Y = light(sky, r);
  gl.enable(gl.DEPTH_TEST); gl.disable(gl.BLEND); gl.disable(gl.CULL_FACE); gl.enable(gl.POLYGON_OFFSET_FILL); gl.polygonOffset(2, 3);
  for (const [map, m] of first ? [[keyMap, K]] : [[keyMap, K], [skyMap, Y]]) {
    gl.bindFramebuffer(gl.FRAMEBUFFER, map.f); gl.viewport(0, 0, map.n, map.n); gl.clear(gl.DEPTH_BUFFER_BIT); draw(G.dark, m, { cut });
  }
  gl.disable(gl.POLYGON_OFFSET_FILL);
  const { w, h } = B, jx = first ? 0 : (halton(k, 2) - 0.5) * 2 / w, jy = first ? 0 : (halton(k, 3) - 0.5) * 2 / h;
  const p2 = c.p.slice(); p2[8] -= jx; p2[9] -= jy; const vp = mul(p2, c.v);
  const share = (P) => {
    const u = P.u; gl.useProgram(P.p); gl.uniformMatrix4fv(u.K, false, K); gl.uniformMatrix4fv(u.S, false, Y); gl.uniform3fv(u.eye, c.eye); gl.uniform3fv(u.key, key); gl.uniform3fv(u.sky, sky); gl.uniform1f(u.first, first);
    gl.activeTexture(gl.TEXTURE5); gl.bindTexture(gl.TEXTURE_2D, keyMap.t); gl.activeTexture(gl.TEXTURE6); gl.bindTexture(gl.TEXTURE_2D, skyMap.t); gl.uniform1i(u.sk, 5); gl.uniform1i(u.ss, 6);
  };
  share(G.main);
  ['tb', 'tm', 'tn', 'te', 'ta'].forEach((n, i) => gl.uniform1i(G.main.u[n], i)); gl.uniform1i(G.main.u.capped, S.axis >= 0 ? 1 : 0); gl.uniform1f(G.main.u.flipT, 1);
  const above = c.eye[1] > ground;
  if (above) { // the model once more, upside down, for the reflection in the floor
    gl.bindFramebuffer(gl.FRAMEBUFFER, B.mir); gl.viewport(0, 0, B.mw, B.mh); gl.clearColor(0, 0, 0, 0); gl.clear(gl.COLOR_BUFFER_BIT | gl.DEPTH_BUFFER_BIT); gl.frontFace(gl.CW);
    draw(G.main, mul(vp, [1, 0, 0, 0, 0, -1, 0, 0, 0, 0, 1, 0, 0, 2 * ground, 0, 1]), { cut, full: 1, eye: c.eye });
    gl.frontFace(gl.CCW); gl.activeTexture(gl.TEXTURE0); gl.bindTexture(gl.TEXTURE_2D, B.t3); gl.generateMipmap(gl.TEXTURE_2D);
  }
  gl.bindFramebuffer(gl.FRAMEBUFFER, B.ms); gl.viewport(0, 0, w, h); gl.clear(gl.DEPTH_BUFFER_BIT);
  gl.disable(gl.DEPTH_TEST); gl.disable(gl.CULL_FACE); gl.bindVertexArray(none); gl.useProgram(G.back.p); gl.drawArrays(gl.TRIANGLES, 0, 3);
  gl.enable(gl.DEPTH_TEST);
  if (above) {
    share(G.floor); const u = G.floor.u; gl.uniformMatrix4fv(u.VP, false, vp); gl.uniform3fv(u.mid, [M.mid[0], ground, M.mid[2]]); gl.uniform1f(u.ext, M.r * 6);
    gl.uniform1f(u.seed, k % 17); gl.uniform2f(u.res, w, h); gl.uniform1i(u.mir, 0); gl.activeTexture(gl.TEXTURE0); gl.bindTexture(gl.TEXTURE_2D, B.t3);
    gl.enable(gl.BLEND); gl.blendFunc(gl.SRC_ALPHA, gl.ONE_MINUS_SRC_ALPHA); gl.drawArrays(gl.TRIANGLE_STRIP, 0, 4); gl.disable(gl.BLEND);
  }
  draw(G.main, vp, { cut, full: 1, eye: c.eye });
  gl.bindFramebuffer(gl.READ_FRAMEBUFFER, B.ms); gl.bindFramebuffer(gl.DRAW_FRAMEBUFFER, B.one); gl.blitFramebuffer(0, 0, w, h, 0, 0, w, h, gl.COLOR_BUFFER_BIT, gl.NEAREST);
  gl.disable(gl.DEPTH_TEST); gl.disable(gl.CULL_FACE); gl.bindVertexArray(none); gl.useProgram(G.copy.p); gl.activeTexture(gl.TEXTURE0); gl.uniform1i(G.copy.u.t, 0);
  // the first pass is only a sketch with a hard shadow, the mean starts with the second
  gl.bindFramebuffer(gl.FRAMEBUFFER, B.sum); gl.enable(gl.BLEND); gl.blendFunc(gl.SRC_ALPHA, gl.ONE_MINUS_SRC_ALPHA);
  gl.bindTexture(gl.TEXTURE_2D, B.t1); gl.uniform1f(G.copy.u.a, k < 2 ? 1 : 1 / k); gl.uniform1f(G.copy.u.grain, 0); gl.drawArrays(gl.TRIANGLES, 0, 3); gl.disable(gl.BLEND);
}
function present() {
  gl.bindFramebuffer(gl.FRAMEBUFFER, null); gl.viewport(0, 0, B.w, B.h); gl.disable(gl.DEPTH_TEST); gl.useProgram(G.copy.p); gl.bindVertexArray(none);
  gl.activeTexture(gl.TEXTURE0); gl.bindTexture(gl.TEXTURE_2D, B.t2); gl.uniform1f(G.copy.u.a, 1); gl.uniform1f(G.copy.u.grain, 1); gl.drawArrays(gl.TRIANGLES, 0, 3);
}
function frame(now) {
  asked = 0;
  if (S.play) { S.time = (S.time + Math.min(0.1, (now - last) / 1000)) % M.clips[S.clip].len; pass = 0; posed = false; clock(); }
  last = now;
  if (!posed) { pose(); posed = true; }
  M.parts.forEach((p) => { p.off = p.skin ? [0, 0, 0] : mulS(sub(p.mid, M.mid), S.explode * 1.1); });
  // the sketch and the first soft passes come together, so a still picture never flashes a hard shadow
  const n = S.play || !soft ? 1 : pass === 0 ? 1 : 2;
  for (let i = 0; i < n && pass < PASSES; i++) { render(); pass++; }
  // nothing better than the sketch until a few passes are in
  if (pass <= 1 || pass >= 7) present();
  lines();
  if (S.play || pass < PASSES) ask();
}

// ---------------------------------------------------------------- measuring
function pick(x, y) {
  const c = camera(), w = innerWidth, h = innerHeight, cut = plane(), nx = x / w * 2 - 1, ny = 1 - y / h * 2;
  const vx = (nx + c.p[8] * 1) / c.p[0], vy = (ny + c.p[9]) / c.p[5], v = c.v;
  const d = norm([0, 1, 2].map((k) => v[k * 4] * vx + v[k * 4 + 1] * vy - v[k * 4 + 2])), o = c.eye;
  let best = Infinity, hit = null;
  for (const p of M.parts) if (seen(p)) for (const pr of p.prims) for (const cp of p.copies || [null]) {
    const m = cp ? mul(M.nodes[p.node].w4, cp) : M.nodes[p.node].w4, src = pr.now || pr.pos, n = src.length / 3, q = new Float32Array(src.length);
    for (let i = 0; i < n; i++) {
      const l = [src[i * 3], src[i * 3 + 1], src[i * 3 + 2]]; let g;
      if (p.skin) { g = [0, 0, 0]; for (let b = 0; b < 4; b++) { const e = pr.we[i * 4 + b]; if (e) g = add(g, mulS(at(p.skin.d.subarray(pr.jo[i * 4 + b] * 16), l), e)); } } else g = at(m, l);
      q[i * 3] = g[0] + p.off[0]; q[i * 3 + 1] = g[1] + p.off[1]; q[i * 3 + 2] = g[2] + p.off[2];
    }
    const I = pr.idx;
    for (let i = 0; i < I.length; i += 3) {
      const a = I[i] * 3, b = I[i + 1] * 3, e = I[i + 2] * 3;
      const e1 = [q[b] - q[a], q[b + 1] - q[a + 1], q[b + 2] - q[a + 2]], e2 = [q[e] - q[a], q[e + 1] - q[a + 1], q[e + 2] - q[a + 2]];
      const g = cross(d, e2), t = dot(e1, g); if (Math.abs(t) < 1e-14) continue;
      const s = [o[0] - q[a], o[1] - q[a + 1], o[2] - q[a + 2]], u = dot(s, g) / t; if (u < 0 || u > 1) continue;
      const z = cross(s, e1), f = dot(d, z) / t; if (f < 0 || u + f > 1) continue;
      const far = dot(e2, z) / t; if (far <= 0 || far >= best) continue;
      const at3 = add(o, mulS(d, far)); if (dot(at3, cut) + cut[3] < 0) continue;
      best = far; hit = { p: at3, part: p, tri: [a, b, e].map((k) => [q[k], q[k + 1], q[k + 2]]) };
    }
  }
  if (hit) { // a corner close to the finger wins
    let near = 11; for (const c3 of hit.tri) { const s = screen(c3), l = Math.hypot(s[0] - x, s[1] - y); if (l < near && dot(c3, cut) + cut[3] >= 0) { near = l; hit.p = c3; } }
  }
  return hit;
}
function screen(p) {
  const m = camera().vp, w = m[3] * p[0] + m[7] * p[1] + m[11] * p[2] + m[15];
  return [((m[0] * p[0] + m[4] * p[1] + m[8] * p[2] + m[12]) / w * 0.5 + 0.5) * innerWidth, (0.5 - (m[1] * p[0] + m[5] * p[1] + m[9] * p[2] + m[13]) / w * 0.5) * innerHeight];
}
function lines() {
  const svg = $('#lines'); svg.replaceChildren(); if (!S.measure) return;
  const el = (n, a, t) => { const e = document.createElementNS('http://www.w3.org/2000/svg', n); for (const k in a) e.setAttribute(k, a[k]); if (t) e.textContent = t; svg.append(e); };
  const s = S.pts.map(screen);
  if (s.length === 2) { el('line', { x1: s[0][0], y1: s[0][1], x2: s[1][0], y2: s[1][1] }); el('text', { x: (s[0][0] + s[1][0]) / 2 + 12, y: (s[0][1] + s[1][1]) / 2 - 8 }, len(Math.hypot(...sub(S.pts[1], S.pts[0])))); }
  s.forEach((p) => el('circle', { cx: p[0], cy: p[1], r: 5 }));
}
function tell() {
  const d = S.pts.length === 2 && sub(S.pts[1], S.pts[0]).map(Math.abs);
  $('#dist').textContent = d ? `${len(Math.hypot(...d))}  (${W.wdh[0]} ${len(d[0])}, ${W.wdh[1]} ${len(d[2])}, ${W.wdh[2]} ${len(d[1])})` : S.pts.length ? W.tap2 : W.tap;
  $('#clear').hidden = !S.pts.length; lines();
}

// ---------------------------------------------------------------- controls
function clock() { const c = M.clips[S.clip]; if (!c) return; $('#time').value = S.time / c.len; $('#p-clips label span').textContent = `${W.time} ${num(S.time, 1)} s`; }
function sync() {
  document.querySelectorAll('#tools button').forEach((b) => b.setAttribute('aria-pressed', b.dataset.t === S.open));
  for (const t of ['parts', 'explode', 'cut', 'measure', 'clips']) $(`#p-${t}`).hidden = S.open !== t;
  S.measure = S.open === 'measure'; document.body.classList.toggle('measuring', S.measure);
  $('#explode').value = S.explode; $('#p-explode span').textContent = `${W.apart} ${num(S.explode * 100, 0)} %`;
  document.querySelectorAll('#axis button').forEach((b, i) => b.setAttribute('aria-pressed', i - 1 === S.axis));
  $('#cut').value = S.cut; $('#cut').disabled = $('#flip').disabled = S.axis < 0;
  $('#p-cut span').textContent = S.axis < 0 ? W.at : `${W.at} ${len(M.size[S.axis] * S.cut)}`;
  document.querySelectorAll('#clips button').forEach((b, i) => b.setAttribute('aria-pressed', i === S.clip));
  $('#play').textContent = S.play ? W.stop : W.play; clock();
  [...$('#list').children].forEach((li, i) => { const p = M.parts[i]; li.className = (seen(p) ? '' : 'off ') + (S.only === p ? 'on' : ''); li.firstChild.checked = p.shown; });
  tell(); redraw();
}
function button(text, on, data) { const b = document.createElement('button'); b.type = 'button'; b.textContent = text; b.onclick = on; if (data) b.dataset.t = data; return b; }
function open(t) { const was = free().x; S.open = S.open === t ? null : t; sync(); if (free().x !== was) redraw(); }
function play(on) { if (S.clip < 0) S.clip = 0; S.play = on; last = performance.now(); posed = false; sync(); }
function controls() {
  $('#name').textContent = document.title; $('#size').textContent = `${box3(M.size)}, ${num(M.tris, 0)} ${W.tris}`;
  canvas.setAttribute('aria-label', W.view);
  const tools = ['parts', 'explode', 'cut', 'measure']; if (M.clips.length) tools.push('clips');
  if (M.parts.length < 2) tools.splice(1, 1);
  $('#tools').append(...tools.map((t) => button(W[t], () => open(t), t)));
  $('#p-parts h2').textContent = `${num(M.parts.length, 0)} ${W.parts}`;
  $('#all').textContent = W.all; $('#all').onclick = () => { S.only = null; M.parts.forEach((p) => { p.shown = true; }); sync(); };
  $('#list').append(...M.parts.map((p) => {
    const li = document.createElement('li'), c = document.createElement('input'), b = button('', () => { S.only = S.only === p ? null : p; p.shown = true; sync(); });
    const n = document.createElement('b'), s = document.createElement('small'); n.textContent = p.copies ? `${p.name} (${p.copies.length} ×)` : p.name; s.textContent = box3(p.size);
    c.type = 'checkbox'; c.checked = true; c.setAttribute('aria-label', `${p.name} ${W.show}`); c.onchange = () => { p.shown = c.checked; sync(); };
    li.onpointerenter = () => { S.hover = p; redraw(); }; li.onpointerleave = () => { S.hover = null; redraw(); };
    b.append(n, s); li.append(c, b); return li;
  }));
  $('#explode').oninput = (e) => { S.explode = +e.target.value; S.pts = []; sync(); };
  $('#axis').append(...[W.off, 'X', 'Y', 'Z'].map((t, i) => button(t, () => { S.axis = i - 1; sync(); })));
  $('#cut').oninput = (e) => { S.cut = +e.target.value; sync(); };
  $('#flip').textContent = W.flip; $('#flip').onclick = () => { S.flip = !S.flip; sync(); };
  $('#clear').textContent = W.clear; $('#clear').onclick = () => { S.pts = []; tell(); };
  $('#clips').append(...M.clips.map((c, i) => button(c.name, () => { S.clip = i; S.time = 0; play(true); })));
  $('#play').onclick = () => play(!S.play);
  $('#time').oninput = (e) => { if (S.clip < 0) S.clip = 0; S.play = false; S.time = +e.target.value * M.clips[S.clip].len * 0.9999; posed = false; sync(); };

  // mouse and touch: one finger turns, two move and zoom
  const on = new Map(); let moved = 0;
  const pan = (dx, dy) => { const c = camera(), k = S.dist * 2 / c.f / innerHeight; S.to = add(S.to, [0, 1, 2].map((i) => (-c.v[i * 4] * dx + c.v[i * 4 + 1] * dy) * k)); };
  const zoom = (f) => { S.dist = Math.min(M.r * 40, Math.max(M.r * 0.05, S.dist * f)); };
  const turn = (dx, dy) => { S.yaw -= dx; S.pitch = Math.min(1.55, Math.max(-1.55, S.pitch + dy)); };
  canvas.onpointerdown = (e) => { canvas.setPointerCapture(e.pointerId); on.set(e.pointerId, [e.clientX, e.clientY]); if (on.size === 1) moved = 0; };
  canvas.onpointermove = (e) => {
    const o = on.get(e.pointerId); if (!o) return;
    const n = [e.clientX, e.clientY], dx = n[0] - o[0], dy = n[1] - o[1]; moved += Math.abs(dx) + Math.abs(dy);
    if (on.size === 1) { if (e.buttons & 6 || e.shiftKey) pan(dx, dy); else turn(dx * 0.008, dy * 0.008); }
    else { const z = [...on].find(([i]) => i !== e.pointerId)[1], a = Math.hypot(o[0] - z[0], o[1] - z[1]), b = Math.hypot(n[0] - z[0], n[1] - z[1]); if (b > 1) zoom(a / b); pan(dx / 2, dy / 2); }
    on.set(e.pointerId, n); redraw();
  };
  canvas.onpointerup = canvas.onpointercancel = (e) => {
    const one = on.size === 1; on.delete(e.pointerId);
    if (S.measure && one && moved < 6 && e.type === 'pointerup') { const h = pick(e.clientX, e.clientY); if (h) { if (S.pts.length === 2) S.pts = []; S.pts.push(h.p); tell(); } }
  };
  canvas.oncontextmenu = (e) => e.preventDefault();
  canvas.addEventListener('wheel', (e) => { e.preventDefault(); zoom(Math.exp(Math.max(-60, Math.min(60, e.deltaY)) * 0.0022)); redraw(); }, { passive: false });
  canvas.ondblclick = () => { if (!S.measure) { fit(); redraw(); } };
  canvas.onkeydown = (e) => {
    const a = { ArrowLeft: [-1, 0], ArrowRight: [1, 0], ArrowUp: [0, -1], ArrowDown: [0, 1] }[e.key];
    if (a) { if (e.shiftKey) pan(a[0] * 30, a[1] * 30); else turn(a[0] * -0.12, a[1] * -0.12); }
    else if (e.key === '+' || e.key === '=') zoom(0.88); else if (e.key === '-') zoom(1.14);
    else if (e.key === '0') { S.yaw = 0.62; S.pitch = 0.3; fit(); }
    else if (e.key === ' ' && M.clips.length) play(!S.play); else return;
    e.preventDefault(); redraw();
  };
  addEventListener('keydown', (e) => { if (e.key === 'Escape' && S.open) open(S.open); });
}
/** every state can be opened by a link: #explode=0.5&section=x:0.1&anim=Walk&t=0.4 */
function fromHash() {
  const f = (k, d) => { const x = parseFloat(hash.get(k)); return Number.isFinite(x) ? x : d; };
  const side = { front: [0, 0], back: [Math.PI, 0], right: [Math.PI / 2, 0], left: [-Math.PI / 2, 0], top: [0, 1.55] }[hash.get('view')];
  S.yaw = side ? side[0] : f('yaw', 35.5) * Math.PI / 180; S.pitch = side ? side[1] : f('pitch', 17) * Math.PI / 180;
  S.explode = Math.min(1, Math.max(0, f('explode', 0)));
  const s = /^(-?)([xyz]):([\d.]+)$/.exec(hash.get('section') || '');
  if (s) { S.axis = 'xyz'.indexOf(s[2]); S.cut = Math.min(1, +s[3] || 0); S.flip = !!s[1]; }
  const c = M.clips.findIndex((x) => x.name.toLowerCase() === (hash.get('anim') || '').toLowerCase());
  if (c >= 0) { S.clip = c; S.time = Math.max(0, f('t', 0)) % M.clips[c].len; S.play = !hash.has('t') && !matchMedia('(prefers-reduced-motion: reduce)').matches; }
  // people stand there in a normal way instead of with their arms stretched out
  else if (M.skins.length && M.clips.length && !hash.has('anim')) S.clip = Math.max(0, M.clips.findIndex((x) => /idle|stand/i.test(x.name)));
  const hide = (hash.get('hide') || '').split(',').filter(Boolean), only = hash.get('only');
  M.parts.forEach((p) => { if (hide.includes(p.name)) p.shown = false; if (p.name === only) S.only = p; });
  if (['parts', 'explode', 'cut', 'measure', 'clips'].includes(hash.get('open'))) S.open = hash.get('open');
}
function resize() {
  const d = Math.min(devicePixelRatio || 1, 2), w = Math.max(1, Math.round(innerWidth * d)), h = Math.max(1, Math.round(innerHeight * d));
  if (canvas.width !== w || canvas.height !== h) { canvas.width = w; canvas.height = h; }
  buffers(w, h);
}
load().then(() => {
  controls(); fromHash(); resize(); sync(); fit(); if (hash.has('zoom')) S.dist /= parseFloat(hash.get('zoom')) || 1;
  // for pictures: all passes at once
  const still = () => { pose(); posed = true; pass = 0; M.parts.forEach((p) => { p.off = p.skin ? [0, 0, 0] : mulS(sub(p.mid, M.mid), S.explode * 1.1); });
    const n = Math.min(PASSES, parseInt(hash.get('n'), 10)); while (pass < n) { render(); pass++; } present(); lines(); pass = PASSES; };
  if (hash.has('n')) { cancelAnimationFrame(asked); asked = 1; still(); }
  const taps = (hash.get('tap') || '').split(';').filter(Boolean).map((t) => t.split(',').map(Number));
  taps.forEach((t) => { const h = pick(...t); if (h) S.pts.push(h.p); }); if (taps.length) tell();
  addEventListener('resize', () => { resize(); fit(); if (hash.has('n')) still(); else redraw(); });
  document.body.dataset.ready = '1';
}).catch((e) => { say(W.bad); console.error(e); document.body.dataset.error = e.message; });
})();
