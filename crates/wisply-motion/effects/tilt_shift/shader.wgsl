fn effect(uv: vec2<f32>) -> vec4<f32> {
    let far = smoothstep(p_size() * 0.5, p_size() * 0.5 + 0.3, abs(uv.y - p_y()));
    let r = far * p_radius();
    var acc = vec4<f32>(0.0);
    for (var i = 0; i < 40; i = i + 1) {
        let k = f32(i) + 0.5;
        let t = k * 2.39996323;
        acc = acc + sample(fw_mirror(uv + vec2<f32>(cos(t), sin(t)) * sqrt(k / 40.0) * r * px()));
    }
    return acc / 40.0;
}
