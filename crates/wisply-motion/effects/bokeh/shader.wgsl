fn lit(base: vec4<f32>, light: vec3<f32>) -> vec4<f32> {
    let l = clamp(light, vec3<f32>(0.0), vec3<f32>(1.0));
    let c = base.rgb + (vec3<f32>(1.0) - min(base.rgb, vec3<f32>(1.0))) * l;
    return vec4<f32>(c, max(base.a, max(l.r, max(l.g, l.b))));
}

fn effect(uv: vec2<f32>) -> vec4<f32> {
    let wide = vec2<f32>(fw.size.x / fw.size.y, 1.0);
    var l = vec3<f32>(0.0);
    for (var i = 0; i < 3; i = i + 1) {
        let n = f32(i);
        let many = (2.4 + n * 1.5) / p_size();
        let p = uv * wide * many + vec2<f32>(fw.time * p_speed() * (0.35 - n * 0.2) + n * 5.3, fw.time * p_speed() * (0.5 - n * 0.1));
        let h = hash21(floor(p) + vec2<f32>(n * 23.0, n * 9.0));
        let r = 0.14 + 0.16 * fract(h * 57.0);
        let d = length(fract(p) - vec2<f32>(0.34 + 0.32 * fract(h * 29.0), 0.34 + 0.32 * fract(h * 83.0)));
        let disc = smoothstep(r, r * 0.86, d) * (0.55 + 0.45 * smoothstep(r * 0.5, r, d));
        let col = mix(vec3<f32>(p_r(), p_g(), p_b()), vec3<f32>(p_b(), p_r(), p_g()), fract(h * 7.0) * 0.35);
        l = l + col * disc * step(h, p_amount()) * (0.5 + 0.5 * sin(fw.time * 0.8 + h * 30.0));
    }
    return lit(sample(uv), l * p_strength());
}
