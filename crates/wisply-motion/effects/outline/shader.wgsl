fn effect(uv: vec2<f32>) -> vec4<f32> {
    let c = sample(uv);
    var near = c.a;
    let w = p_width();
    for (var i = 0; i < 32; i = i + 1) {
        let a = f32(i) * 0.19634954;
        let dir = vec2<f32>(cos(a), sin(a)) * px();
        near = max(near, sample(uv + dir * w).a);
        near = max(near, sample(uv + dir * w * 0.66).a * 1.0);
        near = max(near, sample(uv + dir * w * 0.33).a);
    }
    let s = 0.5 * p_softness() + 0.02;
    let line = smoothstep(0.5 - s, 0.5 + s, near);
    let col = vec3<f32>(p_r(), p_g(), p_b()) * line;
    return vec4<f32>(c.rgb + col * (1.0 - c.a), c.a + line * (1.0 - c.a));
}
