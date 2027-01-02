fn transition(uv: vec2<f32>, progress: f32) -> vec4<f32> {
    let wide = vec2<f32>(fw.size.x / fw.size.y, 1.0);
    let r = p_amount() * sin(progress * 3.14159265);
    var a = vec4<f32>(0.0);
    var b = vec4<f32>(0.0);
    for (var i = 0; i < 32; i = i + 1) {
        let k = f32(i) + 0.5;
        let turn = k * 2.39996323;
        let at = fw_mirror(uv + vec2<f32>(cos(turn), sin(turn)) * sqrt(k / 32.0) * r / wide);
        a = a + sample_a(at);
        b = b + sample_b(at);
    }
    return mix(a, b, smoothstep(0.25, 0.75, progress)) / 32.0;
}
