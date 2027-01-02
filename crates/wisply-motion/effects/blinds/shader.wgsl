fn transition(uv: vec2<f32>, progress: f32) -> vec4<f32> {
    let a = p_angle() * 0.0174533;
    let d = dot(uv - vec2<f32>(0.5), vec2<f32>(cos(a), sin(a))) + 0.5;
    let s = p_softness() + 0.002;
    let edge = progress * (1.0 + 2.0 * s) - s;
    return mix(sample_b(uv), sample_a(uv), smoothstep(edge - s, edge + s, fract(d * p_count())));
}
