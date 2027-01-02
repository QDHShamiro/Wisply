struct U {
    view: mat4x4f,
    back: mat4x4f,
    sun_view: mat4x4f,
    eye: vec4f,
    sun: vec4f,
    sky: vec4f,
    fog: vec4f,
    misc: vec4f,
    more: vec4f,
    goal: vec4f,
    key: vec4f,
    beam: vec4f,
};
@group(0) @binding(0) var<uniform> u: U;
@group(0) @binding(1) var blocks: texture_2d_array<f32>;
@group(0) @binding(2) var skins: texture_2d_array<f32>;
@group(0) @binding(3) var pick: sampler;
@group(0) @binding(4) var dark: texture_depth_2d;
@group(0) @binding(5) var depth_pick: sampler_comparison;

struct V {
    @builtin(position) pos: vec4f,
    @location(0) uv: vec2f,
    @location(1) @interpolate(flat) tex: u32,
    @location(2) color: vec4f,
    @location(3) light: vec2f,
    @location(4) @interpolate(flat) side: u32,
    @location(5) hurt: f32,
    @location(6) at: vec3f,
    @location(7) gi: vec4f,
};

fn place(at: vec3f, uv: vec2f, tex: u32, color: vec4f, light: vec4f, gi: vec4f) -> V {
    var o: V;
    let side = u32(light.z * 255.0 + 0.5);
    var p = at;
    if side == 10u { p.x += u.more.z; }
    o.pos = u.view * vec4f(p, 1.0);
    o.uv = uv;
    o.tex = tex;
    o.color = color;
    o.light = light.xy;
    o.side = side;
    o.hurt = light.w;
    o.at = p;
    o.gi = vec4f(gi.rgb * gi.rgb * 6.0, gi.a);
    return o;
}

@vertex
fn vs(@location(0) at: vec3f, @location(1) uv: vec2f, @location(2) tex: u32, @location(3) color: vec4f, @location(4) light: vec4f, @location(5) gi: vec4f) -> V {
    return place(at, uv, tex, color, light, gi);
}

fn texel(v: V) -> vec4f {
    let dx = dpdx(v.uv);
    let dy = dpdy(v.uv);
    let layer = v.tex & 0xffffu;
    if (v.tex & 0x80000000u) != 0u {
        return textureSampleLevel(skins, pick, v.uv, layer, 0.0);
    }
    let frames = (v.tex >> 16u) & 0xffu;
    var l = layer;
    if frames > 1u { l += u32(u.misc.x * 10.0) % frames; }
    return textureSampleGrad(blocks, pick, v.uv, l, dx, dy);
}

fn in_the_way(at: vec3f) -> bool {
    let c = floor(at - vec3f(0.0, 0.02, 0.0)) + 0.5;
    let d = u.goal.xyz - u.eye.xyz;
    let k = clamp(dot(c - u.eye.xyz, d) / max(dot(d, d), 0.01), 0.0, 0.8);
    return distance(c, u.eye.xyz) < 2.0 || distance(c, u.eye.xyz + d * k) < mix(1.3, 0.7, k);
}

fn curve(l: f32) -> f32 { return l / (4.0 - 3.0 * l); }

// Sharp where something touches, softer the further away it is.
fn shadow(at: vec3f, n: vec3f, far: f32) -> f32 {
    let q = u.sun_view * vec4f(at + n * 0.035, 1.0);
    let p = q.xyz / q.w;
    if any(abs(p.xy) > vec2f(0.99)) || p.z > 1.0 { return far; }
    let uv = vec2f(p.x * 0.5 + 0.5, 0.5 - p.y * 0.5);
    var s = 0.0;
    let size = f32(textureDimensions(dark).x);
    var over = 0.0;
    var n_over = 0.0;
    for (var i = 0; i < 9; i++) {
        let o = vec2f(f32(i % 3) - 1.0, f32(i / 3) - 1.0) * 9.0;
        let z = textureLoad(dark, vec2i(uv * size + o), 0);
        if z < p.z - 0.0006 { over += p.z - z; n_over += 1.0; }
    }
    let wide = clamp(over / max(n_over, 1.0) * 139.0 * 0.011 / 52.0, 0.8 / size, 14.0 / size);
    for (var i = 0; i < 20; i++) {
        let r = sqrt((f32(i) + 0.5) / 20.0) * wide;
        let a = f32(i) * 2.39996;
        s += textureSampleCompareLevel(dark, depth_pick, uv + vec2f(cos(a), sin(a)) * r, p.z - 0.0006);
    }
    let edge = smoothstep(0.85, 0.99, max(abs(p.x), abs(p.y)));
    return mix(s / 20.0, far, edge);
}

fn normal(v: V) -> vec3f {
    switch v.side {
        case 0u: { return vec3f(0.0, -1.0, 0.0); }
        case 1u: { return vec3f(0.0, 1.0, 0.0); }
        case 2u: { return vec3f(0.0, 0.0, -1.0); }
        case 3u: { return vec3f(0.0, 0.0, 1.0); }
        case 4u: { return vec3f(-1.0, 0.0, 0.0); }
        case 5u: { return vec3f(1.0, 0.0, 0.0); }
        default: { return vec3f(0.0, 1.0, 0.0); }
    }
}

fn hash(p: vec3f) -> f32 {
    return fract(sin(dot(p, vec3f(12.9898, 78.233, 37.719))) * 43758.5453);
}

fn paint(v: V) -> vec4f {
    let eye = v.side == 13u;
    let side = select(v.side, 7u, eye);
    if side == 12u {
        let s = textureSampleLevel(blocks, pick, fract(v.uv + u.misc.x * vec2f(0.18, 0.18)), v.tex & 0xffffu, 0.0);
        let d = distance(v.at.xz, u.eye.xz);
        let a = s.a * v.color.a * (1.0 - smoothstep(u.fog.w * 0.5, u.fog.w * 1.1, d));
        return vec4f(v.color.rgb * mix(0.75, 1.25, s.r), a);
    }
    let raw = texel(v);
    let flat_n = normalize(cross(dpdy(v.at), dpdx(v.at)));
    let film = u.misc.y > 0.5;
    let far = distance(v.at, u.eye.xyz);
    if side == 11u { return vec4f(v.color.rgb * select(1.0, 5.0, film), v.color.a); }
    if side == 9u { return vec4f(0.0, 0.0, 0.0, v.color.a); }
    if raw.a < 0.3 || side == 6u && in_the_way(v.at) { discard; }
    var c = raw.rgb * v.color.rgb;
    var n = normal(v);
    if side == 7u { n = flat_n; }
    let ao = select(1.0, v.color.a, side < 8u);
    var shade = 1.0;
    if side < 6u {
        shade = select(select(0.6, 0.8, side == 2u || side == 3u), select(0.5, 1.0, side == 1u), side < 2u);
    } else if side == 7u {
        let a = normalize(vec3f(0.2, 1.0, -0.7));
        let b = normalize(vec3f(-0.2, 1.0, 0.7));
        shade = min(1.0, 0.4 + 0.6 * (max(dot(n, a), 0.0) + max(dot(n, b), 0.0)));
    }
    c = mix(c, vec3f(1.0, 0.0, 0.0), 0.3 * v.hurt);
    if (v.tex & 0x40000000u) != 0u {
        let s = v.uv * 2.2 + vec2f(u.misc.x * 0.11, -u.misc.x * 0.07);
        let g = pow(0.5 + 0.5 * sin((s.x + s.y) * 9.0 + sin(s.x * 7.0) * 1.3), 3.0);
        c += vec3f(0.42, 0.2, 0.62) * g * 0.75;
    }
    let sky_l = curve(v.light.x) * u.sun.w;
    let glow = curve(v.light.y);
    if side == 8u { return vec4f(select(c, c * c * 6.0, film), far * 0.01); }
    if side == 10u {
        let fade = 1.0 - smoothstep(190.0, 420.0, far);
        let w = select(c, c * c * 2.1, film) * u.more.w;
        return vec4f(w, 0.85 * fade);
    }
    if !film {
        let warm = vec3f(glow, glow * (glow * 0.6 + 0.4) * 0.6 + glow * 0.4, glow * (glow * glow * 0.6 + 0.4));
        let cool = mix(vec3f(0.55, 0.62, 1.0), vec3f(1.0), smoothstep(0.2, 0.9, u.sun.w));
        var l = max(sky_l * cool, warm) * 0.96 + 0.04;
        l = mix(l, 1.0 - pow(1.0 - min(l, vec3f(1.0)), vec3f(4.0)), 0.35);
        c *= l * shade * mix(0.35, 1.0, ao);
    } else {
        let doll = side == 7u;
        let base = pow(c, vec3f(2.2)) * 0.84;
        let seen = v.gi.a > 0.001;
        var day = max(dot(n, u.sun.xyz), 0.0);
        if side == 6u { day = 0.62; }
        let lit = day * shadow(v.at, n, select(1.0, v.gi.a, seen)) * smoothstep(0.0, 0.14, v.light.x);
        var air = v.gi.rgb;
        if !seen {
            let up = 0.5 + 0.5 * n.y;
            air = mix(vec3f(0.1), pow(u.sky.rgb, vec3f(1.6)) * 0.5 + vec3f(0.14, 0.17, 0.24), up) * mix(0.14, 1.0, v.light.x) * max(u.sun.w, 0.25);
            air += vec3f(1.0, 0.64, 0.33) * glow * 1.6;
        }
        air *= mix(select(0.75, 0.35, doll), 1.0, ao);
        var l = u.beam.rgb * lit * mix(select(1.0, 0.7, doll), 1.0, ao) + air;
        if u.key.w > 0.5 {
            // A weak lamp beside the camera, only so that a dark room shows its shapes.
            let look = normalize(u.goal.xyz - u.eye.xyz);
            let right = normalize(cross(look, vec3f(0.0, 1.0, 0.0)));
            let lamp = normalize(-look * 0.45 - right * 0.9 + vec3f(0.0, 0.75, 0.0));
            l += pow(u.key.rgb, vec3f(1.8)) * max(dot(n, lamp), 0.0) * 0.38 * ao / (1.0 + far * far / 50.0);
        }
        if doll {
            // Two soft lamps that go with the camera: one lights the faces, one behind draws the edge.
            let look = normalize(u.goal.xyz - u.eye.xyz);
            let right = normalize(cross(look, vec3f(0.0, 1.0, 0.0)));
            let front = normalize(-look * 0.8 - right * 0.5 + vec3f(0.0, 0.45, 0.0));
            let back = normalize(look * 0.55 + right * 0.75 + vec3f(0.0, 0.7, 0.0));
            let near = mix(0.45, 1.0, ao) / (1.0 + far * far / 60.0);
            l += (vec3f(0.5, 0.46, 0.41) * pow(max(dot(n, front), 0.0), 1.4) + vec3f(0.62, 0.72, 0.95) * max(dot(n, back), 0.0)) * near;
        }
        if eye { l = max(mix(vec3f(dot(l, vec3f(0.3, 0.59, 0.11))), l, 0.45) * 1.1, vec3f(0.55)); }
        if !doll && side < 7u { l += vec3f(7.0) * smoothstep(0.95, 1.0, v.light.y) * smoothstep(0.45, 0.85, max(c.r, max(c.g, c.b))); }
        c = base * l;
    }
    let flat_far = distance(v.at.xz, u.eye.xz);
    let f = smoothstep(u.fog.w * 0.55, u.fog.w * 0.97, flat_far);
    var fog = u.fog.rgb;
    if film { fog = pow(fog, vec3f(2.2)) * 1.9; }
    return vec4f(mix(c, fog, f), far * 0.01);
}

@fragment
fn fs(v: V) -> @location(0) vec4f {
    return paint(v);
}

@fragment
fn fs_clear(v: V) -> @location(0) vec4f {
    if v.side >= 9u && v.side <= 12u { return paint(v); }
    let a = texel(v).a;
    let c = paint(v);
    return vec4f(c.rgb, max(a, 0.35));
}

@vertex
fn vs_dark(@location(0) at: vec3f, @location(1) uv: vec2f, @location(2) tex: u32, @location(3) color: vec4f, @location(4) light: vec4f, @location(5) gi: vec4f) -> V {
    var o = place(at, uv, tex, color, light, gi);
    o.pos = u.sun_view * vec4f(at, 1.0);
    return o;
}

@fragment
fn fs_dark(v: V) {
    let layer = v.tex & 0xffffu;
    var a = 1.0;
    if (v.tex & 0x80000000u) != 0u {
        a = textureSampleLevel(skins, pick, v.uv, layer, 0.0).a;
    } else {
        a = textureSampleLevel(blocks, pick, v.uv, layer, 0.0).a;
    }
    if a < 0.3 { discard; }
}

struct S { @builtin(position) pos: vec4f, @location(0) p: vec2f };

@vertex
fn vs_full(@builtin(vertex_index) i: u32) -> S {
    let p = vec2f(f32((i << 1u) & 2u), f32(i & 2u)) * 2.0 - 1.0;
    return S(vec4f(p, 1.0, 1.0), p);
}

@fragment
fn fs_sky(s: S) -> @location(0) vec4f {
    let q = u.back * vec4f(s.p, 1.0, 1.0);
    let d = normalize(q.xyz / q.w - u.eye.xyz);
    let film = u.misc.y > 0.5;
    var c = mix(u.fog.rgb, u.sky.rgb, smoothstep(-0.02, 0.42, d.y));
    if u.more.x > 0.5 {
        let low = 1.0 - smoothstep(0.0, 0.45, abs(u.sun.y));
        let near = pow(max(dot(normalize(d.xz), normalize(u.sun.xz)), 0.0), 2.0);
        c = mix(c, vec3f(1.0, 0.52, 0.24), low * near * (1.0 - smoothstep(-0.1, 0.4, d.y)) * 0.75 * u.more.y);
        if u.more.y < 0.5 {
            let g = floor(d * 140.0);
            c += vec3f(step(0.9975, hash(g))) * 0.7 * smoothstep(0.0, 0.3, d.y);
        }
        let right = normalize(cross(u.sun.xyz, vec3f(0.0, 0.0, 1.0)));
        let up = cross(right, u.sun.xyz);
        let p = vec2f(dot(d, right), dot(d, up)) / max(dot(d, u.sun.xyz), 0.001) / 0.19;
        if dot(d, u.sun.xyz) > 0.0 && max(abs(p.x), abs(p.y)) < 1.0 {
            let t = textureSampleLevel(blocks, pick, p * 0.5 + 0.5, u32(u.misc.z) + select(1u, 0u, u.more.y > 0.5), 0.0);
            c += t.rgb * t.a;
        }
        if film { c += vec3f(1.0, 0.72, 0.4) * pow(max(dot(d, u.sun.xyz), 0.0), 24.0) * 0.35 * u.more.y; }
    }
    if film { c = pow(c, vec3f(2.2)) * 1.9; }
    return vec4f(c, 4.0);
}
