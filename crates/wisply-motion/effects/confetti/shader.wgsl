fn turned(p: vec2<f32>, a: f32) -> vec2<f32> {
    return vec2<f32>(p.x * cos(a) - p.y * sin(a), p.x * sin(a) + p.y * cos(a));
}

fn over(base: vec4<f32>, color: vec3<f32>, a: f32) -> vec4<f32> {
    let k = clamp(a, 0.0, 1.0);
    return vec4<f32>(base.rgb * (1.0 - k) + color * k, base.a * (1.0 - k) + k);
}

fn effect(uv: vec2<f32>) -> vec4<f32> {
    let wide = vec2<f32>(fw.size.x / fw.size.y, 1.0);
    var c = sample(uv);
    for (var i = 0; i < 4; i = i + 1) {
        let n = 3.0 - f32(i);
        let many = (7.0 + n * 3.0) / p_size();
        var p = uv * wide * many;
        p.y = p.y - fw.time * p_speed() * (4.2 - n * 0.5);
        p.x = p.x + sin(fw.time * 1.6 + n * 2.3 + uv.y * 4.0) * 0.3 + n * 2.9;
        let h = hash21(floor(p) + vec2<f32>(n * 17.0, n * 29.0));
        let at = turned(fract(p) - vec2<f32>(0.32 + 0.36 * fract(h * 37.0), 0.32 + 0.36 * fract(h * 71.0)), h * 40.0 + fw.time * (h - 0.3) * 5.0);
        let tip = abs(cos(fw.time * (4.0 + h * 6.0) + h * 20.0));
        let half = vec2<f32>(0.15, 0.085 * tip + 0.006);
        let q = abs(at) - half;
        let on = smoothstep(0.02, 0.0, max(q.x, q.y)) * step(h, p_amount());
        let k = fract(h * 97.0) * 6.0;
        let col = clamp(vec3<f32>(abs(k - 3.0) - 1.0, 2.0 - abs(k - 2.0), 2.0 - abs(k - 4.0)), vec3<f32>(0.08), vec3<f32>(1.0));
        c = over(c, col * (0.65 + 0.35 * tip), on);
    }
    return c;
}
