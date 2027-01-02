fn edge(uv: vec2<f32>, w: f32) -> f32 {
    let d = px() * w;
    let a = luma(sample(uv + vec2<f32>(-d.x, -d.y)).rgb);
    let b = luma(sample(uv + vec2<f32>(0.0, -d.y)).rgb);
    let c = luma(sample(uv + vec2<f32>(d.x, -d.y)).rgb);
    let e = luma(sample(uv + vec2<f32>(-d.x, 0.0)).rgb);
    let f = luma(sample(uv + vec2<f32>(d.x, 0.0)).rgb);
    let g = luma(sample(uv + vec2<f32>(-d.x, d.y)).rgb);
    let h = luma(sample(uv + vec2<f32>(0.0, d.y)).rgb);
    let i = luma(sample(uv + vec2<f32>(d.x, d.y)).rgb);
    return length(vec2<f32>(c + 2.0 * f + i - a - 2.0 * e - g, g + 2.0 * h + i - a - 2.0 * b - c));
}

fn effect(uv: vec2<f32>) -> vec4<f32> {
    let c = sample(uv);
    let e = edge(uv, p_width());
    let g = edge(uv, p_width() * 3.5) * 0.35;
    let line = clamp(e * 1.2, 0.0, 1.0);
    let t = vec3<f32>(p_r(), p_g(), p_b()) * (line + g) * p_strength() + vec3<f32>(pow(line, 3.0) * 0.6);
    return vec4<f32>(min(c.rgb * p_keep() + t * c.a, vec3<f32>(c.a)), c.a);
}
