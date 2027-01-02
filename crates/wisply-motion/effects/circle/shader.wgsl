fn ease_io(x: f32) -> f32 {
    return x * x * x * (x * (x * 6.0 - 15.0) + 10.0);
}

fn transition(uv: vec2<f32>, progress: f32) -> vec4<f32> {
    let wide = vec2<f32>(fw.size.x / fw.size.y, 1.0);
    let mid = vec2<f32>(p_x(), p_y());
    let far = length((abs(mid - vec2<f32>(0.5)) + vec2<f32>(0.5)) * wide);
    let s = p_softness() + 0.002;
    let r = ease_io(progress) * (far + 2.0 * s) - s;
    let d = length((uv - mid) * wide);
    return mix(sample_b(uv), sample_a(uv), smoothstep(r - s, r + s, d));
}
