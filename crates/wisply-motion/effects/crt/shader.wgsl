fn effect(uv: vec2<f32>) -> vec4<f32> {
    let q = uv * 2.0 - vec2<f32>(1.0);
    let b = q * (1.0 + dot(q.yx, q.yx) * vec2<f32>(p_curve() * 0.5)) / (1.0 + p_curve() * 0.4);
    let at = b * 0.5 + vec2<f32>(0.5);
    let c = sample(clamp(at, vec2<f32>(0.0), vec2<f32>(1.0)));
    let rim = smoothstep(1.0, 0.985, abs(b.x)) * smoothstep(1.0, 0.98, abs(b.y));
    let line = 1.0 - p_lines() * (0.5 + 0.5 * cos(at.y * fw.size.y / max(fw.size.y / 270.0, 3.0) * 6.2831853));
    let third = floor(fract(at.x * fw.size.x / max(fw.size.x / 480.0, 3.0)) * 3.0);
    let dots = mix(vec3<f32>(1.0), vec3<f32>(1.0 - abs(sign(third)), 1.0 - abs(sign(third - 1.0)), 1.0 - abs(sign(third - 2.0))) * 1.6 + vec3<f32>(0.35), p_dots());
    let dark = 1.0 - 0.35 * dot(b, b) * 0.5;
    return vec4<f32>(min(c.rgb * line * dots * dark * 1.25, vec3<f32>(1.0)) * rim, max(c.a * rim, c.a));
}
