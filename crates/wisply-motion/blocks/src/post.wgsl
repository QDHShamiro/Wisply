struct P {
    size: vec2f,
    film: f32,
    focus: f32,
    fov: f32,
    time: f32,
    haze: f32,
    bars: f32,
    eye: vec4f,
    sun: vec4f,
    light: vec4f,
    mist: vec4f,
    back: mat4x4f,
    sun_view: mat4x4f,
};
@group(0) @binding(0) var<uniform> u: P;
@group(0) @binding(1) var pic: texture_2d<f32>;
@group(0) @binding(2) var soft: sampler;
@group(0) @binding(3) var dark: texture_depth_2d;
@group(0) @binding(4) var depth_pick: sampler_comparison;
@group(0) @binding(5) var air: texture_2d<f32>;
@group(0) @binding(6) var glow: texture_2d<f32>;
@group(0) @binding(7) var deep: texture_depth_multisampled_2d;
@group(0) @binding(8) var near: texture_2d<f32>;

@vertex
fn vs(@builtin(vertex_index) i: u32) -> @builtin(position) vec4f {
    return vec4f(vec2f(f32((i << 1u) & 2u), f32(i & 2u)) * 2.0 - 1.0, 0.0, 1.0);
}

fn blur(d: f32) -> f32 {
    let k = abs(d - u.focus) / max(d, 0.4);
    return clamp(k * k * 1.25, 0.0, 1.0) * u.size.y * 0.0042 * (52.0 / u.fov);
}

// Like film: white paint in the sun stays below white, only lamps reach it.
fn tone(c: vec3f) -> vec3f {
    let x = pow(max(c * 0.56 * u.light.w, vec3f(0.0)), vec3f(1.22));
    return clamp(x / (x * 0.95 + 0.56), vec3f(0.0), vec3f(1.0));
}

fn spot(px: vec2i) -> vec3f {
    let top = vec2i(u.size) - 1;
    let at = clamp(px, vec2i(0), top);
    let uv = (vec2f(at) + 0.5) / u.size;
    let q = u.back * vec4f(uv.x * 2.0 - 1.0, 1.0 - uv.y * 2.0, textureLoad(deep, at, 0), 1.0);
    return q.xyz / q.w;
}

fn short(a: vec3f, b: vec3f) -> vec3f { return select(b, a, dot(b, b) == 0.0 || dot(a, a) < dot(b, b)); }

// How much stands close around a point and the colour it throws there, half as large.
@fragment
fn fs_near(@builtin(position) pos: vec4f) -> @location(0) vec4f {
    let px = vec2i(pos.xy) * 2;
    if textureLoad(deep, px, 0) >= 1.0 { return vec4f(0.0, 0.0, 0.0, 1.0); }
    let p = spot(px);
    let dx = short(spot(px + vec2i(1, 0)) - p, p - spot(px - vec2i(1, 0)));
    let dy = short(spot(px + vec2i(0, 1)) - p, p - spot(px - vec2i(0, 1)));
    let to_eye = u.eye.xyz - p;
    let c = cross(dy, dx);
    let m = dot(c, c);
    // At the edge of the picture a step can be empty; then the point faces the camera.
    var n = normalize(to_eye);
    if m > 1e-20 && m < 1e10 { n = c / sqrt(m); }
    if dot(n, to_eye) < 0.0 { n = -n; }
    let far = length(to_eye);
    let reach = 0.75;
    let wide = min(reach / far * u.size.y * 0.5 / tan(radians(u.fov * 0.5)), u.size.y * 0.3);
    let turn = fract(52.9829189 * fract(dot(floor(pos.xy), vec2f(0.06711056, 0.00583715)))) * 6.2832;
    var hid = 0.0;
    var thrown = vec3f(0.0);
    for (var i = 0; i < 28; i++) {
        let r = pow((f32(i) + 0.5) / 28.0, 1.4) * wide;
        let a = f32(i) * 2.39996 + turn;
        let at = px + vec2i(vec2f(cos(a), sin(a)) * r);
        let v = spot(at) - p;
        let d = max(length(v), 0.001);
        let k = max(dot(v, n) / d - 0.06 - 0.0015 * far / d, 0.0) * max(1.0 - d / reach, 0.0);
        hid += k;
        thrown += min(textureSampleLevel(pic, soft, (vec2f(at) + 0.5) / u.size, 0.0).rgb, vec3f(3.0)) * k;
    }
    let fade = 1.0 - smoothstep(40.0, 90.0, far);
    return vec4f(thrown / 28.0 * 2.0 * fade, 1.0 - min(hid / 28.0 * 3.4, 0.9) * fade);
}

fn calm(uv: vec2f, px: vec2i, wide: i32) -> vec4f {
    let own = distance(spot(px), u.eye.xyz);
    let half = floor(u.size * 0.5);
    let mid = vec2i(uv * half);
    var sum = vec4f(0.0);
    var n = 0.0001;
    for (var y = -wide; y <= wide; y++) {
        for (var x = -wide; x <= wide; x++) {
            let at = clamp(mid + vec2i(x, y), vec2i(0), vec2i(half) - 1);
            let d = distance(spot(at * 2), u.eye.xyz);
            let w = exp(-abs(d - own) / (0.02 * own + 0.03)) + 0.0001;
            sum += textureLoad(near, at, 0) * w;
            n += w;
        }
    }
    return sum / n;
}

@fragment
fn fs_calm(@builtin(position) pos: vec4f) -> @location(0) vec4f {
    return calm(pos.xy / floor(u.size * 0.5), vec2i(pos.xy) * 2, 3);
}

@fragment
fn fs_join(@builtin(position) pos: vec4f) -> @location(0) vec4f {
    let here = textureLoad(pic, vec2i(pos.xy), 0);
    let a = calm(pos.xy / u.size, vec2i(pos.xy), 1);
    let l = dot(here.rgb, vec3f(0.3, 0.59, 0.11));
    let open = mix(a.a, 1.0, smoothstep(0.5, 2.6, l) * 0.6);
    let paint = here.rgb / (max(here.r, max(here.g, here.b)) + 0.02);
    return vec4f(here.rgb * open + paint * a.rgb * 0.5, here.a);
}

fn sees_sun(at: vec3f) -> f32 {
    let q = u.sun_view * vec4f(at, 1.0);
    if any(abs(q.xy) > vec2f(0.99)) || q.z > 1.0 { return 1.0; }
    return textureSampleCompareLevel(dark, depth_pick, vec2f(q.x * 0.5 + 0.5, 0.5 - q.y * 0.5), q.z - 0.0006);
}

// Light that hangs in the air between the eye and what it sees, half as large.
@fragment
fn fs_air(@builtin(position) pos: vec4f) -> @location(0) vec4f {
    let uv = pos.xy / floor(u.size * 0.5);
    let q = u.back * vec4f(uv.x * 2.0 - 1.0, 1.0 - uv.y * 2.0, 1.0, 1.0);
    let d = normalize(q.xyz / q.w - u.eye.xyz);
    let far = min(textureSampleLevel(pic, soft, uv, 0.0).a * 100.0, 42.0);
    let thick = u.haze * 0.055;
    let start = fract(52.9829189 * fract(dot(floor(pos.xy), vec2f(0.06711056, 0.00583715))));
    let g = 0.55;
    let c = dot(d, u.sun.xyz);
    let way = 0.35 + (1.0 - g * g) / pow(1.0 + g * g - 2.0 * g * c, 1.5) * 0.3;
    let n = 36;
    let step = far / f32(n);
    var lit = 0.0;
    for (var i = 0; i < n; i++) {
        let s = (f32(i) + start) * step;
        lit += sees_sun(u.eye.xyz + d * s) * exp(-thick * s);
    }
    let left = exp(-thick * far);
    return vec4f(u.light.rgb * lit * step * thick * way * 0.8 + u.mist.rgb * (1.0 - left), left);
}

fn hang(uv: vec2f) -> vec4f {
    let e = 1.0 / floor(u.size * 0.5);
    return (textureSampleLevel(air, soft, uv + vec2f(-1.0, -1.0) * e, 0.0)
        + textureSampleLevel(air, soft, uv + vec2f(1.0, -1.0) * e, 0.0)
        + textureSampleLevel(air, soft, uv + vec2f(-1.0, 1.0) * e, 0.0)
        + textureSampleLevel(air, soft, uv + vec2f(1.0, 1.0) * e, 0.0)) * 0.25;
}

// What is brighter than white, a quarter as large.
@fragment
fn fs_bright(@builtin(position) pos: vec4f) -> @location(0) vec4f {
    let uv = pos.xy / floor(u.size * 0.25);
    let e = 1.0 / u.size;
    var sum = vec3f(0.0);
    for (var i = 0; i < 4; i++) {
        let o = vec2f(f32(i % 2) * 2.0 - 1.0, f32(i / 2) * 2.0 - 1.0);
        sum += min(textureSampleLevel(pic, soft, uv + o * e, 0.0).rgb, vec3f(12.0));
    }
    let a = hang(uv);
    let c = sum * 0.25 * a.a + a.rgb;
    let l = max(c.r, max(c.g, c.b));
    return vec4f(c * smoothstep(3.0, 7.0, l), 1.0);
}

fn spread(pos: vec2f, way: vec2f) -> vec4f {
    let size = floor(u.size * 0.25);
    let wide = size.y * 0.036;
    var sum = vec3f(0.0);
    var n = 0.0;
    for (var i = -20; i <= 20; i++) {
        let x = f32(i) / 20.0;
        let w = exp(-x * x * 4.5);
        sum += textureSampleLevel(glow, soft, (pos + way * x * wide * 3.0) / size, 0.0).rgb * w;
        n += w;
    }
    return vec4f(sum / n, 1.0);
}

@fragment
fn fs_wide(@builtin(position) pos: vec4f) -> @location(0) vec4f { return spread(pos.xy, vec2f(1.0, 0.0)); }

@fragment
fn fs_tall(@builtin(position) pos: vec4f) -> @location(0) vec4f { return spread(pos.xy, vec2f(0.0, 1.0)); }

@fragment
fn fs(@builtin(position) pos: vec4f) -> @location(0) vec4f {
    let uv = pos.xy / u.size;
    if u.bars > 0.0 && abs(pos.y - u.size.y * 0.5) > u.size.x / u.bars * 0.5 { return vec4f(0.0, 0.0, 0.0, 1.0); }
    let here = textureLoad(pic, vec2i(pos.xy), 0);
    if u.film < 0.5 { return vec4f(clamp(here.rgb, vec3f(0.0), vec3f(1.0)), 1.0); }
    let depth = here.a * 100.0;
    let own = blur(depth);
    let most = u.size.y * 0.0042 * (52.0 / u.fov);
    var sum = here.rgb;
    var n = 1.0;
    for (var i = 1; i <= 40; i++) {
        let r = sqrt(f32(i) / 40.0);
        let a = f32(i) * 2.39996;
        let o = vec2f(cos(a), sin(a)) * r;
        let s = textureSampleLevel(pic, soft, uv + o * most / u.size, 0.0);
        let d = s.a * 100.0;
        let reach = select(min(blur(d), own), blur(d), d < depth);
        let w = smoothstep(r * most - 1.0, r * most + 1.0, reach);
        sum += min(s.rgb, vec3f(9.0)) * w;
        n += w;
    }
    let mist = hang(uv);
    var c = sum / n * mist.a + mist.rgb;
    c += min(textureSampleLevel(glow, soft, uv, 0.0).rgb, vec3f(3.0)) * 0.3;
    c = tone(c);
    c = pow(c, vec3f(1.0 / 2.2));
    let grey = dot(c, vec3f(0.3, 0.59, 0.11));
    c = mix(vec3f(grey), c, 1.04);
    let q = uv - 0.5;
    c *= 1.0 - dot(q, q) * 0.24;
    return vec4f(clamp(c, vec3f(0.0), vec3f(1.0)), 1.0);
}
