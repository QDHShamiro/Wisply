fn ease_io(x: f32) -> f32 {
    return x * x * x * (x * (x * 6.0 - 15.0) + 10.0);
}

fn face(uv: vec2<f32>, turn: f32, half: f32, back: f32, use_b: bool) -> vec4<f32> {
    let eye = 1.6;
    let d = vec3<f32>(uv - vec2<f32>(0.5), eye);
    let n = vec3<f32>(sin(turn), 0.0, -cos(turn));
    let t = vec3<f32>(cos(turn), 0.0, sin(turn));
    let facing = dot(d, n);
    if (facing > -0.0001) {
        return vec4<f32>(0.0);
    }
    let cam = vec3<f32>(0.0, 0.0, -(half + eye) - back);
    let p = cam + d * ((half - dot(cam, n)) / facing);
    let at = vec2<f32>(dot(p, t), p.y) + vec2<f32>(0.5);
    if (at.x < 0.0 || at.x > 1.0 || at.y < 0.0 || at.y > 1.0) {
        return vec4<f32>(0.0);
    }
    let light = 1.0 - p_shade() * (1.0 - cos(turn));
    var c = sample_a(at);
    if (use_b) {
        c = sample_b(at);
    }
    return vec4<f32>(c.rgb * light, c.a);
}

fn transition(uv: vec2<f32>, progress: f32) -> vec4<f32> {
    let turn = ease_io(progress) * 3.14159265;
    let back = sin(progress * 3.14159265) * 0.5;
    if (turn < 1.57079633) {
        let a = face(uv, -turn, 0.0, back, false);
        return vec4<f32>(a.rgb, max(a.a, step(0.0001, progress)));
    }
    let b = face(uv, 3.14159265 - turn, 0.0, back, true);
    return vec4<f32>(b.rgb, max(b.a, step(progress, 0.9999)));
}
