fn transition(uv: vec2<f32>, progress: f32) -> vec4<f32> {
    let wide = vec2<f32>(fw.size.x / fw.size.y, 1.0);
    let p = (uv - vec2<f32>(0.5)) * wide;
    let d = length(p);
    let power = sin(progress * 3.14159265) * p_strength();
    let push = sin(d * p_waves() * 6.2831853 - progress * 18.0) * power;
    let at = fw_mirror(uv + p / max(d, 0.001) * push / wide);
    return mix(sample_a(at), sample_b(at), smoothstep(0.2, 0.8, progress));
}
