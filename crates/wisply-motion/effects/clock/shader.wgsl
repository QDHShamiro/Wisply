fn transition(uv: vec2<f32>, progress: f32) -> vec4<f32> {
    let wide = vec2<f32>(fw.size.x / fw.size.y, 1.0);
    let p = (uv - vec2<f32>(0.5)) * wide;
    let turn = fract(atan2(p.x, -p.y) / 6.2831853 - p_start() / 360.0);
    let s = p_softness() * 0.5 + 0.001;
    let edge = progress * (1.0 + 2.0 * s) - s;
    return mix(sample_b(uv), sample_a(uv), smoothstep(edge - s, edge + s, turn));
}
