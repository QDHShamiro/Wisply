fn transition(uv: vec2<f32>, progress: f32) -> vec4<f32> {
    let mid = uv.x - 0.5;
    if (progress < 0.5) {
        let k = pow(progress * 2.0, 3.0);
        return sample_a(vec2<f32>(0.5 + mid / (1.0 + k * p_amount()), uv.y));
    }
    let k = pow((1.0 - progress) * 2.0, 3.0);
    let b = sample_b(vec2<f32>(0.5 + mid / (1.0 + k * p_amount()), uv.y));
    let a = sample_a(vec2<f32>(0.5 + mid / (1.0 + p_amount()), uv.y));
    return mix(a, b, smoothstep(0.5, 0.62, progress));
}
