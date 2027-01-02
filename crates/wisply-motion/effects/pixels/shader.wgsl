fn effect(uv: vec2<f32>) -> vec4<f32> {
    let s = max(p_size(), 1.0);
    return sample((floor(uv * fw.size / s) + vec2<f32>(0.5)) * s / fw.size);
}
