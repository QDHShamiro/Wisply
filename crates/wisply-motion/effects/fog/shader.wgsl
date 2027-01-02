fn over(base: vec4<f32>, color: vec3<f32>, a: f32) -> vec4<f32> {
    let k = clamp(a, 0.0, 1.0);
    return vec4<f32>(base.rgb * (1.0 - k) + color * k, base.a * (1.0 - k) + k);
}

fn effect(uv: vec2<f32>) -> vec4<f32> {
    let wide = vec2<f32>(fw.size.x / fw.size.y, 1.0);
    let p = uv * wide * 2.2 / p_size();
    let t = fw.time * p_speed() * 0.4;
    let n = fw_cloud(p + vec2<f32>(t, t * 0.2) + vec2<f32>(fw_cloud(p * 0.7 - vec2<f32>(t * 0.6, 0.0))) * 0.9);
    let a = smoothstep(0.25, 0.85, n) * p_amount() * (0.55 + 0.45 * uv.y);
    return over(sample(uv), vec3<f32>(p_r(), p_g(), p_b()), a);
}
