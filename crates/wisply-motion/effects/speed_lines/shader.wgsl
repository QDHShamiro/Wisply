fn over(base: vec4<f32>, color: vec3<f32>, a: f32) -> vec4<f32> {
    let k = clamp(a, 0.0, 1.0);
    return vec4<f32>(base.rgb * (1.0 - k) + color * k, base.a * (1.0 - k) + k);
}

fn effect(uv: vec2<f32>) -> vec4<f32> {
    let wide = vec2<f32>(fw.size.x / fw.size.y, 1.0);
    let p = (uv - vec2<f32>(p_x(), p_y())) * wide;
    let d = length(p);
    let t = atan2(p.y, p.x) / 6.2831853 + 0.5;
    let tick = floor(fw.time * 14.0);
    let cell = floor(t * 150.0);
    let h = hash21(vec2<f32>(cell, tick));
    let start = p_clear() * (0.7 + 0.9 * hash21(vec2<f32>(cell + 9.0, tick)));
    let thin = 1.0 - abs(fract(t * 150.0) - 0.5) * 2.0;
    let a = smoothstep(0.1, 0.5, thin * smoothstep(start, start + 0.55, d)) * step(h, p_amount() * 0.8);
    return over(sample(uv), vec3<f32>(p_r(), p_g(), p_b()), a * 0.9);
}
