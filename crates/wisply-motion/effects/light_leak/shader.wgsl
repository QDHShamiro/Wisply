fn transition(uv: vec2<f32>, progress: f32) -> vec4<f32> {
    let k = sin(progress * 3.14159265);
    let c = mix(sample_a(uv), sample_b(uv), smoothstep(0.35, 0.65, progress));
    let x = uv.x - mix(-0.3, 1.3, progress);
    let bend = x + 0.25 * sin(uv.y * 2.6 + progress * 3.0);
    let leak = exp(-bend * bend * 5.0) + 0.5 * exp(-pow(bend - 0.35, 2.0) * 18.0);
    let tint = mix(vec3<f32>(1.0, 0.95, 0.9), vec3<f32>(1.0, 0.45, 0.12), p_warmth());
    let add = tint * leak * k * p_strength() * c.a;
    return vec4<f32>(c.rgb + (vec3<f32>(c.a) - min(c.rgb, vec3<f32>(c.a))) * min(add, vec3<f32>(1.0)), c.a);
}
