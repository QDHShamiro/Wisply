fn effect(uv: vec2<f32>) -> vec4<f32> {
    let p = (uv - vec2<f32>(0.5)) * p_count() + vec2<f32>(0.5) - vec2<f32>(p_move_x(), p_move_y()) * fw.time * p_count();
    return sample(select(fract(p), fw_mirror(p), p_mirror() > 0.5));
}
