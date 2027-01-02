fn effect(uv: vec2<f32>) -> vec4<f32> {
    let c = sample(uv);
    let bar = max(1.0 - fw.size.x / fw.size.y / p_ratio(), 0.0) * 0.5 * p_amount();
    if (uv.y < bar || uv.y > 1.0 - bar) {
        return vec4<f32>(0.0, 0.0, 0.0, 1.0);
    }
    return c;
}
