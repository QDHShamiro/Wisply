fn effect(uv: vec2<f32>) -> vec4<f32> {
    let wide = vec2<f32>(fw.size.x / fw.size.y, 1.0);
    let c = sample(uv);
    let n = clamp((fw_cloud(uv * wide * 9.0 / p_size()) - 0.15) / 0.7, 0.0, 1.0);
    let edge = p_amount() * 1.1 - 0.05;
    let left = smoothstep(edge - 0.01, edge + 0.01, n);
    let hot = exp(-max(n - edge, 0.0) * 22.0) * left * p_glow() * step(0.001, p_amount());
    return vec4<f32>(min(c.rgb + vec3<f32>(p_r(), p_g(), p_b()) * hot * c.a, vec3<f32>(c.a)) * left, c.a * left);
}
