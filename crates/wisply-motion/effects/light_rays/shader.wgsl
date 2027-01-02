fn lit(base: vec4<f32>, light: vec3<f32>) -> vec4<f32> {
    let l = clamp(light, vec3<f32>(0.0), vec3<f32>(1.0));
    let c = base.rgb + (vec3<f32>(1.0) - min(base.rgb, vec3<f32>(1.0))) * l;
    return vec4<f32>(c, max(base.a, max(l.r, max(l.g, l.b))));
}

fn effect(uv: vec2<f32>) -> vec4<f32> {
    let c = sample(uv);
    let go = (vec2<f32>(p_x(), p_y()) - uv) * p_length() / 32.0;
    var at = uv + go * hash21(uv * fw.size);
    var acc = vec3<f32>(0.0);
    var w = 1.0;
    for (var i = 0; i < 32; i = i + 1) {
        let s = sample(clamp(at, vec2<f32>(0.0), vec2<f32>(1.0))).rgb;
        acc = acc + s * smoothstep(p_threshold(), 1.0, luma(s)) * w;
        w = w * 0.955;
        at = at + go;
    }
    return lit(c, acc / 14.0 * p_strength());
}
