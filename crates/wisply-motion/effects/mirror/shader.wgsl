fn effect(uv: vec2<f32>) -> vec4<f32> {
    let wide = vec2<f32>(fw.size.x / fw.size.y, 1.0);
    let a = p_angle() * 0.0174533;
    let n = vec2<f32>(cos(a), sin(a));
    let p = (uv - vec2<f32>(0.5)) * wide;
    let d = dot(p, n) - (p_place() - 0.5) * (abs(n.x) * wide.x + abs(n.y));
    return sample(fw_mirror((p - n * 2.0 * max(d, 0.0)) / wide + vec2<f32>(0.5)));
}
