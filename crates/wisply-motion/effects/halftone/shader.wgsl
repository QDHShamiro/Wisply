fn turned(p: vec2<f32>, a: f32) -> vec2<f32> {
    return vec2<f32>(p.x * cos(a) - p.y * sin(a), p.x * sin(a) + p.y * cos(a));
}

fn effect(uv: vec2<f32>) -> vec4<f32> {
    let a = p_angle() * 0.0174533;
    let p = turned(uv * fw.size, a) / p_size();
    let mid = turned((floor(p) + vec2<f32>(0.5)) * p_size(), -a) / fw.size;
    let c = sample(clamp(mid, vec2<f32>(0.0), vec2<f32>(1.0)));
    let l = clamp(luma(c.rgb) / max(c.a, 0.001), 0.0, 1.0);
    let r = sqrt(1.0 - l) * 0.72;
    let soft = 1.2 / p_size();
    let dot_on = 1.0 - smoothstep(r - soft, r + soft, length(fract(p) - vec2<f32>(0.5)));
    let ink = mix(vec3<f32>(0.05), c.rgb / max(c.a, 0.001) * 0.85, p_color());
    let paper = mix(vec3<f32>(0.97), mix(c.rgb / max(c.a, 0.001), vec3<f32>(1.0), 0.72), p_color());
    return vec4<f32>(mix(paper, ink, dot_on) * c.a, c.a);
}
