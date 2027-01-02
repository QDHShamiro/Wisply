fn effect(uv: vec2<f32>) -> vec4<f32> {
    let tick = floor(fw.time * 20.0);
    let slip = step(0.94, hash21(vec2<f32>(floor(uv.y * 30.0), tick))) * 0.012 * p_amount();
    let c = sample(uv + vec2<f32>(slip, 0.0));
    let l = luma(c.rgb);
    let line = 0.72 + 0.28 * sin((uv.y * 180.0 + fw.time * p_speed() * 3.0) * 6.2831853);
    let band = exp(-pow(fract(uv.y + fw.time * p_speed() * 0.25) - 0.5, 2.0) * 60.0) * 0.35;
    let blink = 0.9 + 0.1 * hash11(tick);
    let t = vec3<f32>(p_r(), p_g(), p_b()) * (l * 1.15 + 0.12 * c.a + band * c.a) * line * blink;
    let a = c.a * mix(1.0, 0.82 * line * blink, p_amount());
    return vec4<f32>(min(mix(c.rgb, t, p_amount()), vec3<f32>(a)), a);
}
