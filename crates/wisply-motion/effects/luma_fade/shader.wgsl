fn transition(uv: vec2<f32>, progress: f32) -> vec4<f32> {
    let a = sample_a(uv);
    let s = p_softness();
    let bright = clamp(luma(a.rgb), 0.0, 1.0);
    let late = mix(1.0 - bright, bright, step(0.5, p_dark_first()));
    return mix(a, sample_b(uv), smoothstep(late, late + s, progress * (1.0 + s)));
}
