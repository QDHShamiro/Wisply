fn effect(uv: vec2<f32>) -> vec4<f32> {
    let c = sample(uv);
    let l = clamp(luma(c.rgb) / max(c.a, 0.001), 0.0, 1.0);
    let h = clamp(vec3<f32>(l * 2.6 - 0.7, l * 2.4 - 1.15, 0.9 - abs(l - 0.3) * 3.2 + max(l - 0.8, 0.0) * 7.0), vec3<f32>(0.0), vec3<f32>(1.0));
    return vec4<f32>(mix(c.rgb, h * c.a, p_amount()), c.a);
}
