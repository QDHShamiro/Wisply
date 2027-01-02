fn turned(p: vec2<f32>, a: f32) -> vec2<f32> {
    return vec2<f32>(p.x * cos(a) - p.y * sin(a), p.x * sin(a) + p.y * cos(a));
}

fn effect(uv: vec2<f32>) -> vec4<f32> {
    let wide = vec2<f32>(fw.size.x / fw.size.y, 1.0);
    let mid = vec2<f32>(p_x(), p_y());
    let p = (uv - mid) * wide;
    let k = max(1.0 - length(p) / p_radius(), 0.0);
    return sample(fw_mirror(turned(p, k * k * p_turn() * 0.0174533) / wide + mid));
}
