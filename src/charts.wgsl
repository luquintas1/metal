// A ring of pieces of liquid metal, one for each program, and around it the ring of how full the computer
// is. Each piece is a box with round edges that was bent: from how far a pixel is from its edge comes how
// high it is there, and from that what of the studio (`studio.wgsl`) it shows. The liquid moves with the clock.
//
//   0: how many pieces   1: the one that is picked, or -1   2, 3: where they begin and end, as a part of the radius
//   4..11: where each one ends, 0..1 of the turn   12: how full, 0..1, or -1 without that ring   13: the ripples, 0..1
//   16..19: the color of the ring around   20..23: the part of it that is empty   24..55: the color of each piece

fn box(q: vec2<f32>, half: vec2<f32>, round: f32) -> f32 {
    let d = abs(q) - half + round;
    return min(max(d.x, d.y), 0.0) + length(max(d, vec2<f32>(0.0))) - round;
}

fn color(first: u32) -> vec3<f32> {
    return vec3<f32>(rune_param(first), rune_param(first + 1u), rune_param(first + 2u));
}

// How the surface of the liquid leans: waves that bend the next ones
fn lean(p: vec2<f32>) -> vec2<f32> {
    let t = u_rune.time;
    var q = p / 34.0;
    var out = vec2<f32>(0.0);
    var high = 1.0;
    for (var i = 0; i < 4; i++) {
        let k = f32(i);
        q += 0.75 * sin(q.yx * 1.25 + vec2<f32>(t * 0.55 + k * 1.9, k * 2.3 - t * 0.43));
        out += high * cos(q + vec2<f32>(t * 0.31, -t * 0.27));
        q = turn(q, 1.1) * 1.45;
        high *= 0.55;
    }
    return out;
}

// A piece bent around the middle: `from` and `to` of the turn, between two radii. How far, and how it leans
fn piece(p: vec2<f32>, at: f32, from: f32, to: f32, inner: f32, outer: f32, gap: f32, round: f32, bevel: f32) -> vec3<f32> {
    let r = max(length(p), 0.001);
    let half = vec2<f32>(max((to - from) * 0.5 * TAU * r - gap, 0.0), (outer - inner) * 0.5);
    // Without ends when it goes all around
    let along = select((fract(at - (from + to) * 0.5 + 0.5) - 0.5) * TAU * r, 0.0, to - from > 0.999);
    let q = vec2<f32>(along, r - (inner + outer) * 0.5);
    let c = min(round, min(half.x, half.y));
    let d = box(q, half, c);
    let e = 0.35;
    let g = vec2<f32>(box(q + vec2<f32>(e, 0.0), half, c) - box(q - vec2<f32>(e, 0.0), half, c), box(q + vec2<f32>(0.0, e), half, c) - box(q - vec2<f32>(0.0, e), half, c)) / (2.0 * e);
    let out = p / r;
    let steep = 1.0 - clamp(-d / min(bevel, half.y), 0.0, 1.0);
    return vec3<f32>(d, (vec2<f32>(out.y, -out.x) * g.x + out * g.y) * steep);
}

fn shine(leans: vec2<f32>, p: vec2<f32>, tint: vec3<f32>, deep: f32) -> vec3<f32> {
    let edge = leans * 0.94;
    let n = vec3<f32>(edge, sqrt(max(1.0 - dot(edge, edge), 0.05))) + vec3<f32>(lean(p) * deep * rune_param(13), 0.0);
    return metal(normalize(n), tint);
}

fn over(front: vec3<f32>, a: f32, back: vec4<f32>) -> vec4<f32> {
    return vec4<f32>(front * a, a) + back * (1.0 - a);
}

@fragment
fn fs_main(in: RuneShaderIn) -> @location(0) vec4<f32> {
    let p = (in.uv - vec2<f32>(0.5)) * u_rune.size * vec2<f32>(1.0, -1.0);
    let sharp = u_rune.pixel_size.x / u_rune.size.x;
    let half = min(u_rune.size.x, u_rune.size.y) * 0.5;
    let r = length(p);
    let at = fract(atan2(p.x, p.y) / TAU + 1.0);
    let count = u32(rune_param(0));
    var out = vec4<f32>(0.0);

    let full = rune_param(12);
    if (full >= 0.0) {
        let wide = 3.2;
        let edge = half - 5.0;
        let track = clamp(0.5 - (abs(r - edge) - wide * 0.55) * sharp, 0.0, 1.0);
        out = over(color(20u), track * rune_param(23), out);
        let lit = piece(p, at, 0.0, clamp(full, 0.004, 1.0), edge - wide, edge + wide, 0.0, wide, wide);
        out = over(color(16u), 0.3 * exp(-max(lit.x, 0.0) / 3.0) * step(0.0, half - r), out);
        out = over(shine(lit.yz, p, color(16u), 0.2), clamp(0.5 - lit.x * sharp, 0.0, 1.0), out);
    }

    var best = vec3<f32>(1e6, 0.0, 0.0);
    var which = 0u;
    var from = 0.0;
    for (var i = 0u; i < count; i++) {
        let to = rune_param(4u + i);
        if (to - from > 0.0005) {
            let up = select(0.0, 7.0, i == u32(max(rune_param(1), 0.0)) && rune_param(1) >= 0.0);
            let s = piece(p, at, from, to, half * rune_param(2), half * rune_param(3) + up, 1.3, 6.0, 15.0);
            if (s.x < best.x) { best = s; which = i; }
        }
        from = to;
    }
    if (best.x < 60.0) {
        let tint = color(24u + which * 4u);
        // Its light on what is around
        out = over(tint, 0.22 * exp(-max(best.x, 0.0) / 5.0) * smoothstep(0.0, 6.0, half - r), out);
        out = over(shine(best.yz, p, tint, 0.3), clamp(0.5 - best.x * sharp, 0.0, 1.0), out);
    }
    if (out.a <= 0.0) { return vec4<f32>(0.0); }
    return rune_from_srgb(vec4<f32>(rune_linear_to_srgb(out.rgb / out.a), out.a));
}
