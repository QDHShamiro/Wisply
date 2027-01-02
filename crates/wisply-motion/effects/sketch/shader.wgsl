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
    let l = luma(c.rgb) / max(c.a, 0.001);
    let p = uv * fw.size / max(fw.size.y / 1080.0, 0.3);
    let h1 = smoothstep(0.35, 0.5, abs(fract((p.x + p.y) / 9.0) - 0.5) + l * 0.55);
    let h2 = smoothstep(0.35, 0.5, abs(fract((p.x - p.y) / 9.0) - 0.5) + l * 0.85);
    let line = clamp(edge(uv, 1.2) * p_strength(), 0.0, 1.0);
    let paper = 0.96 - 0.05 * hash21(floor(uv * fw.size));
    let g = paper * (1.0 - line) * (0.72 + 0.28 * h1) * (0.8 + 0.2 * h2);
    return vec4<f32>(mix(vec3<f32>(g), c.rgb / max(c.a, 0.001) * g * 1.1, p_color()) * c.a, c.a);
}
