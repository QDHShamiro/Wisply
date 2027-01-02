fn over(base: vec4<f32>, color: vec3<f32>, a: f32) -> vec4<f32> {
    let k = clamp(a, 0.0, 1.0);
    return vec4<f32>(base.rgb * (1.0 - k) + color * k, base.a * (1.0 - k) + k);
}

fn effect(uv: vec2<f32>) -> vec4<f32> {
    let wide = vec2<f32>(fw.size.x / fw.size.y, 1.0);
    var a = 0.0;
    for (var i = 0; i < 5; i = i + 1) {
        let n = f32(i);
        let many = (5.0 + n * 4.0) / p_size();
        var p = uv * wide * many;
        p = p - vec2<f32>(p_wind() * fw.time * 1.4, fw.time * p_speed() * (1.9 - n * 0.16));
        p.x = p.x + sin(fw.time * 0.9 + n * 2.0 + uv.y * 3.0) * 0.25;
        let h = hash21(floor(p) + vec2<f32>(n * 19.0, n * 7.0));
        let at = fract(p) - vec2<f32>(0.25 + 0.5 * fract(h * 31.0), 0.25 + 0.5 * fract(h * 73.0));
        let r = 0.05 + 0.09 * fract(h * 113.0);
        a = a + smoothstep(r, r * 0.25, length(at)) * step(h, p_amount()) * (0.95 - n * 0.14);
    }
    return over(sample(uv), vec3<f32>(1.0), a);
}
