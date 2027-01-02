fn ease_io(x: f32) -> f32 {
    return x * x * x * (x * (x * 6.0 - 15.0) + 10.0);
}

fn transition(uv: vec2<f32>, progress: f32) -> vec4<f32> {
    let e = ease_io(progress) * 0.5;
    let tall = p_upright() > 0.5;
    let pos = select(uv.x, uv.y, tall) - 0.5;
    let far = abs(pos);
    if (far >= e && progress < 0.9999) {
        let move_by = select(e, -e, pos < 0.0);
        return sample_a(select(uv - vec2<f32>(move_by, 0.0), uv - vec2<f32>(0.0, move_by), tall));
    }
    let b = sample_b(uv);
    let dark = 1.0 - p_shadow() * exp(-(e - far) * 18.0) * (1.0 - smoothstep(0.7, 1.0, progress));
    return vec4<f32>(b.rgb * dark, b.a);
}
