fn ease_io(x: f32) -> f32 {
    return x * x * x * (x * (x * 6.0 - 15.0) + 10.0);
}

fn transition(uv: vec2<f32>, progress: f32) -> vec4<f32> {
    let e = ease_io(progress);
    let mid = vec2<f32>(0.5);
    let near = sample_a(fw_mirror(mid + (uv - mid) / (1.0 + e * p_depth())));
    let far = sample_b(fw_mirror(mid + (uv - mid) * (1.0 + (1.0 - e) * 0.35)));
    return mix(near, far, smoothstep(0.25, 0.8, e));
}
