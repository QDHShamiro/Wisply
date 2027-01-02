fn effect(uv: vec2<f32>) -> vec4<f32> {
    let c = sample(uv);
    let a = p_angle() * 0.0174533;
    let dir = vec2<f32>(cos(a), sin(a)) * px() * p_size();
    var d = 0.0;
    for (var i = 1; i <= 4; i = i + 1) {
        let k = f32(i) / 4.0;
        d = d + sample(uv - dir * k).a - sample(uv + dir * k).a;
    }
    d = d / 4.0 * p_strength();
    let up = (vec3<f32>(c.a) - min(c.rgb, vec3<f32>(c.a))) * clamp(d, 0.0, 1.0);
    return vec4<f32>(c.rgb * (1.0 - clamp(-d, 0.0, 0.85)) + up, c.a);
}
