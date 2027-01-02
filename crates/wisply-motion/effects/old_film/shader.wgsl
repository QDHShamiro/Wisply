fn effect(uv: vec2<f32>) -> vec4<f32> {
    let k = p_amount();
    let tick = floor(fw.time * 18.0);
    let sway = vec2<f32>(hash11(tick) - 0.5, hash11(tick + 9.0) - 0.5) * 0.003 * k;
    let c = sample(fw_mirror(uv + sway));
    let l = luma(c.rgb);
    var t = mix(c.rgb, vec3<f32>(l * 1.08, l * 0.9, l * 0.66), p_sepia());
    t = t * (1.0 + (hash11(tick + 3.0) - 0.5) * 0.16 * k);
    for (var i = 0; i < 3; i = i + 1) {
        let n = hash11(floor(tick / 5.0) * 3.0 + f32(i));
        let x = n + noise11(uv.y * 3.0 + n * 50.0) * 0.002;
        let on = step(0.55, hash11(floor(tick / 5.0) + f32(i) * 17.0));
        t = t + vec3<f32>(smoothstep(0.0012, 0.0, abs(uv.x - x)) * 0.35 * on * k) * c.a;
    }
    let cell = floor(uv * vec2<f32>(14.0, 8.0));
    let h = hash21(cell + vec2<f32>(tick, tick * 3.1));
    let at = (fract(uv * vec2<f32>(14.0, 8.0)) - vec2<f32>(0.3 + 0.4 * fract(h * 37.0), 0.3 + 0.4 * fract(h * 91.0))) * vec2<f32>(1.0, 1.0);
    let speck = smoothstep(0.07, 0.03, length(at)) * step(0.972, h);
    t = mix(t, vec3<f32>(0.06), speck * min(k, 1.0));
    let q = uv - vec2<f32>(0.5);
    t = t * (1.0 - dot(q, q) * 1.1 * k);
    t = t + vec3<f32>((hash21(uv * fw.size + vec2<f32>(tick)) - 0.5) * 0.1 * k) * c.a;
    return vec4<f32>(clamp(t, vec3<f32>(0.0), vec3<f32>(1.0)), c.a);
}
