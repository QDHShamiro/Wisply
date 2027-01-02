fn effect(uv: vec2<f32>) -> vec4<f32> {
    let wide = vec2<f32>(fw.size.x / fw.size.y, 1.0);
    let a = p_angle() * 0.0174533;
    let dir = vec2<f32>(cos(a), sin(a));
    let p = dot(uv * wide, dir) * p_waves() * 6.2831853;
    let t = fw.time * p_speed() * 3.0;
    let push = sin(p + t) * 0.7 + sin(p * 1.7 + t * 1.3) * 0.3;
    return sample(fw_mirror(uv + vec2<f32>(-dir.y, dir.x) * push * p_amount() / wide));
}
