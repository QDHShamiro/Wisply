fn transition(uv: vec2<f32>, progress: f32) -> vec4<f32> {
    let wide = vec2<f32>(fw.size.x / fw.size.y, 1.0);
    let p = (uv - vec2<f32>(0.5)) * wide;
    let near = max(1.0 - length(p) / (length(wide) * 0.5), 0.0);
    let turn = near * near * sin(progress * 3.14159265) * p_turn() * 0.0174533;
    let q = vec2<f32>(p.x * cos(turn) - p.y * sin(turn), p.x * sin(turn) + p.y * cos(turn));
    let at = fw_mirror(q / wide + vec2<f32>(0.5));
    return mix(sample_a(at), sample_b(at), smoothstep(0.35, 0.65, progress));
}
