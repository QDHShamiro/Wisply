fn effect(uv: vec2<f32>) -> vec4<f32> {
    let c = sample(uv);
    let l = luma(c.rgb) / max(c.a, 0.001);
    let t = mix(vec3<f32>(p_dark_r(), p_dark_g(), p_dark_b()), vec3<f32>(p_light_r(), p_light_g(), p_light_b()), clamp(l, 0.0, 1.0));
    return vec4<f32>(mix(c.rgb, t * c.a, p_amount()), c.a);
}
