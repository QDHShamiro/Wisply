fn transition(uv: vec2<f32>, progress: f32) -> vec4<f32> {
    let k = 1.0 - abs(progress * 2.0 - 1.0);
    let side = max(ceil(p_size() * fw.size.y * k * k), 1.0);
    let at = (floor(uv * fw.size / side) + vec2<f32>(0.5)) * side / fw.size;
    return mix(sample_a(fw_mirror(at)), sample_b(fw_mirror(at)), smoothstep(0.42, 0.58, progress));
}
