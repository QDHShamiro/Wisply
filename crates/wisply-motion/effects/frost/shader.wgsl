fn effect(uv: vec2<f32>) -> vec4<f32> {
    let h = hash21(uv * fw.size);
    var acc = vec4<f32>(0.0);
    for (var i = 0; i < 32; i = i + 1) {
        let k = f32(i) + mix(0.5, h, p_grain());
        let t = k * 2.39996323 + h * 6.28 * p_grain();
        acc = acc + sample(fw_mirror(uv + vec2<f32>(cos(t), sin(t)) * sqrt(k / 32.0) * p_blur() * px()));
    }
    let c = acc / 32.0;
    let to = select(vec3<f32>(0.0), vec3<f32>(c.a), p_light() > 0.0);
    return vec4<f32>(mix(c.rgb, to, abs(p_light())), c.a);
}
