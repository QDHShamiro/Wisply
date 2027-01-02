fn ease_io(x: f32) -> f32 {
    return x * x * x * (x * (x * 6.0 - 15.0) + 10.0);
}

fn transition(uv: vec2<f32>, progress: f32) -> vec4<f32> {
    let n = max(round(p_turns()), 1.0);
    let y = ease_io(progress) * n;
    let speed = sin(progress * 3.14159265) * p_blur();
    var acc = vec4<f32>(0.0);
    for (var i = 0; i < 16; i = i + 1) {
        let at = uv.y + y + (f32(i) / 15.0 - 0.5) * speed;
        let which = floor(at);
        let p = vec2<f32>(uv.x, fract(at));
        let last = which >= n - 0.5 || (which > 0.5 && (which % 2.0) > 0.5);
        if (last) {
            acc = acc + sample_b(p);
        } else {
            acc = acc + sample_a(p);
        }
    }
    return acc / 16.0;
}
