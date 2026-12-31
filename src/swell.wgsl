// A window that goes from one size to another: maximized, in full screen, and back. It stretches as something thick
// would: the sides that have the furthest to go leave first and bulge, and a film of metal passes over what is written
// while the picture of the old size becomes the one of the new. At 0 and at 1 it is only a picture, pixel by pixel.
//
//   0: how far it is, 0..1   1: 0 hides it   2: how round the corners are at the start   3: and at the end
//   4..7: where it was, x, y, w, h   8..11: where it goes   12..15: the color   16: 1 when there is a second picture

fn ease(t: f32) -> f32 {
    let x = clamp(t, 0.0, 1.0);
    return x * x * x * (x * (x * 6.0 - 15.0) + 10.0);
}

fn box(q: vec2<f32>, half: vec2<f32>, round: f32) -> f32 {
    let d = abs(q) - half + round;
    return min(max(d.x, d.y), 0.0) + length(max(d, vec2<f32>(0.0))) - round;
}

// The four sides now: left, top, right, bottom
fn sides(t: f32) -> vec4<f32> {
    let a = vec4<f32>(rune_param(4), rune_param(5), rune_param(4) + rune_param(6), rune_param(5) + rune_param(7));
    let b = vec4<f32>(rune_param(8), rune_param(9), rune_param(8) + rune_param(10), rune_param(9) + rune_param(11));
    let far = abs(b - a);
    let most = max(max(far.x, far.y), max(far.z, far.w));
    let late = 0.16 * (1.0 - far / max(most, 1.0));
    let k = vec4<f32>(ease((t - late.x) / 0.84), ease((t - late.y) / 0.84), ease((t - late.z) / 0.84), ease((t - late.w) / 0.84));
    return mix(a, b, k);
}

fn lean(p: vec2<f32>, t: f32) -> vec2<f32> {
    var q = p / 150.0;
    var out = vec2<f32>(0.0);
    var high = 1.0;
    for (var i = 0; i < 3; i++) {
        let k = f32(i);
        q += 0.7 * sin(q.yx * 1.2 + vec2<f32>(t * 3.0 + k * 1.9, k * 2.3 - t * 2.4));
        out += high * cos(q + vec2<f32>(t * 2.0, -t * 1.7));
        q = turn(q, 1.1) * 1.4;
        high *= 0.5;
    }
    return out;
}

// Half a pixel from its edges, or past them there is nothing
fn within(at: vec2<f32>, size: u32) -> vec2<f32> {
    let half = 0.5 * u_rune.size / max(u_rune.pixel_size, vec2<f32>(1.0));
    let all = max(vec2<f32>(rune_param(size), rune_param(size + 1u)), vec2<f32>(1.0));
    return clamp(at, half, all - half) / all;
}

fn shape(p: vec2<f32>, s: vec4<f32>, moving: f32, round: f32) -> f32 {
    let half = max((s.zw - s.xy) * 0.5, vec2<f32>(1.0));
    let q = p - (s.xy + s.zw) * 0.5;
    // The middle of each side is ahead of its corners
    let at = clamp(q / half, vec2<f32>(-1.0), vec2<f32>(1.0));
    let more = moving * min(16.0, min(half.x, half.y) * 0.08) * vec2<f32>(1.0 - at.y * at.y, 1.0 - at.x * at.x);
    return box(q, half - moving * 6.0 + more, min(round, min(half.x, half.y)));
}

@fragment
fn fs_main(in: RuneShaderIn) -> @location(0) vec4<f32> {
    if (rune_param(1) <= 0.0) { return vec4<f32>(0.0); }
    let t = clamp(rune_param(0), 0.0, 1.0);
    let p = in.uv * u_rune.size;
    let sharp = u_rune.pixel_size.x / u_rune.size.x;
    let s = sides(t);
    if (p.x < s.x - 40.0 || p.y < s.y - 40.0 || p.x > s.z + 40.0 || p.y > s.w + 40.0) { return vec4<f32>(0.0); }

    // 0 at both ends, also in how fast it changes: nothing may jump there
    let moving = pow(sin(3.14159265 * t), 2.0);
    let round = mix(rune_param(2), rune_param(3), ease(t)) + moving * 22.0;
    let d = shape(p, s, moving, round);
    if (d > 30.0) { return vec4<f32>(0.0); }
    let e = 0.6;
    let g = vec2<f32>(shape(p + vec2<f32>(e, 0.0), s, moving, round) - shape(p - vec2<f32>(e, 0.0), s, moving, round), shape(p + vec2<f32>(0.0, e), s, moving, round) - shape(p - vec2<f32>(0.0, e), s, moving, round)) / (2.0 * e);

    let waves = lean(p, t);
    // What is written stays by the corner at the top, as programs keep it: so both pictures say the same in the same place
    let at = p - s.xy + waves * 4.0 * moving;
    let old = rune_srgb_to_linear(rune_tex0_srgb(within(at, 6u)).rgb);
    var seen = old;
    if (rune_param(16) > 0.5) {
        seen = mix(old, rune_srgb_to_linear(rune_tex1_srgb(within(at, 10u)).rgb), smoothstep(0.36, 0.5, t));
    }
    let tint = vec3<f32>(rune_param(12), rune_param(13), rune_param(14));
    var rgb = seen;
    if (moving > 0.0) {
        // Thick at the edge, thin over the rest
        let edge = pow(1.0 - clamp(-d / 30.0, 0.0, 1.0), 2.0);
        var n = g * edge * 0.95 + waves * 0.16;
        n.y = -n.y;
        let up = sqrt(max(1.0 - dot(n, n), 0.05));
        let film = metal(normalize(vec3<f32>(n, up)), mix(tint, seen + 0.12, 0.6));
        rgb = mix(seen, film, moving * clamp(0.6 + edge, 0.0, 1.0));
    }
    let a = clamp(0.5 - d * sharp, 0.0, 1.0);
    let glow = 0.28 * exp(-max(d, 0.0) / 6.0) * moving;
    let all = a + glow * (1.0 - a);
    if (all <= 0.0) { return vec4<f32>(0.0); }
    return rune_from_srgb(vec4<f32>(rune_linear_to_srgb((rgb * a + tint * glow * (1.0 - a)) / all), all));
}
