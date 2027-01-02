fn effect(uv: vec2<f32>) -> vec4<f32> {
    let k = p_amount();
    let row = floor(uv.y * 240.0);
    let tick = floor(fw.time * 24.0);
    let band = smoothstep(0.93, 1.0, 1.0 - abs(fract(uv.y - fw.time * 0.11) - 0.5) * 2.0);
    let jump = (hash21(vec2<f32>(row, tick)) - 0.5) * (0.0016 + band * 0.02) * k;
    let sway = noise11(uv.y * 5.0 + fw.time * 1.7) * 0.0012 * k;
    let p = vec2<f32>(uv.x + jump + sway, uv.y);
    let off = 0.0035 * k;
    let c = sample(p);
    let r = sample(p + vec2<f32>(off, 0.0)).r * 0.6 + sample(p + vec2<f32>(off * 2.0, 0.0)).r * 0.4;
    let b = sample(p - vec2<f32>(off, 0.0)).b * 0.6 + sample(p - vec2<f32>(off * 2.0, 0.0)).b * 0.4;
    var t = vec3<f32>(r, c.g, b);
    t = mix(t, vec3<f32>(luma(t)), 0.18 * k);
    t = t * (1.0 - 0.09 * k * step(0.5, fract(uv.y * 240.0)));
    let n = hash21(floor(uv * vec2<f32>(480.0, 240.0)) + vec2<f32>(tick, tick * 1.7)) - 0.5;
    t = t + vec3<f32>(n * (0.14 + band * 0.5) * p_noise()) * c.a;
    return vec4<f32>(clamp(t, vec3<f32>(0.0), vec3<f32>(1.0)), c.a);
}
