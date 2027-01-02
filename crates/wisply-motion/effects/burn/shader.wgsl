fn transition(uv: vec2<f32>, progress: f32) -> vec4<f32> {
    let wide = vec2<f32>(fw.size.x / fw.size.y, 1.0);
    let n = fw_cloud(uv * wide * p_size());
    let low = 0.1;
    let edge = mix(low - 0.15, 1.0, progress);
    let gone = smoothstep(edge - 0.015, edge + 0.015, n);
    let c = mix(sample_b(uv), sample_a(uv), gone);
    let hot = exp(-max(n - edge, 0.0) * 26.0) * gone;
    let life = smoothstep(0.0, 0.08, progress) * (1.0 - smoothstep(0.92, 1.0, progress));
    let fire = vec3<f32>(1.0, 0.42, 0.08) * hot * p_glow() * life;
    return vec4<f32>(min(c.rgb + fire * c.a, vec3<f32>(1.0)), c.a);
}
