fn effect(uv: vec2<f32>) -> vec4<f32> {
    let wide = vec2<f32>(fw.size.x / fw.size.y, 1.0);
    let p = (uv - vec2<f32>(0.5)) * wide;
    let part = 6.2831853 / max(round(p_slices()), 1.0);
    let t = atan2(p.y, p.x) + fw.time * p_speed();
    let a = abs(fract(t / part) - 0.5) * part + fw.time * p_speed() * 0.5;
    return sample(fw_mirror(vec2<f32>(cos(a), sin(a)) * length(p) / p_zoom() / wide + vec2<f32>(0.5)));
}
