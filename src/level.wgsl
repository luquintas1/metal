// The last seconds as the level of a liquid metal: a tube of it on top, and the depth of it below.
//
//   0: how many seconds   1: how far it has gone to the next one, 0..1   2: the ripples, 0..1
//   4..7: the color   8..: each second, 0..1, the newest at the end

fn value(i: i32) -> f32 {
    return clamp(rune_param(8u + u32(clamp(i, 0, i32(rune_param(0)) - 1))), 0.0, 1.0);
}

// Goes through all of them without corners
fn level(x: f32) -> f32 {
    let at = x * (rune_param(0) - 2.0) + rune_param(1);
    let i = i32(floor(at));
    let t = fract(at);
    let a = value(i - 1);
    let b = value(i);
    let c = value(i + 1);
    let d = value(i + 2);
    return clamp(b + 0.5 * t * (c - a + t * (2.0 * a - 5.0 * b + 4.0 * c - d + t * (3.0 * (b - c) + d - a))), 0.0, 1.0);
}

@fragment
fn fs_main(in: RuneShaderIn) -> @location(0) vec4<f32> {
    let size = u_rune.size;
    let wide = 2.0;
    let room = size.y - 2.0 * wide - 2.0;
    let p = vec2<f32>(in.uv.x, 1.0 - in.uv.y) * size;
    let y = level(in.uv.x) * room + wide + 1.0;
    let slope = (level(in.uv.x + 0.7 / size.x) - level(in.uv.x - 0.7 / size.x)) * room / 1.4;
    let up = normalize(vec2<f32>(-slope, 1.0));
    let d = (p.y - y) * up.y;
    let sharp = u_rune.pixel_size.y / size.y;
    let tint = vec3<f32>(rune_param(4), rune_param(5), rune_param(6));
    let t = u_rune.time;

    let k = clamp(d / wide, -1.0, 1.0);
    let tube = metal(normalize(vec3<f32>(up * k, sqrt(1.0 - k * k) + 0.05)), tint);
    let line = clamp(0.5 - (abs(d) - wide) * sharp, 0.0, 1.0);

    let q = p / 15.0;
    let bent = q + 0.8 * sin(q.yx * 1.2 + vec2<f32>(t * 0.6, -t * 0.45));
    let deep = metal(normalize(vec3<f32>(cos(bent + 0.6 * sin(bent.yx * 1.9 - t * 0.5)) * 0.42 * rune_param(2), 1.0)), tint);
    let below = step(d, 0.0) * mix(0.06, 0.5, pow(clamp(p.y / max(y, 1.0), 0.0, 1.0), 1.6));
    // It comes from nothing, at the left
    let a = (line + below * (1.0 - line)) * smoothstep(0.0, 0.12, in.uv.x);
    if (a <= 0.0) { return vec4<f32>(0.0); }
    let c = mix(deep, tube, line / max(line + below * (1.0 - line), 0.001));
    return rune_from_srgb(vec4<f32>(rune_linear_to_srgb(c), a));
}
