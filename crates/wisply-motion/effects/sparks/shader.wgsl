fn lit(base: vec4<f32>, light: vec3<f32>) -> vec4<f32> {
    let l = clamp(light, vec3<f32>(0.0), vec3<f32>(1.0));
    let c = base.rgb + (vec3<f32>(1.0) - min(base.rgb, vec3<f32>(1.0))) * l;
    return vec4<f32>(c, max(base.a, max(l.r, max(l.g, l.b))));
}

fn effect(uv: vec2<f32>) -> vec4<f32> {
    let wide = vec2<f32>(fw.size.x / fw.size.y, 1.0);
    var l = vec3<f32>(0.0);
    let tint = vec3<f32>(p_r(), p_g(), p_b());
    for (var i = 0; i < 5; i = i + 1) {
        let n = f32(i);
        let many = (5.0 + n * 3.5) / p_size();
        var p = uv * wide * many;
        p.y = p.y + fw.time * p_speed() * (2.4 - n * 0.2);
        p.x = p.x + sin(fw.time * 1.3 + n * 1.7 + uv.y * 5.0) * 0.35 + n * 3.7;
        let h = hash21(floor(p) + vec2<f32>(n * 13.0, n * 5.0));
        let at = fract(p) - vec2<f32>(0.25 + 0.5 * fract(h * 41.0), 0.25 + 0.5 * fract(h * 67.0));
        let d = length(at);
        let blink = 0.55 + 0.45 * sin(fw.time * (5.0 + h * 11.0) + h * 40.0);
        let fade = smoothstep(0.0, 0.55, uv.y + 0.12 * h);
        let on = step(h, p_amount()) * blink * fade;
        l = l + (vec3<f32>(1.0, 0.95, 0.85) * smoothstep(0.045, 0.01, d) + tint * smoothstep(0.24, 0.0, d) * 0.55) * on;
    }
    return lit(sample(uv), l);
}
