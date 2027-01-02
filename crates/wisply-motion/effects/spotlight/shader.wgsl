fn effect(uv: vec2<f32>) -> vec4<f32> {
    let wide = vec2<f32>(fw.size.x / fw.size.y, 1.0);
    let c = sample(uv);
    let d = length((uv - vec2<f32>(p_x(), p_y())) * wide);
    return vec4<f32>(c.rgb * (1.0 - p_dark() * smoothstep(p_size(), p_size() + p_softness(), d)), c.a);
}
