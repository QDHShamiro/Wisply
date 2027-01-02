fn ease_io(x: f32) -> f32 {
    return x * x * x * (x * (x * 6.0 - 15.0) + 10.0);
}

fn inside(p: vec2<f32>) -> f32 {
    return step(0.0, p.x) * step(p.x, 1.0) * step(0.0, p.y) * step(p.y, 1.0);
}

fn outside(p: vec2<f32>) -> f32 {
    return length(max(abs(p - vec2<f32>(0.5)) - vec2<f32>(0.5), vec2<f32>(0.0)));
}

fn transition(uv: vec2<f32>, progress: f32) -> vec4<f32> {
    let a = p_angle() * 0.0174533;
    let dir = vec2<f32>(cos(a), sin(a));
    let span = 1.0 / max(abs(dir.x), abs(dir.y));
    let e = ease_io(progress);
    let at = uv + dir * span * e;
    let next = sample_b(uv);
    let dark = 1.0 - p_shadow() * exp(-outside(at) * 14.0) * (1.0 - smoothstep(0.75, 0.99, progress));
    return mix(vec4<f32>(next.rgb * dark, next.a), sample_a(at), inside(at) * step(progress, 0.9999));
}
