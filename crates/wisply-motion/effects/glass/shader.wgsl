fn effect(uv: vec2<f32>) -> vec4<f32> {
    let wide = vec2<f32>(fw.size.x / fw.size.y, 1.0);
    let a = p_angle() * 0.0174533;
    let n = vec2<f32>(cos(a), sin(a));
    let q = fract(dot((uv - vec2<f32>(0.5)) * wide, n) * p_count() / wide.x) - 0.5;
    let push = q * p_strength() * 2.4 / p_count();
    let c = sample(fw_mirror(uv + n * push));
    let light = 1.0 + (q * 0.16 - pow(abs(q) * 2.0, 8.0) * 0.16) * min(p_strength() * 1.6, 1.0);
    return vec4<f32>(min(c.rgb * light, vec3<f32>(1.0)), c.a);
}
