fn effect(uv: vec2<f32>) -> vec4<f32> {
    let s = p_radius() / 4.0 * px();
    var best = vec4<f32>(0.0);
    var calm = 1000.0;
    for (var q = 0; q < 4; q = q + 1) {
        let dir = vec2<f32>(f32(q % 2) * 2.0 - 1.0, f32(q / 2) * 2.0 - 1.0);
        var sum = vec4<f32>(0.0);
        var sq = vec3<f32>(0.0);
        for (var i = 0; i < 16; i = i + 1) {
            let c = sample(uv + dir * vec2<f32>(f32(i % 4), f32(i / 4)) * 1.33 * s);
            sum = sum + c;
            sq = sq + c.rgb * c.rgb;
        }
        let m = sum / 16.0;
        let v = dot(abs(sq / 16.0 - m.rgb * m.rgb), vec3<f32>(1.0));
        if (v < calm) {
            calm = v;
            best = m;
        }
    }
    return best;
}
