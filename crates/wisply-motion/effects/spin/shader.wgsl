fn ease_io(x: f32) -> f32 {
    return x * x * x * (x * (x * 6.0 - 15.0) + 10.0);
}

fn transition(uv: vec2<f32>, progress: f32) -> vec4<f32> {
    let wide = vec2<f32>(fw.size.x / fw.size.y, 1.0);
    let speed = sin(progress * 3.14159265);
    let now = ease_io(progress);
    let full = p_turn() * 0.0174533;
    let size = 1.0 + 0.5 * speed;
    var acc = vec4<f32>(0.0);
    for (var i = 0; i < 16; i = i + 1) {
        let k = f32(i) / 15.0 - 0.5;
        var turn = full * now + k * speed * full * 0.12;
        if (progress >= 0.5) {
            turn = turn - full;
        }
        let p = (uv - vec2<f32>(0.5)) * wide / size;
        let q = vec2<f32>(p.x * cos(turn) + p.y * sin(turn), p.y * cos(turn) - p.x * sin(turn));
        let at = fw_mirror(q / wide + vec2<f32>(0.5));
        if (progress < 0.5) {
            acc = acc + sample_a(at);
        } else {
            acc = acc + sample_b(at);
        }
    }
    return acc / 16.0;
}
