fn effect(uv: vec2<f32>) -> vec4<f32> {
    let wide = vec2<f32>(fw.size.x / fw.size.y, 1.0);
    let p = (uv - vec2<f32>(0.5)) * wide;
    let far = length(wide) * 0.5;
    let r = length(p) / far;
    let k = p_amount();
    let n = select(pow(max(r, 0.0001), 1.0 / (1.0 - k * 0.6)), pow(max(r, 0.0001), 1.0 + k * 0.9), k >= 0.0);
    return sample(fw_mirror(p / max(r, 0.0001) * n / wide + vec2<f32>(0.5)));
}
