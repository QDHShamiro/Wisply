fn effect(uv: vec2<f32>) -> vec4<f32> {
    let wide = vec2<f32>(fw.size.x / fw.size.y, 1.0);
    let c = sample(uv);
    let a = p_angle() * 0.0174533;
    let d = (uv.x - 0.5) * wide.x * cos(a) + (uv.y - 0.5) * sin(a);
    let t = fract(fw.time / p_every()) * p_every() / min(p_every(), 1.2);
    let at = mix(-1.3, 1.3, t);
    let s = exp(-pow((d - at) / p_width(), 2.0) * 2.0) * p_strength() * step(t, 1.0);
    return vec4<f32>(c.rgb + (vec3<f32>(c.a) - min(c.rgb, vec3<f32>(c.a))) * clamp(s, 0.0, 1.0), c.a);
}
