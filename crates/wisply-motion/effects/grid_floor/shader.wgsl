fn lit(base: vec4<f32>, light: vec3<f32>) -> vec4<f32> {
    let l = clamp(light, vec3<f32>(0.0), vec3<f32>(1.0));
    let c = base.rgb + (vec3<f32>(1.0) - min(base.rgb, vec3<f32>(1.0))) * l;
    return vec4<f32>(c, max(base.a, max(l.r, max(l.g, l.b))));
}

fn effect(uv: vec2<f32>) -> vec4<f32> {
    let wide = vec2<f32>(fw.size.x / fw.size.y, 1.0);
    let c = sample(uv);
    let down = uv.y - p_horizon();
    let sky = exp(-abs(down) * 26.0) * 0.55;
    var l = vec3<f32>(p_r(), p_g(), p_b()) * sky;
    if (down > 0.0) {
        let z = 0.16 / max(down, 0.002);
        let g = vec2<f32>((uv.x - 0.5) * wide.x * z * 5.5, z * 3.0 + fw.time * p_speed() * 2.0);
        let w = vec2<f32>(z * 5.5, z * z * 18.75) / fw.size.y * 1.6;
        let d = abs(fract(g) - vec2<f32>(0.5));
        let near = vec2<f32>(0.5) - d;
        let line = vec2<f32>(1.0) - smoothstep(vec2<f32>(0.0), w + vec2<f32>(0.015), near);
        let glow = exp(-min(near.x, near.y) * 9.0) * 0.28;
        let fade = smoothstep(0.0, 0.16, down);
        l = l + vec3<f32>(p_r(), p_g(), p_b()) * (max(line.x, line.y) + glow) * fade;
    }
    return lit(c, l * p_strength());
}
