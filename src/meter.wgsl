// A straight bar that fills from the left.
//
//   0: how full, 0..1
//   4..7: its color   8..11: the part that is empty

@fragment
fn fs_main(in: RuneShaderIn) -> @location(0) vec4<f32> {
    let size = u_rune.pixel_size;
    let x = in.uv.x * size.x;
    // The edge is as sharp as a pixel, also on its way
    let on = clamp(clamp(rune_param(0), 0.0, 1.0) * size.x - x + 0.5, 0.0, 1.0) * step(0.001, rune_param(0));
    let ink = vec4<f32>(rune_param(4), rune_param(5), rune_param(6), rune_param(7));
    let empty = vec4<f32>(rune_param(8), rune_param(9), rune_param(10), rune_param(11));
    let under = empty.a * (1.0 - on);
    let over = ink.a * on;
    let a = under + over;
    if (a <= 0.0) { return vec4<f32>(0.0); }
    return rune_from_srgb(vec4<f32>(rune_linear_to_srgb((empty.rgb * under + ink.rgb * over) / a), a));
}
