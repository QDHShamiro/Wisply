fn ease_io(x: f32) -> f32 {
    return x * x * x * (x * (x * 6.0 - 15.0) + 10.0);
}

fn transition(uv: vec2<f32>, progress: f32) -> vec4<f32> {
    let n = vec2<f32>(p_count(), max(round(p_count() * fw.size.y / fw.size.x), 1.0));
    let cell = floor(uv * n);
    let a = p_angle() * 0.0174533;
    let dir = vec2<f32>(cos(a), sin(a));
    let d = dot((cell + vec2<f32>(0.5)) / n - vec2<f32>(0.5), dir) / (abs(dir.x) + abs(dir.y)) + 0.5;
    let grow = clamp(progress * 2.0 - d, 0.0, 1.0);
    let q = abs(fract(uv * n) - vec2<f32>(0.5)) * 2.0;
    if (grow > 0.0 && max(q.x, q.y) <= ease_io(grow)) {
        return sample_b(uv);
    }
    return sample_a(uv);
}
