fn effect(uv: vec2<f32>) -> vec4<f32> {
    let c = sample(uv);
    let mid = uv - vec2<f32>(p_x(), p_y()) * px();
    var a = 0.0;
    let spin = hash21(uv * fw.size) * 1.2;
    for (var i = 0; i < 64; i = i + 1) {
        let k = f32(i) + 0.5;
        let t = k * 2.39996323 + spin;
        a = a + sample(mid + vec2<f32>(cos(t), sin(t)) * sqrt(k / 64.0) * p_blur() * px()).a;
    }
    a = a / 64.0 * p_opacity() * (1.0 - c.a);
    return vec4<f32>(c.rgb + vec3<f32>(p_r(), p_g(), p_b()) * a, c.a + a);
}
