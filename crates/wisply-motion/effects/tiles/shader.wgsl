fn transition(uv: vec2<f32>, progress: f32) -> vec4<f32> {
    let n = vec2<f32>(p_count(), max(round(p_count() * fw.size.y / fw.size.x), 1.0));
    let h = hash21(floor(uv * n));
    let s = p_softness() + 0.001;
    let m = smoothstep(h, h + s, progress * (1.0 + s));
    return mix(sample_a(uv), sample_b(uv), m);
}
