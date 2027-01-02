fn transition(uv: vec2<f32>, progress: f32) -> vec4<f32> {
    let wide = vec2<f32>(fw.size.x / fw.size.y, 1.0);
    let p = uv * wide;
    let n = fw_cloud(p * p_size() + vec2<f32>(fw_cloud(p * 2.0), fw_cloud(p * 2.0 + 9.0)) * 2.0);
    let d = length((uv - vec2<f32>(0.5)) * wide) / length(wide * 0.5);
    let v = n * 0.6 + d * 0.4;
    let s = p_softness();
    let edge = progress * (1.0 + 2.0 * s) - s;
    return mix(sample_b(uv), sample_a(uv), smoothstep(edge - s, edge + s, v));
}
