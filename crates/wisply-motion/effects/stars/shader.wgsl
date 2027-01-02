fn lit(base: vec4<f32>, light: vec3<f32>) -> vec4<f32> {
    let l = clamp(light, vec3<f32>(0.0), vec3<f32>(1.0));
    let c = base.rgb + (vec3<f32>(1.0) - min(base.rgb, vec3<f32>(1.0))) * l;
    return vec4<f32>(c, max(base.a, max(l.r, max(l.g, l.b))));
}

fn effect(uv: vec2<f32>) -> vec4<f32> {
    let wide = vec2<f32>(fw.size.x / fw.size.y, 1.0);
    let p = (uv - vec2<f32>(p_x(), p_y())) * wide;
    var l = vec3<f32>(0.0);
    for (var i = 0; i < 8; i = i + 1) {
        let n = f32(i);
        let z = fract(n / 8.0 + fw.time * p_speed() * 0.5);
        let q = p * mix(16.0, 0.8, z) + vec2<f32>(n * 31.7, n * 17.3);
        let h = hash21(floor(q) + vec2<f32>(n * 3.0, n));
        let at = fract(q) - vec2<f32>(0.25 + 0.5 * fract(h * 53.0), 0.25 + 0.5 * fract(h * 79.0));
        let d = length(at);
        let on = step(h, p_amount() * 0.7) * smoothstep(0.0, 0.35, z) * smoothstep(1.0, 0.8, z);
        let tint = mix(vec3<f32>(0.7, 0.82, 1.0), vec3<f32>(1.0, 0.9, 0.78), fract(h * 11.0));
        l = l + tint * (smoothstep(0.05, 0.0, d) + smoothstep(0.16, 0.0, d) * 0.25) * on;
    }
    return lit(sample(uv), l);
}
