fn effect(uv: vec2<f32>) -> vec4<f32> {
    let c = sample(uv);
    let n = max(p_steps() - 1.0, 1.0);
    let t = floor(c.rgb / max(c.a, 0.001) * n + 0.5) / n;
    return vec4<f32>(t * c.a, c.a);
}
