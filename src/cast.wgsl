// A key of the keyboard, of liquid metal: a cap with a hollow on top, where the metal ripples when it is pressed.
// It goes after `studio.wgsl`.
//
//   0: how far it is pressed, 0..1   1: another number for each key, so that no two ripple the same
//   2: how much of the height is left free around the cap   3: how much it flows, 0..1   4..7: the color

fn cap(p: vec2<f32>, half: vec2<f32>, r: f32) -> f32 {
    let q = abs(p) - half + r;
    return min(max(q.x, q.y), 0.0) + length(max(q, vec2<f32>(0.0))) - r;
}

// Which way it goes out of the cap
fn away(p: vec2<f32>, half: vec2<f32>, r: f32) -> vec2<f32> {
    let e = vec2<f32>(0.01, 0.0);
    let g = vec2<f32>(cap(p + e.xy, half, r) - cap(p - e.xy, half, r), cap(p + e.yx, half, r) - cap(p - e.yx, half, r));
    return g / max(length(g), 0.0001);
}

@fragment
fn fs_main(in: RuneShaderIn) -> @location(0) vec4<f32> {
    // The height of the whole element is 1, and y goes up
    let wide = u_rune.size.x / u_rune.size.y;
    let one = 1.0 / u_rune.pixel_size.y;
    let p = (in.uv - vec2<f32>(0.5)) * vec2<f32>(wide, -1.0);
    let press = clamp(rune_param(0), 0.0, 1.0);
    let seed = rune_param(1);
    let free = rune_param(2);
    let tint = vec3<f32>(rune_param(4), rune_param(5), rune_param(6));
    let t = u_rune.time * rune_param(3);

    let half = vec2<f32>(wide, 1.0) * 0.5 - free;
    let body = cap(p, half, 0.2);
    // The top is smaller, and nearer to the back. It goes down with the finger
    let middle = vec2<f32>(0.0, 0.045 - 0.03 * press);
    let top = half - vec2<f32>(0.075, 0.095);
    let face = cap(p - middle, top, 0.15);

    let side = away(p, half, 0.2);
    let rim = away(p - middle, top, 0.15);
    // Around the top: a slope that is steeper near the edge
    let edge = clamp(-body / 0.1, 0.0, 1.0);
    let slope = normalize(vec3<f32>(side * mix(0.95, 0.6, edge), 0.55));
    // The top itself: hollow, with waves that cross it, and rings that leave from the middle when it is pressed
    let q = p * 4.2 + vec2<f32>(seed * 3.7, seed * 1.9);
    let bent = q + 0.7 * sin(q.yx * 1.3 + vec2<f32>(t * 0.9, -t * 0.7));
    let waves = cos(bent + 0.6 * sin(bent.yx * 1.8 - t * 0.8)) * (0.15 + 0.1 * press);
    let far = length(p - middle);
    let rings = (p - middle) / max(far, 0.02) * sin(far * 26.0 - (1.0 - press) * 14.0) * 0.3 * press * smoothstep(0.0, 0.1, far);
    let hollow = -(p - middle) / max(top, vec2<f32>(0.01)) * vec2<f32>(0.1, 0.16);
    let flat_ = normalize(vec3<f32>(hollow + waves + rings + vec2<f32>(0.0, 0.16), 1.0));
    // Between the two, a thin round edge that shines
    let lip = 1.0 - smoothstep(0.0, 0.035, abs(face));
    let on = clamp(0.5 - face / max(one * 1.5, 0.02), 0.0, 1.0);
    let n = normalize(mix(mix(slope, flat_, on), vec3<f32>(rim * 0.45, 0.8), lip * 0.7));

    var c = metal(n, tint);
    // What is written on it has to be read: the top never gets dark, and the sides are always darker than it
    // On them the horizon of the studio would be a notch at each corner
    let wall = mix(tint * mix(0.12, 0.5, smoothstep(-0.9, 0.9, side.y)) * mix(0.7, 1.1, edge), c * 0.5, 0.2);
    c = mix(wall, max(c, tint * 0.5) * 1.04, on);
    c = c + tint * lip * 0.12;

    let a = clamp(0.5 - body / one, 0.0, 1.0);
    // Its shadow, for the light windows
    let below = cap(p + vec2<f32>(0.0, 0.03), half, 0.2);
    let shade = 0.42 * pow(1.0 - smoothstep(-0.02, free * 0.95, below), 2.0);
    let all = a + shade * (1.0 - a);
    if (all <= 0.0) { return vec4<f32>(0.0); }
    return rune_from_srgb(vec4<f32>(rune_linear_to_srgb(c * a / all), all));
}
