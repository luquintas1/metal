// A ring that fills from the top, to the right, with round ends.
//
//   0: how full, 0..1   1: what is bad: 0 nothing, 1 full, 2 empty   2: how thick, as a part of its size
//   4..7: its color   8..11: the color of what is bad   12..15: the part that is empty

const TAU: f32 = 6.2831853;

@fragment
fn fs_main(in: RuneShaderIn) -> @location(0) vec4<f32> {
    let size = u_rune.pixel_size;
    let p = (in.uv - vec2<f32>(0.5)) * size;
    let wide = rune_param(2) * min(size.x, size.y);
    let r = min(size.x, size.y) * 0.5 - wide * 0.5 - 0.5;
    let full = clamp(rune_param(0), 0.0, 1.0);
    let track = clamp(0.5 - (abs(length(p) - r) - wide * 0.5), 0.0, 1.0);

    // From the nearest point of the arc: inside of its angle, or one of the two ends
    let angle = fract(atan2(p.x, -p.y) / TAU + 1.0);
    let end = vec2<f32>(sin(full * TAU), -cos(full * TAU)) * r;
    let tips = min(length(p - vec2<f32>(0.0, -r)), length(p - end));
    let d = select(tips, abs(length(p) - r), angle <= full);
    // Almost nothing is still a dot, and nothing is nothing
    let arc = clamp(0.5 - (d - wide * 0.5), 0.0, 1.0) * smoothstep(0.0, 0.01, full);

    let high = smoothstep(0.72, 0.85, full);
    let low = 1.0 - smoothstep(0.15, 0.25, full);
    let bad = select(select(0.0, high, rune_param(1) > 0.5), low, rune_param(1) > 1.5);
    let ink = mix(vec4<f32>(rune_param(4), rune_param(5), rune_param(6), rune_param(7)), vec4<f32>(rune_param(8), rune_param(9), rune_param(10), rune_param(11)), bad);
    let empty = vec4<f32>(rune_param(12), rune_param(13), rune_param(14), rune_param(15));
    let under = empty.a * track * (1.0 - arc);
    let over = ink.a * arc;
    let a = under + over;
    if (a <= 0.0) { return vec4<f32>(0.0); }
    return rune_from_srgb(vec4<f32>(rune_linear_to_srgb((empty.rgb * under + ink.rgb * over) / a), a));
}
