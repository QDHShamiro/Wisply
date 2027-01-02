fn effect(uv: vec2<f32>) -> vec4<f32> {
    let c = sample(uv);
    let a = p_angle() * 0.0174533;
    let k = vec3<f32>(0.57735027);
    let s = sin(a);
    let n = cos(a);
    let t = c.rgb * n + cross(k, c.rgb) * s + k * dot(k, c.rgb) * (1.0 - n);
    return vec4<f32>(clamp(t, vec3<f32>(0.0), vec3<f32>(c.a)), c.a);
}
