fn effect(uv: vec2<f32>) -> vec4<f32> {
    let wide = vec2<f32>(fw.size.x / fw.size.y, 1.0);
    let t = fw.time * p_speed();
    var p = uv * wide * 1.3 / p_size();
    p = p + vec2<f32>(sin(p.y * 1.9 + t * 0.9), cos(p.x * 1.6 - t * 0.7)) * 0.42;
    p = p + vec2<f32>(sin(p.y * 2.7 - t * 0.6), cos(p.x * 2.3 + t * 0.8)) * 0.24;
    let m = 0.5 + 0.5 * sin(p.x * 2.3 + t * 0.5);
    let n = 0.5 + 0.5 * sin(p.y * 2.6 - t * 0.4 + p.x);
    let a = vec3<f32>(p_a_r(), p_a_g(), p_a_b());
    let b = vec3<f32>(p_b_r(), p_b_g(), p_b_b());
    let d = vec3<f32>(p_c_r(), p_c_g(), p_c_b());
    let g = mix(mix(a, b, smoothstep(0.1, 0.95, m)), d, smoothstep(0.45, 1.0, n) * 0.85);
    let c = sample(uv);
    let dither = (hash21(uv * fw.size) - 0.5) / 255.0;
    return vec4<f32>(mix(c.rgb, (g + vec3<f32>(dither)) * c.a, p_amount()), c.a);
}
