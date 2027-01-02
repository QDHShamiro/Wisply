fn transition(uv: vec2<f32>, progress: f32) -> vec4<f32> {
    let a = p_angle() * 0.0174533;
    let far = vec2<f32>(cos(a), sin(a)) * p_amount() * pow(sin(progress * 3.14159265), 2.0);
    let m = smoothstep(0.35, 0.65, progress);
    let r = mix(sample_a(fw_mirror(uv + far)), sample_b(fw_mirror(uv + far)), m);
    let g = mix(sample_a(uv), sample_b(uv), m);
    let b = mix(sample_a(fw_mirror(uv - far)), sample_b(fw_mirror(uv - far)), m);
    return vec4<f32>(r.r, g.g, b.b, max(g.a, max(r.a, b.a)));
}
