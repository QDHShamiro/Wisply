fn over(base: vec4<f32>, color: vec3<f32>, a: f32) -> vec4<f32> {
    let k = clamp(a, 0.0, 1.0);
    return vec4<f32>(base.rgb * (1.0 - k) + color * k, base.a * (1.0 - k) + k);
}

fn effect(uv: vec2<f32>) -> vec4<f32> {
    let wide = vec2<f32>(fw.size.x / fw.size.y, 1.0);
    var a = 0.0;
    for (var i = 0; i < 5; i = i + 1) {
        let n = f32(i);
        let many = vec2<f32>(38.0 + n * 22.0, 2.2 + n * 0.8);
        var p = uv * wide;
        p.x = p.x - p.y * p_wind();
        p = p * many;
        let lane = hash11(floor(p.x) + n * 57.0);
        p.y = p.y - fw.time * p_speed() * (7.5 + lane * 3.0) - lane * 20.0;
        let h = hash21(floor(p) + vec2<f32>(n * 11.0, n * 3.0));
        let f = fract(p);
        let line = smoothstep(0.16, 0.0, abs(f.x - 0.5)) * smoothstep(0.0, 0.5, f.y) * smoothstep(0.62, 0.55, f.y);
        a = a + line * step(h, p_amount() * 0.8) * (0.5 - n * 0.06);
    }
    return over(sample(uv), vec3<f32>(0.82, 0.89, 1.0), a);
}
