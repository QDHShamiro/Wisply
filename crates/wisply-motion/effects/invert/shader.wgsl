fn effect(uv: vec2<f32>) -> vec4<f32> {
    let c = sample(uv);
    return vec4<f32>(mix(c.rgb, vec3<f32>(c.a) - min(c.rgb, vec3<f32>(c.a)), p_amount()), c.a);
}
