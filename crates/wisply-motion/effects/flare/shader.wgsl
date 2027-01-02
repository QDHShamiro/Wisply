fn lit(base: vec4<f32>, light: vec3<f32>) -> vec4<f32> {
    let l = clamp(light, vec3<f32>(0.0), vec3<f32>(1.0));
    let c = base.rgb + (vec3<f32>(1.0) - min(base.rgb, vec3<f32>(1.0))) * l;
    return vec4<f32>(c, max(base.a, max(l.r, max(l.g, l.b))));
}

fn effect(uv: vec2<f32>) -> vec4<f32> {
    let wide = vec2<f32>(fw.size.x / fw.size.y, 1.0);
    let c = sample(uv);
    let sun = vec2<f32>(p_x(), p_y());
    let p = (uv - sun) * wide;
    let d = length(p);
    let tint = vec3<f32>(p_r(), p_g(), p_b());
    let turn = atan2(p.y, p.x);
    let rays = 0.6 + 0.4 * noise11(turn * 6.0 + 20.0);
    var l = vec3<f32>(1.0) * exp(-d * 26.0) * 1.2 + tint * exp(-d * 5.0) * 0.55 * rays;
    l = l + tint * exp(-abs(p.y) * 130.0) * exp(-abs(p.x) * 2.2) * 0.6;
    let axis = vec2<f32>(0.5) - sun;
    for (var i = 0; i < 5; i = i + 1) {
        let k = 0.5 + f32(i) * 0.42;
        let r = 0.025 + 0.05 * hash11(f32(i) + 2.0);
        let q = length((uv - sun - axis * k) * wide);
        let ring = smoothstep(r, r * 0.85, q) * (0.35 + 0.65 * smoothstep(r * 0.4, r, q));
        l = l + mix(tint, vec3<f32>(tint.b, tint.r, tint.g), fract(k * 1.7)) * ring * 0.16;
    }
    return lit(c, l * p_strength());
}
